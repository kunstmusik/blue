use blue_data::project::{
    InstrumentEdit, ProjectDocument, ProjectEdit, ProjectPatch, TransportPatch,
};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

enum Patch {
    Text(ProjectPatch),
    Transport(TransportPatch),
}

struct Step {
    patch: Patch,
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

    pub fn commit(
        &mut self,
        base: &ProjectPatch,
        title: String,
        score: String,
        body: Option<String>,
    ) -> Result<bool, &'static str> {
        let instrument = match (&base.edit.instrument, body) {
            (Some(old), Some(text)) if old.text != text => Some(InstrumentEdit {
                target: old.target.clone(),
                text,
            }),
            (None, None) | (Some(_), Some(_)) => None,
            _ => return Err("Instrument draft does not match its target"),
        };
        let mut patch = base.clone();
        patch.edit = ProjectEdit {
            title: (base.edit.title.as_ref() != Some(&title)).then_some(title),
            score_text: (base.edit.score_text.as_ref() != Some(&score)).then_some(score),
            instrument,
        };
        let label = match (
            patch.edit.title.is_some(),
            patch.edit.score_text.is_some(),
            patch.edit.instrument.is_some(),
        ) {
            (false, false, true) => "Edit GenericInstrument body",
            (false, true, true) => "Edit score and instrument",
            (true, false, true) => "Edit project title and instrument",
            (true, true, true) => "Edit project title, score and instrument",
            (true, true, false) => "Edit project title and score",
            (true, false, false) => "Rename project",
            (false, true, false) => "Edit GenericScore text",
            (false, false, false) => return Ok(false),
        };
        let inverse = self.document.apply_patch(patch)?;
        self.record(Patch::Text(inverse), label);
        Ok(true)
    }

    pub fn set_transport(
        &mut self,
        patch: &TransportPatch,
        label: &'static str,
    ) -> Result<bool, &'static str> {
        if self.document.transport().is_some_and(|t| t.patch == *patch) {
            return Ok(false);
        }
        let inverse = self.document.apply_transport(patch.clone())?;
        self.record(Patch::Transport(inverse), label);
        Ok(true)
    }

    fn record(&mut self, patch: Patch, label: &'static str) {
        self.undo.push(Step {
            patch,
            label,
            destination: self.current,
        });
        self.redo.clear();
        self.current = self.next;
        self.next += 1;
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
        // Only trusted inverses follow the linear history across revisions.
        let revision = self.document.revision();
        let inverse = match &step.patch {
            Patch::Text(p) => Patch::Text(self.document.apply_patch(ProjectPatch {
                revision,
                ..p.clone()
            })?),
            Patch::Transport(p) => {
                Patch::Transport(self.document.apply_transport(TransportPatch {
                    revision,
                    ..p.clone()
                })?)
            }
        };
        to.push(Step {
            patch: inverse,
            label: step.label,
            destination: self.current,
        });
        self.current = step.destination;
        from.pop();
        Ok(true)
    }

    fn stage(&self, path: &Path) -> io::Result<(String, tempfile::NamedTempFile)> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Expected a project file path")
        })?;
        let xml = self.document.project().unwrap().save_xml();
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        stage.write_all(xml.as_bytes())?;
        stage.flush()?;
        Ok((xml, stage))
    }

    fn checkpoint(&mut self, xml: String) {
        self.on_disk = xml;
        self.saved = self.current;
    }

    /// First Save and Save As always publish a new file, even at a clean checkpoint.
    pub fn save_new(&mut self, path: &Path) -> io::Result<()> {
        let (xml, stage) = self.stage(path)?;
        stage.as_file().sync_all()?;
        stage.persist_noclobber(path).map_err(|e| e.error)?;
        self.checkpoint(xml);
        Ok(())
    }

    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        let (xml, stage) = self.stage(path)?;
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
        self.checkpoint(xml);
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
    fn base(h: &ProjectHistory) -> ProjectPatch {
        let doc = h.document();
        let score = doc.score_targets().remove(0);
        doc.patch(
            Some(score.id),
            ProjectEdit {
                title: Some(doc.project().unwrap().view().title.into()),
                score_text: Some(score.text),
                instrument: None,
            },
        )
    }
    #[test]
    fn stale_and_replaced_drafts_do_not_branch_history() {
        let mut h = opened();
        let stale = base(&h);
        h.commit(&stale, "First".into(), "".into(), None).unwrap();
        h.travel(false).unwrap();
        let before = h.document().project().unwrap().save_xml();
        for rejected in [stale, base(&opened())] {
            assert!(
                h.commit(&rejected, "Later".into(), "changed".into(), None)
                    .is_err()
            );
            assert!(!h.dirty());
            assert_eq!(h.undo_label(), None);
            assert_eq!(h.redo_label(), Some("Edit project title and score"));
            assert_eq!(h.document().project().unwrap().save_xml(), before);
        }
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
        assert!(
            h.commit(&base(&h), "New".into(), "i1 0 2 660 0.25".into(), None)
                .unwrap()
        );
        assert_eq!(h.undo_label(), Some("Edit project title and score"));
        assert!(h.dirty());
        let edited = xml(&h);
        h.save(&file).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), edited);
        assert!(!h.dirty());
        h.travel(false).unwrap();
        assert_eq!(xml(&h), original);
        assert!(h.dirty());
        assert!(
            h.commit(&base(&h), "bad\0".into(), "".into(), None)
                .is_err()
        );
        assert_eq!(xml(&h), original);
        h.travel(true).unwrap();
        assert_eq!(xml(&h), edited);
        assert_eq!(ids(&h), before);
        assert!(!h.dirty());
        h.travel(false).unwrap();
        let score = h.document.project().unwrap().view().score_text.to_owned();
        h.commit(&base(&h), "Branch".into(), score, None).unwrap();
        assert_eq!(h.undo_label(), Some("Rename project"));
        assert!(h.dirty());
        assert!(!h.travel(true).unwrap());
    }
    #[test]
    fn first_save_writes_clean_document_and_tracks_the_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new.blue");
        let mut h = opened();
        let xml = h.document().project().unwrap().save_xml();
        h.save_new(&file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), xml);
        assert!(!h.dirty());
        h.commit(&base(&h), "Changed".into(), "".into(), None)
            .unwrap();
        h.save(&file).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            h.document().project().unwrap().save_xml()
        );
        h.travel(false).unwrap();
        fs::write(&file, "external").unwrap();
        assert!(h.save(&file).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "external");
        assert!(h.dirty());
    }

    #[test]
    fn save_as_collision_and_retry_preserve_both_history_directions() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("taken.blue");
        fs::write(&file, "other").unwrap();
        let mut h = opened();
        h.commit(&base(&h), "First".into(), "".into(), None)
            .unwrap();
        let first = base(&h);
        h.commit(&first, "Second".into(), "".into(), None).unwrap();
        h.travel(false).unwrap();
        let revision = h.document().revision();
        assert_eq!(
            h.save_new(&file).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "other");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(h.on_disk, SINE);
        assert!(h.dirty());

        let copy = dir.path().join("copy.blue");
        h.save_new(&copy).unwrap();
        assert_eq!(
            fs::read_to_string(&copy).unwrap(),
            h.document().project().unwrap().save_xml()
        );
        assert_eq!(h.document().revision(), revision);
        assert!(!h.dirty());
        for redo in [false, true] {
            assert!(h.travel(redo).unwrap());
            assert!(h.dirty());
            assert!(h.travel(!redo).unwrap());
            assert!(!h.dirty());
            let restored = base(&h);
            assert_eq!(restored.document, first.document);
            assert_eq!(restored.target, first.target);
            assert_eq!(restored.edit.title, first.edit.title);
        }
    }

    #[cfg(unix)]
    #[test]
    fn first_save_refuses_a_dangling_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("link.blue");
        let target = dir.path().join("missing.blue");
        std::os::unix::fs::symlink(&target, &file).unwrap();
        assert!(opened().save_new(&file).is_err());
        assert_eq!(fs::read_link(file).unwrap(), target);
        assert!(!target.exists());
    }

    #[test]
    fn failed_save_leaves_competing_write_intact_and_cleans_stage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("one.blue");
        fs::write(&file, "other").unwrap();
        let mut h = opened();
        h.commit(&base(&h), "new".into(), "".into(), None).unwrap();
        assert!(h.save(&file).is_err());
        assert!(h.dirty());
        assert_eq!(fs::read_to_string(file).unwrap(), "other");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        h.travel(false).unwrap();
        assert!(!h.dirty());
    }
}
