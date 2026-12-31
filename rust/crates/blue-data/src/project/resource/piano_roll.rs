//! A detached authoring session. The caller owns selection, mount identity and
//! the document or repository revision check at publication. No project edits
//! or library writes occur here.
use super::{Payload, Resource, ResourceFieldKey};
use crate::{
    project::{
        ChangeKind, EditError, PianoNoteClipboard, PianoNoteKey, PianoRollEdit,
        PianoRollProjection,
        editing::identity::{NodeId, NoteAllocator},
        score::{
            Object,
            piano::{PianoRollAction, swap_direct_notes},
        },
        timing::TimeState,
    },
    retained::Retained,
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
};

const MAX_ACTIONS: usize = 200;
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ResourcePianoRoll {
    target: Arc<str>,
    namespace: Arc<str>,
    generation: u32,
    // Cloned submissions and parked drafts cannot reuse a key or generation
    // after branching, even if they reach identical authored content.
    next_generation: Arc<AtomicU32>,
    next_key: Arc<AtomicU64>,
    keys: Vec<NodeId>,
    resource: Resource,
    baseline: Arc<str>,
    dirty: bool,
    undo: VecDeque<HistoryEntry>,
    redo: VecDeque<HistoryEntry>,
}

impl Resource {
    /// Supply a fresh opaque target per draft lifetime, including after reload.
    /// Only direct rolls qualify. An Instance cannot edit its definition here.
    pub fn piano_roll_draft(&self, target: String) -> Result<ResourcePianoRoll, EditError> {
        if target.is_empty() {
            return Err(EditError::InvalidPianoRollTarget);
        }
        let Payload::Sound(object, _) = &self.0 else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        let count = object.checked_roll_note_count()?;
        let next_key = Arc::new(AtomicU64::new(0));
        let keys = NoteAllocator::detached(&next_key).many(count)?;
        Ok(ResourcePianoRoll {
            namespace: format!("resource:{target}").into(),
            target: target.into(),
            generation: 0,
            next_generation: Arc::default(),
            next_key,
            keys,
            baseline: self.save_xml().into(),
            resource: self.clone(),
            dirty: false,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
        })
    }
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    action: PianoRollAction,
    // Reserve the larger direction once, so replay never evicts another step.
    reserved: usize,
}

enum Step {
    Edit(PianoRollEdit),
    Undo,
    Redo,
}

impl ResourcePianoRoll {
    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn object(&self) -> &Object {
        let Payload::Sound(object, _) = &self.resource.0 else {
            unreachable!("only direct PianoRoll resources can start a draft")
        };
        object
    }

    /// A project ruler edit can leave the coordinate clock unchanged. Follow
    /// only its display settings, without rebasing authored content or history.
    pub fn refresh_project_ruler(&mut self, source: &Resource) {
        if let (Payload::Sound(_, Some(current)), Payload::Sound(_, Some(next))) =
            (&mut self.resource.0, &source.0)
            && Arc::ptr_eq(&current.clock, &next.clock)
        {
            current.ruler.clone_from(&next.ruler);
        }
    }

    pub fn projection(&self) -> PianoRollProjection {
        let ruler = match &self.resource.0 {
            Payload::Sound(_, Some(context)) => &context.ruler,
            _ => &TimeState::default(),
        };
        self.object()
            .direct_roll_projection(&self.target, ruler)
            .expect("direct note edits cannot change the resource class")
    }

    pub fn note_keys(&self) -> Vec<PianoNoteKey> {
        self.keys
            .iter()
            .map(|&key| PianoNoteKey::new(&self.namespace, key))
            .collect()
    }

    pub fn copy_piano_notes(&self, indices: &[usize]) -> Result<PianoNoteClipboard, EditError> {
        self.object().copy_direct_notes(&self.target, indices)
    }

    /// Validate scalar fields against the same candidate and project clock
    /// used for note edits. Nothing is published or marked clean here.
    pub fn edited_xml(&self, edits: &[(ResourceFieldKey, String)]) -> Result<String, String> {
        self.resource.edited_xml(edits)
    }

    pub fn apply(
        &mut self,
        target: &str,
        generation: u32,
        op: PianoRollEdit,
    ) -> Result<bool, EditError> {
        self.step(target, generation, Step::Edit(op), MAX_BYTES)
    }

    pub fn undo(&mut self, target: &str, generation: u32) -> Result<bool, EditError> {
        self.step(target, generation, Step::Undo, MAX_BYTES)
    }

    pub fn redo(&mut self, target: &str, generation: u32) -> Result<bool, EditError> {
        self.step(target, generation, Step::Redo, MAX_BYTES)
    }

    fn step(
        &mut self,
        target: &str,
        generation: u32,
        step: Step,
        byte_limit: usize,
    ) -> Result<bool, EditError> {
        if target != self.target() {
            return Err(EditError::InvalidPianoRollTarget);
        }
        if generation != self.generation {
            return Err(EditError::StaleRevision);
        }
        let undoing = matches!(step, Step::Undo);
        let editing = matches!(step, Step::Edit(_));
        // Fixed-size values and in-place group swaps cannot grow on replay.
        let probe_reverse = !matches!(
            step,
            Step::Edit(
                PianoRollEdit::MoveNote { .. }
                    | PianoRollEdit::MoveNotes { .. }
                    | PianoRollEdit::ResizeNote { .. }
                    | PianoRollEdit::ResizeNotes { .. }
                    | PianoRollEdit::Zoom { .. }
                    | PianoRollEdit::SetFieldValues { .. }
            )
        );
        let Some(mut entry) = (match step {
            Step::Edit(op) => Some(HistoryEntry {
                action: op.into(),
                reserved: 0,
            }),
            Step::Undo => self.undo.back().cloned(),
            Step::Redo => self.redo.back().cloned(),
        }) else {
            return Ok(false);
        };
        let mut candidate = self.resource.clone();
        let Payload::Sound(object, _) = &mut candidate.0 else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        let mut keys = self.keys.clone();
        let mut swap = |action: &mut PianoRollAction| {
            swap_direct_notes(
                object,
                NoteAllocator::detached(&self.next_key),
                &mut keys,
                action,
                ChangeKind::PianoRoll,
            )
        };
        if swap(&mut entry.action)?.is_none() {
            return Ok(false);
        }
        if editing {
            entry.reserved = bytes(&entry.action);
            if probe_reverse {
                // Paste initially retains only indices and keys. Undo detaches
                // entire notes. Measure the actual reverse payload on the same
                // private candidate, then restore it without allocating new IDs.
                swap(&mut entry.action)?.ok_or(EditError::HistoryStateMismatch)?;
                entry.reserved = entry.reserved.max(bytes(&entry.action));
                swap(&mut entry.action)?.ok_or(EditError::HistoryStateMismatch)?;
            }
        }
        let xml = candidate.save_xml();
        let dirty = xml != self.baseline.as_ref();
        if editing && self.dirty == dirty && (!dirty || xml == self.resource.save_xml()) {
            return Ok(false);
        }
        if entry.reserved > byte_limit {
            return Err(EditError::PianoRollDraftHistoryLimit);
        }
        // The portable WASM toolchain predates AtomicU32::try_update.
        #[allow(deprecated)]
        let previous = self
            .next_generation
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| EditError::RevisionExhausted)?;
        self.generation = previous + 1;
        self.dirty = dirty;
        self.resource = candidate;
        self.keys = keys;
        if editing {
            self.redo.clear();
            let mut remaining = byte_limit - entry.reserved;
            let keep = self
                .undo
                .iter()
                .rev()
                .take(MAX_ACTIONS - 1)
                .take_while(|prior| {
                    if prior.reserved > remaining {
                        return false;
                    }
                    remaining -= prior.reserved;
                    true
                })
                .count();
            self.undo.drain(..self.undo.len() - keep);
            self.undo.push_back(entry);
        } else if undoing {
            self.undo.pop_back();
            self.redo.push_back(entry);
        } else {
            self.redo.pop_back();
            self.undo.push_back(entry);
        }
        Ok(true)
    }
}

fn bytes(action: &PianoRollAction) -> usize {
    size_of::<HistoryEntry>().saturating_add(action.heap_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectDocument;

    #[test]
    fn an_oversized_reverse_payload_cannot_strand_undo_or_clear_redo() {
        let mut doc = ProjectDocument::default();
        let source = include_str!("../../../../../fixtures/resource-piano-roll.blue");
        assert!(doc.load_xml(source, "roll.blue", "seed").ok);
        let mut roll = doc
            .project_sound_object_resource("two")
            .unwrap()
            .piano_roll_draft("draft".into())
            .unwrap();
        let resize = |duration| PianoRollEdit::ResizeNote {
            index: 0,
            start: 0.5,
            duration,
        };
        assert!(roll.apply("draft", 0, resize(1.)).unwrap());
        assert!(roll.apply("draft", 1, resize(2.)).unwrap());
        assert!(roll.undo("draft", 2).unwrap());
        let before = roll.projection();
        let keys = roll.note_keys();
        let paste = roll
            .copy_piano_notes(&[0])
            .unwrap()
            .paste_at(&before, 1., 8, 0)
            .unwrap();
        // Allow each compact inverse but exclude the newly authored payload.
        let compact = size_of::<HistoryEntry>() + size_of::<(usize, NodeId)>();
        let template = PianoRollEdit::SetNoteTemplate {
            index: 0,
            template: "x".repeat(512),
        };
        for (op, limit) in [(paste.clone(), compact), (template, compact + 128)] {
            assert_eq!(
                roll.step("draft", 3, Step::Edit(op), limit),
                Err(EditError::PianoRollDraftHistoryLimit)
            );
            assert_eq!(roll.generation(), 3);
            assert_eq!(roll.projection(), before);
            assert_eq!(roll.note_keys(), keys);
            assert!(roll.dirty() && roll.can_undo() && roll.can_redo());
        }
        assert!(roll.redo("draft", 3).unwrap());
        assert_eq!(roll.projection().notes[0].duration, 2.);
        assert!(roll.undo("draft", 4).unwrap());
        assert!(roll.undo("draft", 5).unwrap());
        assert!(!roll.dirty());

        // The reservation follows a step in both directions, so fitting a
        // second step must account for the larger payload before undo.
        assert!(roll.apply("draft", 6, paste).unwrap());
        let reserved = roll.undo.back().unwrap().reserved;
        assert!(reserved > compact);
        let pasted = roll.note_keys();
        assert!(roll.step("draft", 7, Step::Undo, reserved).unwrap());
        assert!(!roll.dirty());
        assert!(roll.step("draft", 8, Step::Redo, reserved).unwrap());
        assert_eq!(roll.note_keys(), pasted);
        let limit = reserved.max(compact + size_of::<HistoryEntry>());
        assert!(
            roll.step("draft", 9, Step::Edit(resize(1.)), limit)
                .unwrap()
        );
        assert!(roll.step("draft", 10, Step::Undo, limit).unwrap());
        assert!(!roll.can_undo());
        assert!(roll.can_redo());
        assert!(roll.dirty());
    }
}
