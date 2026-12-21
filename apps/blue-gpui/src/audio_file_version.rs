//! Shared identity check for user-selected and staged recordings.
use same_file::Handle;
use std::{
    fs::{File, Metadata},
    io,
    path::Path,
};

#[derive(Debug)]
pub(crate) struct FileVersion {
    pub(crate) identity: Handle,
    pub(crate) metadata: Metadata,
}

impl FileVersion {
    pub(crate) fn new(file: File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a regular file.",
            ));
        }
        Ok(Self {
            identity: Handle::from_file(file)?,
            metadata,
        })
    }

    pub(crate) fn matches(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.metadata.len() == other.metadata.len()
            && same_mtime(&self.metadata, &other.metadata)
    }

    pub(crate) fn unchanged(&self, path: &Path) -> bool {
        self.check_path(path).unwrap_or(false)
    }

    pub(crate) fn check_path(&self, path: &Path) -> io::Result<bool> {
        // A symlink is never an owned file, even if it points to the copy.
        match path.symlink_metadata() {
            Ok(entry) if !entry.is_file() => return Ok(false),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        }
        let identity = match Handle::from_path(path) {
            Ok(identity) => identity,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        if identity != self.identity {
            return Ok(false);
        }
        let current = identity.as_file().metadata()?;
        Ok(self.metadata.len() == current.len() && same_mtime(&self.metadata, &current))
    }
}

fn same_mtime(first: &Metadata, second: &Metadata) -> bool {
    first
        .modified()
        .ok()
        .is_some_and(|time| second.modified().ok() == Some(time))
}
