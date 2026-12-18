use blue_data::project::{
    InstrumentEdit, ProjectDocument, ProjectEdit, ProjectPatch, TransportPatch,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct StateId(u64);

enum Patch {
    Text(ProjectPatch),
    Transport(TransportPatch),
}

struct Step {
    patch: Patch,
    label: &'static str,
    destination: StateId,
}

// Inverse patches always target this one loaded document. Revisited states
// retain their IDs, while a branch never reuses the abandoned save point.
pub struct ProjectHistory {
    document: ProjectDocument,
    undo: Vec<Step>,
    redo: Vec<Step>,
    current: StateId,
    next: u64,
    saved: StateId,
}

impl ProjectHistory {
    pub fn new(document: ProjectDocument) -> Self {
        Self {
            document,
            undo: vec![],
            redo: vec![],
            current: StateId(0),
            next: 1,
            saved: StateId(0),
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
        self.current = StateId(self.next);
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

    pub(crate) fn state(&self) -> StateId {
        self.current
    }

    pub(crate) fn mark_saved(&mut self, state: StateId) {
        self.saved = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SINE: &str = include_str!("../../../skills/blue-projects/assets/example.blue");
    fn opened() -> ProjectHistory {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(SINE, "test", "test").ok);
        ProjectHistory::new(doc)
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
        h.mark_saved(h.state());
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
}
