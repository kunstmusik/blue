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
use tempfile::NamedTempFile;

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
    staged: NamedTempFile,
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
        let staged = atomic_file::stage(&destination, |file| file.write_all(xml.as_bytes()))?;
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
            (None, None) => staged.persist_noclobber(&next.path),
            (Some(current), Some(expected))
                if current.path.as_os_str() == next.path.as_os_str()
                    && current.original.matches(&next.original)
                    && current.sibling.identity == expected =>
            {
                // As for explicit Save, a non-cooperating writer after the
                // final comparison and before rename cannot be excluded.
                current.verify(&current.path)?;
                staged.persist(&next.path)
            }
            _ => return Err(conflict()),
        }
        .map_err(|e| e.error)?;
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

/// Only offer strictly newer copies, as in Java Blue's OpenProjectAction.
/// The caller must validate the XML and keep the reopened document unsaved.
pub(super) fn newer(original: &Path) -> io::Result<Option<String>> {
    let path = sibling(original)?;
    regular(original)?;
    let source = FileVersion::new(File::open(original)?)?;
    match regular(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let version = FileVersion::new(File::open(&path)?)?;
    let file = version.identity.as_file();
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    if version.metadata.modified()? <= source.metadata.modified()? {
        return Ok(None);
    }
    if !(1..=LIMIT as u64).contains(&version.metadata.len()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut xml = String::new();
    file.take(version.metadata.len() + 1)
        .read_to_string(&mut xml)?;
    if xml.len() as u64 != version.metadata.len()
        || !version.check_path(&path)?
        || !source.check_path(original)?
    {
        return Err(conflict());
    }
    Ok(Some(xml))
}
