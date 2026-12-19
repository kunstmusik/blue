use blue_data::project::{
    ChangeKind, EditError, HistoryState, InstrumentEdit, ProjectDocument, ProjectEdit,
    ProjectOperation, ProjectPatch, SelectionChange, UndoRecord,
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

/// A single placement can replace an unrelated group. Both ends stay with the
/// history entry, so later clicks cannot change what Undo or Redo restores.
struct ScoreSelection {
    before: Vec<String>,
    // A blank canvas click clears highlights but keeps the editor open.
    previous_editor: Option<String>,
    after: Vec<String>,
}

impl ScoreSelection {
    fn new(before: &[String], editor: Option<&str>, change: &SelectionChange) -> Self {
        let after = match change {
            SelectionChange::Removed { .. } => Vec::new(),
            SelectionChange::Added { targets } => targets.clone(),
            SelectionChange::Moved { targets } => {
                // Source traversal order may differ from the order clicked.
                // Keep the first selected editor when the group is unchanged.
                let moved: std::collections::HashSet<_> = targets.iter().collect();
                if moved.len() == before.len() && before.iter().all(|t| moved.contains(t)) {
                    before.to_vec()
                } else {
                    targets.clone()
                }
            }
        };
        Self {
            before: before.to_vec(),
            previous_editor: editor.filter(|_| before.is_empty()).map(str::to_owned),
            after,
        }
    }
}

struct Step {
    selection: Option<Box<ScoreSelection>>,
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
                ..Default::default()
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
        self.perform(ProjectOperation::Text(patch), "Edit project", &[], None)
    }

    pub(crate) fn perform(
        &mut self,
        operation: ProjectOperation,
        label: &'static str,
        selection: &[String],
        editor: Option<&str>,
    ) -> Result<Option<ChangeKind>, CommandError> {
        // A drag on a different bar gives the canvas keyboard focus. Keep
        // a subsequent Cut or Delete from targeting the old selection.
        let retarget = match &operation {
            ProjectOperation::Placement(p)
                if !selection.is_empty() && !selection.contains(&p.target) =>
            {
                Some(p.target.clone())
            }
            _ => None,
        };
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
            | ChangeKind::Arrangement(_)
            | ChangeKind::ObjectProperties
            | ChangeKind::PatternGrid
            | ChangeKind::PianoRoll
            | ChangeKind::PatternRows { .. }
            | ChangeKind::Layer
            | ChangeKind::Marker
            | ChangeKind::Placement
            | ChangeKind::Selection(_)
            | ChangeKind::Structure(_) => label,
        };
        let selection = match &change.kind {
            ChangeKind::Selection(change) => {
                Some(Box::new(ScoreSelection::new(selection, editor, change)))
            }
            ChangeKind::Placement => retarget.map(|id| {
                Box::new(ScoreSelection {
                    before: selection.to_vec(),
                    previous_editor: None,
                    after: vec![id],
                })
            }),
            _ => None,
        };
        self.undo.push(Step {
            selection,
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
        let mut step = from.pop().expect("replayed the last step");
        step.inverse = change.inverse;
        to.push(step);
        Ok(Some(change.kind))
    }

    pub(crate) fn selection_after(&self, undo: bool) -> Option<(&[String], Option<&str>)> {
        if undo {
            let restored = self.redo.last()?.selection.as_ref()?;
            Some((&restored.before, restored.previous_editor.as_deref()))
        } else {
            Some((&self.undo.last()?.selection.as_ref()?.after, None))
        }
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
    use crate::test_support::SINE;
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
