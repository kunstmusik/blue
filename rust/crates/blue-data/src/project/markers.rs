//! Revision-bound marker and snap edits. Markers retain authored list order.
use super::{
    ChangeKind, ProjectDocument,
    operation::named,
    timing::{SNAP_VALUES, time_base, time_for_beat},
    xml::valid_text,
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::{Deserialize, Deserializer, Serialize};

pub const MARKER_SNAP_VALUES: &[&str] = SNAP_VALUES;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    #[doc(hidden)]
    #[serde(skip)]
    Restore(MarkerRestore),
}

/// Exact coordinates and original indices are kept only in trusted history.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub struct MarkerRestore(MarkerUndo);

#[derive(Clone, Debug, PartialEq)]
enum MarkerUndo {
    Time(usize, TimeValue),
    Insert(usize, String, TimeValue),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MarkerPatch {
    pub document: String,
    pub revision: u32,
    pub op: MarkerEdit,
}

impl<'de> Deserialize<'de> for MarkerPatch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            document: String,
            revision: u32,
            #[serde(deserialize_with = "named")]
            op: MarkerEdit,
        }
        let Fields {
            document,
            revision,
            op,
        } = named(d)?;
        Ok(Self {
            document,
            revision,
            op,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkerSnapshot {
    /// Index in the authored list, valid for the containing revision.
    pub source_index: usize,
    pub name: String,
    /// An unresolvable historical coordinate remains available for rename or removal.
    pub beat: Option<f64>,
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
        patch: &mut MarkerPatch,
    ) -> Result<Option<ChangeKind>, &'static str> {
        use MarkerEdit::*;
        const BAD_INDEX: &str = "Marker index outside the authored list";
        const BAD_NAME: &str = "Marker name contains an invalid XML character";
        let p = self.current.as_mut().ok_or("No project loaded")?;
        let markers = &mut p.markers.0;
        let context = &p.score.context;
        let state = &mut p.score.timing.state;
        let inverse = match &patch.op {
            Add { beat, name } => {
                let source_index = markers.len();
                let name = name
                    .clone()
                    .unwrap_or_else(|| format!("Marker {}", source_index + 1));
                if !valid_text(&name) {
                    return Err(BAD_NAME);
                }
                let time = time_for_beat(*beat, state.displays()[0], context)?;
                markers.push((name, time));
                Remove { source_index }
            }
            Move { source_index, beat } => {
                let (_, time) = markers.get_mut(*source_index).ok_or(BAD_INDEX)?;
                let value = time_for_beat(*beat, time_base(*time), context)?;
                if value == *time || marker_beat(*time, context) == Some(*beat) {
                    return Ok(None);
                }
                let old = std::mem::replace(time, value);
                Restore(MarkerRestore(MarkerUndo::Time(*source_index, old)))
            }
            Rename { source_index, name } => {
                if !valid_text(name) {
                    return Err(BAD_NAME);
                }
                let (current, _) = markers.get_mut(*source_index).ok_or(BAD_INDEX)?;
                if current.as_str() == name.as_str() {
                    return Ok(None);
                }
                Rename {
                    source_index: *source_index,
                    name: std::mem::replace(current, name.clone()),
                }
            }
            Remove { source_index } => {
                if *source_index >= markers.len() {
                    return Err(BAD_INDEX);
                }
                let (name, time) = markers.remove(*source_index);
                Restore(MarkerRestore(MarkerUndo::Insert(*source_index, name, time)))
            }
            SetSnapEnabled { enabled } => {
                if state.snap_enabled == *enabled {
                    return Ok(None);
                }
                SetSnapEnabled {
                    enabled: std::mem::replace(&mut state.snap_enabled, *enabled),
                }
            }
            SetSnapValue { value } => {
                let snap = SNAP_VALUES
                    .iter()
                    .copied()
                    .find(|token| *token == value.as_str())
                    .ok_or("Unknown project snap value")?;
                if state.snap_value == snap {
                    return Ok(None);
                }
                SetSnapValue {
                    value: std::mem::replace(&mut state.snap_value, snap).into(),
                }
            }
            SetMarkersVisible { visible } => {
                if state.markers_visible == *visible {
                    return Ok(None);
                }
                SetMarkersVisible {
                    visible: std::mem::replace(&mut state.markers_visible, *visible),
                }
            }
            Restore(MarkerRestore(MarkerUndo::Time(index, value))) => {
                let (_, time) = markers.get_mut(*index).ok_or(BAD_INDEX)?;
                let old = std::mem::replace(time, *value);
                Restore(MarkerRestore(MarkerUndo::Time(*index, old)))
            }
            Restore(MarkerRestore(MarkerUndo::Insert(index, name, time))) => {
                if *index > markers.len() {
                    return Err(BAD_INDEX);
                }
                markers.insert(*index, (name.clone(), *time));
                Remove {
                    source_index: *index,
                }
            }
        };
        patch.op = inverse;
        Ok(Some(ChangeKind::Marker))
    }
}

fn marker_beat(time: TimeValue, context: &TimeContext) -> Option<f64> {
    context
        .resolve(TimeInput::Position(TimePosition(time)), None)
        .ok()
        .map(|resolved| resolved.beats)
}
