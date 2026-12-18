//! App-owned history of successful editable project opens and saves.
use gpui_kit::{App, Context, Global};
#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::{
    ffi::OsString,
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
use tempfile::NamedTempFile;

const LIMIT: usize = 10;
const MAX_PATH_BYTES: usize = 64 * 1024;

// The platform-specific version is followed by a byte count of entries,
// then each path prefixed with its byte length as a little-endian u32.
#[cfg(unix)]
const HEADER: &[u8] = b"blue-recent-projects-unix-v1\n";
#[cfg(windows)]
const HEADER: &[u8] = b"blue-recent-projects-windows-v1\n";
const MAX_FILE_BYTES: usize = HEADER.len() + 1 + LIMIT * (4 + MAX_PATH_BYTES);

#[derive(Default)]
struct RecentProjects {
    paths: Vec<PathBuf>,
    storage: Option<PathBuf>,
}

impl Global for RecentProjects {}

impl RecentProjects {
    fn at(storage: PathBuf) -> Self {
        let paths = load_or_empty(&storage).unwrap_or_else(|error| {
            eprintln!(
                "Cannot read recent projects from {}: {error}",
                storage.display()
            );
            Vec::new()
        });
        Self {
            paths,
            storage: Some(storage),
        }
    }

    fn update(&mut self, operation: Operation<'_>) -> io::Result<()> {
        let Some(path) = &self.storage else {
            operation.apply(&mut self.paths);
            return Ok(());
        };
        let record = matches!(operation, Operation::Record(_));

        // Atomic replacement makes startup reads safe, but writers must lock
        // across the read, edit and replacement to merge with other instances.
        let latest = lock(path).and_then(|guard| load_or_empty(path).map(|paths| (guard, paths)));
        let result = match latest {
            Ok((_guard, mut paths)) => {
                let saved = if operation.apply(&mut paths) {
                    replace(path, &paths)
                } else {
                    Ok(())
                };
                // Keep a failed removal visible so it can be retried.
                if saved.is_ok() || record {
                    self.paths = paths;
                }
                saved
            }
            Err(error) => {
                if record {
                    operation.apply(&mut self.paths);
                }
                Err(error)
            }
        };
        if let Err(error) = &result {
            eprintln!("Cannot save recent projects to {}: {error}", path.display());
        }
        result
    }
}

enum Operation<'a> {
    Record(&'a Path),
    Forget(&'a Path),
}

impl Operation<'_> {
    fn apply(self, paths: &mut Vec<PathBuf>) -> bool {
        match self {
            Self::Record(path) => {
                match position(paths, path) {
                    Some(0) => return false,
                    Some(index) => {
                        paths.remove(index);
                    }
                    None => {}
                }
                paths.insert(0, path.to_path_buf());
                paths.truncate(LIMIT);
            }
            Self::Forget(path) => {
                let Some(index) = position(paths, path) else {
                    return false;
                };
                paths.remove(index);
            }
        }
        true
    }
}

pub(crate) fn install(cx: &mut App) {
    if let Some(directory) = crate::zoom::preferences::config_dir() {
        install_at(directory.join("recent-projects"), cx);
    } else {
        eprintln!("Cannot locate user configuration directory for recent projects");
        cx.set_global(RecentProjects::default());
    }
}

pub(crate) fn install_at(path: PathBuf, cx: &mut App) {
    cx.set_global(RecentProjects::at(path));
}

/// A welcome window can stay open while another window opens or saves a project.
pub(crate) fn observe<T: 'static>(cx: &mut Context<T>) {
    cx.observe_global::<RecentProjects>(|_, cx| cx.notify())
        .detach();
}

pub(crate) fn paths(cx: &App) -> &[PathBuf] {
    cx.try_global::<RecentProjects>()
        .map_or(&[], |recents| recents.paths.as_slice())
}

pub(crate) fn record(path: &Path, cx: &mut App) {
    if is_project_path(path) && cx.has_global::<RecentProjects>() {
        let _ = cx
            .global_mut::<RecentProjects>()
            .update(Operation::Record(path));
    }
}

pub(crate) fn forget(path: &Path, cx: &mut App) -> Result<(), String> {
    if is_project_path(path) && cx.has_global::<RecentProjects>() {
        cx.global_mut::<RecentProjects>()
            .update(Operation::Forget(path))
            .map_err(|_| "Could not remove this recent project. Try again.".into())
    } else {
        Ok(())
    }
}

fn position(paths: &[PathBuf], path: &Path) -> Option<usize> {
    paths
        .iter()
        .position(|candidate| candidate.as_os_str() == path.as_os_str())
}

fn is_project_path(path: &Path) -> bool {
    path.is_absolute()
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
}

#[cfg(unix)]
fn encode_path(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(windows)]
fn encode_path(path: &Path) -> Vec<u8> {
    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(unix)]
fn decode_path(bytes: &[u8]) -> Option<PathBuf> {
    Some(OsString::from_vec(bytes.to_vec()).into())
}

#[cfg(windows)]
fn decode_path(bytes: &[u8]) -> Option<PathBuf> {
    let chunks = bytes.chunks_exact(2);
    if !chunks.remainder().is_empty() {
        return None;
    }
    let units: Vec<_> = chunks
        .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
        .collect();
    Some(OsString::from_wide(&units).into())
}

fn decode(bytes: &[u8]) -> Option<Vec<PathBuf>> {
    let (&count, mut entries) = bytes.strip_prefix(HEADER)?.split_first()?;
    let count = usize::from(count);
    if count > LIMIT {
        return None;
    }

    let mut paths = Vec::with_capacity(count);
    for _ in 0..count {
        let (length, rest) = entries.split_at_checked(4)?;
        let length = u32::from_le_bytes(length.try_into().ok()?) as usize;
        if length > MAX_PATH_BYTES {
            return None;
        }
        let (bytes, rest) = rest.split_at_checked(length)?;
        entries = rest;
        let path = decode_path(bytes)?;
        if !is_project_path(&path) || position(&paths, &path).is_some() {
            return None;
        }
        paths.push(path);
    }
    entries.is_empty().then_some(paths)
}

fn load(path: &Path) -> io::Result<Vec<PathBuf>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    decode(&bytes).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid recent-project settings",
        )
    })
}

fn load_or_empty(path: &Path) -> io::Result<Vec<PathBuf>> {
    match load(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            eprintln!(
                "Cannot read recent projects from {}: {error}",
                path.display()
            );
            Ok(Vec::new())
        }
        result => result,
    }
}

fn lock(path: &Path) -> io::Result<File> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(directory)?;
    // Keep the same lock file across replacements and process exits.
    let guard = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_added_extension("lock"))?;
    for _ in 0..3 {
        match guard.try_lock() {
            Ok(()) => return Ok(guard),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(5)),
            Err(error) => return Err(error.into()),
        }
    }
    guard.try_lock()?;
    Ok(guard)
}

fn stage(path: &Path, paths: &[PathBuf]) -> io::Result<NamedTempFile> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(directory)?;
    let mut staged = NamedTempFile::new_in(directory)?;
    staged.write_all(HEADER)?;
    staged.write_all(&[paths.len() as u8])?;
    for path in paths {
        let bytes = encode_path(path);
        if bytes.len() > MAX_PATH_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "project path is too long",
            ));
        }
        staged.write_all(&(bytes.len() as u32).to_le_bytes())?;
        staged.write_all(&bytes)?;
    }
    staged.as_file().sync_all()?;
    Ok(staged)
}

fn replace(path: &Path, paths: &[PathBuf]) -> io::Result<()> {
    stage(path, paths)?.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn most_recent_distinct_projects_survive_restart_and_removal(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("settings").join("recent-projects");
        let projects: Vec<_> = (0..12)
            .map(|number| dir.path().join(format!("{number}.BLUE")))
            .collect();
        fs::write(&projects[4], b"unchanged").unwrap();

        cx.update(|cx| {
            record(&projects[4], cx);
            forget(&projects[4], cx).unwrap();
            assert!(paths(cx).is_empty());

            cx.set_global(RecentProjects::default());
            record(&projects[4], cx);
            assert_eq!(paths(cx), std::slice::from_ref(&projects[4]));
            forget(&projects[4], cx).unwrap();
            assert!(paths(cx).is_empty());

            install_at(storage.clone(), cx);
            assert!(!storage.exists());
            for path in &projects {
                record(path, cx);
            }
            let mut expected: Vec<_> = projects[2..].iter().rev().cloned().collect();
            assert_eq!(paths(cx), expected);
            record(&projects[4], cx);
            expected.retain(|path| path != &projects[4]);
            expected.insert(0, projects[4].clone());
            for path in [
                PathBuf::from("relative.blue"),
                dir.path().join("ignored.csd"),
            ] {
                record(&path, cx);
            }
            install_at(storage.clone(), cx);
            assert_eq!(paths(cx), expected);

            forget(&projects[4], cx).unwrap();
            install_at(storage, cx);
            assert_eq!(paths(cx), &expected[1..]);
        });
        assert_eq!(fs::read(&projects[4]).unwrap(), b"unchanged");
    }

    #[gpui::test]
    fn malformed_settings_are_ignored_and_left_alone(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let project = dir.path().join("project.blue");
        let duplicate = [project.clone(), project.clone()];
        replace(&storage, &duplicate).unwrap();
        let repeated = fs::read(&storage).unwrap();
        replace(&storage, std::slice::from_ref(&project)).unwrap();
        let valid = fs::read(&storage).unwrap();
        let mut oversized = valid.clone();
        oversized.resize(MAX_FILE_BYTES + 2, 0);

        for corrupt in [
            b"old format".as_slice(),
            &valid[..valid.len() - 1],
            &repeated,
            &oversized,
        ] {
            fs::write(&storage, corrupt).unwrap();
            cx.update(|cx| {
                install_at(storage.clone(), cx);
                forget(&project, cx).unwrap();
                assert!(paths(cx).is_empty());
            });
            assert_eq!(fs::read(&storage).unwrap(), corrupt);
        }
        cx.update(|cx| record(&project, cx));
        assert_eq!(load(&storage).unwrap(), [project]);
    }

    #[gpui::test]
    fn inaccessible_settings_keep_memory_and_recover_on_the_next_record(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        fs::create_dir(&storage).unwrap();
        let sentinel = storage.join("keep");
        fs::write(&sentinel, b"untouched").unwrap();
        let project = dir.path().join("kept.blue");

        cx.update(|cx| {
            install_at(storage.clone(), cx);
            record(&project, cx);
            assert_eq!(paths(cx), std::slice::from_ref(&project));
            assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
            assert!(storage.with_added_extension("lock").is_file());
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
            fs::remove_file(&sentinel).unwrap();
            fs::remove_dir(&storage).unwrap();
            record(&project, cx);
            assert_eq!(load(&storage).unwrap(), [project]);
        });
    }

    #[test]
    fn stale_instances_merge_each_operation_with_the_committed_history() {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let a = dir.path().join("a.blue");
        let b = dir.path().join("b.blue");
        replace(&storage, std::slice::from_ref(&a)).unwrap();
        let mut first = RecentProjects::at(storage.clone());
        let mut second = RecentProjects::at(storage.clone());

        first.update(Operation::Forget(&a)).unwrap();
        second.update(Operation::Record(&b)).unwrap();
        assert_eq!(load(&storage).unwrap(), std::slice::from_ref(&b));

        first.update(Operation::Forget(&a)).unwrap();
        assert_eq!(first.paths, std::slice::from_ref(&b));
        first.update(Operation::Record(&a)).unwrap();
        assert_eq!(load(&storage).unwrap(), [a.clone(), b.clone()]);

        second.update(Operation::Forget(&a)).unwrap();
        assert_eq!(load(&storage).unwrap(), [b]);
    }

    #[gpui::test]
    fn a_contended_forget_keeps_the_project_visible_and_retryable(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let a = dir.path().join("a.blue");
        let b = dir.path().join("b.blue");
        replace(&storage, std::slice::from_ref(&a)).unwrap();
        cx.update(|cx| install_at(storage.clone(), cx));

        let guard = lock(&storage).unwrap();
        cx.update(|cx| {
            assert!(forget(&a, cx).is_err());
            assert_eq!(paths(cx), std::slice::from_ref(&a));
        });
        assert_eq!(load(&storage).unwrap(), std::slice::from_ref(&a));
        drop(guard);

        cx.update(|cx| {
            record(&b, cx);
            assert_eq!(paths(cx), [b.clone(), a.clone()]);
            forget(&a, cx).unwrap();
            assert_eq!(paths(cx), std::slice::from_ref(&b));
        });
        assert_eq!(load(&storage).unwrap(), [b]);
    }

    #[test]
    fn abandoning_a_staged_replacement_keeps_the_committed_history() {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let original = [dir.path().join("original.blue")];
        replace(&storage, &original).unwrap();
        let staged = stage(&storage, &[dir.path().join("unpublished.blue")]).unwrap();
        assert_eq!(load(&storage).unwrap(), original);
        drop(staged);
        assert_eq!(load(&storage).unwrap(), original);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn storage_round_trips_native_paths_without_normalizing_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let folder = dir.path().join("音 études");
        #[cfg(unix)]
        let special = OsString::from_vec(b"line\nbreak\\quote\"\xff.BLUE".to_vec());
        #[cfg(windows)]
        let special = OsString::from_wide(&[0xd800, 0x002e, 0x0042, 0x004c, 0x0055, 0x0045]);

        let original = [
            folder.join(&special),
            folder.join(".").join(&special),
            dir.path().join("unused").join("..").join("Piano.blue"),
        ];
        replace(&storage, &original).unwrap();
        let persisted: Vec<_> = load(&storage)
            .unwrap()
            .into_iter()
            .map(PathBuf::into_os_string)
            .collect();
        assert_eq!(persisted, original.map(PathBuf::into_os_string));
    }
}
