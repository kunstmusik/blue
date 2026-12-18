use blue_data::project::{ProjectDocument, ProjectEdit};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

struct Step {
    patch: ProjectEdit,
    label: &'static str,
    destination: u64,
}

// Inverse patches always target this one loaded document. Revisited states
// retain their IDs, while a branch never reuses the abandoned save point.
pub struct ProjectHistory {
    document: ProjectDocument,
    undo: Vec<Step>,
    redo: Vec<Step>,
    current: u64,
    next: u64,
    saved: u64,
    on_disk: String,
}

impl ProjectHistory {
    pub fn new(document: ProjectDocument, on_disk: String) -> Self {
        Self {
            document,
            on_disk,
            undo: vec![],
            redo: vec![],
            current: 0,
            next: 1,
            saved: 0,
        }
    }

    pub fn document(&self) -> &ProjectDocument {
        &self.document
    }
    pub fn dirty(&self) -> bool {
        self.current != self.saved
    }
    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(|s| s.label)
    }
    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(|s| s.label)
    }

    pub fn commit(&mut self, title: String, score: String) -> Result<bool, &'static str> {
        let view = self.document.project().unwrap().view();
        let patch = ProjectEdit {
            title: (view.title != title).then_some(title),
            score_text: (view.score_text != score).then_some(score),
        };
        let label = match (patch.title.is_some(), patch.score_text.is_some()) {
            (true, true) => "Edit project title and score",
            (true, false) => "Rename project",
            (false, true) => "Edit GenericScore text",
            _ => return Ok(false),
        };
        let inverse = self.document.edit(patch)?;
        self.undo.push(Step {
            patch: inverse,
            label,
            destination: self.current,
        });
        self.redo.clear();
        self.current = self.next;
        self.next += 1;
        Ok(true)
    }

    pub fn travel(&mut self, redo: bool) -> Result<bool, &'static str> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(step) = from.last() else {
            return Ok(false);
        };
        let inverse = self.document.edit(step.patch.clone())?;
        to.push(Step {
            patch: inverse,
            label: step.label,
            destination: self.current,
        });
        self.current = step.destination;
        from.pop();
        Ok(true)
    }

    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        let xml = self.document.project().unwrap().save_xml();
        let mut stage = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        stage.write_all(xml.as_bytes())?;
        stage.flush()?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err(io::Error::other("Expected a writable regular project file"));
        }
        stage.as_file().set_permissions(metadata.permissions())?;
        stage.as_file().sync_all()?;
        if fs::read(path)? != self.on_disk.as_bytes() {
            return Err(io::Error::other("Project changed on disk. Save cancelled."));
        }
        stage.persist(path).map_err(|e| e.error)?;
        self.on_disk = xml;
        self.saved = self.current;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SINE: &str = include_str!("../../../skills/blue-projects/assets/example.blue");
    fn opened() -> ProjectHistory {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(SINE, "test", "test").ok);
        ProjectHistory::new(doc, SINE.into())
    }
    #[test]
    fn branch_and_checkpoint_preserve_identity() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("one.blue");
        fs::write(&file, SINE).unwrap();
        let mut h = opened();
        let xml = |h: &ProjectHistory| h.document().project().unwrap().save_xml();
        let original = xml(&h);
        let ids = |h: &ProjectHistory| {
            h.document()
                .project()
                .unwrap()
                .view()
                .parameter_ids
                .map(str::to_owned)
        };
        let before = ids(&h);
        assert!(h.commit("New".into(), "i1 0 2 660 0.25".into()).unwrap());
        assert_eq!(h.undo_label(), Some("Edit project title and score"));
        assert!(h.dirty());
        let edited = xml(&h);
        h.save(&file).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), edited);
        assert!(!h.dirty());
        h.travel(false).unwrap();
        assert_eq!(xml(&h), original);
        assert!(h.dirty());
        assert!(h.commit("bad\0".into(), "".into()).is_err());
        assert_eq!(xml(&h), original);
        h.travel(true).unwrap();
        assert_eq!(xml(&h), edited);
        assert_eq!(ids(&h), before);
        assert!(!h.dirty());
        h.travel(false).unwrap();
        let score = h.document.project().unwrap().view().score_text.to_owned();
        h.commit("Branch".into(), score).unwrap();
        assert_eq!(h.undo_label(), Some("Rename project"));
        assert!(h.dirty());
        assert!(!h.travel(true).unwrap());
    }
    #[test]
    fn failed_save_leaves_competing_write_intact_and_cleans_stage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("one.blue");
        fs::write(&file, "other").unwrap();
        let mut h = opened();
        h.commit("new".into(), "".into()).unwrap();
        assert!(h.save(&file).is_err());
        assert!(h.dirty());
        assert_eq!(fs::read_to_string(file).unwrap(), "other");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        h.travel(false).unwrap();
        assert!(!h.dirty());
    }
}
