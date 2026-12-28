//! Bounded scheduled Score preparation for a known, unscoped performance.
//! The portable compiler prepares the graph and full timeline. Only the host
//! can negotiate readiness, keep a publication identity and prove adoption.
pub(super) mod bindings;
pub(super) mod orchestra;

use super::RuntimeScoreProfile;

use crate::project::{
    AssignmentKey, CompileError, MAX_SCHEDULED_PFIELDS, PianoNoteKey, PianoNoteMove, PianoRollEdit,
    PlacementKey, ProjectDocument, ProjectOperation, RenderCsdResult,
    engine_plan::{EnginePlan, add_initializer, replace_initializers},
    instrument::{BSB, GENERIC},
};
use serde::{Serialize, Serializer};
use std::{collections::HashMap, sync::Arc};

const SCORE: &str = "/blueData/score";
const ORCHESTRA: &str = "/blueData/arrangement";
const TEMPO: &str = "/blueData/score/timeContext/tempoMap";
// The shared v1 scheduler admits at most this many starts within a rolling
// control-period window, regardless of the transport's block phase.
pub(super) const MAX_DUE_EVENTS_PER_BLOCK: usize = 64;
pub(super) const MAX_ENGINE_FRAME: f64 = (1_u64 << 52) as f64;
// Upper bound for the shared v1 Score-only request. The host also checks
// negotiated limits and its exact encoded size before dispatch.
const MAX_CANDIDATE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledScore {
    pub document: String,
    pub revision: u32,
    pub startup: RenderCsdResult,
    pub startup_dependency_signature: String,
    pub instrument_numbers: Vec<u32>,
    pub start_beat: f64,
    pub end_beat: f64,
    pub bounded: bool,
    pub tail_seconds: f64,
    pub tempo: Vec<ScheduledTempoPoint>,
    pub events: Vec<ScheduledScoreEvent>,
    /// The project this was prepared from.
    #[serde(skip)]
    pub(super) source: Arc<ProjectDocument>,
    /// Only an Orchestra note move can bind a pending body to this revision.
    #[serde(skip)]
    pub(super) moved_body: Option<Arc<super::live_orchestra::MovedBody>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ScheduledTempoPoint {
    pub beat: f64,
    pub bpm: f64,
    pub linear: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledScoreEvent {
    /// Document-local wire identity. In JSON keep the full precision of u64.
    #[serde(serialize_with = "decimal_key")]
    pub key: u64,
    pub source_order: u32,
    pub placement: PlacementKey,
    pub note: PianoNoteKey,
    pub start_beat: f64,
    pub end_beat: f64,
    pub pfields: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScheduledNoteMove {
    pub key: u64,
    pub old_start_beat: f64,
    pub new_start_beat: f64,
}

pub(super) struct ScheduledGraph {
    pub target: u32,
    pub required_fields: usize,
    pub start_beat: f64,
    pub bounded: bool,
    pub tempo: Vec<ScheduledTempoPoint>,
}

impl ProjectDocument {
    pub(super) fn scheduled_graph(&self) -> Result<ScheduledGraph, CompileError> {
        self.scheduled_graph_with(true, false)
    }

    fn scheduled_graph_with(
        &self,
        exact_seeds: bool,
        track: bool,
    ) -> Result<ScheduledGraph, CompileError> {
        let data = self.compilable()?;
        qualify_environment(data)?;
        let mut arrangement = std::borrow::Cow::Borrowed(&data.assignment);
        if track {
            data.prepare_track_instruments(&mut arrangement)?;
        }
        let mut enabled = arrangement.iter().filter(|assignment| assignment.enabled);
        let assignment = enabled
            .next()
            .filter(|_| enabled.next().is_none())
            .ok_or_else(|| {
                CompileError::new(
                    ORCHESTRA,
                    "Scheduled Score requires exactly one enabled numeric instrument.",
                )
            })?;
        let (target, body) = qualify_assignment(assignment)?;
        let (_, outputs) = super::audio_header(&data.properties, super::Profile::Realtime)?;
        if outputs > 256 {
            return Err(CompileError::new(
                ORCHESTRA,
                "Scheduled Score requires 1 to 256 outputs.",
            ));
        }
        let instrument_controls = bindings::qualify(data, assignment, outputs, exact_seeds)?;
        let required_fields =
            orchestra::qualify(&body, outputs, data.mixer.enabled, &instrument_controls)?;
        let (start_beat, bounded, tempo) = qualify_transport(data)?;
        Ok(ScheduledGraph {
            target,
            required_fields,
            start_beat,
            bounded,
            tempo,
        })
    }
}

pub(super) fn qualify_environment(data: &crate::project::BlueData) -> Result<(), CompileError> {
    if !data.automation_ids().is_empty() {
        return Err(CompileError::new(
            SCORE,
            "Scheduled Score does not admit project automation.",
        ));
    }
    if let Some(statement) = orchestra::statements(&data.global_orc).next() {
        return Err(orchestra::unsupported_global(statement));
    }
    if orchestra::statements(&data.tables).next().is_some() {
        return Err(CompileError::new(
            "/blueData/tableSet",
            "Scheduled Score does not admit authored startup tables.",
        ));
    }
    if !data.opcodes.render().trim().is_empty() {
        return Err(CompileError::new(
            ORCHESTRA,
            "Scheduled Score does not admit custom opcodes.",
        ));
    }
    Ok(())
}

pub(super) fn qualify_assignment(
    assignment: &crate::project::instrument::Assignment,
) -> Result<(u32, String), CompileError> {
    let voice = &assignment.instrument;
    let target = assignment
            .id
            .parse::<u32>()
            .ok()
            .filter(|&id| (1..32_768).contains(&id) && id.to_string() == assignment.id)
            .filter(|_| matches!(voice.kind, GENERIC | BSB) && voice.enabled())
            .ok_or_else(|| {
                CompileError::new(
                    ORCHESTRA,
                    "Scheduled Score requires a canonical numeric GenericInstrument or BlueSynthBuilder.",
                )
            })?;
    let expand = |text| assignment.expand_target(&voice.expand_controls(text, 0));
    if let Some(statement) = orchestra::statements(&expand(&voice.global_orc)).next() {
        return Err(orchestra::unsupported_global(statement));
    }
    if orchestra::statements(&expand(&voice.global_sco))
        .next()
        .is_some()
    {
        return Err(CompileError::new(
            ORCHESTRA,
            "Scheduled Score does not admit instrument Global Score events.",
        ));
    }
    if !voice.always_on.trim().is_empty() || !voice.opcodes.render().trim().is_empty() {
        return Err(CompileError::new(
            ORCHESTRA,
            "Scheduled Score does not admit autonomous instruments or custom opcodes.",
        ));
    }
    Ok((target, expand(&voice.text)))
}

pub(super) fn qualify_transport(
    data: &crate::project::BlueData,
) -> Result<(f64, bool, Vec<ScheduledTempoPoint>), CompileError> {
    let start_beat = data.render_start;
    let bounded = data.render_end >= 0. && (start_beat != 0. || data.render_end != 0.);
    if !start_beat.is_finite()
        || start_beat < 0.
        || !data.render_end.is_finite()
        || (bounded && data.render_end <= start_beat)
    {
        return Err(CompileError::new(
            SCORE,
            "Scheduled Score requires a finite valid render range.",
        ));
    }
    let global_score: Vec<_> = orchestra::statements(&data.global_sco).collect();
    let tempo = qualify_tempo(&global_score, data.score.timing.active_tempos())?;
    Ok((start_beat, bounded, tempo))
}

impl ProjectDocument {
    /// Instrument number supported by the current bounded MIDI input profile.
    /// Incoming notes supply exactly p4 (pitch) and p5 (amplitude).
    pub fn midi_input_target(&self) -> Result<u32, CompileError> {
        let graph = self.scheduled_graph()?;
        if graph.required_fields > 5 {
            return Err(CompileError::new(
                ORCHESTRA,
                "Managed MIDI input supplies p4 and p5; this instrument requires additional p-fields.",
            ));
        }
        Ok(graph.target)
    }

    /// The exact authored assignment behind the current managed-input profile.
    pub fn midi_input_assignment(&self) -> Result<(AssignmentKey, u32), CompileError> {
        let project = self.compilable()?;
        if project
            .score
            .track_instruments()
            .any(|(_, voice)| voice.enabled())
        {
            return Err(CompileError::new(
                "/blueData/score/trackLayerGroup",
                "Track instruments are unavailable in managed Project Audio.",
            ));
        }
        let target = self.midi_input_target()?;
        let (_, &key) = project
            .assignment
            .iter()
            .zip(self.identities.assignments())
            .find(|(assignment, _)| assignment.enabled && assignment.number() == Some(target))
            .ok_or_else(|| {
                CompileError::new(ORCHESTRA, "The managed input assignment is unavailable.")
            })?;
        Ok((
            AssignmentKey::new(&Arc::from(self.document.as_str()), key),
            target,
        ))
    }

    pub fn prepare_scheduled_score(&self) -> Result<ScheduledScore, CompileError> {
        self.prepare_scheduled_score_with(false)
    }

    /// Prepare the bounded timeline with an explicit metering request so a
    /// shared session can keep the ordinary taps and binding map.
    pub fn prepare_scheduled_score_with(
        &self,
        metering: bool,
    ) -> Result<ScheduledScore, CompileError> {
        self.scheduled_score(metering, true, RuntimeScoreProfile::QualifiedScheduled)
    }

    /// Prepare a note move for a running startup. Its performer already holds
    /// the live values, so a seed that text cannot reproduce exactly is fine.
    pub fn prepare_scheduled_note_move(
        &self,
        applied: &ScheduledScore,
        metering: bool,
    ) -> Result<ScheduledScore, CompileError> {
        self.scheduled_score(metering, false, RuntimeScoreProfile::QualifiedScheduled)?
            .retaining_startup(applied)
    }

    pub(super) fn scheduled_track_score(
        &self,
        metering: bool,
    ) -> Result<ScheduledScore, CompileError> {
        self.scheduled_score(metering, true, RuntimeScoreProfile::ScheduledTrack)
    }

    fn scheduled_score(
        &self,
        metering: bool,
        exact_seeds: bool,
        profile: RuntimeScoreProfile,
    ) -> Result<ScheduledScore, CompileError> {
        let data = self.compilable()?;
        let track = profile == RuntimeScoreProfile::ScheduledTrack;
        let ScheduledGraph {
            target,
            required_fields,
            start_beat,
            bounded,
            tempo,
        } = self.scheduled_graph_with(exact_seeds, track)?;
        let document = Arc::from(self.document.as_str());
        let events = data.score.scheduled_piano_events(
            &document,
            &self.identities,
            target,
            required_fields,
            track.then_some(
                start_beat..if bounded {
                    data.render_end
                } else {
                    f64::INFINITY
                },
            ),
        )?;
        let extent = events
            .iter()
            .map(|event| event.end_beat)
            .fold(start_beat, f64::max);
        let end_beat = if bounded { data.render_end } else { extent };
        if end_beat <= start_beat
            || !events
                .iter()
                .any(|event| (start_beat..end_beat).contains(&event.start_beat))
        {
            return Err(CompileError::new(
                SCORE,
                "Scheduled Score has no attacks within the selected range.",
            ));
        }
        // audio_header already validated the realtime profile. Parse its
        // sample rate and block size with the same rules for the engine budget.
        let sample_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<f64>()
            .map_err(|_| CompileError::new(SCORE, "Invalid scheduled Score sample rate."))?;
        let block_frames = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .map_err(|_| CompileError::new(SCORE, "Invalid scheduled Score control period."))?;
        qualify_event_timing(&events, end_beat, tempo[0].bpm, sample_rate, block_frames)?;
        if 512
            + 17 * tempo.len()
            + events
                .iter()
                .map(|event| 40 + 8 * event.pfields.len())
                .sum::<usize>()
            > MAX_CANDIDATE_BYTES
        {
            return Err(CompileError::new(
                SCORE,
                "Scheduled Score exceeds the candidate byte limit.",
            ));
        }
        let prepared = data.runtime_score_csd(profile, metering, None)?;
        let attributed = events.iter().zip(&prepared.events).all(|(event, score)| {
            score.strip_prefix('i').is_some_and(|line| {
                let fields = line.split_ascii_whitespace();
                fields.clone().count() == event.pfields.len()
                    && fields
                        .zip(&event.pfields)
                        .all(|(text, value)| text.parse::<f64>() == Ok(*value))
            })
        });
        if !attributed
            || events.len() != prepared.events.len()
            || prepared.enabled_targets != [target]
        {
            return Err(CompileError::new(
                SCORE,
                "Scheduled Score could not map each generated event to its unique PianoRoll note.",
            ));
        }
        let mut startup = prepared.startup;
        EnginePlan::record_bounds(self, &mut startup);
        Ok(ScheduledScore {
            document: self.document.clone(),
            revision: self.revision,
            startup,
            startup_dependency_signature: prepared.startup_dependency_signature,
            instrument_numbers: prepared.enabled_targets,
            start_beat,
            end_beat,
            bounded,
            tail_seconds: 0.,
            tempo,
            events,
            source: Arc::new(self.clone()),
            moved_body: None,
        })
    }
}

impl ScheduledScore {
    /// A candidate that differs from the applied startup only in values the
    /// live writer owns (manual seeds and gate initials) takes that startup.
    /// Any other difference is refused.
    pub fn retaining_startup(mut self, applied: &Self) -> Result<Self, CompileError> {
        let changed = || {
            CompileError::new(
                SCORE,
                "Scheduled Score startup, dependencies or selected range have changed.",
            )
        };
        let (next, sounding) = (&self.startup, &applied.startup);
        let mut replacements = HashMap::new();
        if next.parameters.len() != sounding.parameters.len() {
            return Err(changed());
        }
        for (new, old) in next.parameters.iter().zip(&sounding.parameters) {
            let mut expected = new.clone();
            expected.value = old.value;
            // A disabled curve is authored material the startup never reads.
            if !new.automation_enabled && !old.automation_enabled {
                expected.points.clone_from(&old.points);
            }
            if expected != *old {
                return Err(changed());
            }
            let symbol = &new.compilation_var_name;
            add_initializer(&mut replacements, symbol, new.value, old.value);
        }
        let mut gates = next.mixer_gate_bindings.clone();
        if let (Some(gates), Some(old)) = (&mut gates, &sounding.mixer_gate_bindings) {
            for (gate, old) in gates.gates.iter_mut().zip(&old.gates) {
                let (before, after) = (gate.initial.into(), old.initial.into());
                for symbol in &gate.bank_symbols {
                    add_initializer(&mut replacements, symbol, before, after);
                }
                let state = format!("kMixGateState_{}", gate.ordinal);
                add_initializer(&mut replacements, &state, before, after);
                gate.initial = old.initial;
            }
        }
        let routes =
            serde_json::to_value((&gates, &next.panner_bindings)).map_err(|_| changed())?;
        let applied_routes =
            serde_json::to_value((&sounding.mixer_gate_bindings, &sounding.panner_bindings))
                .map_err(|_| changed())?;
        if routes != applied_routes {
            return Err(changed());
        }
        let text = if replacements.is_empty() {
            next.csd_text.clone()
        } else {
            replace_initializers(&next.csd_text, replacements).map_err(|_| changed())?
        };
        if text != sounding.csd_text {
            return Err(changed());
        }
        self.startup = sounding.clone();
        self.startup_dependency_signature = applied.startup_dependency_signature.clone();
        Ok(self)
    }

    /// The sounding project with `newer`'s note positions. Other edits that
    /// wait for the next Play are left out, so a note move made after them
    /// can still be prepared against this performance.
    pub fn with_note_moves(&self, newer: &ProjectDocument) -> Option<ProjectDocument> {
        let mut document = (*self.source).clone();
        for roll in newer.piano_roll_targets() {
            let notes = newer.piano_roll(&roll.id).ok()?.notes;
            let sounding = document.piano_roll(&roll.id).ok()?.notes;
            if notes.len() != sounding.len() {
                return None;
            }
            let moved: Vec<_> = notes
                .iter()
                .zip(&sounding)
                .enumerate()
                .filter(|(_, (new, old))| new != old)
                .map(|(index, (new, _))| PianoNoteMove {
                    index,
                    start: new.start,
                    octave: new.octave,
                    scale_degree: new.scale_degree,
                })
                .collect();
            if moved.is_empty() {
                continue;
            }
            let patch =
                document.piano_roll_patch(roll.id, PianoRollEdit::MoveNotes { notes: moved });
            document.submit(ProjectOperation::PianoRoll(patch)).ok()??;
        }
        document.set_revision(newer.revision);
        Some(document)
    }

    /// Check structural compatibility against the last applied schedule.
    /// The caller must require typed move metadata and verify both onsets
    /// against the sounding transport before and after publication.
    pub fn note_move_from(&self, applied: &Self) -> Result<ScheduledNoteMove, CompileError> {
        let invalid = |reason| CompileError::new(SCORE, reason);
        if self.document != applied.document || self.revision <= applied.revision {
            return Err(invalid(
                "Scheduled Score revision must advance in the same document.",
            ));
        }
        if self.startup.csd_text != applied.startup.csd_text
            || self.startup_dependency_signature != applied.startup_dependency_signature
            || self.instrument_numbers != applied.instrument_numbers
            || self.tempo != applied.tempo
            || self.tail_seconds != applied.tail_seconds
            || self.bounded != applied.bounded
            || self.start_beat != applied.start_beat
            || (self.bounded && self.end_beat != applied.end_beat)
        {
            return Err(invalid(
                "Scheduled Score startup, dependencies or selected range have changed.",
            ));
        }
        if !ordered_schedule(self) || !ordered_schedule(applied) {
            return Err(invalid(
                "Scheduled Score event order or timing fields are invalid.",
            ));
        }
        let mut previous: HashMap<_, _> = applied
            .events
            .iter()
            .map(|event| (event.key, event))
            .collect();
        if previous.len() != applied.events.len() || previous.len() != self.events.len() {
            return Err(invalid(
                "Scheduled Score occurrence identities have changed.",
            ));
        }
        let mut changed = None;
        for event in &self.events {
            let original = previous
                .remove(&event.key)
                .filter(|old| old.placement == event.placement && old.note == event.note)
                .ok_or_else(|| invalid("Scheduled Score occurrence identities have changed."))?;
            if original.pfields == event.pfields {
                continue;
            }
            if changed.is_some()
                || original.pfields.len() != event.pfields.len()
                || original.pfields.first() != event.pfields.first()
                || original.pfields.get(2) != event.pfields.get(2)
            {
                return Err(invalid(
                    "Scheduled Score admits one note move with unchanged target, duration and field layout.",
                ));
            }
            if !(applied.start_beat..applied.end_beat).contains(&original.start_beat)
                || !(self.start_beat..self.end_beat).contains(&event.start_beat)
            {
                return Err(invalid(
                    "Both the original and moved attack must be inside the selected range.",
                ));
            }
            changed = Some(ScheduledNoteMove {
                key: event.key,
                old_start_beat: original.start_beat,
                new_start_beat: event.start_beat,
            });
        }
        let changed =
            changed.ok_or_else(|| invalid("Scheduled Score contains no changed note."))?;
        let unchanged_keys = |score: &Self| {
            score
                .events
                .iter()
                .filter(|event| event.key != changed.key)
                .map(|event| event.key)
                .collect::<Vec<_>>()
        };
        if unchanged_keys(self) != unchanged_keys(applied) {
            return Err(invalid(
                "Scheduled Score changed the order of unchanged occurrences.",
            ));
        }
        Ok(changed)
    }
}

fn ordered_schedule(score: &ScheduledScore) -> bool {
    let [target] = score.instrument_numbers.as_slice() else {
        return false;
    };
    score
        .events
        .windows(2)
        .all(|pair| pair[0].start_beat <= pair[1].start_beat)
        && score.events.iter().enumerate().all(|(ordinal, event)| {
            let [instrument, onset, duration, rest @ ..] = event.pfields.as_slice() else {
                return false;
            };
            event.pfields.len() <= MAX_SCHEDULED_PFIELDS
                && event.key != 0
                && event.source_order as usize == ordinal
                && *instrument == f64::from(*target)
                && event.start_beat.is_finite()
                && event.start_beat >= 0.
                && event.start_beat == *onset
                && *duration > 0.
                && event.end_beat.is_finite()
                && event.end_beat == onset + duration
                && rest.iter().all(|field| field.is_finite())
        })
}

pub(super) fn qualify_tempo(
    global: &[&str],
    project: &[crate::time::TempoPoint],
) -> Result<Vec<ScheduledTempoPoint>, CompileError> {
    let invalid = |reason| CompileError::new(TEMPO, reason);
    if let [statement] = global {
        let fields: Vec<_> = statement.split_ascii_whitespace().collect();
        if let ["t", zero, bpm] = fields.as_slice()
            && zero.parse::<f64>() == Ok(0.)
            && let Ok(bpm) = bpm.parse::<f64>()
            && bpm.is_finite()
            && bpm > 0.
            && (60. / bpm).is_finite()
            && project.is_empty()
        {
            return Ok(vec![ScheduledTempoPoint {
                beat: 0.,
                bpm,
                linear: false,
            }]);
        }
    }
    if !global.is_empty() {
        return Err(invalid(
            "Scheduled Score accepts only an isolated fixed Global Score tempo without a competing map or events.",
        ));
    }
    if project.is_empty() {
        return Ok(vec![ScheduledTempoPoint {
            beat: 0.,
            bpm: 60.,
            linear: false,
        }]);
    }
    let [point] = project else {
        return Err(invalid(
            "Scheduled Score requires a single fixed tempo. Tempo steps and ramps need ordinary playback.",
        ));
    };
    if point.beat != 0.
        || !point.bpm.is_finite()
        || point.bpm <= 0.
        || !(60. / point.bpm).is_finite()
    {
        return Err(invalid(
            "Scheduled Score requires a finite positive tempo starting at zero.",
        ));
    }
    Ok(vec![ScheduledTempoPoint {
        beat: 0.,
        bpm: point.bpm,
        linear: false,
    }])
}

fn qualify_event_timing(
    events: &[ScheduledScoreEvent],
    end_beat: f64,
    bpm: f64,
    sample_rate: f64,
    block_frames: u32,
) -> Result<(), CompileError> {
    let frames_per_beat = (60. / bpm) * sample_rate;
    let frame = |beat| beat * frames_per_beat;
    let valid = |value| (0.0..=MAX_ENGINE_FRAME).contains(&value);
    if !valid(frame(end_beat))
        || events.iter().any(|event| {
            let start = frame(event.start_beat);
            let end = frame(event.end_beat);
            !valid(start) || !valid(end) || start >= end
        })
    {
        return Err(CompileError::new(
            SCORE,
            "Scheduled Score intervals exceed the engine frame range.",
        ));
    }
    if events.windows(MAX_DUE_EVENTS_PER_BLOCK + 1).any(|window| {
        let beats = window[MAX_DUE_EVENTS_PER_BLOCK].start_beat - window[0].start_beat;
        frame(beats) < f64::from(block_frames)
    }) {
        return Err(CompileError::new(
            SCORE,
            "Scheduled Score exceeds 64 starts per control period.",
        ));
    }
    Ok(())
}

pub(super) fn decimal_key<S: Serializer>(key: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(key)
}
