//! App-owned layout preferences. The caller owns the versioned envelope and
//! validates its meaning. Storage bounds the bytes and publishes whole files.
use crate::{
    layout_storage::{self, MAX_FILE_BYTES, Restore, Writer},
    preference_warnings::{Preference, Reporter},
};
use gpui_kit::{App, Global};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    thread::JoinHandle,
};

type Snapshots = [Option<Arc<[u8]>>; 3];

#[derive(Clone, Copy)]
enum Profile {
    Project,
    Preview,
    Source,
}

impl Profile {
    const ALL: [Self; 3] = [Self::Project, Self::Preview, Self::Source];

    fn parse(profile: &str) -> Option<Self> {
        match profile {
            "project" => Some(Self::Project),
            "preview" => Some(Self::Preview),
            "source" => Some(Self::Source),
            _ => None,
        }
    }

    fn preference(self) -> Preference {
        match self {
            Self::Project => Preference::Project,
            Self::Preview => Preference::Preview,
            Self::Source => Preference::Source,
        }
    }

    fn filename(self) -> &'static str {
        match self {
            Self::Project => "workbench-project.json",
            Self::Preview => "workbench-preview.json",
            Self::Source => "workbench-source.json",
        }
    }
}

#[derive(Default)]
struct Preferences {
    layouts: Snapshots,
    restore: [Restore; 3],
    revisions: [u64; 3],
    writer: Option<Writer<3>>,
}

impl Global for Preferences {}

pub(in crate::workbench) fn install(cx: &mut App, directory: Option<PathBuf>) {
    if cx.has_global::<Preferences>() {
        // Reinstallation is a startup/test operation. Finish the old writer
        // before reading or opening another writer for the same profile.
        if let Some(worker) = stop(cx) {
            join(worker);
        }
    } else {
        cx.on_app_quit(|cx| {
            let worker = stop(cx);
            let executor = cx.background_executor().clone();
            async move {
                if let Some(worker) = worker {
                    executor.spawn(async move { join(worker) }).await;
                }
            }
        })
        .detach();
    }

    let preferences = if let Some(directory) = directory {
        // Read each small local file once before opening the first workbench.
        let mut restore = [Restore::Ready; 3];
        let layouts = Profile::ALL.map(|profile| {
            let path = directory.join(profile.filename());
            read(&path)
                .inspect_err(|error| {
                    if error.kind() != io::ErrorKind::NotFound {
                        restore[profile as usize].reject();
                        eprintln!(
                            "Cannot read workbench layout from {}: {error}",
                            path.display()
                        );
                    }
                })
                .ok()
                .map(Arc::from)
        });
        let writer = start_writer(directory, Reporter::get(cx))
            .inspect_err(|error| eprintln!("Cannot start workbench layout writer: {error}"))
            .ok();
        Preferences {
            layouts,
            restore,
            writer,
            revisions: [0; 3],
        }
    } else {
        Preferences::default()
    };
    cx.set_global(preferences);
}

pub(in crate::workbench) fn enabled(cx: &App) -> bool {
    cx.has_global::<Preferences>()
}

pub(super) fn restore_state<'a>(cx: &'a mut App, profile: &str) -> Option<&'a mut Restore> {
    let profile = Profile::parse(profile)?;
    enabled(cx).then(|| &mut cx.global_mut::<Preferences>().restore[profile as usize])
}

pub(super) fn revision(cx: &App, profile: &str) -> u64 {
    Profile::parse(profile)
        .and_then(|p| {
            cx.try_global::<Preferences>()
                .map(|s| s.revisions[p as usize])
        })
        .unwrap_or(0)
}

pub(in crate::workbench) fn load(cx: &App, profile: &str) -> Option<Vec<u8>> {
    let profile = Profile::parse(profile)?;
    let preferences = cx.try_global::<Preferences>()?;
    preferences.layouts[profile as usize]
        .as_deref()
        .map(<[u8]>::to_vec)
}

pub(in crate::workbench) fn save(cx: &mut App, profile: &str, data: Vec<u8>) {
    let Some(profile) = Profile::parse(profile) else {
        return;
    };
    if !enabled(cx) {
        return;
    }
    let reporter = Reporter::get(cx);
    if data.len() > MAX_FILE_BYTES {
        reporter.published(profile.preference(), false);
        return;
    }
    let preferences = cx.global_mut::<Preferences>();
    let data: Arc<[u8]> = Arc::from(data);
    if preferences.restore[profile as usize] == Restore::Ready
        && preferences
            .writer
            .as_ref()
            .is_none_or(|writer| !writer.save(profile as usize, data.clone()))
    {
        reporter.published(profile.preference(), false);
    }
    preferences.layouts[profile as usize] = Some(data);
    preferences.revisions[profile as usize] += 1;
}

#[cfg(test)]
pub(in crate::workbench) fn flush(cx: &App) {
    if let Some(writer) = cx
        .try_global::<Preferences>()
        .and_then(|p| p.writer.as_ref())
    {
        writer.flush();
    }
}

fn stop(cx: &mut App) -> Option<JoinHandle<()>> {
    cx.global_mut::<Preferences>().writer.take()?.stop()
}

fn join(worker: JoinHandle<()>) {
    if worker.join().is_err() {
        eprintln!("Workbench layout writer stopped unexpectedly");
    }
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    layout_storage::read(path, "workbench layout exceeds the byte limit")
}

fn start_writer(directory: PathBuf, reporter: Reporter) -> io::Result<Writer<3>> {
    Writer::start(
        "workbench-layout",
        directory,
        reporter,
        Profile::ALL.map(|p| (p.filename(), p.preference())),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};
    use std::fs::{self, File};

    #[gpui::test]
    fn the_in_memory_store_is_optional_and_accepts_only_known_bounded_profiles(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            assert!(!enabled(cx));
            save(cx, "project", b"before installation".to_vec());
            assert!(load(cx, "project").is_none());

            install(cx, None);
            assert!(enabled(cx));
            save(cx, "project", b"project".to_vec());
            save(cx, "source", b"source".to_vec());
            save(cx, "../project", b"unknown".to_vec());
            save(cx, "project", vec![0; MAX_FILE_BYTES + 1]);
            flush(cx);
            assert_eq!(load(cx, "project").unwrap(), b"project");
            assert_eq!(load(cx, "source").unwrap(), b"source");
            assert!(load(cx, "preview").is_none());
            assert!(load(cx, "../project").is_none());
        });
    }

    #[test]
    fn bounded_reads_handle_missing_oversized_and_nonregular_layouts() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(Profile::Project.filename());
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::NotFound);
        fs::create_dir(&path).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        fs::remove_dir(&path).unwrap();

        let file = File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES as u64).unwrap();
        assert_eq!(read(&path).unwrap().len(), MAX_FILE_BYTES);
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(Profile::parse("../project").is_none());
    }

    #[test]
    fn flush_waits_for_publication_and_shutdown_drains_after_a_failure() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(Profile::Preview.filename());
        fs::create_dir(&path).unwrap();
        let reporter = Reporter::default();
        let mut writer = start_writer(directory.path().to_owned(), reporter.clone()).unwrap();
        writer.save(Profile::Preview as usize, Arc::from(&b"blocked"[..]));
        writer.flush();
        assert!(path.is_dir());
        assert!(reporter.failed(Preference::Preview));
        writer.save(Profile::Project as usize, Arc::from(&b"other"[..]));
        writer.flush();
        assert!(reporter.failed(Preference::Preview));
        assert!(!reporter.failed(Preference::Project));
        assert_eq!(
            read(&directory.path().join(Profile::Project.filename())).unwrap(),
            b"other"
        );

        fs::remove_dir(&path).unwrap();
        writer.save(Profile::Preview as usize, Arc::from(&b"first"[..]));
        writer.flush();
        assert_eq!(read(&path).unwrap(), b"first");
        assert!(!reporter.failed(Preference::Preview));

        writer.save(Profile::Preview as usize, Arc::from(&b"second"[..]));
        writer.save(Profile::Preview as usize, Arc::from(&b"final"[..]));
        writer.stop().unwrap().join().unwrap();
        assert_eq!(read(&path).unwrap(), b"final");
    }

    #[gpui::test]
    fn reinstall_drains_only_panels_then_quit_drains_both_layout_stores(cx: &mut TestAppContext) {
        use crate::window_layout::{self, storage as windows};
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        cx.update(|cx| {
            install(cx, Some(path.to_owned()));
            windows::install(cx, Some(path.to_owned()));
            save(cx, "project", b"before".to_vec());
            install(cx, Some(path.to_owned()));
            assert_eq!(load(cx, "project").unwrap(), b"before");
            windows::reset(cx);
            save(cx, "project", b"after".to_vec());
            save(cx, "source", b"source".to_vec());
        });
        cx.update(App::shutdown);
        assert_eq!(
            fs::read(path.join("workbench-project.json")).unwrap(),
            b"after"
        );
        assert_eq!(
            fs::read(path.join("workbench-source.json")).unwrap(),
            b"source"
        );
        let bytes = fs::read(path.join(window_layout::FILENAME)).unwrap();
        assert!(window_layout::parse_snapshot(&bytes).is_some());
    }
}
