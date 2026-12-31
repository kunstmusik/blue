//! Direct Clips rolls use the complete authored address and clip ID. Locators
//! are resolved afresh for each revision, including private history travel.

use super::{Clip, ClipsSlot, Item, clip_at, fresh_id, locate};
use crate::project::{
    ChangeKind, EditError, PianoRollEdit, ProjectDocument,
    clips::Clips,
    editing::identity::{IdentityIndex, NodeId},
    operation::{named, named_patch},
    score::{
        Object,
        piano::{PianoRollAction, swap_direct_notes},
    },
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct ClipsPianoRollPatch {
    pub document: String,
    pub revision: u32,
    pub slot: ClipsSlot,
    /// Authored clip ID. Labels, cell ordinals and Score placement IDs are not addresses.
    pub target: String,
    pub op: PianoRollEdit,
}

named_patch! { ClipsPianoRollPatch {
    #[serde(deserialize_with = "named")]
    slot: ClipsSlot,
    target: String,
    #[serde(deserialize_with = "named")]
    op: PianoRollEdit,
} }

impl ProjectDocument {
    pub fn clips_piano_roll_patch(
        &self,
        slot: ClipsSlot,
        target: String,
        op: PianoRollEdit,
    ) -> ClipsPianoRollPatch {
        ClipsPianoRollPatch {
            document: self.document.clone(),
            revision: self.revision,
            slot,
            target,
            op,
        }
    }

    pub(in crate::project) fn clips_roll_source(
        &self,
        slot: &ClipsSlot,
        target: &str,
    ) -> Result<(&Object, &[NodeId]), EditError> {
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let clips = data.clips.as_ref().ok_or(EditError::MissingClipsScene)?;
        let clip = clip_at(clips, &locate(data, clips, slot)?, target)?;
        let Item::Sound(object) = &clip.item else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        Ok((object, &clip.note_keys))
    }

    pub(in crate::project) fn swap_clips_piano_roll(
        &mut self,
        slot: &ClipsSlot,
        target: &str,
        action: &mut PianoRollAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let data = self.current.as_mut().ok_or(EditError::NoProject)?;
        let clips = data.clips.as_ref().ok_or(EditError::MissingClipsScene)?;
        let index = locate(data, clips, slot)?;
        clip_at(clips, &index, target)?;
        let clip = index.clip_mut(data.clips.as_mut().expect("validated Clips slot"));
        let Item::Sound(object) = &mut clip.item else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        swap_direct_notes(
            object,
            self.identities.note_allocator(),
            &mut clip.note_keys,
            action,
            ChangeKind::Clips,
        )
    }
}

impl Clip {
    fn note_count(&self) -> usize {
        match &self.item {
            Item::Sound(object) => object.direct_roll_note_count(),
            Item::Audio(_) => 0,
        }
    }

    pub(super) fn allocate_note_keys(&mut self, index: &IdentityIndex) -> Result<(), EditError> {
        self.note_keys = index.note_allocator().many(self.note_count())?;
        Ok(())
    }

    pub(super) fn rekey(&mut self, index: &IdentityIndex) -> Result<(), EditError> {
        self.id = fresh_id(index, "clip")?;
        self.allocate_note_keys(index)
    }
}

impl Clips {
    pub(in crate::project) fn allocate_note_keys(
        &mut self,
        index: &IdentityIndex,
    ) -> Result<(), EditError> {
        for clip in self
            .scenes
            .iter_mut()
            .flat_map(|scene| &mut scene.cells)
            .filter_map(|cell| cell.clip.as_mut())
        {
            clip.allocate_note_keys(index)?;
        }
        Ok(())
    }

    #[cfg(any(debug_assertions, test))]
    pub(in crate::project) fn validate_note_keys(
        &self,
        seen: &mut std::collections::HashSet<NodeId>,
    ) {
        for clip in self
            .scenes
            .iter()
            .flat_map(|scene| &scene.cells)
            .filter_map(|cell| cell.clip.as_ref())
        {
            assert_eq!(clip.note_keys.len(), clip.note_count());
            for &key in &clip.note_keys {
                assert!(seen.insert(key));
            }
        }
    }
}
