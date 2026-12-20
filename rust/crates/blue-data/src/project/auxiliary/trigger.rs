//! Prepare immutable managed notes from explicitly selected or enabled cells.
//! Native audio owns admission, voices, performance timing and cancellation.
use super::LiveObject;
use crate::project::{
    CompileError, ProjectDocument,
    operation::named,
    score::{LiveVoice, live_generic_notes},
};
use serde::{Deserialize, Deserializer, Serialize};

const PATH: &str = "/blueData/liveData/liveObjectBins";
// This profile shares the desktop host's bounded managed voice capacity.
const MAX_BATCH_NOTES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlueLiveTrigger {
    Selected(String),
    Enabled,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveNote {
    pub instrument: f64,
    pub onset_seconds: f64,
    pub duration_seconds: f64,
    pub pfields: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveBatch {
    pub document: String,
    pub revision: u32,
    pub notes: Vec<BlueLiveNote>,
}

impl ProjectDocument {
    pub fn prepare_blue_live_trigger(
        &self,
        request: BlueLiveTrigger,
    ) -> Result<BlueLiveBatch, CompileError> {
        let data = self.compilable()?;
        let mut notes = Vec::new();
        let chosen: Vec<_> = match request {
            BlueLiveTrigger::Selected(id) => vec![
                data.live
                    .objects()
                    .map(|(_, object)| object)
                    .find(|object| object.id == id)
                    .ok_or_else(|| {
                        CompileError::new(PATH, format!("Live cell {id} is no longer present."))
                    })?,
            ],
            BlueLiveTrigger::Enabled => data
                .live
                .objects()
                .map(|(_, object)| object)
                .filter(|object| object.enabled && object.sound.is_some())
                .collect(),
        };
        if !chosen.is_empty() {
            let (target, required_fields) = self.blue_live_fixed_voice()?;
            let voice = LiveVoice {
                target,
                required_fields,
                tempo_scale: 60. / data.live.tempo as f64,
            };
            for cell in chosen {
                let result = prepare_cell(
                    cell,
                    voice,
                    data.score.time_context(),
                    MAX_BATCH_NOTES - notes.len(),
                );
                notes.extend(result.map_err(|error| {
                    CompileError::new(PATH, format!("Live cell {}: {}", cell.id, error.message))
                })?);
            }
        }
        Ok(BlueLiveBatch {
            document: self.document.clone(),
            revision: self.revision,
            notes,
        })
    }
}

fn prepare_cell(
    cell: &LiveObject,
    voice: LiveVoice,
    context: &crate::time::TimeContext,
    remaining: usize,
) -> Result<Vec<BlueLiveNote>, CompileError> {
    let sound = cell
        .sound
        .as_deref()
        .ok_or_else(|| CompileError::new(PATH, "No SoundObject is available."))?;
    live_generic_notes(sound, voice, context, remaining)
}

/// Strictly named wire request. Authored cells always use their stable IDs.
pub enum BlueLiveTriggerRequest {
    Selected { id: String },
    Enabled {},
}

impl<'de> Deserialize<'de> for BlueLiveTriggerRequest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
        enum Fields {
            Selected { id: String },
            Enabled {},
        }
        Ok(match named(d)? {
            Fields::Selected { id } => Self::Selected { id },
            Fields::Enabled {} => Self::Enabled {},
        })
    }
}

impl From<BlueLiveTriggerRequest> for BlueLiveTrigger {
    fn from(request: BlueLiveTriggerRequest) -> Self {
        match request {
            BlueLiveTriggerRequest::Selected { id } => Self::Selected(id),
            BlueLiveTriggerRequest::Enabled {} => Self::Enabled,
        }
    }
}
