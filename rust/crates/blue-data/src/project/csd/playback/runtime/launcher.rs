//! Immutable schedule for one shared Score and Clips performer. Keys are
//! local to this exact document revision. Authored IDs never go on the wire.
use super::{
    CompileError, ProjectDocument, RenderCsdResult, ScheduledTempoPoint,
    scheduled::{MAX_DUE_EVENTS_PER_BLOCK, MAX_ENGINE_FRAME},
};
use crate::project::{ClipCheckDiagnostic, ClipCheckKind, ClipMode};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedClipScore {
    pub document: String,
    pub revision: u32,
    pub startup: RenderCsdResult,
    pub tempo: Vec<ScheduledTempoPoint>,
    pub tracks: Vec<u32>,
    pub clips: Vec<PreparedClip>,
    pub events: Vec<PreparedClipEvent>,
    pub score_track_keys: Vec<u32>,
    pub start_beat: f64,
    pub end_beat: f64,
    pub bounded: bool,
    pub tail_seconds: f64,
    pub grid: Vec<(f64, f64)>,
}

impl PreparedClipScore {
    /// Project the saved loop onto the playable bounds of this exact Score.
    pub fn saved_loop(
        &self,
        document: &ProjectDocument,
    ) -> Result<Option<(f64, f64)>, CompileError> {
        let error = |message| CompileError::new("/blueData/clips", message);
        if self.document != document.document_id() || self.revision != document.revision() {
            return Err(error(
                "The prepared Score belongs to another project revision.",
            ));
        }
        if !document.compilable()?.loop_rendering
            || self.events.is_empty()
            || self.end_beat <= self.start_beat
        {
            return Ok(None);
        }
        if !self.start_beat.is_finite() || !self.end_beat.is_finite() || self.start_beat < 0. {
            return Err(error("The saved Score loop has no valid playable range."));
        }
        Ok(Some((self.start_beat, self.end_beat)))
    }
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedClip {
    pub clip_id: String,
    #[serde(serialize_with = "super::scheduled::decimal_key")]
    pub instance_id: u64,
    pub track_key: u32,
    pub length_beats: f64,
    pub looping: bool,
    pub events: Vec<PreparedClipEvent>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedClipEvent {
    #[serde(serialize_with = "super::scheduled::decimal_key")]
    pub key: u64,
    pub source_order: u32,
    pub start_beat: f64,
    pub end_beat: f64,
    pub pfields: Vec<f64>,
}

// A powered Score-only pass has no launch inventory and all events
// belong to the Score. Preserve its validated timing and source order.
impl From<super::ScheduledScore> for PreparedClipScore {
    fn from(score: super::ScheduledScore) -> Self {
        PreparedClipScore {
            document: score.document,
            revision: score.revision,
            startup: score.startup,
            tempo: score.tempo,
            tracks: vec![],
            clips: vec![],
            score_track_keys: vec![0; score.events.len()],
            events: score
                .events
                .into_iter()
                .map(|event| PreparedClipEvent {
                    key: event.key,
                    source_order: event.source_order,
                    start_beat: event.start_beat,
                    end_beat: event.end_beat,
                    pfields: event.pfields,
                })
                .collect(),
            start_beat: score.start_beat,
            end_beat: score.end_beat,
            bounded: score.bounded,
            tail_seconds: score.tail_seconds,
            grid: vec![],
        }
    }
}

fn valid_frame(frame: f64) -> bool {
    (0.0..=MAX_ENGINE_FRAME).contains(&frame)
}

fn qualify_event_timing(
    events: &[PreparedClipEvent],
    frames_per_beat: f64,
    block_frames: f64,
    period: Option<f64>,
) -> Result<(), &'static str> {
    let length = period.map(|beats| beats * frames_per_beat);
    if length.is_some_and(|frames| !valid_frame(frames) || frames < block_frames) {
        return Err(
            "A looping clip needs at least one control period within the engine frame range.",
        );
    }
    let count = events.len();
    if events.iter().any(|event| {
        let start = event.start_beat * frames_per_beat;
        let end = event.end_beat * frames_per_beat;
        !valid_frame(start) || !valid_frame(end) || start >= end
    }) {
        return Err("Shared playback intervals exceed the engine frame range.");
    }
    // Two passes check an arbitrary control-period window across the loop seam.
    // A supported loop is at least one control period long.
    let onset = |index: usize| {
        events[index % count].start_beat * frames_per_beat
            + if index >= count {
                length.unwrap_or_default()
            } else {
                0.
            }
    };
    let attacks = if length.is_some() { 2 * count } else { count };
    if (MAX_DUE_EVENTS_PER_BLOCK..attacks)
        .any(|i| onset(i) - onset(i - MAX_DUE_EVENTS_PER_BLOCK) < block_frames)
    {
        return Err("Shared playback exceeds 64 starts per control period.");
    }
    Ok(())
}

impl ProjectDocument {
    /// Inspect only the requested Clips target without starting playback or executing scripts.
    /// A successful check does not guarantee that Csound or the complete shared graph will compile.
    pub fn check_clip_playback(
        &self,
        scene_id: &str,
        clip_id: Option<&str>,
    ) -> Result<Vec<ClipCheckDiagnostic>, CompileError> {
        let error = |message| CompileError::new("/blueData/clips", message);
        let data = self.compilable()?;
        let clips = data
            .clips
            .as_ref()
            .ok_or_else(|| error("The scene no longer exists."))?;
        let items = clips.check_items(scene_id, clip_id).map_err(error)?;
        if items.is_empty() {
            return Ok(vec![ClipCheckDiagnostic {
                clip_id: String::new(),
                kind: ClipCheckKind::EmptyScene,
                message: "This scene has no occupied clips.".into(),
            }]);
        }
        let graph = self.scheduled_graph()?;
        let sample_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<f64>()
            .map_err(|_| error("Invalid shared playback sample rate."))?;
        let block_frames = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .map(f64::from)
            .map_err(|_| error("Invalid shared playback control period."))?;
        let frames_per_beat = sample_rate * 60. / graph.tempo[0].bpm;
        if !frames_per_beat.is_finite() || frames_per_beat <= 0. {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        let mut budget = 8192_usize;
        let tracks: HashSet<_> = data
            .score
            .clip_track_labels()
            .map(|(group, track, _, _)| (group, track))
            .collect();
        let mut diagnostics = Vec::new();
        for (group, track, _, id, mode, sound) in items {
            let result = if !tracks.contains(&(group, track)) {
                Err((
                    ClipCheckKind::Track,
                    "The clip references an unavailable Track.".to_owned(),
                ))
            } else if let Some(object) = sound {
                data.score
                    .launch_events(object, graph.target, graph.required_fields)
                    .map_err(|e| (ClipCheckKind::Sound, e.message))
                    .and_then(|(length, events)| {
                        if !valid_frame(length * frames_per_beat) || length * frames_per_beat <= 0.
                        {
                            return Err((
                                ClipCheckKind::Sound,
                                "Clip duration exceeds the engine frame range.".to_owned(),
                            ));
                        }
                        qualify_event_timing(
                            &events,
                            frames_per_beat,
                            block_frames,
                            (mode == ClipMode::Loop).then_some(length),
                        )
                        .map_err(|message| (ClipCheckKind::Sound, message.to_owned()))?;
                        budget = budget.checked_sub(events.len()).ok_or_else(|| {
                            (
                                ClipCheckKind::Sound,
                                "Shared playback exceeds 8192 events.".to_owned(),
                            )
                        })?;
                        Ok(())
                    })
            } else {
                Err((
                    ClipCheckKind::AudioUnsupported,
                    "Audio clips are not supported by shared playback; media was not inspected."
                        .to_owned(),
                ))
            };
            if let Err((kind, message)) = result {
                diagnostics.push(ClipCheckDiagnostic {
                    clip_id: id.to_owned(),
                    kind,
                    message,
                });
            }
        }
        Ok(diagnostics)
    }

    /// Cheap admission hint. The worker validates every bin and the Score
    /// before publishing a shared performance.
    pub fn has_launch_items(&self) -> bool {
        self.current
            .as_ref()
            .and_then(|p| p.clips.as_ref())
            .is_some_and(|c| c.launch_items().next().is_some())
    }

    pub fn prepare_clip_score(&self) -> Result<PreparedClipScore, CompileError> {
        self.prepare_clip_score_with(false)
    }

    /// Prepare the launcher graph with an explicit metering request.
    pub fn prepare_clip_score_with(
        &self,
        metering: bool,
    ) -> Result<PreparedClipScore, CompileError> {
        let error = |reason| CompileError::new("/blueData/clips", reason);
        let data = self.compilable()?;
        let clips = data
            .clips
            .as_ref()
            .ok_or_else(|| error("Create a clip first."))?;
        let graph = self.scheduled_graph()?;
        // scheduled_graph validated this same realtime profile and fixed tempo.
        let sample_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<f64>()
            .map_err(|_| error("Invalid shared playback sample rate."))?;
        let block_frames = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .map(f64::from)
            .map_err(|_| error("Invalid shared playback control period."))?;
        let frames_per_beat = sample_rate * 60. / graph.tempo[0].bpm;
        if !frames_per_beat.is_finite()
            || frames_per_beat <= 0.
            || !valid_frame(graph.start_beat * frames_per_beat)
        {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        let mut keys = HashMap::new();
        let mut tracks = Vec::new();
        for (group, track, group_name, track_name) in data.score.clip_track_labels() {
            let key = u32::try_from(tracks.len() + 1).map_err(|_| error("Too many Tracks."))?;
            if keys
                .insert((group, track), (key, group_name, track_name))
                .is_some()
            {
                return Err(error("Clips require distinct Track addresses."));
            }
            tracks.push(key);
        }
        let mut budget = 8192_usize;
        let mut bins = Vec::new();
        for (group, track, scene, id, mode, sound) in clips.launch_items() {
            let &(track_key, group_name, track_name) =
                keys.get(&(group, track)).ok_or_else(|| {
                    CompileError::new(
                        "/blueData/clips",
                        format!(
                            "Unknown Track {group:?}/{track:?} for bin {id:?} in scene {scene:?}."
                        ),
                    )
                })?;
            let in_bin = |reason: &str| {
                CompileError::new(
                    "/blueData/clips",
                    format!(
                        "Track {group_name:?}/{track_name:?}, scene {scene:?}, bin {id:?}. {reason}"
                    ),
                )
            };
            let object =
                sound.ok_or_else(|| in_bin("Audio bins do not support shared synth playback."))?;
            let (length_beats, events) = data
                .score
                .launch_events(object, graph.target, graph.required_fields)
                .map_err(|err| in_bin(&err.message))?;
            let looping = mode == ClipMode::Loop;
            if !valid_frame(length_beats * frames_per_beat) || length_beats * frames_per_beat <= 0.
            {
                return Err(in_bin("Clip duration exceeds the engine frame range."));
            }
            qualify_event_timing(
                &events,
                frames_per_beat,
                block_frames,
                looping.then_some(length_beats),
            )
            .map_err(in_bin)?;
            budget = budget
                .checked_sub(events.len())
                .ok_or_else(|| in_bin("Shared playback exceeds 8192 events."))?;
            bins.push(PreparedClip {
                clip_id: id.to_owned(),
                instance_id: bins.len() as u64 + 1,
                track_key,
                length_beats,
                looping,
                events,
            });
        }
        if bins.is_empty() {
            return Err(error("Create a playable clip first."));
        }
        let attributed =
            data.score
                .launch_track_events(graph.target, graph.required_fields, budget)?;
        let runtime = data.to_runtime_score_csd_with(true, metering)?;
        if runtime.enabled_targets != [graph.target]
            || runtime.events.len() != attributed.len()
            || !attributed
                .iter()
                .zip(&runtime.events)
                .all(|((_, event), line)| {
                    line.strip_prefix('i').is_some_and(|line| {
                        let fields = line.split_ascii_whitespace();
                        fields.clone().count() == event.pfields.len()
                            && fields
                                .zip(&event.pfields)
                                .all(|(s, value)| s.parse::<f64>() == Ok(*value))
                    })
                })
        {
            return Err(error(
                "Shared playback could not identify every Score event by Track.",
            ));
        }
        let mut attributed = attributed;
        attributed.sort_by(|a, b| a.1.start_beat.total_cmp(&b.1.start_beat));
        let (score_track_keys, events): (Vec<_>, Vec<_>) = attributed.into_iter().unzip();
        let end_beat = if graph.bounded {
            data.render_end
        } else {
            events
                .iter()
                .map(|e| e.end_beat)
                .fold(graph.start_beat, f64::max)
        };
        if !valid_frame(end_beat * frames_per_beat) {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        qualify_event_timing(&events, frames_per_beat, block_frames, None).map_err(error)?;
        let grid = data
            .score
            .time_context()
            .meter_starts()
            .iter()
            .map(|(meter, start)| {
                (
                    *start,
                    f64::from(meter.numerator) * 4. / f64::from(meter.denominator),
                )
            })
            .collect();
        Ok(PreparedClipScore {
            document: self.document.clone(),
            revision: self.revision,
            startup: runtime.startup,
            tempo: graph.tempo,
            tracks,
            clips: bins,
            events,
            score_track_keys,
            start_beat: graph.start_beat,
            end_beat,
            bounded: graph.bounded,
            tail_seconds: 0.,
            grid,
        })
    }
}
