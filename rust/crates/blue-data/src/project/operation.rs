//! Revision checks, publication and linear undo shared by document commands.
//! Public wire patches carry a revision. Only an opaque inverse can revisit
//! its previous history state, and only from its exact successor.
use super::{ProjectDocument, ProjectPatch, TransportPatch};
use serde::{Deserialize, Deserializer};
use std::sync::Arc;

// Reject positional arrays even for fields that Serde would normally
// deserialize from either a sequence or a map.
pub(super) fn named<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    struct Named<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Named<T> {
        type Value = T;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object with named fields")
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Named(std::marker::PhantomData))
}

/// Clones of the same snapshot share a token. Even an identical edit on a
/// different branch gets a fresh token. None of these tokens enter the XML.
#[derive(Clone, Debug, Default)]
pub struct HistoryState(Arc<()>);

impl PartialEq for HistoryState {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for HistoryState {}

#[derive(Clone, Debug)]
pub enum ProjectOperation {
    Text(ProjectPatch),
    Transport(TransportPatch),
    Structure(super::StructurePatch),
    Placement(super::PlacementPatch),
    Marker(super::MarkerPatch),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChangeKind {
    Text {
        title: bool,
        score: bool,
        instrument: bool,
    },
    Transport,
    Marker,
    Placement,
    Structure(super::StructureChange),
}

#[derive(Debug)]
pub struct UndoRecord {
    source: HistoryState,
    destination: HistoryState,
    operation: ProjectOperation,
    direction: Direction,
}

// Returning to the same savepoint on another branch must not revive an
// abandoned redo. Each undo issues a fresh ticket and keeps the next one in
// the returned record so the document needs only the head of the redo chain.
#[derive(Debug)]
enum Direction {
    Undo,
    Redo {
        ticket: HistoryState,
        following: Option<HistoryState>,
    },
}

#[derive(Debug)]
pub struct ProjectChange {
    pub kind: ChangeKind,
    pub inverse: UndoRecord,
}

#[derive(Clone, Copy)]
enum Mode<'a> {
    // Older bindings count every accepted patch, even an identical value.
    Wire,
    Command,
    Travel(&'a UndoRecord),
}

impl ProjectOperation {
    fn base(&self) -> (&str, u32) {
        match self {
            Self::Text(p) => (&p.document, p.revision),
            Self::Marker(p) => (&p.document, p.revision),
            Self::Placement(p) => (&p.document, p.revision),
            Self::Structure(p) => (&p.document, p.revision),
            Self::Transport(p) => (&p.document, p.revision),
        }
    }
}

impl ProjectDocument {
    pub fn history_state(&self) -> HistoryState {
        self.history_state.clone()
    }

    /// Validate every supplied target before changing any field. An unchanged
    /// command keeps the current revision and leaves the redo branch intact.
    pub fn submit(
        &mut self,
        operation: ProjectOperation,
    ) -> Result<Option<ProjectChange>, &'static str> {
        self.transition(operation, Mode::Command)
    }

    /// Never refresh revisions on an incoming draft. A stored inverse carries
    /// the state that must be current for the next undo or redo.
    pub fn replay(&mut self, record: &UndoRecord) -> Result<ProjectChange, &'static str> {
        if self.history_state != record.source {
            return Err("History step does not match the current state");
        }
        if let Direction::Redo { ticket, .. } = &record.direction
            && self.next_redo.as_ref() != Some(ticket)
        {
            return Err("Redo is no longer available");
        }
        self.transition(record.operation.clone(), Mode::Travel(record))?
            .ok_or("History step has no changes")
    }

    fn transition(
        &mut self,
        mut operation: ProjectOperation,
        mode: Mode<'_>,
    ) -> Result<Option<ProjectChange>, &'static str> {
        let before = self.history_state();
        let Some(kind) = self.publish(&mut operation, mode)? else {
            return Ok(None);
        };
        // Keep only displaced fields in a text inverse. The optional target
        // still identifies which score was validated for the original edit.
        if let (
            ProjectOperation::Text(patch),
            ChangeKind::Text {
                title,
                score,
                instrument,
            },
        ) = (&mut operation, &kind)
        {
            if !*title {
                patch.edit.title = None;
            }
            if !*score {
                patch.edit.score_text = None;
            }
            if !*instrument {
                patch.edit.instrument = None;
            }
        }
        let direction = match mode {
            Mode::Travel(record) => match &record.direction {
                Direction::Undo => {
                    let ticket = HistoryState::default();
                    let following = self.next_redo.replace(ticket.clone());
                    Direction::Redo { ticket, following }
                }
                Direction::Redo { following, .. } => {
                    self.next_redo = following.clone();
                    Direction::Undo
                }
            },
            _ => Direction::Undo,
        };
        Ok(Some(ProjectChange {
            kind,
            inverse: UndoRecord {
                source: self.history_state(),
                destination: before,
                direction,
                operation,
            },
        }))
    }

    // Each family resolves and validates before its first infallible swap.
    // The swapped operation contains the displaced values, ready for undo.
    fn publish(
        &mut self,
        operation: &mut ProjectOperation,
        mode: Mode<'_>,
    ) -> Result<Option<ChangeKind>, &'static str> {
        let (document, revision) = operation.base();
        if document != self.document {
            return Err("Wrong document");
        }
        if revision != self.revision && !matches!(mode, Mode::Travel(_)) {
            return Err("Stale project revision");
        }
        let next = self
            .revision
            .checked_add(1)
            .ok_or("Project revision exhausted")?;
        let change = match operation {
            ProjectOperation::Text(p) => self.swap_text(p)?,
            ProjectOperation::Marker(p) => self.swap_marker(p)?,
            ProjectOperation::Placement(p) => self.swap_placement(p)?,
            ProjectOperation::Structure(p) => self.swap_structure(p)?,
            ProjectOperation::Transport(p) => self.swap_transport(p, matches!(mode, Mode::Wire))?,
        };
        if change.is_some() || matches!(mode, Mode::Wire) {
            self.revision = next;
            self.history_state = match mode {
                Mode::Travel(record) => record.destination.clone(),
                _ => {
                    self.next_redo = None;
                    HistoryState::default()
                }
            };
        }
        Ok(change)
    }

    pub fn apply_patch(&mut self, patch: ProjectPatch) -> Result<ProjectPatch, &'static str> {
        let mut operation = ProjectOperation::Text(patch);
        self.publish(&mut operation, Mode::Wire)?;
        let ProjectOperation::Text(mut inverse) = operation else {
            unreachable!()
        };
        inverse.revision = self.revision;
        Ok(inverse)
    }

    pub fn apply_transport(
        &mut self,
        patch: TransportPatch,
    ) -> Result<TransportPatch, &'static str> {
        let mut operation = ProjectOperation::Transport(patch);
        self.publish(&mut operation, Mode::Wire)?;
        let ProjectOperation::Transport(mut inverse) = operation else {
            unreachable!()
        };
        inverse.revision = self.revision;
        Ok(inverse)
    }
}
