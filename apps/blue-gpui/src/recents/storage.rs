use super::{LIMIT, Operation, is_project_path, position};
use crate::atomic_file;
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

const MAX_PATH_BYTES: usize = 64 * 1024;

// The platform-specific version is followed by a byte count of entries,
// then each path prefixed with its byte length as a little-endian u32.
#[cfg(unix)]
const HEADER: &[u8] = b"blue-recent-projects-unix-v1\n";
#[cfg(windows)]
const HEADER: &[u8] = b"blue-recent-projects-windows-v1\n";
pub(super) const MAX_FILE_BYTES: usize = HEADER.len() + 1 + LIMIT * (4 + MAX_PATH_BYTES);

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
        let length = usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()?;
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

pub(super) fn load(path: &Path) -> io::Result<Vec<PathBuf>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(u64::try_from(MAX_FILE_BYTES + 1).map_err(|_| io::ErrorKind::InvalidData)?)
        .read_to_end(&mut bytes)?;
    decode(&bytes).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid recent-project settings",
        )
    })
}

pub(super) fn load_or_empty(path: &Path) -> io::Result<Vec<PathBuf>> {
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

pub(super) fn lock(path: &Path) -> io::Result<File> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(directory)?;
    // Keep the same lock file across replacements and process exits.
    let guard = open_lock(&path.with_added_extension("lock"))?;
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

fn open_lock(path: &Path) -> io::Result<File> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => check_lock_type(&metadata)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match File::options()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
            {
                Ok(file) => return Ok(file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    check_lock_type(&fs::symlink_metadata(path)?)?;
                }
                Err(error) => return Err(error),
            }
        }
        Err(error) => return Err(error),
    }
    // Read/write also avoids the write-only FIFO open waiting for a reader if
    // the path is replaced between the metadata check and open on macOS/Linux.
    let file = File::options().read(true).write(true).open(path)?;
    check_lock_type(&file.metadata()?)?;
    check_lock_type(&fs::symlink_metadata(path)?)?;
    Ok(file)
}

fn check_lock_type(metadata: &fs::Metadata) -> io::Result<()> {
    if metadata.is_file() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular recent-projects lock file",
        ))
    }
}

pub(super) fn validate(path: &Path) -> io::Result<()> {
    check_path_length(encode_path(path).len())?;
    Ok(())
}

fn check_path_length(length: usize) -> io::Result<u32> {
    if length > MAX_PATH_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "project path is too long",
        ));
    }
    u32::try_from(length).map_err(|_| io::ErrorKind::InvalidInput.into())
}

pub(super) fn stage(path: &Path, paths: &[PathBuf]) -> io::Result<tempfile::NamedTempFile> {
    let count = u8::try_from(paths.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    atomic_file::stage(path, |staged| {
        staged.write_all(HEADER)?;
        staged.write_all(&[count])?;
        for path in paths {
            let bytes = encode_path(path);
            staged.write_all(&check_path_length(bytes.len())?.to_le_bytes())?;
            staged.write_all(&bytes)?;
        }
        Ok(())
    })
}

pub(super) fn replace(path: &Path, paths: &[PathBuf]) -> io::Result<()> {
    stage(path, paths)?.persist(path)?;
    Ok(())
}

#[derive(Debug)]
pub(super) struct MergeError {
    pub(super) error: io::Error,
    pub(super) before: Option<Vec<PathBuf>>,
}

impl From<io::Error> for MergeError {
    fn from(error: io::Error) -> Self {
        Self {
            error,
            before: None,
        }
    }
}

pub(super) fn merge(path: &Path, operations: &[Operation]) -> Result<Vec<PathBuf>, MergeError> {
    merge_with(path, operations, replace)
}

pub(super) fn merge_with(
    path: &Path,
    operations: &[Operation],
    publish: impl FnOnce(&Path, &[PathBuf]) -> io::Result<()>,
) -> Result<Vec<PathBuf>, MergeError> {
    // The lock file survives atomic replacement and is held across read, edit and rename.
    let _guard = lock(path)?;
    let before = load_or_empty(path)?;
    let mut paths = before.clone();
    let mut changed = false;
    for operation in operations {
        changed |= operation.apply(&mut paths);
    }
    if changed {
        publish(path, &paths).map_err(|error| MergeError {
            error,
            before: Some(before),
        })?;
    }
    Ok(paths)
}
