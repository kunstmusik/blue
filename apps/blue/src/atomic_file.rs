use same_file::Handle;
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};

/// Prepare a durable sibling of the destination. The caller controls directory
/// creation, permissions, conflict checks and the publication mechanism.
pub(crate) fn stage(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<NamedTempFile> {
    let mut staged = sibling(path)?;
    write_durable(staged.as_file_mut(), write)?;
    Ok(staged)
}

fn sibling(path: &Path) -> io::Result<NamedTempFile> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a destination file path",
        )
    })?;
    NamedTempFile::new_in(parent)
}

fn write_durable(
    file: &mut File,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    write(file)?;
    file.flush()?;
    file.sync_all()
}

/// Project saves, recovery and exports can be abandoned between staging
/// and publication. Never clean up another writer's file at the old name.
pub(crate) struct OwnedStage {
    file: Handle,
    path: PathBuf,
    published: bool,
    #[cfg(windows)]
    exfat_export: bool,
}

impl OwnedStage {
    pub(crate) fn new(
        path: &Path,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Self> {
        Self::new_checked(
            path,
            write,
            #[cfg(windows)]
            false,
        )
    }

    pub(crate) fn new_checked(
        path: &Path,
        write: impl FnOnce(&mut File) -> io::Result<()>,
        #[cfg(windows)] exfat_export: bool,
    ) -> io::Result<Self> {
        let (file, mut temporary) = sibling(path)?.into_parts();
        let mut staged = Self {
            file: Handle::from_file(file)?,
            path: temporary.to_path_buf(),
            published: false,
            #[cfg(windows)]
            exfat_export,
        };
        temporary.disable_cleanup(true);
        write_durable(staged.file.as_file_mut(), write)?;
        Ok(staged)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn as_file(&self) -> &File {
        self.file.as_file()
    }

    fn owned(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_ok_and(|entry| entry.is_file())
            && Handle::from_path(&self.path).is_ok_and(|found| {
                #[cfg(windows)]
                if self.exfat_export
                    && !blue_host::engine::WindowsExportDirectory::same_exfat_entry(
                        self.file.as_file(),
                        found.as_file(),
                    )
                    .unwrap_or(false)
                {
                    return false;
                }
                found == self.file
            })
    }

    fn source(&self) -> io::Result<TempPath> {
        if !self.owned() {
            return Err(io::Error::other("The staged file changed."));
        }
        let mut source = TempPath::try_from_path(self.path.clone())?;
        // Our Drop checks identity even on failed persist or keep.
        source.disable_cleanup(true);
        Ok(source)
    }

    pub(crate) fn persist_noclobber(mut self, path: &Path) -> io::Result<()> {
        self.source()?
            .persist_noclobber(path)
            .map_err(|e| e.error)?;
        self.published = true;
        Ok(())
    }

    /// Respect readers denying delete sharing during an export. On Windows
    /// this uses MoveFileEx without the locked project save's rename fallback.
    pub(crate) fn replace_export(mut self, path: &Path) -> io::Result<()> {
        self.source()?.persist(path).map_err(|e| e.error)?;
        self.published = true;
        Ok(())
    }

    pub(crate) fn replace(mut self, path: &Path) -> io::Result<()> {
        #[cfg(not(windows))]
        self.source()?.persist(path).map_err(|e| e.error)?;
        #[cfg(windows)]
        {
            // tempfile uses MoveFileEx, which rejects an open destination.
            // Keep clears the temporary attribute. Rust rename also tries
            // FileRenameInfoEx without releasing the old lock or unlinking.
            let source = self.source()?.keep().map_err(|e| e.error)?;
            let destination = path.symlink_metadata()?;
            if !destination.is_file() || destination.permissions().readonly() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            std::fs::rename(source, path)?;
        }
        self.published = true;
        Ok(())
    }
}

impl Drop for OwnedStage {
    fn drop(&mut self) {
        if !self.published && self.owned() {
            #[cfg(windows)]
            if self.exfat_export {
                let _ = blue_host::engine::WindowsExportDirectory::remove_exfat_entry(
                    self.file.as_file(),
                    &self.path,
                    None,
                );
                return;
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
