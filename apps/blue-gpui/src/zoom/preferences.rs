use crate::atomic_file;
use crate::preference_warnings::{Preference, Reporter};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level(u16);

impl Default for Level {
    fn default() -> Self {
        Self(100)
    }
}

impl Level {
    pub(crate) fn new(percent: u16) -> Option<Self> {
        ((50..=300).contains(&percent) && percent.is_multiple_of(10)).then_some(Self(percent))
    }

    pub(crate) fn percent(self) -> u16 {
        self.0
    }

    pub(crate) fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.
    }

    pub(crate) fn step(self, direction: i8) -> Self {
        Self(
            self.0
                .saturating_add_signed(i16::from(direction.signum()) * 10)
                .clamp(50, 300),
        )
    }
}

pub(crate) fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let root = env::home_dir()?.join("Library/Application Support");
    #[cfg(windows)]
    let root = PathBuf::from(env::var_os("APPDATA")?);
    #[cfg(not(any(target_os = "macos", windows)))]
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))?;
    root.is_absolute().then(|| root.join("Blue"))
}

/// Publish only absent settings, even when two app launches race.
pub(crate) fn seed_preference(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let staged = atomic_file::stage(path, |file| file.write_all(bytes))?;
    match staged.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error.error),
    }
}

/// Run once at startup before the preference owners read their files. Settings
/// with a shared Electron filename require separate validation in settings/store.
/// Never import script grants, databases, locks or arbitrary profile contents.
pub(crate) fn migrate_legacy() {
    if let Some(dir) = config_dir() {
        migrate_from_sibling(&dir);
    }
}

fn migrate_from_sibling(dir: &Path) {
    let legacy = dir.with_file_name("blue-gpui");
    for name in [
        "zoom-percent",
        "recent-projects",
        "workbench-project.json",
        "workbench-preview.json",
        "workbench-source.json",
        "file-manager.json",
    ] {
        let target = dir.join(name);
        if let Err(error) = migrate_file(&legacy.join(name), &target) {
            eprintln!("Cannot migrate {}: {error}", target.display());
        }
    }
}

fn migrate_file(source: &Path, target: &Path) -> io::Result<()> {
    // Largest allowed preference is the File Manager profile. Each owner
    // applies its own format and size checks on load.
    const LIMIT: u64 = 1024 * 1024;
    if target.try_exists()? || !source.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let mut bytes = Vec::new();
    fs::File::open(source)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 <= LIMIT {
        seed_preference(target, &bytes)?;
    }
    Ok(())
}

fn replace(path: &Path, level: Level) -> io::Result<()> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(directory)?;
    atomic_file::stage(path, |file| writeln!(file, "{}", level.percent()))?.persist(path)?;
    Ok(())
}

/// App-owned FIFO. Only shutdown waits for the writer. A failed replacement
/// leaves the previous file intact and the worker ready for the next change.
pub(crate) struct Preferences {
    sender: Option<mpsc::Sender<Level>>,
    reporter: Reporter,
    worker: Option<thread::JoinHandle<()>>,
}

impl Preferences {
    pub(crate) fn open(reporter: Reporter) -> (Self, Level) {
        if let Some(dir) = config_dir() {
            return Self::with_reporter(dir.join("zoom-percent"), reporter);
        }
        eprintln!("Cannot locate user configuration directory for app zoom");
        (
            Self {
                sender: None,
                reporter,
                worker: None,
            },
            Level::default(),
        )
    }

    #[cfg(any(test, feature = "zoom-probe", feature = "visual-audit"))]
    pub(crate) fn at(path: PathBuf) -> (Self, Level) {
        Self::with_reporter(path, Reporter::default())
    }

    fn with_reporter(path: PathBuf, reporter: Reporter) -> (Self, Level) {
        let level = match fs::read_to_string(&path) {
            Ok(text) => text
                .trim()
                .parse()
                .ok()
                .and_then(Level::new)
                .unwrap_or_default(),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("Cannot read {}: {error}", path.display());
                }
                Level::default()
            }
        };
        let preferences = Self::start(reporter, move |level| replace(&path, level));
        (preferences, level)
    }

    fn start(
        reporter: Reporter,
        mut write: impl FnMut(Level) -> io::Result<()> + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let report = reporter.clone();
        let worker = thread::Builder::new()
            .name("zoom-preferences".into())
            .spawn(move || {
                for level in receiver {
                    report.published(Preference::Zoom, write(level).is_ok());
                }
            })
            .inspect_err(|error| eprintln!("Cannot start app zoom writer: {error}"))
            .ok();
        Self {
            sender: Some(sender),
            reporter,
            worker,
        }
    }

    pub(super) fn close(mut self) -> Option<thread::JoinHandle<()>> {
        drop(self.sender.take());
        self.worker.take()
    }

    pub(crate) fn save(&self, level: Level) {
        if self
            .sender
            .as_ref()
            .is_none_or(|sender| sender.send(level).is_err())
        {
            self.reporter.published(Preference::Zoom, false);
        }
    }
}

impl Drop for Preferences {
    fn drop(&mut self) {
        drop(self.sender.take());
        join(self.worker.take());
    }
}

pub(super) fn join(worker: Option<thread::JoinHandle<()>>) {
    if let Some(worker) = worker
        && worker.join().is_err()
    {
        eprintln!("App zoom writer stopped unexpectedly");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_levels_and_steps() {
        assert_eq!(Level::default().percent(), 100);
        for percent in 0..=u16::MAX {
            assert_eq!(
                Level::new(percent).is_some(),
                (50..=300).step_by(10).any(|n| n == percent)
            );
        }
        for percent in (50..=300).step_by(10) {
            let level = Level::new(percent).unwrap();
            assert_eq!(level.factor(), f32::from(percent) / 100.);
            assert_eq!(level.step(-1).percent(), (percent - 10).max(50));
            assert_eq!(level.step(1).percent(), (percent + 10).min(300));
        }
    }

    #[test]
    fn missing_and_invalid_files_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom-percent");
        assert_eq!(Preferences::at(path.clone()).1, Level::default());
        assert!(!path.exists());
        for bytes in [
            "", "NaN", "-50", "40", "55", "310", "65536", "150.0", "120 150",
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(Preferences::at(path.clone()).1, Level::default());
            assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
        }
    }

    use gpui_kit::{self as gpui, App, TestAppContext};

    #[gpui::test]
    fn lifecycle_zoom_writer_drains_after_other_quit_observers(cx: &mut TestAppContext) {
        use std::time::Duration;
        let (release, gate) = mpsc::channel();
        let (sent, saved) = mpsc::channel();
        let prefs = Preferences::start(Reporter::default(), move |level| {
            // Bound a regression that joins before the next observer runs.
            gate.recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            sent.send(level).unwrap();
            Ok(())
        });
        prefs.save(Level(120));
        cx.update(|cx| {
            crate::configure(cx);
            crate::zoom::install(cx, Some((prefs, Level(120))));
            cx.on_app_quit(move |cx| {
                assert!(cx.global::<crate::zoom::Zoom>().preferences.is_none());
                release.send(()).unwrap();
                async {}
            })
            .detach();
        });
        cx.update(App::shutdown);
        assert_eq!(saved.try_recv().unwrap(), Level(120));
    }

    #[test]
    fn shutdown_drains_rapid_changes_in_order_and_recovers_after_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom-percent");
        fs::create_dir(&path).unwrap();
        let target = path.clone();
        let (tx, rx) = mpsc::channel();
        let reporter = Reporter::default();
        let prefs = Preferences::start(reporter.clone(), move |level| {
            let saved = replace(&target, level);
            tx.send((level, saved.is_ok())).unwrap();
            saved
        });
        prefs.save(Level(150));
        assert_eq!(rx.recv().unwrap(), (Level(150), false));
        fs::remove_dir(&path).unwrap();
        let commands = [Level(200), Level(300), Level(50), Level::default()];
        for level in commands {
            prefs.save(level);
        }
        drop(prefs);
        assert_eq!(
            rx.into_iter().collect::<Vec<_>>(),
            commands.map(|level| (level, true))
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "100\n");
        assert!(!reporter.failed(Preference::Zoom));
    }

    #[test]
    fn hundred_save_and_reopen_cycles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Blue/zoom-percent");
        let (mut prefs, mut current) = Preferences::at(path.clone());
        assert_eq!(current, Level::default());
        for i in 0..100 {
            let next = Level(50 + (i % 26) * 10);
            prefs.save(next);
            drop(prefs);
            (prefs, current) = Preferences::at(path.clone());
            assert_eq!(current, next);
        }
    }

    #[test]
    fn legacy_preferences_fill_only_absent_desktop_files() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("Blue");
        let old = home.path().join("blue-gpui");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("zoom-percent"), "130").unwrap();
        fs::write(old.join("recent-projects"), [0, 255]).unwrap();
        fs::write(old.join("workbench-project.json"), "{}").unwrap();
        fs::write(old.join("file-manager.json"), "{}").unwrap();
        let excluded = [
            "program-settings.json",
            "script-permissions.json",
            "blue_libraries.sqlite",
        ];
        for name in excluded {
            fs::write(old.join(name), "private").unwrap();
        }
        migrate_from_sibling(&dir);
        let zoom = dir.join("zoom-percent");
        assert_eq!(Preferences::at(zoom.clone()).1, Level(130));
        assert_eq!(fs::read(dir.join("recent-projects")).unwrap(), [0, 255]);
        for name in ["workbench-project.json", "file-manager.json"] {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"{}");
        }
        for name in excluded {
            assert!(!dir.join(name).exists());
        }
        fs::write(&zoom, "150").unwrap();
        migrate_from_sibling(&dir);
        seed_preference(&zoom, b"120").unwrap();
        assert_eq!(fs::read(zoom).unwrap(), b"150");
        assert_eq!(fs::read(old.join("zoom-percent")).unwrap(), b"130");
    }

    #[test]
    fn config_dir_uses_blue_folder_name() {
        if let Some(dir) = config_dir() {
            assert_eq!(dir.file_name(), Some(std::ffi::OsStr::new("Blue")));
        }
    }

    #[test]
    fn failed_zoom_write_is_reported_and_a_successful_write_rearms_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom-percent");
        let reporter = Reporter::default();
        let save = |level| {
            let (prefs, _) = Preferences::with_reporter(path.clone(), reporter.clone());
            prefs.save(level);
            drop(prefs);
        };
        fs::create_dir(&path).unwrap();
        save(Level(140));
        assert!(reporter.failed(Preference::Zoom));
        fs::remove_dir(&path).unwrap();
        save(Level(160));
        assert_eq!(fs::read_to_string(&path).unwrap(), "160\n");
        assert!(!reporter.failed(Preference::Zoom));
    }
}
