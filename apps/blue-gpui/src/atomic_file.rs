use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

/// Prepare a durable sibling of the destination. The caller controls directory
/// creation, permissions, conflict checks and the publication mechanism.
pub(crate) fn stage(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<NamedTempFile> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a destination file path",
        )
    })?;
    let mut staged = NamedTempFile::new_in(parent)?;
    let file = staged.as_file_mut();
    write(file)?;
    file.flush()?;
    file.sync_all()?;
    Ok(staged)
}
