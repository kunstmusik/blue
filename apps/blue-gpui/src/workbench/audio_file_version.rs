//! Shared identity check for user-selected and staged recordings.
use same_file::Handle;
use std::{
    fs::{File, Metadata},
    io,
    path::Path,
};

pub(super) struct FileVersion {
    pub(super) identity: Handle,
    pub(super) metadata: Metadata,
}

impl FileVersion {
    pub(super) fn new(file: File) -> io::Result<Self> {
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

    pub(super) fn matches(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.metadata.len() == other.metadata.len()
            && same_mtime(&self.metadata, &other.metadata)
    }

    pub(super) fn unchanged(&self, path: &Path) -> bool {
        // A symlink is never an owned file, even if it points to the copy.
        let Ok(entry) = path.symlink_metadata() else {
            return false;
        };
        if !entry.is_file() {
            return false;
        }
        let Ok(identity) = Handle::from_path(path) else {
            return false;
        };
        identity == self.identity
            && identity.as_file().metadata().is_ok_and(|current| {
                self.metadata.len() == current.len() && same_mtime(&self.metadata, &current)
            })
    }
}

fn same_mtime(first: &Metadata, second: &Metadata) -> bool {
    first
        .modified()
        .ok()
        .is_some_and(|time| second.modified().ok() == Some(time))
}
