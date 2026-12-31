//! Reversible tempo and meter authoring against one score revision.
use super::{MeterChange as PersistedMeter, ScoreTiming};
use crate::{
    project::{
        ChangeKind, EditError, ProjectDocument,
        operation::{named, named_patch},
        score::timing_geometry::GeometryChange,
    },
    time::{MeterChange, TempoMap, TempoPoint, TimeInput, TimePosition},
};
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreTimingView {
    pub tempo_enabled: bool,
    pub tempo_visible: bool,
    pub tempo_row_visible: bool,
    pub meter_visible: bool,
    pub tempo_points: Vec<TempoPoint>,
    pub meters: Vec<MeterChange>,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ScoreTimingEdit {
    SetRuler {
        primary: String,
        secondary: String,
        #[serde(rename = "secondaryEnabled")]
        secondary_enabled: bool,
        #[serde(rename = "frameRate")]
        frame_rate: f64,
        #[serde(rename = "dropFrame")]
        drop_frame: bool,
    },
    SetSmpteFormat {
        #[serde(rename = "frameRate")]
        frame_rate: f64,
        #[serde(rename = "dropFrame")]
        drop_frame: bool,
    },
    SetTempoEnabled {
        enabled: bool,
    },
    SetTempoVisible {
        visible: bool,
    },
    SetTempoRowVisible {
        visible: bool,
    },
    SetMeterVisible {
        visible: bool,
    },
    ReplaceTempo {
        #[serde(deserialize_with = "tempo_points")]
        points: Vec<TempoPoint>,
    },
    ReplaceMeters {
        #[serde(deserialize_with = "meter_entries")]
        entries: Vec<MeterChange>,
    },
}

impl ScoreTimingEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SetRuler { .. } => "Configure Score Rulers",
            Self::SetSmpteFormat { .. } => "Change SMPTE Format",
            Self::SetTempoEnabled { enabled: true } => "Enable Tempo Map",
            Self::SetTempoEnabled { enabled: false } => "Disable Tempo Map",
            Self::SetTempoVisible { .. } => "Change Tempo Editor Visibility",
            Self::SetTempoRowVisible { .. } => "Change Tempo Row Visibility",
            Self::SetMeterVisible { .. } => "Change Meter Row Visibility",
            Self::ReplaceTempo { .. } => "Edit Tempo Map",
            Self::ReplaceMeters { .. } => "Edit Meter Map",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct ScoreTimingPatch {
    pub document: String,
    pub revision: u32,
    pub edit: ScoreTimingEdit,
}

named_patch! { ScoreTimingPatch {
    #[serde(deserialize_with = "named")]
    edit: ScoreTimingEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum TimingAction {
    Edit(ScoreTimingEdit),
    Restore(Box<TimingChange>),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct TimingChange {
    timing: ScoreTiming,
    geometry: Option<GeometryChange>,
}

impl ProjectDocument {
    pub fn score_timing(&self) -> Result<ScoreTimingView, EditError> {
        let timing = &self.project().ok_or(EditError::NoProject)?.score.timing;
        Ok(ScoreTimingView {
            tempo_enabled: timing.tempo.enabled,
            tempo_visible: timing.tempo.visible,
            tempo_row_visible: timing.state.tempo_visible,
            meter_visible: timing.state.meter_visible,
            tempo_points: timing.tempo.points.clone(),
            meters: timing.meters().map_err(|_| EditError::InvalidMeterMap)?,
        })
    }

    pub fn score_timing_patch(&self, edit: ScoreTimingEdit) -> ScoreTimingPatch {
        ScoreTimingPatch {
            document: self.document.clone(),
            revision: self.revision,
            edit,
        }
    }

    /// Check the projected geometry against the draft's captured revision.
    pub fn validate_score_timing(&self, patch: &ScoreTimingPatch) -> Result<(), EditError> {
        self.checked_revision(&patch.document, Some(patch.revision))?;
        self.prepare_score_timing(&patch.edit)?;
        Ok(())
    }

    fn prepare_score_timing(
        &self,
        edit: &ScoreTimingEdit,
    ) -> Result<Option<TimingChange>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let before = &project.score.timing;
        let mut timing = before.clone();
        match edit {
            ScoreTimingEdit::SetRuler {
                primary,
                secondary,
                secondary_enabled,
                frame_rate,
                drop_frame,
            } => {
                let display = |name: &str| {
                    super::DISPLAYS
                        .iter()
                        .copied()
                        .find(|v| *v == name)
                        .ok_or(EditError::InvalidTimeDisplay)
                };
                timing.state.time_display = display(primary)?;
                timing.state.secondary_display = display(secondary)?;
                timing.state.secondary_enabled = *secondary_enabled;
                timing.state.set_smpte_format(*frame_rate, *drop_frame)?;
            }
            ScoreTimingEdit::SetSmpteFormat {
                frame_rate,
                drop_frame,
            } => {
                timing.state.set_smpte_format(*frame_rate, *drop_frame)?;
            }
            ScoreTimingEdit::SetTempoEnabled { enabled } => {
                if *enabled && !timing.tempo.enabled {
                    validate_tempo(&timing.tempo.points, before.tempo.points[0].beat)?;
                }
                timing.tempo.enabled = *enabled;
            }
            ScoreTimingEdit::SetTempoVisible { visible } => timing.tempo.visible = *visible,
            ScoreTimingEdit::SetTempoRowVisible { visible } => {
                timing.state.tempo_visible = *visible
            }
            ScoreTimingEdit::SetMeterVisible { visible } => timing.state.meter_visible = *visible,
            ScoreTimingEdit::ReplaceTempo { points } => {
                validate_tempo(points, before.tempo.points[0].beat)?;
                // Beat-only callers cannot identify a moved or deleted musical
                // anchor. Preserve exact matches even when earlier rows changed.
                for (index, _) in &mut timing.tempo.musical {
                    let beat = before.tempo.points[*index].beat;
                    *index = points.partition_point(|point| point.beat < beat);
                    if points.get(*index).is_none_or(|point| point.beat != beat) {
                        return Err(EditError::TimingCoordinate);
                    }
                }
                timing.tempo.points.clone_from(points);
            }
            ScoreTimingEdit::ReplaceMeters { entries } => {
                validate_meters(entries)?;
                timing.meter = entries.iter().copied().map(PersistedMeter::from).collect();
            }
        }
        if timing.meter != before.meter && !timing.tempo.musical.is_empty() {
            let meters =
                PersistedMeter::meter_map(&timing.meter).map_err(|_| EditError::InvalidMeterMap)?;
            for &(index, value) in &timing.tempo.musical {
                timing.tempo.points[index].beat = meters
                    .musical_beats(TimeInput::Position(TimePosition(value)))
                    .map_err(|_| EditError::TimingCoordinate)?;
            }
            validate_tempo(&timing.tempo.points, timing.tempo.points[0].beat)?;
        }
        if timing == *before {
            return Ok(None);
        }
        let meter_changed = before.meter != timing.meter;
        let tempo_changed = before.tempo.enabled != timing.tempo.enabled
            || before.tempo.points != timing.tempo.points;
        let geometry = if meter_changed || tempo_changed {
            let sample_rate = project.score.context.sample_rate as u32;
            let context = timing
                .context(sample_rate)
                .map_err(|_| EditError::TimingCoordinate)?;
            if context
                .meter_starts()
                .windows(2)
                .any(|pair| pair[0].1 >= pair[1].1)
            {
                return Err(EditError::InvalidMeterMap);
            }
            Some(GeometryChange::prepare(
                project,
                Arc::new(context),
                meter_changed,
            )?)
        } else {
            None
        };
        Ok(Some(TimingChange { timing, geometry }))
    }

    pub(in crate::project) fn swap_score_timing(
        &mut self,
        action: &mut TimingAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        if let TimingAction::Edit(edit) = action {
            let Some(change) = self.prepare_score_timing(edit)? else {
                return Ok(None);
            };
            *action = TimingAction::Restore(Box::new(change));
        }
        let TimingAction::Restore(change) = action else {
            unreachable!("prepared score timing operation")
        };
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        if let Some(geometry) = &mut change.geometry {
            geometry.swap(project);
        }
        mem::swap(&mut project.score.timing, &mut change.timing);
        Ok(Some(ChangeKind::ScoreTiming))
    }
}

fn validate_tempo(points: &[TempoPoint], original_anchor: f64) -> Result<(), EditError> {
    if points
        .first()
        .is_none_or(|point| point.beat != 0. && point.beat != original_anchor)
        || points.windows(2).any(|pair| pair[0].beat >= pair[1].beat)
        || points.iter().any(|point| !(60. / point.bpm).is_finite())
    {
        return Err(EditError::InvalidTempoMap);
    }
    let clock = TempoMap::new(true, points.to_vec()).map_err(|_| EditError::InvalidTempoMap)?;
    let mut last = f64::NEG_INFINITY;
    for point in points {
        let seconds = clock.beats_to_seconds(point.beat);
        if !seconds.is_finite() || seconds <= last {
            return Err(EditError::InvalidTempoMap);
        }
        last = seconds;
    }
    Ok(())
}

fn validate_meters(entries: &[MeterChange]) -> Result<(), EditError> {
    if entries.first().is_none_or(|entry| entry.bar != 1)
        || entries
            .iter()
            .any(|entry| entry.numerator == 0 || entry.denominator == 0)
        || entries.windows(2).any(|pair| pair[0].bar >= pair[1].bar)
    {
        return Err(EditError::InvalidMeterMap);
    }
    Ok(())
}

impl From<MeterChange> for PersistedMeter {
    fn from(value: MeterChange) -> Self {
        Self {
            measure: i64::from(value.bar),
            numerator: i64::from(value.numerator),
            denominator: i64::from(value.denominator),
        }
    }
}

fn tempo_points<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<TempoPoint>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Point(#[serde(deserialize_with = "named")] TempoPoint);
    Vec::<Point>::deserialize(d).map(|points| points.into_iter().map(|point| point.0).collect())
}

fn meter_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<MeterChange>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Entry(#[serde(deserialize_with = "named")] MeterChange);
    Vec::<Entry>::deserialize(d).map(|entries| entries.into_iter().map(|entry| entry.0).collect())
}
