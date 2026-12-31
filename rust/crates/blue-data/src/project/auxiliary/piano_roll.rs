//! A Live object owns its authored notes and runtime identities. Resolve both
//! coordinates and ID on each operation so a replacement cannot inherit a draft.
use super::{BlueLiveSlot, LiveData, LiveObject};
use crate::project::{
    ChangeKind, EditError, PianoRollEdit, ProjectDocument,
    editing::identity::{IdentityIndex, NodeId},
    operation::{named, named_patch},
    score::{
        Object,
        piano::{PianoRollAction, swap_direct_notes},
    },
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct BlueLivePianoRollPatch {
    pub document: String,
    pub revision: u32,
    pub slot: BlueLiveSlot,
    /// Authored live object ID. The slot alone does not identify a cell after replacement.
    pub target: String,
    pub op: PianoRollEdit,
}

named_patch! { BlueLivePianoRollPatch {
    #[serde(deserialize_with = "named")]
    slot: BlueLiveSlot,
    target: String,
    #[serde(deserialize_with = "named")]
    op: PianoRollEdit,
} }

impl ProjectDocument {
    pub fn blue_live_piano_roll_patch(
        &self,
        slot: BlueLiveSlot,
        target: String,
        op: PianoRollEdit,
    ) -> BlueLivePianoRollPatch {
        BlueLivePianoRollPatch {
            document: self.document.clone(),
            revision: self.revision,
            slot,
            target,
            op,
        }
    }

    pub(in crate::project) fn blue_live_roll_source(
        &self,
        slot: &BlueLiveSlot,
        target: &str,
    ) -> Result<(&Object, &[NodeId]), EditError> {
        let live = &self.current.as_ref().ok_or(EditError::NoProject)?.live;
        live.verify_target(*slot, Some(target))?;
        let cell = live.bins[slot.column][slot.row]
            .as_ref()
            .ok_or(EditError::MissingBlueLiveObject)?;
        let object = cell
            .sound
            .as_deref()
            .ok_or(EditError::UnsupportedPianoRollTarget)?;
        Ok((object, &cell.note_keys))
    }

    pub(in crate::project) fn swap_blue_live_piano_roll(
        &mut self,
        slot: &BlueLiveSlot,
        target: &str,
        action: &mut PianoRollAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let live = &mut self.current.as_mut().ok_or(EditError::NoProject)?.live;
        live.verify_target(*slot, Some(target))?;
        let cell = live.bins[slot.column][slot.row]
            .as_mut()
            .ok_or(EditError::MissingBlueLiveObject)?;
        let object = cell
            .sound
            .as_deref_mut()
            .ok_or(EditError::UnsupportedPianoRollTarget)?;
        swap_direct_notes(
            object,
            self.identities.note_allocator(),
            &mut cell.note_keys,
            action,
            ChangeKind::BlueLive,
        )
    }
}

impl LiveObject {
    fn note_count(&self) -> usize {
        self.sound
            .as_deref()
            .map_or(0, Object::direct_roll_note_count)
    }
}

impl LiveData {
    pub(in crate::project) fn allocate_note_keys(
        &mut self,
        index: &IdentityIndex,
    ) -> Result<(), EditError> {
        for cell in self.bins.iter_mut().flatten().flatten() {
            cell.note_keys = index.note_allocator().many(cell.note_count())?;
        }
        Ok(())
    }

    #[cfg(any(debug_assertions, test))]
    pub(in crate::project) fn validate_note_keys(
        &self,
        seen: &mut std::collections::HashSet<NodeId>,
    ) {
        for (_, cell) in self.objects() {
            assert_eq!(cell.note_keys.len(), cell.note_count());
            for &key in &cell.note_keys {
                assert!(seen.insert(key));
            }
        }
    }
}
