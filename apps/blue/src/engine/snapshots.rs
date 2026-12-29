//! A run holds its manifest exclusively until its process retires. A reviewer
//! must take that same lease, retaining both file handles until Keep or Delete.
//! Incomplete pairs from interrupted creation are deliberately never inferred.
use blue_host::sha256_hex;
use same_file::Handle;
use std::{
    ffi::OsStr,
    fs::{self, File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

const ID_LEN: usize = 24;
const MAX_FILES: usize = 64;
const MAX_BYTES: u64 = 128 * 1024 * 1024;

pub(super) struct Snapshot {
    candidate: std::sync::Arc<Candidate>,
    #[cfg(test)]
    _directory: tempfile::TempDir,
}

pub(crate) struct Candidate {
    path: PathBuf,
    csd: Handle,
    lease: Handle,
    record: String,
    length: u64,
}

impl Drop for Candidate {
    fn drop(&mut self) {
        // An unrelated child can still have a duplicate between fork and
        // exec. The last owner ends its lease here, even if that copy lingers.
        let _ = self.lease.as_file().unlock();
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Unverified temporary CSD")
}

#[cfg(not(test))]
fn directory() -> io::Result<PathBuf> {
    crate::zoom::preferences::config_dir()
        .map(|root| root.join("CsdSnapshots"))
        .ok_or_else(|| io::Error::other("Cannot locate the Blue temporary CSD directory"))
}

fn check_directory(root: &Path) -> io::Result<()> {
    let metadata = root.symlink_metadata()?;
    if !root.is_absolute() || !metadata.is_dir() {
        return Err(invalid());
    }
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o077 != 0 {
        return Err(invalid());
    }
    Ok(())
}

fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() {
        return Err(invalid());
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&metadata) != 1 {
        return Err(invalid());
    }
    Ok(metadata)
}

// same-file hashes the platform file key. This private token need only be
// comparable across compatible builds. A changed hash leaves the pair alone.
fn key(handle: &Handle) -> u64 {
    let mut hash = DefaultHasher::new();
    handle.hash(&mut hash);
    hash.finish()
}

impl Snapshot {
    pub(super) fn create(text: &str) -> io::Result<Self> {
        #[cfg(not(test))]
        {
            Ok(Self {
                candidate: Candidate::create_in(&directory()?, text)?.into(),
            })
        }

        #[cfg(test)]
        {
            let dir = tempfile::tempdir()?;
            Ok(Self {
                candidate: Candidate::create_in(&dir.path().join("csd"), text)?.into(),
                _directory: dir,
            })
        }
    }
}

impl Candidate {
    fn create_in(root: &Path, text: &str) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.recursive(true).create(root)?;
        check_directory(root)?;
        let mut file = tempfile::Builder::new()
            .prefix("blue-")
            .rand_bytes(ID_LEN)
            .suffix(".csd")
            .tempfile_in(root)?;
        file.write_all(text.as_bytes())?;
        let csd = Handle::from_file(file.reopen()?)?;
        let path = file.into_temp_path();

        // Publish a complete, already locked manifest. Until then the CSD
        // alone can never be offered, even to a simultaneous startup scan.
        let staged = tempfile::NamedTempFile::new_in(root)?;
        staged.as_file().try_lock()?;
        let lease = Handle::from_file(staged.as_file().try_clone()?)?;
        let mut candidate = Candidate {
            path: path.to_path_buf(),
            csd,
            lease,
            record: String::new(),
            length: text.len() as u64,
        };
        candidate.record = candidate.describe(&sha256_hex(text.as_bytes()))?;
        staged.as_file().write_all(candidate.record.as_bytes())?;
        let file = staged
            .persist_noclobber(candidate.manifest())
            .map_err(|e| e.error)?;
        candidate.lease = Handle::from_file(file)?;
        path.keep().map_err(|e| e.error)?;
        Ok(candidate)
    }
}

impl std::ops::Deref for Snapshot {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.candidate.path()
    }
}

impl AsRef<OsStr> for Snapshot {
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // A large CSD may take longer than a frame to verify. Hand off
        // the live lease together with the bytes, never just a path.
        let owner = self.candidate.clone();
        let retire = move || match owner.retire() {
            Ok(Removal::ManifestLeft(_, error)) | Err(error) => {
                eprintln!("Cannot retire a temporary Blue CSD: {error}")
            }
            _ => {}
        };
        if self.candidate.length > 64 * 1024 {
            if let Err(e) = std::thread::Builder::new()
                .name("Blue CSD retirement".into())
                .spawn(retire)
            {
                eprintln!("Temporary CSD retained until restart: {e}");
            }
        } else {
            retire();
        }
    }
}

impl Candidate {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn manifest(&self) -> PathBuf {
        self.path.with_extension("lease")
    }

    fn describe(&self, digest: &str) -> io::Result<String> {
        let metadata = self.csd.as_file().metadata()?;
        let modified = metadata
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| invalid())?
            .as_nanos();
        let name = self
            .path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(invalid)?;
        Ok(format!(
            "Blue-CSD-1 {name} {} {} {} {modified} {digest}\n",
            key(&self.lease),
            key(&self.csd),
            metadata.len()
        ))
    }

    fn check_paths(&self) -> io::Result<()> {
        check_directory(self.path.parent().ok_or_else(invalid)?)?;
        for (path, expected) in [(&self.manifest(), &self.lease), (&self.path, &self.csd)] {
            regular(path)?;
            if Handle::from_path(path)? != *expected {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn verify(&self) -> io::Result<()> {
        self.check_paths()?;
        let mut lease = self.lease.as_file();
        lease.rewind()?;
        let mut bytes = Vec::new();
        lease.take(513).read_to_end(&mut bytes)?;
        if bytes != self.record.as_bytes() {
            return Err(invalid());
        }
        // Reject size or time changes before reading an unexpected payload.
        let digest = self
            .record
            .split_ascii_whitespace()
            .next_back()
            .ok_or_else(invalid)?;
        let mut csd = self.csd.as_file();
        csd.rewind()?;
        if digest.len() != 64
            || csd.metadata()?.len() != self.length
            || self.describe(digest)? != self.record
            || blue_host::sha256_reader_hex(csd.take(self.length.saturating_add(1)))? != digest
            || self.describe(digest)? != self.record
        {
            return Err(invalid());
        }
        self.check_paths()
    }

    fn retire(&self) -> io::Result<Removal> {
        self.verify()?;
        fs::remove_file(&self.path)?;
        Ok(self.retire_manifest())
    }

    fn retire_manifest(&self) -> Removal {
        let manifest = self.manifest();
        let result = regular(&manifest).and_then(|_| {
            if Handle::from_path(&manifest)? != self.lease {
                return Err(invalid());
            }
            fs::remove_file(&manifest)
        });
        match result {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Removal::ManifestLeft(manifest, error)
            }
            _ => Removal::Deleted,
        }
    }

    pub(crate) fn remove(self) -> io::Result<Removal> {
        match self.retire() {
            Ok(outcome) => Ok(outcome),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                Ok(Removal::Skipped)
            }
            Err(e) => Err(e),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Removal {
    Deleted,
    ManifestLeft(PathBuf, io::Error),
    Skipped,
}

pub(crate) fn abandoned() -> io::Result<Vec<Candidate>> {
    #[cfg(not(test))]
    {
        scan(&directory()?)
    }
    #[cfg(test)]
    Ok(Vec::new())
}

fn scan(root: &Path) -> io::Result<Vec<Candidate>> {
    match check_directory(root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        checked => checked?,
    }
    let mut remaining = MAX_BYTES;
    let mut candidates = Vec::new();
    for entry in fs::read_dir(root)?.take(4096) {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Some(id) = path
            .file_name()
            .and_then(OsStr::to_str)
            .and_then(|s| s.strip_prefix("blue-"))
            .and_then(|s| s.strip_suffix(".csd"))
        else {
            continue;
        };
        if id.len() != ID_LEN || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        match claim(path, &mut remaining) {
            Ok(Some(candidate)) => candidates.push(candidate),
            Ok(None) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) => {}
            Err(e) => eprintln!("Cannot verify a temporary Blue CSD: {e}"),
        }
        if candidates.len() >= MAX_FILES {
            break;
        }
    }
    candidates.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(candidates)
}

fn claim(path: PathBuf, remaining: &mut u64) -> io::Result<Option<Candidate>> {
    let manifest = path.with_extension("lease");
    regular(&manifest)?;
    let mut file = File::options().read(true).write(true).open(manifest)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let size = regular(&path)?.len();
    if size > *remaining {
        return Ok(None);
    }
    *remaining -= size;
    let mut record = String::new();
    (&mut file).take(513).read_to_string(&mut record)?;
    if record.len() > 512 || !record.starts_with("Blue-CSD-1 ") {
        return Err(invalid());
    }
    let candidate = Candidate {
        csd: Handle::from_file(File::open(&path)?)?,
        lease: Handle::from_file(file)?,
        path,
        record,
        length: size,
    };
    candidate.verify()?;
    Ok(Some(candidate))
}
