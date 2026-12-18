use blue_data::project::{
    ChangeKind, EditError, HistoryState, InstrumentEdit, ProjectDocument, ProjectEdit,
    ProjectOperation, ProjectPatch, UndoRecord,
};

/// Rejections before publication. File errors are a separate outcome because
/// an edit can succeed even when the following save fails.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandError {
    ReadOnly,
    InstrumentDraftMismatch,
    Edit(EditError),
}

impl From<EditError> for CommandError {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadOnly => f.write_str("Project is read only"),
            Self::InstrumentDraftMismatch => {
                f.write_str("Instrument draft does not match its target")
            }
            Self::Edit(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CommandError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Edit(error) => Some(error),
            _ => None,
        }
    }
}

struct Step {
    inverse: UndoRecord,
    label: &'static str,
}

pub struct ProjectHistory {
    document: ProjectDocument,
    undo: Vec<Step>,
    redo: Vec<Step>,
    saved: HistoryState,
}

impl ProjectHistory {
    pub fn new(document: ProjectDocument) -> Self {
        Self {
            saved: document.history_state(),
            document,
            undo: vec![],
            redo: vec![],
        }
    }

    pub fn document(&self) -> &ProjectDocument {
        &self.document
    }
    pub fn dirty(&self) -> bool {
        self.state() != self.saved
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
    ) -> Result<Option<ChangeKind>, CommandError> {
        let instrument = match (&base.edit.instrument, body) {
            (Some(old), Some(text)) => Some(InstrumentEdit {
                target: old.target.clone(),
                text,
            }),
            (None, None) => None,
            _ => return Err(CommandError::InstrumentDraftMismatch),
        };
        let patch = ProjectPatch {
            document: base.document.clone(),
            revision: base.revision,
            target: base.target.clone(),
            edit: ProjectEdit {
                title: Some(title),
                score_text: (base.target.is_some() || !score.is_empty()).then_some(score),
                instrument,
            },
        };
        self.perform(ProjectOperation::Text(patch), "Edit project")
    }

    pub(crate) fn perform(
        &mut self,
        operation: ProjectOperation,
        label: &'static str,
    ) -> Result<Option<ChangeKind>, CommandError> {
        let Some(change) = self.document.submit(operation)? else {
            return Ok(None);
        };
        let label = match change.kind {
            ChangeKind::Text {
                title,
                score,
                instrument,
            } => match (title, score, instrument) {
                (false, false, true) => "Edit GenericInstrument body",
                (false, true, true) => "Edit score and instrument",
                (true, false, true) => "Edit project title and instrument",
                (true, true, true) => "Edit project title, score and instrument",
                (true, true, false) => "Edit project title and score",
                (true, false, false) => "Rename project",
                (false, true, false) => "Edit GenericScore text",
                (false, false, false) => unreachable!("no-op edits have no inverse"),
            },
            ChangeKind::Transport
            | ChangeKind::Marker
            | ChangeKind::Placement
            | ChangeKind::Structure(_) => label,
        };
        self.undo.push(Step {
            inverse: change.inverse,
            label,
        });
        self.redo.clear();
        Ok(Some(change.kind))
    }

    pub fn travel(&mut self, redo: bool) -> Result<Option<ChangeKind>, CommandError> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(step) = from.last() else {
            return Ok(None);
        };
        let change = self.document.replay(&step.inverse)?;
        to.push(Step {
            inverse: change.inverse,
            label: step.label,
        });
        from.pop();
        Ok(Some(change.kind))
    }

    pub(crate) fn state(&self) -> HistoryState {
        self.document.history_state()
    }

    pub(crate) fn mark_saved(&mut self, state: HistoryState) {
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
        for (rejected, expected) in [
            (stale, EditError::StaleRevision),
            (base(&opened()), EditError::WrongDocument),
        ] {
            assert!(matches!(
                h.commit(&rejected, "Later".into(), "changed".into(), None),
                Err(CommandError::Edit(actual)) if actual == expected
            ));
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
                .is_some()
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
        assert!(h.travel(true).unwrap().is_none());
    }
}
