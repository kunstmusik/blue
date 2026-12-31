//! Prepare held notes from the same tuning and per-note templates as Piano Roll
//! generation. This path leaves authored timing, fields and history untouched.
use super::{
    super::{Group, render::audition_fields},
    Event,
};
use crate::project::{CompileError, ProjectDocument};

const PATH: &str = "/blueData/score/pianoNote";
const MAX_CHORD: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PianoAuditionPitch {
    pub octave: i64,
    pub scale_degree: i64,
    pub note_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PianoAuditionField {
    Number(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PianoAuditionNote {
    pub instrument: PianoAuditionField,
    pub pfields: Vec<PianoAuditionField>,
}

impl ProjectDocument {
    /// Prepare one atomic held batch for managed Project Audio. No score
    /// processors, transport timing or project mutations take part.
    pub fn prepare_piano_audition(
        &self,
        placement: &str,
        pitches: &[PianoAuditionPitch],
    ) -> Result<Vec<PianoAuditionNote>, CompileError> {
        if pitches.is_empty() || pitches.len() > MAX_CHORD {
            return Err(CompileError::new(
                PATH,
                "Piano Roll audition supports 1 to 64 notes.",
            ));
        }
        let project = self.compilable()?;
        let (_, path) = self
            .piano_roll_address(placement)
            .map_err(|e| CompileError::new(PATH, e.to_string()))?;
        if let [group, layer, ..] = path.as_slice()
            && let Some(Group::Tracks { layers, .. }) = project.score.groups.get(*group)
            && layers
                .get(*layer)
                .is_some_and(|track| track.instrument.is_some())
        {
            return Err(CompileError::new(
                PATH,
                "The Track instrument is unavailable in Project Audio.",
            ));
        }
        let (_, _, piano) = self
            .placed_piano_roll(placement)
            .map_err(|e| CompileError::new(PATH, e.to_string()))?;
        let degrees = piano.degree_count() as i64;
        // Bound work before retaining each member of a chord. Keep these
        // limits in step with the managed input wire format in blue-host.
        let mut remaining = 4 * 1024 * 1024_usize;
        pitches
            .iter()
            .map(|pitch| {
                let PianoAuditionPitch {
                    octave,
                    scale_degree,
                    note_index,
                } = *pitch;
                let index = octave
                    .checked_mul(degrees)
                    .and_then(|n| n.checked_add(scale_degree));
                if !(0..degrees).contains(&scale_degree)
                    || !(i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&octave)
                    || piano.uses_midi() && !index.is_some_and(|n| (0..128).contains(&n))
                {
                    return Err(CompileError::new(PATH, "Invalid Piano Roll pitch."));
                }
                let mut event =
                    match note_index {
                        Some(index) => piano.events.get(index).cloned().ok_or_else(|| {
                            CompileError::new(PATH, "The Piano Roll note changed.")
                        })?,
                        None => Event {
                            octave,
                            degree: scale_degree,
                            start: 0.,
                            duration: 1.,
                            template: None,
                            values: piano
                                .defs
                                .iter()
                                .enumerate()
                                .map(|(i, def)| (i, def.default_value))
                                .collect(),
                        },
                    };
                event.octave = octave;
                event.degree = scale_degree;
                event.start = 0.;
                event.duration = 1.;
                let line = piano
                    .lines_for(std::slice::from_ref(&event))
                    .next()
                    .expect("one audition event")?;
                remaining = remaining.checked_sub(line.len()).ok_or_else(|| {
                    CompileError::new(PATH, "Piano Roll audition exceeds the 4 MiB batch limit.")
                })?;
                let (instrument, fields) = audition_fields(&line)?;
                if fields.len() > 64 {
                    return Err(CompileError::new(
                        PATH,
                        "Piano Roll audition allows at most 64 p-fields.",
                    ));
                }
                let instrument = read_field(instrument)?;
                let available = project.assignment.iter().any(|assignment| {
                    assignment.enabled
                        && match &instrument {
                            PianoAuditionField::Number(id) => {
                                (1. ..f64::from(u32::MAX) + 1.).contains(id)
                                    && assignment.number() == Some(id.trunc() as u32)
                            }
                            PianoAuditionField::Text(name) => assignment.id == *name,
                        }
                });
                if !available {
                    return Err(CompileError::new(
                        PATH,
                        "The Piano Roll instrument is unavailable in Project Audio.",
                    ));
                }
                let pfields = fields
                    .into_iter()
                    .map(read_field)
                    .collect::<Result<_, _>>()?;
                Ok(PianoAuditionNote {
                    instrument,
                    pfields,
                })
            })
            .collect()
    }
}

fn read_field(value: String) -> Result<PianoAuditionField, CompileError> {
    if let Some(text) = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    {
        let text = text.replace("\\\"", "\"");
        if text.len() > 1024 || text.contains(['\0', '\r', '\n']) {
            return Err(CompileError::new(
                PATH,
                "Audition strings must be single-line and at most 1024 bytes.",
            ));
        }
        return Ok(PianoAuditionField::Text(text));
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(PianoAuditionField::Number)
        .ok_or_else(|| {
            CompileError::new(
                PATH,
                "Piano Roll audition requires numbers or quoted strings.",
            )
        })
}
