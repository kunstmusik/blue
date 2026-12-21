//! One fixed Track reader. The engine host owns authorization, immutable media
//! staging and native reader readiness before it publishes this plan.

use super::{
    super::{
        super::{audio_header, orchestra, track_clip_output},
        Profile,
    },
    CompileError, ProjectDocument, RenderCsdResult, ScheduledTempoPoint, scheduled,
};
use crate::project::{
    CompileHost, HostReply, HostRequest,
    audio_clip::{AudioClipSpeedMode, BoundedTrackAudio},
    blue_number,
    host::Session,
    instrument::{Arrangement, GenericInstrument},
    score::ScheduledTrack,
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::Serialize;
use std::collections::HashSet;

const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track/audioClip";
const TARGET: u32 = 1;
const MAX_RENDERED_FRAME: f64 = (1_u64 << 52) as f64;
const MAX_SOURCE_SAMPLES: u64 = (256 * 1024 * 1024) / 8;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedTrackScore {
    pub document: String,
    pub revision: u32,
    pub startup: RenderCsdResult,
    pub startup_dependency_signature: String,
    pub start_beat: f64,
    pub end_beat: f64,
    pub bounded: bool,
    pub tail_seconds: f64,
    pub tempo: Vec<ScheduledTempoPoint>,
    pub event: PreparedTrackEvent,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedTrackEvent {
    #[serde(serialize_with = "super::scheduled::decimal_key")]
    pub key: u64,
    pub track_key: u32,
    pub source_order: u32,
    pub start_beat: f64,
    pub end_beat: f64,
    /// Fourteen fixed fields of the shared reader event. The engine host
    /// supplies p4 and inserts its private path bytes before p13 and p14.
    pub pfields: Vec<f64>,
    /// Host-resolved native path, used to stage media outside the CSD.
    pub path: String,
    pub channels: u32,
    pub sample_rate: u32,
    pub frames: u64,
    pub rendered_start: u64,
    pub rendered_end: u64,
    pub entry_frame: u64,
}

impl ProjectDocument {
    /// Resolve one eligible Track asset through the caller's explicit host, and
    /// prepare an immutable startup and reader event for a fresh shared run.
    pub fn prepare_track_score(
        &self,
        host: &mut CompileHost<'_>,
    ) -> Result<PreparedTrackScore, CompileError> {
        let data = self.compilable()?;
        let invalid = |message| CompileError::new(PATH, message);
        if data.assignment.iter().any(|assignment| assignment.enabled)
            || scheduled::orchestra::statements(&data.global_orc)
                .next()
                .is_some()
            || scheduled::orchestra::statements(&data.tables)
                .next()
                .is_some()
            || !data.opcodes.render().trim().is_empty()
        {
            return Err(invalid(
                "Prepared Track Score does not admit authored orchestra, tables or opcodes.",
            ));
        }
        let (header, outputs) = audio_header(&data.properties, Profile::Realtime)?;
        if !matches!(outputs, 1 | 2) {
            return Err(invalid(
                "Prepared Track Score requires mono or stereo output.",
            ));
        }
        let output_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|rate| *rate > 0)
            .ok_or_else(|| {
                invalid("Prepared Track Score requires an integral output sample rate.")
            })?;
        let track = data
            .score
            .scheduled_track(&self.identities, data.mixer.enabled)?;
        if data.mixer.enabled {
            scheduled::bindings::qualify_dry_mixer(
                &data.mixer,
                data.mixer.source_slot(track.id),
                outputs,
                &mut HashSet::new(),
            )?;
        }
        let global_score: Vec<_> = scheduled::orchestra::statements(&data.global_sco).collect();
        let tempo = scheduled::qualify_tempo(&global_score, data.score.timing.active_tempos())?;
        let bounded_source = track
            .clip
            .bounded_source()
            .filter(|audio| {
                track.clip.speed_mode() == AudioClipSpeedMode::Original
                    && audio.source.offset >= 0.
                    && audio.fades.fade_in == 0.
                    && audio.fades.fade_out == 0.
            })
            .ok_or_else(|| {
                invalid("Prepared Track Score does not admit audio processing, fades or synchronized excerpts.")
            })?;
        let source_end = bounded_source.source_end;
        let source = &bounded_source.source;
        // The ordinary excerpt clock is the Score tempo map. A Global Score
        // tempo statement is only supported by the legacy streaming path.
        if source_end.is_some() && !global_score.is_empty() {
            return Err(invalid(
                "Prepared Track excerpts require the project tempo map.",
            ));
        }
        let window = Window::qualify(
            &track,
            data.score.time_context(),
            data.render_start,
            data.render_end,
            tempo[0].bpm,
            output_rate,
        )?;
        // Ordinary Track seek uses the Score time context. An authored
        // Global Score tempo changes the scheduled clock but not that seek.
        if !global_score.is_empty() && tempo[0].bpm != 60. && window.start > window.clip_start {
            return Err(invalid(
                "Prepared Track Score requires ordinary playback for a mid-clip entry with a non-60 Global Score tempo.",
            ));
        }
        if !(0..=2).contains(&source.channels) {
            return Err(invalid(
                "Prepared Track Score requires an authored channel count of zero, mono or stereo.",
            ));
        }
        let file = track.clip.file();
        if file.trim().is_empty() || file.chars().any(char::is_control) {
            return Err(invalid(
                "Prepared Track Score requires a valid audio file reference.",
            ));
        }
        // Inspect the ordinary on-load dependencies without a callback.
        // Live objects can require a script even for an audio-only Score.
        data.score
            .on_load(data.live.sounds(), &mut Session::default())?;
        let reply = host(HostRequest::Audio { path: file.into() }).map_err(|error| {
            CompileError::new(PATH, format!("Cannot prepare audio {file:?}: {error}"))
        })?;
        let HostReply::Audio {
            path,
            channels,
            sample_rate,
            frames,
        } = reply
        else {
            return Err(invalid("Expected resolved Track audio metadata."));
        };
        if !absolute_path(&path)
            || path.chars().any(char::is_control)
            || !matches!(channels, 1 | 2)
            || sample_rate == 0
            || frames == 0
            || frames > MAX_SOURCE_SAMPLES / u64::from(channels)
            || (source.channels != 0 && source.channels != i64::from(channels))
        {
            return Err(invalid(
                "Prepared Track Score requires stable mono or stereo metadata and an absolute source within the native reader budget.",
            ));
        }
        if let Some(source_end) = source_end {
            let rate = f64::from(sample_rate);
            if source_end > frames as f64 / rate {
                return Err(invalid(
                    "Recording no longer contains the clip’s source passage.",
                ));
            }
            // Electron rounds the raw excerpt start to a source frame.
            // Ordinary Rust uses the authored seconds with diskin2. Use a
            // prepared reader only where these two starts agree.
            if source.offset != (source.offset * rate).round() / rate {
                return Err(invalid(
                    "Prepared Track excerpts require a sample-aligned source start.",
                ));
            }
        }
        let native_frame_limit = f64::from(i32::MAX);
        let rate_ratio = f64::from(sample_rate) / f64::from(output_rate);
        let last_seek = source.offset + (window.rendered_end - 1) as f64 / f64::from(output_rate);
        let last_source_frame = (last_seek * f64::from(output_rate)) * rate_ratio;
        if !last_source_frame.is_finite()
            || last_source_frame >= native_frame_limit
            || !(0.5 / f64::from(1 << 28)..=native_frame_limit).contains(&rate_ratio)
        {
            return Err(invalid(
                "Prepared Track Score seek exceeds the native source cursor range.",
            ));
        }
        let startup = startup(
            data,
            &track,
            header,
            outputs,
            channels,
            source_end.is_some(),
        )?;
        let event = window.event(&track, bounded_source, path, channels, sample_rate, frames);
        // Includes the complete generated graph with authored routes and
        // initial values. Media identity is established by the host lease.
        let startup_dependency_signature = startup.csd_text.clone();
        Ok(PreparedTrackScore {
            document: self.document.clone(),
            revision: self.revision,
            startup,
            startup_dependency_signature,
            start_beat: window.start,
            end_beat: window.end,
            bounded: window.bounded,
            tail_seconds: 0.,
            tempo,
            event,
        })
    }
}

fn absolute_path(path: &str) -> bool {
    // A media reply is a native identity and never a Csound string. Keep both
    // platform spellings intact when compiling through WASM.
    path.starts_with('/')
        || path.starts_with("\\\\")
        || matches!(path.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

fn startup(
    data: &crate::project::BlueData,
    track: &ScheduledTrack<'_>,
    header: String,
    outputs: u32,
    channels: u32,
    excerpt: bool,
) -> Result<RenderCsdResult, CompileError> {
    let post = track_clip_output(Some(&data.mixer), track.id, channels, outputs);
    // Cut at the same exclusive frame as the native reader binding, even
    // when Csound rounds p3 to a later control boundary. Counting rounded
    // frames also avoids accumulation error from a ramp in seconds. p6
    // includes the native scheduler's offset at a mid-clip entry.
    let gate = if excerpt {
        "iClipFrames = round(p7 * sr) - round(p6 * sr)\naClipFrame line 0, 1, sr\naClipGate cmp round(aClipFrame), \"<\", iClipFrames\naChannel1 *= aClipGate\naChannel2 *= aClipGate\n"
    } else {
        ""
    };
    let text = format!(
        "iSeek = p5 + p6\niWrap = p12\niChannels blueSharedReaderInfo iSeek, iWrap\nif iChannels == {channels} then\naChannel1, aChannel2 blueSharedReader iSeek, iWrap\n{gate}{post}\nendif\n"
    );
    let mut arrangement = Arrangement::default();
    arrangement.append_private(
        TARGET.to_string(),
        GenericInstrument::audio("Prepared Track Audio", text),
        Some(track.id.into()),
    );
    let mono_tracks = if channels == 1 {
        HashSet::from([track.id.to_owned()])
    } else {
        HashSet::new()
    };
    let mut instruments = orchestra::render(
        &arrangement,
        &data.mixer,
        Default::default(),
        orchestra::OutputLayout {
            count: outputs,
            mono_tracks: &mono_tracks,
            emit_metering: false,
        },
        false,
        0.,
        true,
    )?;
    let mut result = RenderCsdResult::new(String::new());
    data.bind_playback(
        &mut result,
        &arrangement,
        &instruments.gates,
        Profile::Playback,
    )?;
    let mut helpers = vec![];
    let mut duration = -1.;
    instruments.finish_mixer(&mut helpers, &mut duration)?;
    result.csd_text = format!(
        "<CsoundSynthesizer>\n\n<CsInstruments>\n{header}\n;@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets {TARGET}\n;@blue-score-shared-v1\n;@blue-shared-prepared-readers {TARGET}\n\n{}\n{}\n</CsInstruments>\n\n<CsScore>\n\nf 0 z\n{}\ne\n\n</CsScore>\n\n</CsoundSynthesizer>",
        instruments.prelude,
        instruments.body,
        helpers.join("\n"),
    );
    result.live_only_always_on_notes = helpers;
    Ok(result)
}

struct Window {
    start: f64,
    end: f64,
    bounded: bool,
    clip_start: f64,
    clip_length: f64,
    seconds: f64,
    rendered_end: u64,
}

impl Window {
    fn qualify(
        track: &ScheduledTrack<'_>,
        context: &TimeContext,
        start: f64,
        render_end: f64,
        bpm: f64,
        rate: u32,
    ) -> Result<Self, CompileError> {
        let invalid = |message| CompileError::new(PATH, message);
        let seconds_per_beat = 60. / bpm;
        let (authored_start, authored_duration) = track.clip.authored_placement();
        let (clip_start, clip_length, seconds) =
            if let Some(seconds) = track.clip.original_excerpt_seconds() {
                let start = context
                    .resolve(TimeInput::Position(TimePosition(authored_start)), None)
                    .map_err(invalid)?;
                // Electron computes the reader duration in seconds from the
                // unformatted beat span, but publishes the note's rounded p3.
                // At half-frame boundaries the seconds round trip is audible.
                let beats = seconds / seconds_per_beat;
                let observed_beats = (start.beats + beats) - start.beats;
                let invalid_duration =
                    || invalid("Prepared Track Score requires a finite clip duration.");
                if !observed_beats.is_finite() {
                    return Err(invalid_duration());
                }
                let note_length = blue_number(observed_beats)
                    .parse::<f64>()
                    .map_err(|_| invalid_duration())?;
                (start.beats, note_length, beats * seconds_per_beat)
            } else if let (TimeValue::Beats(start), TimeValue::Beats(length)) =
                (authored_start, authored_duration)
            {
                (start, length, length * seconds_per_beat)
            } else {
                return Err(invalid(
                    "Prepared Track Score requires a beat-authored legacy clip.",
                ));
            };
        let clip_end = clip_start + clip_length;
        let bounded = render_end >= 0. && (start != 0. || render_end != 0.);
        let end = if bounded { render_end } else { clip_end };
        if !start.is_finite()
            || start < 0.
            || !render_end.is_finite()
            || !clip_start.is_finite()
            || clip_start < 0.
            || !clip_end.is_finite()
            || clip_end <= clip_start
            || end <= start
            || clip_end <= start
            || clip_start >= end
        {
            return Err(invalid(
                "Prepared Track Score requires a valid render window intersecting the audio clip.",
            ));
        }
        let frames_per_beat = seconds_per_beat * f64::from(rate);
        let rendered_end = (seconds * f64::from(rate)).round();
        // The native reader rounds its offset and checks it against the
        // rounded media extent. Quantize both clip-relative boundaries
        // independently so a positive beat interval cannot skip playback.
        let entry = (start.max(clip_start) - clip_start) * frames_per_beat;
        let audible_end = ((end.min(clip_end) - clip_start) * frames_per_beat)
            .round()
            .min(rendered_end);
        let last_frame = clip_end.max(end) * frames_per_beat;
        if !(1. ..MAX_RENDERED_FRAME).contains(&rendered_end)
            || entry.round() >= audible_end
            || !last_frame.is_finite()
            || last_frame >= MAX_RENDERED_FRAME
        {
            return Err(invalid(
                "Prepared Track Score exceeds the exact output frame range or has no audible frames.",
            ));
        }
        if entry != entry.round() {
            return Err(invalid(
                "Prepared Track Score requires a sample-aligned mid-clip entry.",
            ));
        }
        Ok(Self {
            start,
            end,
            bounded,
            clip_start,
            clip_length,
            seconds,
            rendered_end: rendered_end as u64,
        })
    }

    fn event(
        &self,
        track: &ScheduledTrack<'_>,
        audio: BoundedTrackAudio<'_>,
        path: String,
        channels: u32,
        sample_rate: u32,
        frames: u64,
    ) -> PreparedTrackEvent {
        PreparedTrackEvent {
            key: track.clip_key,
            track_key: track.key,
            source_order: 0,
            start_beat: self.clip_start,
            end_beat: self.clip_start + self.clip_length,
            pfields: vec![
                f64::from(TARGET),
                self.clip_start,
                self.clip_length,
                0.,
                audio.source.offset,
                0.,
                self.seconds,
                fade_shape(audio.fades.in_type),
                audio.fades.fade_in,
                fade_shape(audio.fades.out_type),
                audio.fades.fade_out,
                f64::from(u8::from(audio.source.looping)),
                0.,
                1.,
            ],
            path,
            channels,
            sample_rate,
            frames,
            rendered_start: 0,
            rendered_end: self.rendered_end,
            entry_frame: 0,
        }
    }
}

// Csound blue_fade curve IDs used by the shared reader event.
fn fade_shape(shape: &str) -> f64 {
    match shape {
        "Constant Power" => 1.,
        "S-Curve" => 2.,
        "Fast" => 3.,
        "Slow" => 4.,
        _ => 0.,
    }
}
