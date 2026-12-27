//! Prepared media for a qualified audio-only Track. The engine host owns authorization, immutable media
//! staging and native reader readiness before it publishes this plan.

use super::{
    super::{
        super::{audio_header, orchestra, track_clip_output},
        Profile,
    },
    CompileError, ProjectDocument, RenderCsdResult, ScheduledTempoPoint, scheduled,
};
pub use crate::project::score::PreparedTrackStretch;
use crate::project::{
    CompileHost, HostReply, HostRequest,
    audio_clip::{AudioClip, AudioClipSpeedMode, BoundedTrackAudio},
    blue_number,
    host::{AudioSource, Session},
    instrument::{Arrangement, GenericInstrument},
};
use crate::time::{TimeContext, TimeInput, TimePosition, TimeValue};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track/audioClip";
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
    pub events: Vec<PreparedTrackEvent>,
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
    /// Session-local identity for immutable original or derived audio.
    pub media_id: u64,
    pub stretch: Option<PreparedTrackStretch>,
    #[serde(skip)]
    pub authored_path: String,
    /// Host-resolved original path and metadata, used to verify fallback
    /// and capture the source before any derived audio is generated.
    pub path: String,
    pub channels: u32,
    pub sample_rate: u32,
    pub frames: u64,
    pub rendered_start: u64,
    pub rendered_end: u64,
    pub entry_frame: u64,
}

impl ProjectDocument {
    /// Resolve eligible Track assets and reader events for a fresh shared run.
    pub fn prepare_track_score(
        &self,
        host: &mut CompileHost<'_>,
    ) -> Result<PreparedTrackScore, CompileError> {
        self.prepare_track_score_with(host, false)
    }

    /// Resolve the shared Track run with an explicit metering request.
    pub fn prepare_track_score_with(
        &self,
        host: &mut CompileHost<'_>,
        metering: bool,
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
        let tracks = data
            .score
            .scheduled_tracks(&self.identities, data.mixer.enabled)?;
        if data.mixer.enabled {
            let track_ids: Vec<_> = tracks.iter().map(|track| track.id).collect();
            scheduled::bindings::qualify_dry_mixer_tracks(
                &data.mixer,
                &track_ids,
                outputs,
                &mut HashSet::new(),
            )?;
        }
        let global_score: Vec<_> = scheduled::orchestra::statements(&data.global_sco).collect();
        let tempo = scheduled::qualify_tempo(&global_score, data.score.timing.active_tempos())?;
        let window = RenderWindow::new(data.render_start, data.render_end)?;
        let block_size = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|value| *value > 0)
            .ok_or_else(|| {
                invalid("Prepared Track Score requires an integral output block size.")
            })?;
        let reference_level =
            if data.properties.use_zero_db {
                data.properties.zero_db.trim().parse::<f64>().map_err(|_| {
                    invalid("Prepared Track Score requires a finite full-scale value.")
                })?
            } else {
                32_768.
            };
        let mut clips = Vec::new();
        let mut next_source_order = 0u32;
        for (track_index, track) in tracks.iter().enumerate() {
            for &(key, clip) in &track.clips {
                let Some(span) = ClipSpan::in_window(
                    clip,
                    data.score.time_context(),
                    &window,
                    tempo[0].bpm,
                    output_rate,
                )?
                else {
                    continue;
                };
                let audio = clip
                    .bounded_source()
                    .filter(|audio| {
                        audio.source.offset >= 0.
                            && audio.fades.fade_in == 0.
                            && audio.fades.fade_out == 0.
                    })
                    .ok_or_else(|| {
                        invalid("Prepared Track Score does not admit audio processing or fades.")
                    })?;
                if audio.source_end.is_some() && !global_score.is_empty() {
                    return Err(invalid(
                        "Prepared Track excerpts require the project tempo map.",
                    ));
                }
                // Ordinary Track seek uses the Score time context. Global Score
                // tempo changes the scheduled clock but not that seek.
                if !global_score.is_empty() && tempo[0].bpm != 60. && window.start > span.start {
                    return Err(invalid(
                        "Prepared Track Score requires ordinary playback for a mid-clip entry with a non-60 Global Score tempo.",
                    ));
                }
                let file = clip.file();
                if !(0..=2).contains(&audio.source.channels) {
                    return Err(invalid(
                        "Prepared Track Score requires an authored channel count of zero, mono or stereo.",
                    ));
                }
                if file.trim().is_empty() || file.chars().any(char::is_control) {
                    return Err(invalid(
                        "Prepared Track Score requires a valid audio file reference.",
                    ));
                }
                if clip.speed_mode() != AudioClipSpeedMode::Original {
                    if clip.speed_mode() == AudioClipSpeedMode::Sync && window.start > span.start {
                        return Err(invalid(
                            "Pitch-preserving Sync requires ordinary playback for a mid-clip entry.",
                        ));
                    }
                    let onset =
                        (span.start.max(window.start) - window.start) * span.frames_per_beat;
                    // The worker and the ordinary reader must have the same
                    // control-block phase when they start rendering this excerpt.
                    if onset % f64::from(block_size) != 0. {
                        return Err(invalid(
                            "Prepared stretch requires a control-block-aligned start.",
                        ));
                    }
                }
                clips.push((track_index, key, next_source_order, clip, span, audio));
                next_source_order += 1;
            }
        }
        if clips.is_empty() {
            return Err(invalid(
                "Prepared Track Score requires a valid render window intersecting an audio clip.",
            ));
        }
        // Live objects can cause an ordinary on-load host request.
        data.score
            .on_load(data.live.sounds(), &mut Session::default(), true)?;
        let mut recordings = HashMap::new();
        let mut targets: Vec<(&str, u32, bool)> = Vec::new();
        let mut track_channels: Vec<Vec<u32>> = vec![Vec::new(); tracks.len()];
        let mut events: Vec<PreparedTrackEvent> = Vec::new();
        let mut unique_media = 0;
        let mut media_samples = MAX_SOURCE_SAMPLES;
        for (track_index, key, index, clip, span, audio) in clips {
            let track = &tracks[track_index];
            let file = clip.file();
            let media = match recordings.entry(file) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(resolve(host, file)?)
                }
            };
            if audio.source.channels != 0 && audio.source.channels != i64::from(media.channels) {
                return Err(invalid(
                    "Prepared Track Score requires stable mono or stereo metadata.",
                ));
            }
            let stretch = if let Some(end) = audio.source_end {
                if end > media.seconds {
                    return Err(invalid(
                        "Recording no longer contains the clip’s source passage.",
                    ));
                }
                if clip.speed_mode() == AudioClipSpeedMode::Original {
                    let rate = f64::from(media.sample_rate);
                    if audio.source.offset != (audio.source.offset * rate).round() / rate {
                        return Err(invalid(
                            "Prepared Track excerpts require a sample-aligned source start.",
                        ));
                    }
                    None
                } else {
                    Some(PreparedTrackStretch::new(
                        audio.source.offset..end,
                        clip.speed_mode(),
                        media,
                        (output_rate, block_size, reference_level),
                        (span.seconds, span.rendered_end),
                    )?)
                }
            } else {
                None
            };
            track_channels[track_index].push(media.channels);
            let target = (track.id, media.channels, audio.source_end.is_some());
            let target = match targets.iter().position(|candidate| *candidate == target) {
                Some(index) => index + 1,
                None => {
                    targets.push(target);
                    targets.len()
                }
            };
            let media_id = match events
                .iter()
                .find(|event| event.authored_path == file && event.stretch == stretch)
            {
                Some(event) => event.media_id,
                None => {
                    let frames = stretch.as_ref().map_or(media.frames, |recipe| {
                        let block = u64::from(recipe.output_ksmps);
                        recipe.output_frames.div_ceil(block) * block
                    });
                    media_samples = media_samples
                        .checked_sub(frames.saturating_mul(u64::from(media.channels)))
                        .ok_or_else(|| {
                            invalid("Prepared Track Score exceeds the native reader budget.")
                        })?;
                    unique_media += 1;
                    unique_media
                }
            };
            let sample_rate = stretch
                .as_ref()
                .map_or(media.sample_rate, |recipe| recipe.output_sample_rate);
            let offset = if stretch.is_some() {
                0.
            } else {
                audio.source.offset
            };
            qualify_cursor(span.rendered_end, offset, sample_rate, output_rate)?;
            let pfields = span.fields(target as u32, &audio, offset);
            events.push(PreparedTrackEvent {
                key,
                track_key: track.key,
                source_order: index,
                start_beat: span.start,
                end_beat: span.start + span.length,
                pfields,
                media_id,
                stretch,
                authored_path: file.into(),
                path: media.path.clone(),
                channels: media.channels,
                sample_rate: media.sample_rate,
                frames: media.frames,
                rendered_start: 0,
                rendered_end: span.rendered_end,
                entry_frame: 0,
            });
        }
        // XML order survives a drag past another clip. The engine needs
        // nondecreasing onsets and uses source_order to break ties.
        events.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        let end = window
            .end
            .unwrap_or_else(|| events.iter().map(|event| event.end_beat).fold(0., f64::max));
        let mut mono_tracks = HashSet::new();
        for (track_index, track) in tracks.iter().enumerate() {
            let channels = &track_channels[track_index];
            if channels.is_empty() {
                continue;
            }
            let mut mono = channels.iter().all(|&count| count == 1);
            if mono && data.mixer.enabled && data.mixer.panning && outputs == 2 {
                for &(_, clip) in &track.clips {
                    match recordings.get(clip.file()) {
                        Some(media) if media.channels != 1 => {
                            mono = false;
                            break;
                        }
                        Some(_) => {}
                        None => {
                            return Err(invalid(
                                "Prepared Track Score needs ordinary playback to classify a partial mono mixer route.",
                            ));
                        }
                    }
                }
            }
            if mono {
                mono_tracks.insert(track.id.to_owned());
            }
        }
        let mut startup = startup(
            data,
            header,
            outputs,
            &targets,
            &mono_tracks,
            metering,
            Arrangement::default(),
        )?;
        crate::project::EnginePlan::record_bounds(self, &mut startup);
        // Includes the complete generated graph with authored routes and
        // initial values. Media identity is established by the host lease.
        let startup_dependency_signature = startup.csd_text.clone();
        Ok(PreparedTrackScore {
            document: self.document.clone(),
            revision: self.revision,
            startup,
            startup_dependency_signature,
            start_beat: window.start,
            end_beat: end,
            bounded: window.end.is_some(),
            tail_seconds: 0.,
            tempo,
            events,
        })
    }
}

pub(super) fn resolve(host: &mut CompileHost<'_>, file: &str) -> Result<AudioSource, CompileError> {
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
        return Err(CompileError::new(
            PATH,
            "Expected resolved Track audio metadata.",
        ));
    };
    if !absolute_path(&path)
        || path.chars().any(char::is_control)
        || !matches!(channels, 1 | 2)
        || sample_rate == 0
        || frames == 0
        || frames > MAX_SOURCE_SAMPLES / u64::from(channels)
    {
        return Err(CompileError::new(
            PATH,
            "Prepared Track Score requires stable mono or stereo metadata and an absolute source within the native reader budget.",
        ));
    }
    let seconds = frames as f64 / f64::from(sample_rate);
    Ok(AudioSource {
        path,
        channels,
        sample_rate,
        frames,
        seconds,
    })
}

pub(super) fn qualify_cursor(
    rendered_end: u64,
    offset: f64,
    sample_rate: u32,
    output_rate: u32,
) -> Result<(), CompileError> {
    let native_frame_limit = f64::from(i32::MAX);
    let rate_ratio = f64::from(sample_rate) / f64::from(output_rate);
    let last_seek = offset + (rendered_end - 1) as f64 / f64::from(output_rate);
    let last_source_frame = (last_seek * f64::from(output_rate)) * rate_ratio;
    if !last_source_frame.is_finite()
        || last_source_frame >= native_frame_limit
        || !(0.5 / f64::from(1 << 28)..=native_frame_limit).contains(&rate_ratio)
    {
        return Err(CompileError::new(
            PATH,
            "Prepared Track Score seek exceeds the native source cursor range.",
        ));
    }
    Ok(())
}

fn absolute_path(path: &str) -> bool {
    // A media reply is a native identity and never a Csound string. Keep both
    // platform spellings intact when compiling through WASM.
    path.starts_with('/')
        || path.starts_with("\\\\")
        || matches!(path.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

pub(super) fn startup(
    data: &crate::project::BlueData,
    header: String,
    outputs: u32,
    targets: &[(&str, u32, bool)],
    mono_tracks: &HashSet<String>,
    metering: bool,
    mut arrangement: Arrangement,
) -> Result<RenderCsdResult, CompileError> {
    // Mixed Clips prequalify an authored instrument before appending readers.
    // The prepared Track Score and audio-only launcher start with none.
    let mut clip_targets: Vec<_> = arrangement.iter().map(|a| a.id.clone()).collect();
    let offset = clip_targets.len();
    let mut target_markers = Vec::new();
    for (index, &(track_id, channels, excerpt)) in targets.iter().enumerate() {
        let target = (offset + index + 1).to_string();
        let post = track_clip_output(Some(&data.mixer), track_id, channels, outputs);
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
        arrangement.append_private(
            target.clone(),
            GenericInstrument::audio("Prepared Track Audio", text),
            Some(track_id.into()),
            None,
        );
        clip_targets.push(target.clone());
        target_markers.push(target);
    }
    let target_markers = target_markers.join(" ");
    let clip_targets = clip_targets.join(" ");
    let mut instruments = orchestra::render(
        &arrangement,
        &data.mixer,
        Default::default(),
        orchestra::OutputLayout {
            count: outputs,
            mono_tracks,
            emit_metering: metering,
            switches: false,
            stub: false,
            definitions: "",
        },
        false,
        0.,
        true,
    )?;
    let mut result = RenderCsdResult::new(String::new());
    data.bind_playback(&mut result, &arrangement, &instruments, Profile::Playback)?;
    let mut helpers = vec![];
    let mut duration = -1.;
    instruments.finish_mixer(&mut helpers, &mut duration)?;
    result.meter_binding_map = instruments.meter_binding_map;
    result.csd_text = format!(
        "<CsoundSynthesizer>\n\n<CsInstruments>\n{header}\n;@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets {clip_targets}\n;@blue-score-shared-v1\n;@blue-shared-prepared-readers {target_markers}\n\n{}\n{}\n</CsInstruments>\n\n<CsScore>\n\nf 0 z\n{}\ne\n\n</CsScore>\n\n</CsoundSynthesizer>",
        instruments.prelude,
        instruments.body,
        helpers.join("\n"),
    );
    result.live_only_always_on_notes = helpers;
    Ok(result)
}

struct RenderWindow {
    start: f64,
    end: Option<f64>,
}

impl RenderWindow {
    fn new(start: f64, end: f64) -> Result<Self, CompileError> {
        let bounded = end >= 0. && (start != 0. || end != 0.);
        if !start.is_finite() || start < 0. || !end.is_finite() || bounded && end <= start {
            return Err(CompileError::new(
                PATH,
                "Prepared Track Score requires a valid render window.",
            ));
        }
        Ok(Self {
            start,
            end: bounded.then_some(end),
        })
    }
}

struct ClipSpan {
    start: f64,
    length: f64,
    seconds: f64,
    rendered_end: u64,
    frames_per_beat: f64,
}

impl ClipSpan {
    fn in_window(
        clip: &AudioClip,
        context: &TimeContext,
        window: &RenderWindow,
        bpm: f64,
        rate: u32,
    ) -> Result<Option<Self>, CompileError> {
        let invalid = |message| CompileError::new(PATH, message);
        let seconds_per_beat = 60. / bpm;
        let (authored_start, authored_duration) = clip.authored_placement();
        let (clip_start, clip_length, seconds) =
            if let Some(seconds) = clip.original_excerpt_seconds() {
                let start = context
                    .resolve(TimeInput::Position(TimePosition(authored_start)), None)
                    .map_err(invalid)?;
                // Original's seconds length and serialized p3 retain the
                // ordinary reader's independent rounding at frame edges.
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
            } else if clip.speed_mode() != AudioClipSpeedMode::Original {
                let (start, beats) = clip.bounds(context).map_err(invalid)?;
                // Derive the recording from duration alone. Subtracting
                // absolute positions made identical excerpts differ by an ulp.
                (start, beats, beats * seconds_per_beat)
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
        let end = window.end.unwrap_or(clip_end);
        if !clip_start.is_finite()
            || !clip_end.is_finite()
            || clip_start < 0.
            || clip_end <= clip_start
        {
            return Err(invalid(
                "Prepared Track Score requires a positive clip span.",
            ));
        }
        if clip_end <= window.start || clip_start >= end {
            return Ok(None);
        }
        let frames_per_beat = seconds_per_beat * f64::from(rate);
        let rendered_end = (seconds * f64::from(rate)).round();
        // The native reader rounds its offset and checks it against the
        // rounded media extent. Quantize both clip-relative boundaries
        // independently so a positive beat interval cannot skip playback.
        let entry = (window.start.max(clip_start) - clip_start) * frames_per_beat;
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
        Ok(Some(Self {
            start: clip_start,
            length: clip_length,
            seconds,
            rendered_end: rendered_end as u64,
            frames_per_beat,
        }))
    }

    fn fields(&self, target: u32, audio: &BoundedTrackAudio<'_>, offset: f64) -> Vec<f64> {
        vec![
            f64::from(target),
            self.start,
            self.length,
            0.,
            offset,
            0.,
            self.seconds,
            fade_shape(audio.fades.in_type),
            audio.fades.fade_in,
            fade_shape(audio.fades.out_type),
            audio.fades.fade_out,
            f64::from(u8::from(audio.source.looping)),
            0.,
            1.,
        ]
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
