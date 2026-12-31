//! Revision-bound marker and snap edits. Markers retain authored list order.
use super::{
    ChangeKind, EditError, ObjectTimeBase, ProjectDocument,
    operation::{named, named_patch},
    timing::{SNAP_VALUES, time_base, time_for_beat},
    xml::valid_text,
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::{Deserialize, Serialize};

pub const MARKER_SNAP_VALUES: &[&str] = SNAP_VALUES;

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MarkerEdit {
    Add {
        beat: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Move {
        source_index: usize,
        beat: f64,
    },
    SetTime {
        source_index: usize,
        beat: f64,
        time_base: ObjectTimeBase,
    },
    Rename {
        source_index: usize,
        name: String,
    },
    Remove {
        source_index: usize,
    },
    SetSnapEnabled {
        enabled: bool,
    },
    SetSnapValue {
        value: String,
    },
    SetMarkersVisible {
        visible: bool,
    },
}

impl MarkerEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Add { .. } => "Add Marker",
            Self::Move { .. } => "Move Marker",
            Self::SetTime { .. } => "Set Marker Time",
            Self::Rename { .. } => "Rename Marker",
            Self::Remove { .. } => "Remove Marker",
            Self::SetSnapEnabled { .. } => "Toggle Snap",
            Self::SetSnapValue { .. } => "Change Snap Value",
            Self::SetMarkersVisible { .. } => "Toggle Markers",
        }
    }
}

/// Keep exact coordinates and authored indices in trusted history.
#[derive(Retained, Clone, Debug)]
pub(super) enum MarkerAction {
    Edit(MarkerEdit),
    Time(usize, TimeValue),
    Insert(usize, String, TimeValue),
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct MarkerPatch {
    pub document: String,
    pub revision: u32,
    pub op: MarkerEdit,
}

named_patch! { MarkerPatch {
    #[serde(deserialize_with = "named")]
    op: MarkerEdit,
} }

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkerSnapshot {
    /// Index in the authored list, valid for the containing revision.
    pub source_index: usize,
    pub name: String,
    /// An unresolvable historical coordinate remains available for rename or removal.
    pub beat: Option<f64>,
    #[serde(skip)]
    pub time_base: ObjectTimeBase,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkerState {
    pub document: String,
    pub revision: u32,
    pub markers: Vec<MarkerSnapshot>,
    pub snap_enabled: bool,
    pub snap_value: &'static str,
    pub markers_visible: bool,
}

impl ProjectDocument {
    pub fn marker_state(&self) -> Option<MarkerState> {
        let p = self.project()?;
        let context = p.score.time_context();
        let state = &p.score.timing.state;
        let markers = p
            .markers
            .0
            .iter()
            .enumerate()
            .map(|(source_index, (name, time))| MarkerSnapshot {
                source_index,
                name: name.clone(),
                beat: marker_beat(*time, context),
                time_base: (*time).into(),
            })
            .collect();
        Some(MarkerState {
            document: self.document.clone(),
            revision: self.revision,
            markers,
            snap_enabled: state.snap_enabled,
            snap_value: state.snap_value,
            markers_visible: state.markers_visible,
        })
    }

    pub(super) fn swap_marker(
        &mut self,
        action: &mut MarkerAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        use MarkerEdit::*;
        let p = self.current.as_mut().ok_or(EditError::NoProject)?;
        let markers = &mut p.markers.0;
        let context = &p.score.context;
        let state = &mut p.score.timing.state;
        let requested_base = match action {
            MarkerAction::Edit(SetTime { time_base, .. }) => Some(time_base.as_str()),
            _ => None,
        };
        let inverse = match action {
            MarkerAction::Edit(edit) => match edit {
                Add { beat, name } => {
                    let source_index = markers.len();
                    let name = name
                        .clone()
                        .unwrap_or_else(|| format!("Marker {}", source_index + 1));
                    if !valid_text(&name) {
                        return Err(EditError::InvalidMarkerName);
                    }
                    let time = time_for_beat(*beat, state.displays()[0], context)?;
                    markers.push((name, time));
                    MarkerAction::Edit(Remove { source_index })
                }
                Move { source_index, beat }
                | SetTime {
                    source_index, beat, ..
                } => {
                    let (_, time) = markers
                        .get_mut(*source_index)
                        .ok_or(EditError::MarkerIndex)?;
                    let current_base = time_base(*time);
                    let value =
                        time_for_beat(*beat, requested_base.unwrap_or(current_base), context)?;
                    if value == *time
                        || (time_base(value) == current_base
                            && marker_beat(*time, context) == Some(*beat))
                    {
                        return Ok(None);
                    }
                    let old = std::mem::replace(time, value);
                    MarkerAction::Time(*source_index, old)
                }
                Rename { source_index, name } => {
                    if !valid_text(name) {
                        return Err(EditError::InvalidMarkerName);
                    }
                    let (current, _) = markers
                        .get_mut(*source_index)
                        .ok_or(EditError::MarkerIndex)?;
                    if current.as_str() == name.as_str() {
                        return Ok(None);
                    }
                    MarkerAction::Edit(Rename {
                        source_index: *source_index,
                        name: std::mem::replace(current, name.clone()),
                    })
                }
                Remove { source_index } => {
                    if *source_index >= markers.len() {
                        return Err(EditError::MarkerIndex);
                    }
                    let (name, time) = markers.remove(*source_index);
                    MarkerAction::Insert(*source_index, name, time)
                }
                SetSnapEnabled { enabled } => {
                    if state.snap_enabled == *enabled {
                        return Ok(None);
                    }
                    MarkerAction::Edit(SetSnapEnabled {
                        enabled: std::mem::replace(&mut state.snap_enabled, *enabled),
                    })
                }
                SetSnapValue { value } => {
                    let snap = SNAP_VALUES
                        .iter()
                        .copied()
                        .find(|token| *token == value.as_str())
                        .ok_or(EditError::UnknownSnapValue)?;
                    if state.snap_value == snap {
                        return Ok(None);
                    }
                    MarkerAction::Edit(SetSnapValue {
                        value: std::mem::replace(&mut state.snap_value, snap).into(),
                    })
                }
                SetMarkersVisible { visible } => {
                    if state.markers_visible == *visible {
                        return Ok(None);
                    }
                    MarkerAction::Edit(SetMarkersVisible {
                        visible: std::mem::replace(&mut state.markers_visible, *visible),
                    })
                }
            },
            MarkerAction::Time(index, value) => {
                let (_, time) = markers.get_mut(*index).ok_or(EditError::MarkerIndex)?;
                let old = std::mem::replace(time, *value);
                MarkerAction::Time(*index, old)
            }
            MarkerAction::Insert(index, name, time) => {
                if *index > markers.len() {
                    return Err(EditError::MarkerIndex);
                }
                markers.insert(*index, (name.clone(), *time));
                MarkerAction::Edit(Remove {
                    source_index: *index,
                })
            }
        };
        *action = inverse;
        Ok(Some(ChangeKind::Marker))
    }
}

fn marker_beat(time: TimeValue, context: &TimeContext) -> Option<f64> {
    context
        .resolve(TimeInput::Position(TimePosition(time)), None)
        .ok()
        .map(|resolved| resolved.beats)
}
