//! Java-compatible sibling, always optional alongside private recovery.
//! A live owner locks the sibling itself. Neither a matching filename nor
//! matching bytes authorize adoption, replacement or deletion after restart.
use crate::{atomic_file, audio_file_version::FileVersion};
use same_file::Handle;
use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

const LIMIT: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Sidecar(Option<Owned>);

struct Owned {
    path: PathBuf,
    directory: Handle,
    original: FileVersion,
    sibling: FileVersion,
    xml: String,
}

pub(super) struct Prepared<'a> {
    expected: &'a str,
    original_path: PathBuf,
    previous: Option<Handle>,
    staged: atomic_file::OwnedStage,
    next: Owned,
}

fn conflict() -> io::Error {
    io::Error::new(io::ErrorKind::ResourceBusy, "Backup destination changed")
}

fn sibling(original: &Path) -> io::Result<PathBuf> {
    if !original.is_absolute()
        || !original
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut path = original.as_os_str().to_owned();
    path.push("~");
    Ok(path.into())
}

fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() {
        return Err(conflict());
    }
    Ok(metadata)
}

fn directory(path: &Path) -> io::Result<Handle> {
    Handle::from_path(path.parent().ok_or_else(conflict)?)
}

fn writable(path: &Path) -> io::Result<()> {
    if regular(path)?.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.sibling.identity.as_file().unlock();
    }
}

fn verify_bytes(mut file: &File, xml: &str) -> io::Result<()> {
    if file.metadata()?.len() != xml.len() as u64 {
        return Err(conflict());
    }
    file.rewind()?;
    let mut buffer = [0; 8192];
    for expected in xml.as_bytes().chunks(buffer.len()) {
        file.read_exact(&mut buffer[..expected.len()])?;
        if &buffer[..expected.len()] != expected {
            return Err(conflict());
        }
    }

    Ok(())
}

impl Owned {
    // A Java writer could have changed the file in place despite our advisory
    // lock. Compare through the locked handle and check the name again last.
    fn verify(&self, path: &Path) -> io::Result<()> {
        verify_bytes(self.sibling.identity.as_file(), &self.xml)?;
        if directory(path)? != self.directory || !self.sibling.check_path(path)? {
            return Err(conflict());
        }
        Ok(())
    }
}

impl Sidecar {
    pub(super) fn is_owned(&self) -> bool {
        self.0.is_some()
    }

    #[cfg(test)]
    pub(super) fn verified_xml(&self, path: &Path) -> io::Result<&str> {
        let current = self.0.as_ref().ok_or_else(conflict)?;
        current.verify(path)?;
        Ok(&current.xml)
    }

    pub(super) fn prepare<'a>(
        path: &Path,
        xml: &str,
        expected: &'a str,
    ) -> io::Result<Prepared<'a>> {
        let destination = sibling(path)?;
        if xml.is_empty() || xml.len() > LIMIT {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        writable(path)?;
        let original = FileVersion::new(File::options().read(true).write(true).open(path)?)?;
        verify_bytes(original.identity.as_file(), expected)?;
        let directory = directory(path)?;
        let previous = match regular(&destination) {
            Ok(_) => Some(Handle::from_path(&destination)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let staged =
            atomic_file::OwnedStage::new(&destination, |file| file.write_all(xml.as_bytes()))?;
        let sibling = FileVersion::new(staged.as_file().try_clone()?)?;
        sibling.identity.as_file().try_lock()?;
        Ok(Prepared {
            expected,
            original_path: path.to_owned(),
            previous,
            staged,
            next: Owned {
                path: destination,
                directory,
                original,
                sibling,
                xml: xml.to_owned(),
            },
        })
    }

    pub(super) fn publish(&mut self, prepared: Prepared<'_>) -> io::Result<()> {
        let Prepared {
            expected,
            original_path,
            previous,
            staged,
            next,
        } = prepared;
        next.verify(staged.path())?;
        writable(&original_path)?;
        verify_bytes(next.original.identity.as_file(), expected)?;
        if !next.original.check_path(&original_path)? {
            return Err(conflict());
        }
        match (&self.0, previous) {
            (None, None) => {
                staged.persist_noclobber(&next.path)?;
            }
            (Some(current), Some(expected))
                if current.path.as_os_str() == next.path.as_os_str()
                    && current.original.matches(&next.original)
                    && current.sibling.identity == expected =>
            {
                // As for explicit Save, a non-cooperating writer after the
                // final comparison and before rename cannot be excluded.
                current.verify(&current.path)?;
                staged.replace(&next.path)?;
            }
            _ => return Err(conflict()),
        }
        self.0 = Some(next);
        Ok(())
    }

    pub(super) fn retire(&mut self) -> io::Result<()> {
        // Save can legitimately replace the original before this runs.
        if let Some(current) = self.0.take() {
            current.verify(&current.path)?;
            fs::remove_file(&current.path)?;
        }
        Ok(())
    }
}

/// A reader holds the lock through the prompt but never adopts the file for
/// writing or retirement. Revalidate both names after the user answers.
pub(super) struct Backup {
    pub(super) original: PathBuf,
    path: PathBuf,
    pub(super) xml: String,
    source: Option<(FileVersion, String)>,
    reader: SharedRead,
    directory: Handle,
    explicit: bool,
}

struct SharedRead(FileVersion);

impl Drop for SharedRead {
    fn drop(&mut self) {
        // A subprocess can briefly inherit this descriptor during spawn.
        // Release our lock explicitly even if another copy is still open.
        let _ = self.0.identity.as_file().unlock();
    }
}

// The original may be corrupt or non-UTF-8. Keep only a digest while asking.
fn original_digest(version: &FileVersion) -> io::Result<String> {
    let len = version.metadata.len();
    if len > LIMIT as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The original project exceeds the 64 MiB recovery limit.",
        ));
    }
    let mut file = version.identity.as_file();
    file.rewind()?;
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(len + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != len {
        return Err(conflict());
    }
    Ok(blue_host::sha256_hex(&bytes))
}

impl Backup {
    pub(super) fn detail(&self) -> String {
        let original = self.original.display();
        let status = if self.source.is_none() {
            format!("The original project could not be found at {original}.")
        } else if self.explicit {
            format!("The original project at {original} will stay unchanged.")
        } else {
            format!("This copy is newer than {original}.")
        };
        format!(
            "Recovery copy: {}\n{status}\n\nRecover opens a separate unsaved project. Use Save As to save it as a .blue file.",
            self.path.display()
        )
    }

    pub(super) fn verify(&self) -> io::Result<()> {
        verify_bytes(self.reader.0.identity.as_file(), &self.xml)?;
        if let Some((source, digest)) = &self.source
            && original_digest(source)? != *digest
        {
            return Err(conflict());
        }
        self.check_paths()
    }

    fn check_paths(&self) -> io::Result<()> {
        let original_unchanged = match &self.source {
            Some((source, _)) => source.check_path(&self.original)?,
            None => {
                matches!(self.original.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound)
            }
        };
        if !original_unchanged
            || directory(&self.path)? != self.directory
            || !self.reader.0.check_path(&self.path)?
        {
            return Err(conflict());
        }
        Ok(())
    }
}

pub(crate) fn is_backup(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("blue~"))
}

pub(super) fn read(request: &Path) -> io::Result<Option<Backup>> {
    let explicit = is_backup(request);
    let original = if explicit {
        // Preserve native path bytes and the exact case of the ASCII suffix.
        let extension = request
            .extension()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix('~'))
            .ok_or(io::ErrorKind::InvalidInput)?;
        request.with_extension(extension)
    } else {
        request.to_owned()
    };
    let path = sibling(&original)?;
    match regular(&path) {
        Err(e) if !explicit && e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let directory = directory(&path)?;
    let source = match regular(&original) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        result => Some(
            result
                .and_then(|_| FileVersion::new(File::open(&original)?))
                .map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!(
                            "Cannot access the original project {}: {e}",
                            original.display()
                        ),
                    )
                })?,
        ),
    };
    let version = FileVersion::new(File::open(&path)?)?;
    let file = version.identity.as_file();
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) if !explicit => return Ok(None),
        Err(TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "The recovery copy is in use.",
            ));
        }
        Err(e) => return Err(e.into()),
    }
    let reader = SharedRead(version);
    let version = &reader.0;
    let file = version.identity.as_file();
    if !explicit
        && let Some(source) = &source
        && version.metadata.modified()? <= source.metadata.modified()?
    {
        return Ok(None);
    }
    if !(1..=LIMIT as u64).contains(&version.metadata.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a nonempty recovery copy of at most 64 MiB.",
        ));
    }
    let source = source
        .map(|source| original_digest(&source).map(|digest| (source, digest)))
        .transpose()?;
    let mut xml = String::new();
    file.take(version.metadata.len() + 1)
        .read_to_string(&mut xml)?;
    if xml.len() as u64 != version.metadata.len() {
        return Err(conflict());
    }
    let backup = Backup {
        original,
        path,
        xml,
        source,
        reader,
        directory,
        explicit,
    };
    backup.check_paths()?;
    Ok(Some(backup))
}
