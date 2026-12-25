use crate::atomic_file;
use std::{
    env, fs,
    io::{self, Write},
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
    worker: Option<thread::JoinHandle<()>>,
}

impl Preferences {
    pub(crate) fn open() -> (Self, Level) {
        if let Some(dir) = config_dir() {
            return Self::at(dir.join("zoom-percent"));
        }
        eprintln!("Cannot locate user configuration directory for app zoom");
        (
            Self {
                sender: None,
                worker: None,
            },
            Level::default(),
        )
    }

    pub(crate) fn at(path: PathBuf) -> (Self, Level) {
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
        let preferences = Self::start(move |level| {
            if let Err(error) = replace(&path, level) {
                eprintln!("Cannot save {}: {error}", path.display());
            }
        });
        (preferences, level)
    }

    fn start(mut write: impl FnMut(Level) + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("zoom-preferences".into())
            .spawn(move || {
                for level in receiver {
                    write(level);
                }
            })
            .inspect_err(|error| eprintln!("Cannot start app zoom writer: {error}"))
            .ok();
        Self {
            sender: Some(sender),
            worker,
        }
    }

    pub(crate) fn save(&self, level: Level) {
        if self
            .sender
            .as_ref()
            .is_none_or(|sender| sender.send(level).is_err())
        {
            eprintln!("Cannot save app zoom: writer unavailable");
        }
    }
}

impl Drop for Preferences {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            eprintln!("App zoom writer stopped unexpectedly");
        }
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

    #[test]
    fn shutdown_drains_rapid_changes_in_order_and_recovers_after_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom-percent");
        fs::create_dir(&path).unwrap();
        let target = path.clone();
        let (tx, rx) = mpsc::channel();
        let prefs = Preferences::start(move |level| {
            let saved = replace(&target, level).is_ok();
            tx.send((level, saved)).unwrap();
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
    fn config_dir_uses_blue_folder_name() {
        if let Some(dir) = config_dir() {
            assert_eq!(dir.file_name(), Some(std::ffi::OsStr::new("Blue")));
        }
    }
}
