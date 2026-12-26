//! The session lock survives atomic replacement of its sibling snapshot. A
//! scanner must hold the same lock before it can offer an abandoned snapshot.
//! The original project path is display metadata only, never a write target.
use crate::atomic_file;
use blue_host::sha256_hex;
use same_file::Handle;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::{self, File, TryLockError},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use tempfile::NamedTempFile;

#[cfg(test)]
mod tests;

const PREFIX: &str = "blue-recovery-";
const ID_LEN: usize = 24;
const RECORD_LIMIT: usize = 64 * 1024 * 1024;
const SCAN_LIMIT: usize = 2 * RECORD_LIMIT;
const RECORD_COUNT: usize = 64;
const HEADER_LIMIT: usize = 400 * 1024;
const HASH_LEN: usize = 64;

pub(super) struct Lease {
    lock: PathBuf,
    owner: Handle,
    snapshot: Option<Snapshot>,
    generation: Arc<()>,
}

struct Snapshot {
    handle: Handle,
    digest: String,
}

impl Snapshot {
    fn verify(&self, path: &Path) -> io::Result<()> {
        // The lock coordinates Blue sessions. Other writers can still
        // replace content in place, even with a new valid checksum.
        let mut file = self.handle.as_file();
        file.rewind()?;
        let mut prefix = [0; HASH_LEN];
        file.read_exact(&mut prefix)?;
        if prefix != self.digest.as_bytes() {
            return Err(invalid());
        }
        let mut body = Vec::new();
        file.take((RECORD_LIMIT - HASH_LEN + 1) as u64)
            .read_to_end(&mut body)?;
        if body.len() > RECORD_LIMIT - HASH_LEN || sha256_hex(&body) != self.digest {
            return Err(invalid());
        }
        check_identity(path, &self.handle)
    }
}

pub(super) struct Prepared {
    digest: String,
    generation: Arc<()>,
    staged: NamedTempFile,
}

#[derive(Default)]
pub(super) struct Scan {
    pub(super) records: Vec<Record>,
    pub(super) damaged: usize,
    pub(super) deferred: usize,
}

pub(super) struct Record {
    pub(super) lease: Lease,
    pub(super) original: Option<PathBuf>,
    pub(super) timestamp: u64,
    pub(super) xml: String,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid recovery snapshot")
}

fn check_root(root: &Path) -> io::Result<()> {
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !fs::symlink_metadata(root)?.is_dir() {
        return Err(invalid());
    }
    Ok(())
}

fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(invalid());
    }
    Ok(metadata)
}

fn check_identity(path: &Path, expected: &Handle) -> io::Result<()> {
    regular(path)?;
    if Handle::from_path(path)? != *expected {
        return Err(invalid());
    }
    Ok(())
}

impl Lease {
    pub(super) fn create(root: &Path) -> io::Result<Self> {
        if !root.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.recursive(true).create(root)?;
        check_root(root)?;
        let file = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(ID_LEN)
            .suffix(".lock")
            .tempfile_in(root)?;
        file.as_file().try_lock()?;
        let (owner, lock) = file.keep().map_err(|e| e.error)?;
        Ok(Self {
            lock,
            owner: Handle::from_file(owner)?,
            snapshot: None,
            generation: Arc::new(()),
        })
    }

    fn path(&self) -> PathBuf {
        self.lock.with_extension("snapshot")
    }

    fn check(&self) -> io::Result<()> {
        check_root(self.lock.parent().ok_or_else(invalid)?)?;
        check_identity(&self.lock, &self.owner)?;
        if let Some(previous) = &self.snapshot {
            previous.verify(&self.path())?;
        }
        Ok(())
    }

    pub(super) fn prepare(&self, original: Option<&Path>, xml: &str) -> io::Result<Prepared> {
        self.check()?;
        let header = Header::new(&self.lock, original)?;
        let mut bytes = serde_json::to_vec(&header).map_err(|_| invalid())?;
        if bytes.len() > HEADER_LIMIT
            || xml.is_empty()
            || xml.len() > RECORD_LIMIT - HASH_LEN - 1 - bytes.len()
        {
            return Err(invalid());
        }
        bytes.push(b'\n');
        bytes.extend_from_slice(xml.as_bytes());
        let digest = sha256_hex(&bytes);
        let staged = atomic_file::stage(&self.path(), |file| {
            file.write_all(digest.as_bytes())?;
            file.write_all(&bytes)
        })?;
        Ok(Prepared {
            digest,
            generation: self.generation.clone(),
            staged,
        })
    }

    pub(super) fn publish(&mut self, prepared: Prepared) -> io::Result<()> {
        if !Arc::ptr_eq(&self.generation, &prepared.generation) {
            return Err(invalid());
        }
        self.check()?;
        let next = Snapshot {
            handle: Handle::from_file(prepared.staged.as_file().try_clone()?)?,
            digest: prepared.digest,
        };
        next.verify(prepared.staged.path())?;
        if self.snapshot.is_some() {
            prepared.staged.persist(self.path())
        } else {
            prepared.staged.persist_noclobber(self.path())
        }
        .map_err(|e| e.error)?;
        self.snapshot = Some(next);
        self.generation = Arc::new(());
        Ok(())
    }

    pub(super) fn retire(&mut self) -> io::Result<()> {
        self.generation = Arc::new(());
        if self.snapshot.is_some() {
            self.check()?;
            fs::remove_file(self.path())?;
            self.snapshot = None;
        }
        Ok(())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        // An abandoned snapshot must keep its lock file for the next scan.
        if self.snapshot.is_none()
            && self.check().is_ok()
            && fs::symlink_metadata(self.path()).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            let _ = fs::remove_file(&self.lock);
        }
        // A process forked before exec may still hold the open description.
        let _ = self.owner.as_file().unlock();
    }
}

// Version and native path representation are part of the checksummed header.
// Keep XML outside JSON so the reader can bound the header separately.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u8,
    session: String,
    timestamp: u64,
    #[cfg(unix)]
    unix: Option<Vec<u8>>,
    #[cfg(windows)]
    windows: Option<Vec<u16>>,
}

impl Header {
    fn new(lock: &Path, original: Option<&Path>) -> io::Result<Self> {
        if original.is_some_and(|path| !valid_path(path)) {
            return Err(invalid());
        }
        Ok(Self {
            version: 1,
            session: session_name(lock)?.to_owned(),
            timestamp: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(|_| invalid())?
                .as_secs(),
            #[cfg(unix)]
            unix: original.map(|p| std::os::unix::ffi::OsStrExt::as_bytes(p.as_os_str()).to_vec()),
            #[cfg(windows)]
            windows: original
                .map(|p| std::os::windows::ffi::OsStrExt::encode_wide(p.as_os_str()).collect()),
        })
    }

    fn original(self) -> io::Result<Option<PathBuf>> {
        #[cfg(unix)]
        let path = self.unix.map(|bytes| {
            use std::os::unix::ffi::OsStringExt;
            PathBuf::from(OsString::from_vec(bytes))
        });
        #[cfg(windows)]
        let path = self.windows.map(|units| {
            use std::os::windows::ffi::OsStringExt;
            PathBuf::from(OsString::from_wide(&units))
        });
        if path.as_deref().is_some_and(|p| !valid_path(p)) {
            return Err(invalid());
        }
        Ok(path)
    }
}

fn valid_path(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    path.is_absolute() && bytes.len() <= 64 * 1024 && !bytes.contains(&0)
}

fn session_name(path: &Path) -> io::Result<&str> {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    let id = name.strip_prefix(PREFIX).ok_or_else(invalid)?;
    if id.len() != ID_LEN || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(invalid());
    }
    Ok(name)
}

pub(super) fn scan(root: &Path) -> io::Result<Scan> {
    let mut result = Scan::default();
    match check_root(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(result),
        other => other?,
    }
    let mut remaining = SCAN_LIMIT;
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path.extension().is_none_or(|s| s != "snapshot") || session_name(&path).is_err() {
            continue;
        }
        if let Err(error) = claim(&path, &mut result, &mut remaining) {
            // A retiring session may have removed its copy since read_dir.
            if error.kind() != io::ErrorKind::NotFound || path.try_exists().unwrap_or(true) {
                result.damaged += 1;
            }
        }
    }
    result
        .records
        .sort_by_key(|record| std::cmp::Reverse(record.timestamp));
    Ok(result)
}

fn claim(path: &Path, scan: &mut Scan, remaining: &mut usize) -> io::Result<()> {
    regular(path)?;
    let lock = path.with_extension("lock");
    regular(&lock)?;
    let file = File::options().read(true).write(true).open(&lock)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let owner = Handle::from_file(file)?;
    check_identity(&lock, &owner)?;
    let size = usize::try_from(regular(path)?.len()).map_err(|_| invalid())?;
    if !(HASH_LEN + 1..=RECORD_LIMIT).contains(&size) {
        return Err(invalid());
    }
    if size > *remaining || scan.records.len() >= RECORD_COUNT {
        scan.deferred += 1;
        return Ok(());
    }
    // Charge invalid records too. Processing a directory full of damaged
    // files must not trigger unbounded reads at startup.
    *remaining -= size;
    let file = File::open(path)?;
    let snapshot = Handle::from_file(file.try_clone()?)?;
    check_identity(path, &snapshot)?;
    let mut bytes = Vec::with_capacity(size);
    file.take(size as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() != size || bytes[..HASH_LEN] != *sha256_hex(&bytes[HASH_LEN..]).as_bytes() {
        return Err(invalid());
    }
    let body = &bytes[HASH_LEN..];
    let end = body
        .iter()
        .take(HEADER_LIMIT + 1)
        .position(|&b| b == b'\n')
        .ok_or_else(invalid)?;
    let header: Header = serde_json::from_slice(&body[..end]).map_err(|_| invalid())?;
    if header.version != 1 || header.session != session_name(path)? || end + 1 == body.len() {
        return Err(invalid());
    }
    let xml = std::str::from_utf8(&body[end + 1..])
        .map_err(|_| invalid())?
        .to_owned();
    let timestamp = header.timestamp;
    let original = header.original()?;
    scan.records.push(Record {
        lease: Lease {
            lock,
            owner,
            snapshot: Some(Snapshot {
                handle: snapshot,
                digest: std::str::from_utf8(&bytes[..HASH_LEN])
                    .map_err(|_| invalid())?
                    .to_owned(),
            }),
            generation: Arc::new(()),
        },
        timestamp,
        original,
        xml,
    });
    Ok(())
}
