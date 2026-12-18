//! Edit authored geometry without moving the placement's slot or changing its key.
use super::{Coordinate, SoundObjectFields};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{identity::Kind, target_key},
    operation::{named, named_patch},
    timing::{time_base, time_for_beat},
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
#[derive(Clone, Debug)]
pub(in crate::project) enum PlacementAction {
    Edit(PlacementEdit),
    Restore(PlacementBounds),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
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
        let path = self.placement_path(target)?;
        let score = &self.current.as_ref().ok_or(EditError::NoProject)?.score;
        let before = PlacementBounds::from_fields(score.generic_placement(&path)?);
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

#[derive(Clone, Copy, Debug, PartialEq)]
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
    let authored = match (duration, base) {
        (true, "BBT" | "BBST" | "BBF") => musical_duration(beat, base, context)?,
        // Clock/frame durations are measured from the origin in both the
        // project model and Electron. A move does not recalculate duration.
        _ => time_for_beat(beat, base, context).map_err(|_| EditError::InvalidPlacementBounds)?,
    };
    Coordinate::from_authored(authored, duration, context)
        .map_err(|_| EditError::InvalidPlacementBounds)
}

/// Musical durations use the first meter and zero-based units even when the
/// placement starts after a meter change. Decompose into authored whole and
/// fractional units without using a position's bar index.
fn musical_duration(beats: f64, base: &str, context: &TimeContext) -> Result<TimeValue, EditError> {
    let (meter, _) = context.meter_starts()[0];
    let per_bar = f64::from(meter.numerator);
    let scaled = beats * f64::from(meter.denominator) / 4.;
    let bars = (scaled / per_bar).floor();
    if !bars.is_finite() || bars > f64::from(u32::MAX) {
        return Err(EditError::InvalidPlacementBounds);
    }
    let local = (scaled - bars * per_bar).clamp(0., per_bar);
    let unit = local.floor();
    let parts = if base == "BBF" { 100. } else { 960. };
    let mut fraction = ((local - unit) * parts).round() as u32;
    let mut bars = bars as u32;
    let mut units = unit as u64;
    if base == "BBST" && fraction == parts as u32 {
        units += 1;
        fraction = 0;
    } else {
        // Electron caps BBT ticks and BBF hundredths within the final beat.
        fraction = fraction.min(parts as u32 - 1);
    }
    if units >= u64::from(meter.numerator) {
        bars = bars
            .checked_add(1)
            .ok_or(EditError::InvalidPlacementBounds)?;
        units = 0;
    }
    let units = units as u32;
    Ok(match base {
        "BBF" => TimeValue::Bbf(bars, units, fraction),
        "BBT" => TimeValue::Bbt(bars, units, fraction),
        _ => TimeValue::Bbst(bars, units, fraction / 240, fraction % 240),
    })
}
