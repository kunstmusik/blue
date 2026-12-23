//! Immutable schedule for one shared Score and Clips performer. Keys are
//! local to this exact document revision. Authored IDs never go on the wire.
use super::{
    BlueData, CompileError, ProjectDocument, RenderCsdResult, RuntimeScoreProfile,
    ScheduledTempoPoint,
    scheduled::{MAX_DUE_EVENTS_PER_BLOCK, MAX_ENGINE_FRAME, qualify_tempo},
};
use crate::project::{
    ClipCheckDiagnostic, ClipCheckKind, ClipMode, CompileHost, EnginePlan, HostReply,
    host::Session, opcode::active_code_with_spans, score::timing_geometry::GeometryChange,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, atomic::AtomicBool};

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

/// The runtimes the launch options already allow. Without one, a project that
/// needs it is refused before any script starts.
#[derive(Default)]
pub struct ClipHost<'h> {
    pub javascript: bool,
    /// Python and Clojure objects, and Python instruments and processors.
    pub java: bool,
    /// Seeds the random processors that have no authored seed.
    pub seed: Option<u64>,
    pub cancelled: Option<Arc<AtomicBool>>,
    pub callback: Option<&'h mut CompileHost<'h>>,
}

/// Only function tables, and in the Global Score one tempo, reach the
/// launcher. Anything else would be dropped or heard differently.
pub(super) fn qualify_statements(
    source: &str,
    text: &str,
    tempo: bool,
) -> Result<(), CompileError> {
    let code = active_code_with_spans(text, |_, _| {});
    for line in code.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if !(line.starts_with(['f', 'F']) || tempo && line.starts_with('t')) {
            return Err(CompileError::new(
                "/blueData/clips",
                format!("Clip playback cannot run this statement from {source}: {line}"),
            ));
        }
    }
    Ok(())
}

fn clips_tempo(data: &BlueData) -> Result<Vec<ScheduledTempoPoint>, CompileError> {
    let code = active_code_with_spans(&data.global_sco, |_, _| {});
    let global: Vec<_> = code
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('t'))
        .collect();
    let points = data.score.timing.active_tempos();
    // Several equal points are still one constant tempo.
    let constant = points.windows(2).all(|pair| pair[0].bpm == pair[1].bpm);
    let points = if constant {
        &points[..points.len().min(1)]
    } else {
        points
    };
    qualify_tempo(&global, points)
}

/// The render range of the Score that plays beside the clips.
fn clips_range(data: &BlueData) -> Result<(f64, bool), CompileError> {
    let start = data.render_start;
    let bounded = data.render_end >= 0. && (start != 0. || data.render_end != 0.);
    if !start.is_finite()
        || start < 0.
        || !data.render_end.is_finite()
        || (bounded && data.render_end <= start)
    {
        return Err(CompileError::new(
            "/blueData/score",
            "Shared playback requires a finite valid render range.",
        ));
    }
    Ok((start, bounded))
}

/// The project as the launcher hears it: one constant tempo, so that clip
/// lengths and object times written in seconds or frames follow it.
/// Follows createConstantPlaybackContext.
fn on_launch_clock(data: &BlueData, bpm: f64) -> Result<BlueData, CompileError> {
    let invalid = |_| {
        CompileError::new(
            "/blueData/clips",
            "A time cannot be resolved at the launcher tempo.",
        )
    };
    let context = data.score.time_context().with_constant_tempo(bpm);
    let context = Arc::new(context.map_err(invalid)?);
    let mut clocked = data.clone();
    GeometryChange::prepare(data, context, false)
        .map_err(|_| invalid(""))?
        .swap(&mut clocked);
    Ok(clocked)
}

/// Runtimes the whole launch would call, each with the first thing that needs
/// it. Objects the launcher cannot play are refused. Nothing is called.
fn clip_requirements(data: &BlueData) -> Result<BTreeMap<&'static str, String>, CompileError> {
    type Needed = BTreeMap<&'static str, String>;
    fn note(needed: &mut Needed, runtimes: BTreeSet<&'static str>, what: &str) {
        for runtime in runtimes {
            needed.entry(runtime).or_insert_with(|| what.to_owned());
        }
    }
    let mut needed = Needed::new();
    let instruments = data
        .assignment
        .iter()
        .filter(|a| a.enabled)
        .map(|a| (&a.instrument, format!("instrument {}", a.id)))
        .chain(
            data.score
                .track_instruments()
                .map(|(_, voice)| (voice, "a Track instrument".to_owned())),
        );
    for (instrument, what) in instruments {
        if instrument.enabled() && instrument.scripted() {
            note(&mut needed, [instrument.script_runtime()].into(), &what);
        }
    }
    if let Some(clips) = data.clips.as_ref() {
        for (group, track, scene, id, _, sound) in clips.launch_items() {
            if let Some(object) = sound {
                let what = format!("scene {scene:?}, bin {id:?}");
                let mut runtimes = BTreeSet::new();
                data.score
                    .clip_runtimes(object, data.score.clip_track(group, track), &mut runtimes)
                    .map_err(|e| {
                        CompileError::new("/blueData/clips", format!("{what}: {}", e.message))
                    })?;
                note(&mut needed, runtimes, &what);
            }
        }
    }
    let mut runtimes = BTreeSet::new();
    data.score.clip_score_runtimes(
        data.score.track_flags_use_mixer(data.mixer.enabled),
        &mut runtimes,
    )?;
    note(&mut needed, runtimes, "the Score");
    // A launch that runs no script runs no On Load either, so an unrelated
    // script elsewhere in the project needs no grant.
    if needed.is_empty() {
        return Ok(needed);
    }
    // On Load reaches objects that no bin plays. Record what it would call
    // instead of calling it.
    let mut loaded = BTreeSet::new();
    let mut record = |request: crate::project::HostRequest| {
        if let crate::project::HostRequest::Script { language, .. } = request {
            loaded.insert(match language.as_str() {
                "javascript" => "javascript",
                "python" => "python",
                "clojure" => "clojure",
                _ => "external",
            });
        }
        Ok(HostReply::Text {
            text: String::new(),
        })
    };
    let mut session = Session {
        callback: Some(&mut record),
        python_processor: true,
        live_seed: Some(0),
        ..Default::default()
    };
    data.score.on_load(data.live.sounds(), &mut session, true)?;
    drop(session);
    if loaded.contains("external") {
        return Err(CompileError::new(
            "/blueData/clips",
            "Clip playback does not run external commands.",
        ));
    }
    note(&mut needed, loaded, "an On Load script");
    Ok(needed)
}

fn numbered_targets<'a>(
    assignments: impl Iterator<Item = &'a crate::project::instrument::Assignment>,
) -> HashSet<u32> {
    assignments
        .filter(|a| {
            let voice = &a.instrument;
            a.enabled && (voice.scripted() || voice.blue_x7.is_some() || !voice.text.is_empty())
        })
        .filter_map(|a| a.id.parse::<u32>().ok().filter(|id| id.to_string() == a.id))
        .collect()
}

/// The frame grid every event must fit.
#[derive(Clone, Copy)]
struct Frames {
    per_beat: f64,
    block: f64,
}

impl Frames {
    fn new(data: &BlueData, tempo: &[ScheduledTempoPoint]) -> Result<Self, CompileError> {
        let error = |message| CompileError::new("/blueData/clips", message);
        let sample_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<f64>()
            .map_err(|_| error("Invalid shared playback sample rate."))?;
        let block = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .map(f64::from)
            .map_err(|_| error("Invalid shared playback control period."))?;
        let per_beat = sample_rate * 60. / tempo[0].bpm;
        if !per_beat.is_finite() || per_beat <= 0. {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        Ok(Self { per_beat, block })
    }

    fn clip(
        self,
        length: f64,
        events: &[PreparedClipEvent],
        looping: bool,
    ) -> Result<(), &'static str> {
        if !valid_frame(length * self.per_beat) || length * self.per_beat <= 0. {
            return Err("Clip duration exceeds the engine frame range.");
        }
        qualify_event_timing(events, self.per_beat, self.block, looping.then_some(length))
    }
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
        qualify_statements("Global Score", &data.global_sco, true)?;
        qualify_statements("Tables", &data.tables, false)?;
        let tempo = clips_tempo(data)?;
        let frames = Frames::new(data, &tempo)?;
        let data = &on_launch_clock(data, tempo[0].bpm)?;
        let items = data
            .clips
            .as_ref()
            .ok_or_else(|| error("The scene no longer exists."))?
            .check_items(scene_id, clip_id)
            .map_err(error)?;
        let mut arrangement = std::borrow::Cow::Borrowed(&data.assignment);
        data.prepare_track_instruments(&mut arrangement)?;
        let targets = numbered_targets(arrangement.iter());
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
                let layer = data.score.clip_track(group, track);
                let instrument = arrangement
                    .iter()
                    .find(|a| a.track.as_deref() == Some(track))
                    .map(|a| a.id.as_str());
                let mut runtimes = BTreeSet::new();
                data.score
                    .clip_runtimes(object, layer, &mut runtimes)
                    .and_then(|()| {
                        // Scripts only run at launch, under its permissions.
                        if !runtimes.is_empty() {
                            return Ok(None);
                        }
                        data.score
                            .launch_events(
                                object,
                                layer,
                                instrument,
                                &targets,
                                &mut Session {
                                    live_seed: Some(0),
                                    ..Default::default()
                                },
                            )
                            .map(Some)
                    })
                    .map_err(|e| (ClipCheckKind::Sound, e.message))
                    .and_then(|generated| {
                        let Some((length, events)) = generated else {
                            return Ok(());
                        };
                        frames
                            .clip(length, &events, mode == ClipMode::Loop)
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

    /// The live controls of a startup the launcher publishes without clips.
    pub fn bind_launcher_plan(
        &self,
        startup: &RenderCsdResult,
    ) -> Result<EnginePlan, CompileError> {
        self.bind_live_input_plan(startup.clone())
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
        Ok(self.prepare_clips(metering, ClipHost::default())?.0)
    }

    /// Prepare the launcher graph and the live controls of its performer.
    pub fn prepare_clips(
        &self,
        metering: bool,
        host: ClipHost<'_>,
    ) -> Result<(PreparedClipScore, EnginePlan), CompileError> {
        let error = |reason: &str| CompileError::new("/blueData/clips", reason);
        let data = self.compilable()?;
        if data.clips.is_none() {
            return Err(error("Create a clip first."));
        }
        let requirements = clip_requirements(data)?;
        let scripted = !requirements.is_empty();
        for (runtime, what) in requirements {
            let (granted, option) = match runtime {
                "javascript" => (host.javascript, "--javascript"),
                _ => (host.java, "--java-jar"),
            };
            if !granted || host.callback.is_none() {
                return Err(error(&format!(
                    "Clips need a {runtime} runtime for {what}. Start Blue with {option} to allow it."
                )));
            }
        }
        let tempo = clips_tempo(data)?;
        let frames = Frames::new(data, &tempo)?;
        let (start_beat, bounded) = clips_range(data)?;
        let data = &on_launch_clock(data, tempo[0].bpm)?;
        let clips = data
            .clips
            .as_ref()
            .ok_or_else(|| error("Create a clip first."))?;
        if !valid_frame(start_beat * frames.per_beat) {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        let mut session = Session {
            callback: host.callback,
            python_processor: host.java,
            live_seed: host.seed,
            cancelled: host.cancelled,
            ..Default::default()
        };
        if scripted && session.callback.is_some() {
            data.score.on_load(data.live.sounds(), &mut session, true)?;
        }
        // Notes are generated before the orchestra, as ordinary compilation
        // does, so that scripts share their session in the same order.
        let mut arrangement = std::borrow::Cow::Borrowed(&data.assignment);
        data.prepare_track_instruments(&mut arrangement)?;
        let targets = numbered_targets(arrangement.iter());
        let instrument = |track: &str| {
            arrangement
                .iter()
                .find(|a| a.track.as_deref() == Some(track))
                .map(|a| a.id.clone())
        };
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
                .launch_events(
                    object,
                    data.score.clip_track(group, track),
                    instrument(track).as_deref(),
                    &targets,
                    &mut session,
                )
                .map_err(|err| in_bin(&err.message))?;
            let looping = mode == ClipMode::Loop;
            frames
                .clip(length_beats, &events, looping)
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
        let mut attributed = data.score.launch_track_events(
            data.score.track_flags_use_mixer(data.mixer.enabled),
            instrument,
            &targets,
            budget,
            &mut session,
        )?;
        if !attributed.is_empty() && self.automation_parameters().iter().any(|p| p.enabled) {
            return Err(error(
                "Clip playback does not run Score automation. Turn automation off or use Score playback.",
            ));
        }
        attributed.sort_by(|a, b| a.1.start_beat.total_cmp(&b.1.start_beat));
        let (score_track_keys, events): (Vec<_>, Vec<_>) = attributed.into_iter().unzip();
        let end_beat = if bounded {
            data.render_end
        } else {
            events.iter().map(|e| e.end_beat).fold(start_beat, f64::max)
        };
        if !valid_frame(end_beat * frames.per_beat) {
            return Err(error(
                "Shared playback transport exceeds the engine frame range.",
            ));
        }
        qualify_event_timing(&events, frames.per_beat, frames.block, None).map_err(error)?;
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
        let runtime =
            data.runtime_score_csd(RuntimeScoreProfile::Clips, metering, Some(&mut session))?;
        let emitted: HashSet<u32> = runtime.enabled_targets.iter().copied().collect();
        if let Some(missing) = bins
            .iter()
            .flat_map(|bin| &bin.events)
            .chain(&events)
            .map(|event| event.pfields[0])
            .find(|p1| !emitted.contains(&(p1.trunc() as u32)))
        {
            return Err(error(&format!("Instrument {missing} has no code to play.")));
        }
        let plan = self.bind_live_input_plan(runtime.startup.clone())?;
        Ok((
            PreparedClipScore {
                document: self.document.clone(),
                revision: self.revision,
                startup: runtime.startup,
                tempo,
                tracks,
                clips: bins,
                events,
                score_track_keys,
                start_beat,
                end_beat,
                bounded,
                tail_seconds: 0.,
                grid,
            },
            plan,
        ))
    }
}
