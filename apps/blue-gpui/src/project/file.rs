use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct ProjectFile {
    path: Option<PathBuf>,
    published_xml: Option<String>,
}

impl ProjectFile {
    pub(super) fn open(path: PathBuf) -> (Self, io::Result<String>) {
        let xml = fs::metadata(&path).and_then(|metadata| {
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Expected a regular project file",
                ));
            }
            fs::read_to_string(&path)
        });
        let file = Self {
            path: Some(path),
            published_xml: xml.as_ref().ok().cloned(),
        };
        (file, xml)
    }

    pub(super) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(super) fn save_new(&mut self, path: &Path, xml: String) -> io::Result<()> {
        let stage = Self::stage(path, &xml)?;
        stage.as_file().sync_all()?;
        stage.persist_noclobber(path).map_err(|e| e.error)?;
        self.path = Some(path.to_owned());
        self.published_xml = Some(xml);
        Ok(())
    }

    pub(super) fn save(&mut self, xml: String) -> io::Result<()> {
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("Choose a filename first."))?;
        let stage = Self::stage(path, &xml)?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err(io::Error::other("Expected a writable regular project file"));
        }
        stage.as_file().set_permissions(metadata.permissions())?;
        stage.as_file().sync_all()?;
        // Protect competing changes observed before replacement. This check is
        // separate from rename and cannot exclude a writer between the two.
        if Some(fs::read(path)?.as_slice()) != self.published_xml.as_deref().map(str::as_bytes) {
            return Err(io::Error::other("Project changed on disk. Save cancelled."));
        }
        stage.persist(path).map_err(|e| e.error)?;
        self.published_xml = Some(xml);
        Ok(())
    }

    fn stage(path: &Path, xml: &str) -> io::Result<tempfile::NamedTempFile> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Expected a project file path")
        })?;
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        stage.write_all(xml.as_bytes())?;
        stage.flush()?;
        Ok(stage)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn first_save_refuses_a_dangling_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("link.blue");
        let target = dir.path().join("missing.blue");
        std::os::unix::fs::symlink(&target, &file).unwrap();
        let mut project = ProjectFile::default();
        assert!(project.save_new(&file, "new".into()).is_err());
        assert!(project.path().is_none());
        assert_eq!(fs::read_link(file).unwrap(), target);
        assert!(!target.exists());
    }
}
