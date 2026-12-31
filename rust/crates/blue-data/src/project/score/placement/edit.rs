//! Edit authored geometry without moving the placement's slot or changing its key.
use super::{Coordinate, SoundObjectFields};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{identity::Kind, target_key},
    operation::{named, named_patch},
    timing::{authored_time_for_beat, time_base},
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum PlacementEdit {
    /// Change the start in local Csound beats, retaining authored duration.
    Move { start: f64 },
    /// Change the left edge in local Csound beats while keeping the right edge.
    ResizeLeft { start: f64 },
    /// Change the right edge in local Csound beats while keeping the start.
    ResizeRight { end: f64 },
}

impl PlacementEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Move { .. } => "Move Score Object",
            Self::ResizeLeft { .. } | Self::ResizeRight { .. } => "Resize Score Object",
        }
    }
}

/// Trusted history restores the exact authored coordinates.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum PlacementAction {
    Edit(PlacementEdit),
    Restore(PlacementBounds),
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct PlacementPatch {
    pub document: String,
    pub revision: u32,
    /// The opaque GenericScore target for this placement.
    pub target: String,
    pub op: PlacementEdit,
}

impl PlacementPatch {
    pub fn new(document: String, revision: u32, target: String, op: PlacementEdit) -> Self {
        Self {
            document,
            revision,
            target,
            op,
        }
    }
}

named_patch! { PlacementPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: PlacementEdit,
} }

impl ProjectDocument {
    pub fn placement_patch(&self, target: String, op: PlacementEdit) -> PlacementPatch {
        PlacementPatch::new(self.document.clone(), self.revision, target, op)
    }

    fn placement_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
        let key = target_key(&self.document, target).ok_or(EditError::InvalidScoreTarget)?;
        self.identities
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingScoreTarget)
    }

    /// Resolve a local preview at the authored time resolution. The result is
    /// (start, duration) in beats, or None for a gesture that would be a no-op.
    pub fn preview_placement(
        &self,
        target: &str,
        edit: PlacementEdit,
    ) -> Result<Option<(f64, f64)>, EditError> {
        let score = &self.current.as_ref().ok_or(EditError::NoProject)?.score;
        let fields = if let (Some(id), PlacementEdit::Move { .. }) =
            (target.strip_prefix("placement:"), edit)
        {
            let path = self.placement_path(id)?;
            let object = super::super::selection::selection_object(score, &path)?;
            if matches!(object.content, super::super::Content::Generic(_)) {
                return Err(EditError::InvalidScoreTarget);
            }
            &object.basic
        } else {
            score.generic_placement(&self.placement_path(target)?)?
        };
        let before = PlacementBounds::from_fields(fields);
        let after = before.edited(edit, &score.context)?;
        Ok((after != before).then_some((after.start.beats, after.duration.beats)))
    }

    pub(in crate::project) fn swap_placement(
        &mut self,
        target: &str,
        action: &mut PlacementAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.placement_path(target)?;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let context = project.score.context.clone();
        let fields = project.score.generic_placement_mut(&path)?;
        let before = PlacementBounds::from_fields(fields);
        let after = match action {
            PlacementAction::Edit(edit) => before.edited(*edit, &context)?,
            PlacementAction::Restore(bounds) => *bounds,
        };
        if after == before {
            return Ok(None);
        }
        fields.start = after.start;
        fields.duration = after.duration;
        *action = PlacementAction::Restore(before);
        Ok(Some(ChangeKind::Placement))
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
pub(in crate::project) struct PlacementBounds {
    start: Coordinate,
    duration: Coordinate,
}

impl PlacementBounds {
    fn from_fields(fields: &SoundObjectFields) -> Self {
        Self {
            start: fields.start,
            duration: fields.duration,
        }
    }

    fn end(self, context: &TimeContext) -> Result<f64, EditError> {
        checked_end(self.start.beats, self.duration.beats, context)
    }

    fn edited(self, edit: PlacementEdit, context: &TimeContext) -> Result<Self, EditError> {
        let updated = match edit {
            PlacementEdit::Move { start } => Self {
                start: coordinate_at(self.start, start, false, context)?,
                ..self
            },
            PlacementEdit::ResizeLeft { start } => {
                let fixed_end = self.end(context)?;
                if start >= fixed_end {
                    return Err(EditError::InvalidPlacementBounds);
                }
                let start = coordinate_at(self.start, start, false, context)?;
                if start == self.start {
                    return Ok(self);
                }
                let duration =
                    coordinate_at(self.duration, fixed_end - start.beats, true, context)?;
                Self { start, duration }
            }
            PlacementEdit::ResizeRight { end } => {
                let old_end = self.end(context)?;
                if end == old_end {
                    return Ok(self);
                }
                let duration = coordinate_at(self.duration, end - self.start.beats, true, context)?;
                Self { duration, ..self }
            }
        };
        updated.end(context)?;
        Ok(updated)
    }
}

pub(in crate::project::score) fn checked_end(
    start: f64,
    duration: f64,
    context: &TimeContext,
) -> Result<f64, EditError> {
    let end = start + duration;
    if start < 0. || !start.is_finite() || !end.is_finite() || end <= start {
        return Err(EditError::InvalidPlacementBounds);
    }
    context
        .resolve(
            TimeInput::Position(TimePosition(TimeValue::Beats(end))),
            None,
        )
        .map_err(|_| EditError::InvalidPlacementBounds)?;
    Ok(end)
}

pub(in crate::project::score) fn coordinate_at(
    previous: Coordinate,
    beat: f64,
    duration: bool,
    context: &TimeContext,
) -> Result<Coordinate, EditError> {
    if !beat.is_finite() || beat < 0. || (duration && beat == 0.) {
        return Err(EditError::InvalidPlacementBounds);
    }
    if beat == previous.beats {
        return Ok(previous);
    }
    coordinate_for_beat(time_base(previous.authored), beat, duration, context)
}

pub(in crate::project::score) fn coordinate_for_beat(
    base: &str,
    beat: f64,
    duration: bool,
    context: &TimeContext,
) -> Result<Coordinate, EditError> {
    if !beat.is_finite() || beat < 0. || (duration && beat == 0.) {
        return Err(EditError::InvalidPlacementBounds);
    }
    let authored = authored_time_for_beat(beat, base, duration, context)
        .map_err(|_| EditError::InvalidPlacementBounds)?;
    Coordinate::from_authored(authored, duration, context)
        .map_err(|_| EditError::InvalidPlacementBounds)
}
