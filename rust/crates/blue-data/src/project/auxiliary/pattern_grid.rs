//! Direct Blue Live PatternObjects use the same compact inverses as placed grids.
use super::BlueLiveSlot;
use crate::project::{
    ChangeKind, EditError, PatternGridEdit, PatternGridProjection, ProjectDocument,
    operation::{named, named_patch},
    score::pattern_grid::PatternGridAction,
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct BlueLivePatternGridPatch {
    pub document: String,
    pub revision: u32,
    pub slot: BlueLiveSlot,
    /// Authored live object ID. The slot alone does not identify a cell after replacement.
    pub target: String,
    pub op: PatternGridEdit,
}

named_patch! { BlueLivePatternGridPatch {
    #[serde(deserialize_with = "named")]
    slot: BlueLiveSlot,
    target: String,
    #[serde(deserialize_with = "named")]
    op: PatternGridEdit,
} }

impl ProjectDocument {
    pub fn blue_live_pattern_grid_patch(
        &self,
        slot: BlueLiveSlot,
        target: String,
        op: PatternGridEdit,
    ) -> BlueLivePatternGridPatch {
        BlueLivePatternGridPatch {
            document: self.document.clone(),
            revision: self.revision,
            slot,
            target,
            op,
        }
    }

    pub fn blue_live_pattern_grid(
        &self,
        slot: &BlueLiveSlot,
        target: &str,
    ) -> Result<PatternGridProjection, EditError> {
        let live = &self.current.as_ref().ok_or(EditError::NoProject)?.live;
        live.verify_target(*slot, Some(target))?;
        let object = live.bins[slot.column][slot.row]
            .as_ref()
            .and_then(|cell| cell.sound.as_deref())
            .ok_or(EditError::UnsupportedPatternGridTarget)?;
        Self::direct_grid(target, object)
    }

    pub(in crate::project) fn swap_blue_live_pattern_grid(
        &mut self,
        slot: &BlueLiveSlot,
        target: &str,
        action: &mut PatternGridAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let live = &mut self.current.as_mut().ok_or(EditError::NoProject)?.live;
        live.verify_target(*slot, Some(target))?;
        let object = live.bins[slot.column][slot.row]
            .as_mut()
            .and_then(|cell| cell.sound.as_deref_mut())
            .ok_or(EditError::UnsupportedPatternGridTarget)?;
        // A direct cell has fixed shallow XML depth, like a Pattern layer source.
        Ok(
            Self::swap_direct_grid(object, target, action, true)?.map(|kind| match kind {
                ChangeKind::PatternRows { target, change } => {
                    ChangeKind::BlueLivePatternRows { target, change }
                }
                _ => ChangeKind::BlueLive,
            }),
        )
    }
}
