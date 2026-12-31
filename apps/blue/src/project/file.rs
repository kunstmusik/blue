use crate::atomic_file;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct ProjectFile {
    path: Option<PathBuf>,
    pub(super) published_xml: Option<std::sync::Arc<str>>,
    // One owner, one save. Tests run a competing writer after the sibling
    // is durable and before the last comparison, without timing sleeps.
    #[cfg(test)]
    pub(super) after_stage: Option<fn(&Path, &Path)>,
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
            published_xml: xml.as_deref().ok().map(Into::into),
            #[cfg(test)]
            after_stage: None,
        };
        (file, xml)
    }

    pub(super) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(super) fn save_new(&mut self, path: &Path, xml: String) -> io::Result<()> {
        let stage = atomic_file::OwnedStage::new(path, |file| file.write_all(xml.as_bytes()))?;
        stage.persist_noclobber(path)?;
        self.path = Some(path.to_owned());
        self.published_xml = Some(xml.into());
        Ok(())
    }

    pub(super) fn save(&mut self, xml: String) -> io::Result<()> {
        #[cfg(test)]
        let after_stage = self.after_stage.take();
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("Choose a filename first."))?;
        let stage = atomic_file::OwnedStage::new(path, |file| {
            file.write_all(xml.as_bytes())?;
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.is_file() || metadata.permissions().readonly() {
                return Err(io::Error::other("Expected a writable regular project file"));
            }
            file.set_permissions(metadata.permissions())
        })?;
        #[cfg(test)]
        if let Some(writer) = after_stage {
            writer(path, stage.path());
        }
        // Protect competing changes observed before replacement. This check is
        // separate from rename and cannot exclude a writer between the two.
        if Some(fs::read(path)?.as_slice()) != self.published_xml.as_deref().map(str::as_bytes) {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "Project changed on disk. Save cancelled.",
            ));
        }
        stage.replace(path)?;
        self.published_xml = Some(xml.into());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn competing_save_leaves_a_foreign_stage_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.blue");
        fs::write(&path, "original").unwrap();
        let (mut project, _) = ProjectFile::open(path.clone());
        project.after_stage = Some(|target, stage| {
            fs::rename(stage, stage.with_file_name("moved")).unwrap();
            fs::write(stage, "foreign").unwrap();
            fs::write(target, "competing").unwrap();
        });
        assert_eq!(
            project.save("new".into()).unwrap_err().kind(),
            io::ErrorKind::ResourceBusy
        );
        assert_eq!(project.published_xml.as_deref(), Some("original"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "competing");
        assert!(
            fs::read_dir(dir.path())
                .unwrap()
                .any(|item| { fs::read(item.unwrap().path()).unwrap() == b"foreign" })
        );
    }

    #[cfg(unix)]
    #[test]
    fn replacement_preserves_permissions_and_rejects_competing_content() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.blue");
        fs::write(&path, "original").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let (mut project, original) = ProjectFile::open(path.clone());
        assert_eq!(original.unwrap(), "original");
        project.save("updated".into()).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        fs::write(&path, "competing").unwrap();
        assert_eq!(
            project.save("replacement".into()).unwrap_err().kind(),
            io::ErrorKind::ResourceBusy
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "competing");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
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
