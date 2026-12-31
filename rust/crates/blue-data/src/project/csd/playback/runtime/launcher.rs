//! Immutable schedule for one shared Score and Clips performer. Keys are
//! local to this exact document revision. Authored IDs never go on the wire.
use super::{
    BlueData, CompileError, ProjectDocument, RenderCsdResult, RuntimeScoreProfile,
    ScheduledTempoPoint,
    scheduled::{MAX_DUE_EVENTS_PER_BLOCK, MAX_ENGINE_FRAME, qualify_tempo},
};
use crate::project::{
    ClipCheckDiagnostic, ClipCheckKind, ClipMode, CompileHost, EnginePlan, HostReply,
    host::Session,
    instrument::{Arrangement, GENERIC},
    opcode::active_code_with_spans,
    score::timing_geometry::GeometryChange,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CompiledInstrument {
    /// Authored arrangement instrument matched by its stable identity (`NodeId`).
    Arrangement(u64),
    /// Track-owned instrument matched by its Track uniqueId, kind, and replacement mark.
    Track {
        track_id: String,
        kind: String,
        mark: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompiledTrackInstrument {
    pub number: u32,
    pub kind: String,
    pub mark: u64,
}

/// Dependencies captured when a launcher graph is compiled. Later single-clip
/// refreshes match instrument identity (not just number), Track, and tempo
/// against this snapshot without re-running any scripts.
#[derive(Clone, Debug)]
pub struct CompiledClipGraph {
    pub(in crate::project::csd) automated_launch: Option<Arc<()>>,
    /// Even removing a script cannot change what the active pass ran.
    scripted: bool,
    mixed: Option<Box<MixedLayout>>,
    pub document: String,
    pub tempo_bpm: f64,
    pub sample_rate: f64,
    pub ksmps: u32,
    pub tracks: BTreeMap<(String, String), u32>,
    pub instruments: BTreeMap<u32, CompiledInstrument>,
    pub track_instruments: BTreeMap<String, CompiledTrackInstrument>,
    pub emitted_targets: BTreeSet<u32>,
    pub score_event_count: usize,
    /// Per-clip content fingerprints captured at compile time.
    pub clip_fingerprints: BTreeMap<String, u64>,
    /// Instrument target numbers referenced by each clip at compile time.
    pub clip_used_targets: BTreeMap<String, BTreeSet<u32>>,
}

fn track_marks_by_unique_id(document: &ProjectDocument, data: &BlueData) -> BTreeMap<String, u64> {
    let mut marks = BTreeMap::new();
    for (track_node, mark) in document.identities.track_marks() {
        let Some(path) = document
            .identities
            .score_path(track_node, crate::project::editing::identity::Kind::Layer)
        else {
            continue;
        };
        if let [group_idx, layer_idx] = path.as_slice()
            && let Some((_, _, _, track_id, _)) = data
                .score
                .instrument_track_layers()
                .find(|(g, l, _, _, _)| g == group_idx && l == layer_idx)
        {
            marks.insert(track_id.to_owned(), mark.scheduled_event_id());
        }
    }
    marks
}

impl CompiledClipGraph {
    #[allow(clippy::too_many_arguments)]
    fn from_compiled(
        document: &ProjectDocument,
        data: &BlueData,
        tempo_bpm: f64,
        keys: &HashMap<(&str, &str), (u32, &str, &str)>,
        arrangement: &crate::project::instrument::Arrangement,
        emitted_targets: &HashSet<u32>,
        score_event_count: usize,
        bins: &[PreparedClip],
        scripted: bool,
    ) -> Result<Self, CompileError> {
        let error = |message| CompileError::new("/blueData/clips", message);
        let sample_rate = data
            .properties
            .sample_rate
            .trim()
            .parse::<f64>()
            .map_err(|_| error("Invalid shared playback sample rate."))?;
        let ksmps = data
            .properties
            .ksmps
            .trim()
            .parse::<u32>()
            .map_err(|_| error("Invalid shared playback control period."))?;
        let tracks = keys
            .iter()
            .map(|((group, track), (key, _, _))| (((*group).to_owned(), (*track).to_owned()), *key))
            .collect();
        let mut instruments = BTreeMap::new();
        for (slot, assignment) in data.assignment.iter().enumerate() {
            let voice = &assignment.instrument;
            if !assignment.enabled
                || !(voice.scripted() || voice.blue_x7.is_some() || !voice.text.is_empty())
            {
                continue;
            }
            let Some(number) = assignment
                .id
                .parse::<u32>()
                .ok()
                .filter(|id| id.to_string() == assignment.id)
            else {
                continue;
            };
            if let Some(node_id) = document.identities.assignment_key_at(slot) {
                instruments.insert(number, CompiledInstrument::Arrangement(node_id));
            }
        }
        let marks = track_marks_by_unique_id(document, data);
        let mut track_instruments = BTreeMap::new();
        for assignment in arrangement.iter() {
            let Some(track_id) = assignment.track.as_deref() else {
                continue;
            };
            let Some(number) = assignment
                .id
                .parse::<u32>()
                .ok()
                .filter(|id| id.to_string() == assignment.id)
            else {
                continue;
            };
            let mark = marks.get(track_id).copied().unwrap_or(0);
            let kind = assignment.instrument.kind.to_owned();
            instruments.insert(
                number,
                CompiledInstrument::Track {
                    track_id: track_id.to_owned(),
                    kind: kind.clone(),
                    mark,
                },
            );
            track_instruments.insert(
                track_id.to_owned(),
                CompiledTrackInstrument { number, kind, mark },
            );
        }
        let mut clip_fingerprints = BTreeMap::new();
        if let Some(clips) = data.clips.as_ref() {
            for (group, track, _, _, id, _, mode, sound) in clips.launch_items_detailed() {
                if let Some(object) = sound {
                    let track_info = track_instruments
                        .get(track)
                        .map(|ti| (ti.kind.as_str(), ti.mark));
                    let fp = data
                        .score
                        .clip_content_fingerprint(group, track, mode, object, track_info);
                    clip_fingerprints.insert(id.to_owned(), fp);
                }
            }
        }
        let clip_used_targets = bins
            .iter()
            .map(|clip| {
                let used = clip
                    .events
                    .iter()
                    .map(|event| event.pfields[0].trunc() as u32)
                    .collect();
                (clip.clip_id.clone(), used)
            })
            .collect();
        Ok(Self {
            scripted,
            automated_launch: None,
            mixed: None,
            document: document.document_id().to_owned(),
            tempo_bpm,
            sample_rate,
            ksmps,
            tracks,
            instruments,
            track_instruments,
            emitted_targets: emitted_targets.iter().copied().collect(),
            score_event_count,
            clip_fingerprints,
            clip_used_targets,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedClipUpdate {
    pub clip_id: String,
    pub scene_id: String,
    pub clip_name: String,
    pub track_key: u32,
    pub length_beats: f64,
    pub looping: bool,
    pub events: Vec<PreparedClipEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipUpdateRefusal {
    pub clip_id: String,
    pub clip_name: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipUpdateBatch {
    pub updates: Vec<PreparedClipUpdate>,
    pub refusals: Vec<ClipUpdateRefusal>,
    pub present_clip_ids: BTreeSet<String>,
    /// Clip IDs whose fingerprint matched the previously prepared graph and
    /// whose Track/tempo/layout/instrument dependencies are still valid.
    pub unchanged_clip_ids: BTreeSet<String>,
    /// Latest fingerprints for every clip successfully verified or updated.
    pub fingerprints: BTreeMap<String, u64>,
    /// Instrument target numbers referenced by each updated/verified clip.
    pub used_targets: BTreeMap<String, BTreeSet<u32>>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedClipScore {
    // The launch obligation survives replacing both public startup handles.
    #[serde(skip)]
    pub(in crate::project::csd) automated_launch: Option<Arc<()>>,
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
    #[serde(skip)]
    pub compiled_graph: Option<CompiledClipGraph>,
}

impl EnginePlan {
    // A second compile of identical text still has a separate private layout
    // and mutable last-on gate history. Neither may be exchanged between runs.
    pub(in crate::project) fn matches_launcher_catalog(&self) -> bool {
        self.shared_mixer.as_ref().is_some_and(|original| {
            self.playback.requires_send_automation() == original.requires_send_automation
                && self.document == original.document
                && self.revision == original.revision
                && self.render_start == original.render_start
                && self.controls == original.controls
                && self.playback.parameters == original.parameters
                && self.playback.panner_bindings == original.panners
                && self
                    .playback
                    .live_mixer
                    .as_ref()
                    .and_then(|layout| layout.launcher.as_ref())
                    .is_some_and(|tag| Arc::ptr_eq(tag, &self.binding_generation))
                && self
                    .playback
                    .mixer_gate_bindings
                    .as_ref()
                    .is_some_and(|gates| gates.same_catalog(&original.gates))
        })
    }
}

impl PreparedClipScore {
    /// Construct a Clips-only wire schedule without a compiled refresh graph.
    /// This cannot waive an automated startup's admission requirement.
    pub fn from_clips(
        document: String,
        revision: u32,
        startup: RenderCsdResult,
        tempo: Vec<ScheduledTempoPoint>,
        tracks: Vec<u32>,
        clips: Vec<PreparedClip>,
        grid: Vec<(f64, f64)>,
    ) -> Self {
        Self {
            automated_launch: startup.requires_send_automation().then(|| Arc::new(())),
            document,
            revision,
            startup,
            tempo,
            tracks,
            clips,
            events: vec![],
            score_track_keys: vec![],
            start_beat: 0.,
            end_beat: 0.,
            bounded: false,
            tail_seconds: 0.,
            grid,
            compiled_graph: None,
        }
    }

    pub(in crate::project) fn matches_launcher(&self, plan: &EnginePlan) -> bool {
        (!plan.requires_send_automation() || self.automated_launch().is_some())
            && self.requires_send_automation() == plan.requires_send_automation()
            && self.startup.requires_send_automation() == plan.requires_send_automation()
            && plan.matches_launcher_catalog()
            && plan.shared_mixer.as_ref().is_some_and(|original| {
                self.startup
                    .live_mixer
                    .as_ref()
                    .and_then(|layout| layout.launcher.as_ref())
                    .is_some_and(|tag| Arc::ptr_eq(tag, &plan.binding_generation))
                    && self
                        .startup
                        .mixer_gate_bindings
                        .as_ref()
                        .is_some_and(|gates| gates.same_catalog(&original.gates))
                    && self.mixer_stamp(plan) == Some(original.stamp)
            })
    }

    // The public wire image excludes the clip-refresh dependencies. Include
    // them too, without changing their serialized representation.
    fn mixer_stamp(&self, plan: &EnginePlan) -> Option<u64> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let graph = self.compiled_graph.as_ref()?;
        if graph.scripted
            || graph.mixed.is_some()
            || plan.playback.csd_text != self.startup.csd_text
        {
            return None;
        }
        let mut hash = DefaultHasher::new();
        hash.write(&serde_json::to_vec(&(self, plan)).ok()?);
        graph.document.hash(&mut hash);
        graph.tempo_bpm.to_bits().hash(&mut hash);
        graph.sample_rate.to_bits().hash(&mut hash);
        graph.ksmps.hash(&mut hash);
        graph.tracks.hash(&mut hash);
        graph.instruments.hash(&mut hash);
        graph.track_instruments.hash(&mut hash);
        graph.emitted_targets.hash(&mut hash);
        graph.score_event_count.hash(&mut hash);
        graph.clip_fingerprints.hash(&mut hash);
        graph.clip_used_targets.hash(&mut hash);
        Some(hash.finish())
    }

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

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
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
            automated_launch: score
                .startup
                .requires_send_automation()
                .then(|| Arc::new(())),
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
            compiled_graph: None,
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
    /// External shell score commands.
    pub external: bool,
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
    launch_projection(data, bpm).map(|(clocked, _)| clocked)
}

fn launch_projection(data: &BlueData, bpm: f64) -> Result<(BlueData, bool), CompileError> {
    let invalid = |_| {
        CompileError::new(
            "/blueData/clips",
            "A time cannot be resolved at the launcher tempo.",
        )
    };
    let context = data.score.time_context().with_constant_tempo(bpm);
    let context = Arc::new(context.map_err(invalid)?);
    let (mut geometry, preserves_score) =
        GeometryChange::prepare_with_score_status(data, context, false).map_err(|_| invalid(""))?;
    let mut clocked = data.clone();
    geometry.swap(&mut clocked);
    Ok((clocked, preserves_score))
}

/// Runtimes the whole launch would call, each with the first thing that needs
/// it. Objects the launcher cannot play are refused. Nothing is called.
pub(in crate::project) fn clip_requirements(
    data: &BlueData,
) -> Result<BTreeMap<&'static str, String>, CompileError> {
    launch_requirements(data, Scan::WholeLaunch)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scan {
    WholeLaunch,
    CheckMachine,
    // Refresh keeps the installed Score. Local errors in edited Score notes
    // and unrelated bins cannot invalidate a running sibling.
    MachineDependencies,
}

fn launch_requirements(
    data: &BlueData,
    scan: Scan,
) -> Result<BTreeMap<&'static str, String>, CompileError> {
    type Needed = BTreeMap<&'static str, String>;
    fn note(needed: &mut Needed, runtimes: BTreeSet<&'static str>, what: &str) {
        for runtime in runtimes {
            needed.entry(runtime).or_insert_with(|| what.to_owned());
        }
    }
    let mut needed = Needed::new();
    let mut machine_bin = None;
    let instruments = data
        .assignment
        .iter()
        .filter(|a| a.enabled)
        .map(|a| (&a.instrument, format!("instrument {}", a.id)))
        .chain(
            data.score
                .track_instruments()
                .filter(|(_, voice)| voice.enabled())
                .map(|(_, voice)| (voice, "a Track instrument".to_owned())),
        );
    for (instrument, what) in instruments {
        if instrument.scripted() {
            note(&mut needed, [instrument.script_runtime()].into(), &what);
        }
    }
    if let Some(clips) = data.clips.as_ref() {
        for (group, track, scene, id, _, sound) in clips.launch_items() {
            if let Some(object) = sound {
                let what = format!("scene {scene:?}, bin {id:?}");
                let mut runtimes = BTreeSet::new();
                let result = data.score.clip_runtimes(
                    object,
                    data.score.clip_track(group, track),
                    &mut runtimes,
                );
                if scan == Scan::WholeLaunch {
                    result.map_err(|e| {
                        CompileError::new("/blueData/clips", format!("{what}: {}", e.message))
                    })?;
                    if object.private_clip_voice().is_some() && data.mixer.enabled {
                        return Err(CompileError::new(
                            "/blueData/clips",
                            format!(
                                "{what}: private Audio Machine clips require a disabled mixer."
                            ),
                        ));
                    }
                }
                if object.machine_bin() {
                    machine_bin.get_or_insert((scene, id));
                }
                note(&mut needed, runtimes, &what);
            }
        }
    }
    let mut runtimes = BTreeSet::new();
    let score = data.score.clip_score_runtimes(
        data.score.track_flags_use_mixer(data.mixer.enabled),
        &mut runtimes,
    );
    if scan != Scan::MachineDependencies {
        score?;
    }
    note(&mut needed, runtimes, "the Score");
    // A launch that runs no script runs no On Load either, so an unrelated
    // script elsewhere in the project needs no grant.
    if needed.is_empty() {
        return Ok(needed);
    }
    if let Some((scene, id)) = machine_bin {
        return Err(CompileError::new(
            "/blueData/clips",
            format!("Scene {scene:?}, bin {id:?}: Machine clips require a graph without scripts."),
        ));
    }
    if data
        .score
        .has_track_machine(data.score.track_flags_use_mixer(data.mixer.enabled))
    {
        return Err(CompileError::new(
            "/blueData/score",
            "A root Track Machine in shared playback requires a graph without scripts.",
        ));
    }
    if scan != Scan::WholeLaunch {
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

/// Run on the same immutable, clock-adjusted snapshot for eligibility, note
/// generation and startup. Disabled assignments and Track voices retain their
/// numbers. Only the private note path sees these additional targets.
fn private_numbers<'a>(
    data: &'a BlueData,
    arrangement: &crate::project::instrument::Arrangement,
) -> BTreeMap<&'a str, Result<u32, CompileError>> {
    let mut numbers = BTreeMap::new();
    // Assignment::number excludes very large digit strings. These still
    // reserve their place, even on disabled assignments. The engine's
    // collectTargets accepts at most INT32_MAX.
    let mut last = arrangement
        .iter()
        .filter(|a| a.id.bytes().all(|b| b.is_ascii_digit()) && !a.id.is_empty())
        .map(|a| a.id.parse::<u32>().unwrap_or(u32::MAX))
        .max()
        .unwrap_or(0);
    for (_, _, scene, id, _, sound) in data.clips.iter().flat_map(|bins| bins.launch_items()) {
        if sound.and_then(|o| o.private_clip_voice()).is_none() {
            continue;
        }
        // Keep errors local. A later claim that exhausts the range must not
        // block a check of an earlier bin that still fits.
        last = last.saturating_add(1);
        let number = if i32::try_from(last).is_ok() {
            Ok(last)
        } else {
            Err(CompileError::new(
                "/blueData/clips",
                format!(
                    "Scene {scene:?}, bin {id:?}: no private Machine instrument ID is available. Renumber Orchestra assignments to leave space through 2147483647."
                ),
            ))
        };
        if numbers.insert(id, number).is_some() {
            numbers.insert(
                id,
                Err(CompileError::new(
                    "/blueData/clips",
                    "Duplicate private Machine bin ID.",
                )),
            );
        }
    }
    numbers
}

pub(super) fn append_private_voices(
    data: &BlueData,
    arrangement: &mut std::borrow::Cow<'_, crate::project::instrument::Arrangement>,
) -> Result<(), CompileError> {
    let numbers = private_numbers(data, arrangement);
    for (_, track, _, id, _, sound) in data.clips.iter().flat_map(|bins| bins.launch_items()) {
        if let Some(template) = sound.and_then(|o| o.private_clip_voice()) {
            arrangement.to_mut().append_private(
                numbers[id].clone()?.to_string(),
                template.clone(),
                Some(track.to_owned()),
                None,
            );
        }
    }
    Ok(())
}

/// The engine accepts signed 32-bit targets. Check even unused enabled
/// startup assignments, leaving disabled IDs reserved by private_numbers.
fn check_startup_numbers(
    arrangement: &crate::project::instrument::Arrangement,
) -> Result<(), CompileError> {
    if arrangement.iter().any(|a| {
        a.enabled
            && (a.instrument.scripted()
                || a.instrument.blue_x7.is_some()
                || !a.instrument.text.is_empty())
            && !a.id.is_empty()
            && a.id.bytes().all(|b| b.is_ascii_digit())
            && a.id.parse::<i32>().is_err()
    }) {
        return Err(CompileError::new(
            "/blueData/arrangement",
            "Shared playback instrument numbers must not exceed 2147483647.",
        ));
    }
    Ok(())
}

fn numbered_targets<'a>(
    assignments: impl Iterator<Item = &'a crate::project::instrument::Assignment>,
) -> HashMap<u32, Option<&'a str>> {
    assignments
        .filter(|a| {
            let voice = &a.instrument;
            a.enabled && (voice.scripted() || voice.blue_x7.is_some() || !voice.text.is_empty())
        })
        .filter_map(|a| {
            a.id.parse::<u32>()
                .ok()
                .filter(|id| id.to_string() == a.id)
                .map(|id| (id, a.track.as_deref()))
        })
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

struct AudioClock {
    reader_offset: u32,
    rate: u32,
    bpm: f64,
    frames: Frames,
}

struct AudioGraph<'a> {
    grid: Vec<(f64, f64)>,
    tempo: Vec<ScheduledTempoPoint>,
    targets: Vec<(&'a str, u32, bool)>,
    bins: Vec<AudioBin<'a>>,
    notes: Vec<PreparedClip>,
    arrangement: Arrangement,
}

/// The editable part of a mixed run is just the notes and length of
/// existing numeric loops. Qualification is host-free, including on Undo.
#[derive(Clone, Debug, PartialEq)]
struct MixedLayout {
    grid: Vec<(f64, f64)>,
    slots: Vec<(String, String, u32, bool)>,
    readers: Vec<(String, PreparedClipEvent)>,
    one_shots: Vec<PreparedClip>,
}

impl AudioGraph<'_> {
    fn refresh_base(
        &self,
        doc: &ProjectDocument,
        data: &BlueData,
    ) -> Result<Option<CompiledClipGraph>, CompileError> {
        if !self.notes.iter().any(|clip| clip.looping) {
            return Ok(None);
        }
        let keys = data
            .score
            .clip_track_labels()
            .enumerate()
            .map(|(i, (group, track, group_name, track_name))| {
                ((group, track), (i as u32 + 1, group_name, track_name))
            })
            .collect();
        let mut base = CompiledClipGraph::from_compiled(
            doc,
            data,
            self.tempo[0].bpm,
            &keys,
            &self.arrangement,
            &HashSet::from([1]),
            0,
            &self.notes,
            false,
        )?;
        let slots = data
            .clips
            .iter()
            .flat_map(|clips| clips.launch_items_detailed())
            .map(|(group, track, scene, _, id, _, mode, _)| {
                (
                    scene.to_owned(),
                    id.to_owned(),
                    keys[&(group, track)].0,
                    mode == ClipMode::Loop,
                )
            })
            .collect();
        base.mixed = Some(Box::new(MixedLayout {
            grid: self.grid.clone(),
            slots,
            readers: self
                .bins
                .iter()
                .map(|bin| (bin.file.to_owned(), bin.event.clone()))
                .collect(),
            one_shots: self
                .notes
                .iter()
                .filter(|clip| !clip.looping)
                .cloned()
                .collect(),
        }));
        Ok(Some(base))
    }
}

fn mixed_updates(
    doc: &ProjectDocument,
    data: &BlueData,
    base: &CompiledClipGraph,
    filter: Option<&BTreeSet<String>>,
) -> Result<ClipUpdateBatch, CompileError> {
    let restart = || {
        CompileError::new(
            "/blueData/clips",
            "Mixed scene bindings changed. Stop and launch again.",
        )
    };
    let data = on_launch_clock(data, clips_tempo(data)?[0].bpm)?;
    let graph = audio_graph(&data)?;
    let current = graph.refresh_base(doc, &data)?.ok_or_else(restart)?;
    if current.mixed != base.mixed
        || current.tracks != base.tracks
        || current.tempo_bpm != base.tempo_bpm
        || current.sample_rate != base.sample_rate
        || current.ksmps != base.ksmps
        || current.instruments != base.instruments
        || !current.instruments.contains_key(&1)
    {
        return Err(restart());
    }
    let mut batch = ClipUpdateBatch::default();
    for (_, _, scene, _, id, name, _, _) in data
        .clips
        .as_ref()
        .ok_or_else(restart)?
        .launch_items_detailed()
    {
        batch.present_clip_ids.insert(id.to_owned());
        if filter.is_some_and(|ids| !ids.contains(id)) {
            continue;
        }
        if let Some(clip) = graph
            .notes
            .iter()
            .find(|clip| clip.clip_id == id && clip.looping)
        {
            // Always offer the complete loop. The acknowledged graph compares
            // exact events, even if an Undo arrived during publication.
            batch.updates.push(PreparedClipUpdate {
                clip_id: id.to_owned(),
                scene_id: scene.to_owned(),
                clip_name: name.to_owned(),
                track_key: clip.track_key,
                length_beats: clip.length_beats,
                looping: true,
                events: clip.events.clone(),
            });
        } else {
            batch.unchanged_clip_ids.insert(id.to_owned());
        }
    }
    Ok(batch)
}

struct AudioBin<'a> {
    looping: bool,
    id: &'a str,
    track_key: u32,
    file: &'a str,
    rate: u32,
    offset: f64,
    end: f64,
    frames: u64,
    event: PreparedClipEvent,
}

/// Reader numbers follow this prefix. Never use generated readers as
/// targets when translating authored notes.
fn audio_arrangement(data: &BlueData, mixed: bool) -> Result<Arrangement, CompileError> {
    let error = |reason| CompileError::new("/blueData/clips", reason);
    if !mixed {
        if data.assignment.iter().any(|a| a.enabled) {
            return Err(error("Audio-only launch needs an inactive arrangement."));
        }
        return Ok(Arrangement::default());
    }
    let invalid = || {
        error(
            "Mixed scenes need one enabled GenericInstrument numbered 1 without global code, always-on code or UDOs.",
        )
    };
    let [assignment] = data.assignment.iter().as_slice() else {
        return Err(invalid());
    };
    let voice = &assignment.instrument;
    if !assignment.enabled
        || assignment.id != "1"
        || voice.kind != GENERIC
        || voice.text.trim().is_empty()
        || !voice.global_orc.trim().is_empty()
        || !voice.global_sco.trim().is_empty()
        || !voice.always_on.trim().is_empty()
        || !voice.opcodes.render().trim().is_empty()
    {
        return Err(invalid());
    }
    data.validate_automation_bindings(&data.assignment)?;
    Ok(data.assignment.clone())
}

/// Validate the entire audio graph before the first media request. Track keys
/// follow Score order, independent of the order of occupied cells in the XML.
fn audio_graph(data: &BlueData) -> Result<AudioGraph<'_>, CompileError> {
    let error = |message| CompileError::new("/blueData/clips", message);
    let invalid = || error("Audio launch requires Original audio bins triggered from the start.");
    let clips = data
        .clips
        .as_ref()
        .filter(|clips| clips.starts_from_beginning())
        .ok_or_else(invalid)?;
    if !data.score.empty_audio_bin_tracks()
        || data.mixer.enabled
        || !data.global_sco.trim().is_empty()
        || !data.global_orc.trim().is_empty()
        || !data.tables.trim().is_empty()
        || !data.opcodes.render().trim().is_empty()
        || data.live.sounds().next().is_some()
    {
        return Err(error(
            "Audio launch needs empty, unmuted Tracks without Track instruments, mixer, scripts or Score playback.",
        ));
    }
    let tempo = clips_tempo(data)?;
    let clock = Frames::new(data, &tempo)?;
    let rate = data
        .properties
        .sample_rate
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|r| *r > 0)
        .ok_or_else(|| error("Audio launch needs an integral sample rate."))?;
    let (_, outputs) = super::audio_header(&data.properties, super::Profile::Realtime)?;
    if outputs != 2 {
        return Err(error("Audio launch needs stereo output."));
    }
    let mixed = clips.launch_items().any(|item| item.5.is_some());
    let arrangement = audio_arrangement(data, mixed)?;
    let clock = AudioClock {
        reader_offset: u32::from(mixed),
        rate,
        bpm: tempo[0].bpm,
        frames: clock,
    };
    let mut targets = Vec::new();
    let mut keys = HashMap::new();
    for (group, track, _, _) in data.score.clip_track_labels() {
        if targets.len() >= 128 {
            return Err(error("Audio launch supports at most 128 Tracks."));
        }
        targets.push((track, 2, true));
        if keys.insert((group, track), targets.len() as u32).is_some() {
            return Err(error("Clips require distinct Track addresses."));
        }
    }
    let instruments = numbered_targets(arrangement.iter());
    let mut bins = Vec::new();
    let mut notes = Vec::new();
    // At most one cell per Track sounds. Charge a full cycle of its
    // densest bin, even when those notes do not actually overlap.
    let mut costs = vec![0; targets.len()];
    for (order, (group, track, _, id, mode, item)) in clips.launch_cells().enumerate() {
        if order >= 128 {
            return Err(error("Audio launch supports at most 128 bins."));
        }
        let &track_key = keys.get(&(group, track)).ok_or_else(invalid)?;
        let in_bin =
            |message: &str| CompileError::new("/blueData/clips", format!("Bin {id:?}. {message}"));
        let count = match item {
            crate::project::clips::Item::Audio(clip) => {
                let bin = audio_bin(clip, id, mode, track_key, order as u32, &clock)
                    .map_err(|err| in_bin(&err.message))?;
                bins.push(bin);
                1
            }
            crate::project::clips::Item::Sound(object) => {
                if object.clip_score_text().is_none()
                    && object.kind() != "blue.soundObject.PianoRoll"
                {
                    return Err(in_bin(
                        "Use GenericScore or PianoRoll notes in a mixed scene.",
                    ));
                }
                let (length_beats, events) = data
                    .score
                    .launch_events(
                        object,
                        data.score.clip_track(group, track),
                        None,
                        &instruments,
                        &mut Session::default(),
                    )
                    .map_err(|err| in_bin(&err.message))?;
                let looping = mode == ClipMode::Loop;
                clock
                    .frames
                    .clip(length_beats, &events, looping)
                    .map_err(in_bin)?;
                let count = events.len();
                notes.push(PreparedClip {
                    clip_id: id.into(),
                    instance_id: order as u64 + 1,
                    track_key,
                    length_beats,
                    looping,
                    events,
                });
                count
            }
        };
        let cost = &mut costs[track_key as usize - 1];
        *cost = (*cost).max(count);
        if costs.iter().sum::<usize>() > MAX_DUE_EVENTS_PER_BLOCK {
            return Err(in_bin(
                "Audio launch exceeds the simultaneous Track onset limit.",
            ));
        }
    }
    if bins.is_empty() {
        return Err(invalid());
    }
    // The shared protocol uses the same capacity for meter and tempo points.
    // Refuse an invalid grid before capturing even the first recording.
    const MAX_TEMPO: usize = 1024;
    let meters = data.score.time_context().meter_starts();
    if meters.len() > MAX_TEMPO {
        return Err(error("Audio launch supports at most 1024 meter changes."));
    }
    let mut grid = Vec::with_capacity(meters.len());
    let mut prior = -1.;
    for &(meter, beat) in meters {
        let interval = f64::from(meter.numerator) * 4. / f64::from(meter.denominator);
        if !beat.is_finite()
            || (grid.is_empty() && beat != 0.)
            || beat <= prior
            || !interval.is_finite()
            || interval <= 0.
        {
            return Err(error(
                "Audio launch requires a finite increasing meter grid starting at zero.",
            ));
        }
        grid.push((beat, interval));
        prior = beat;
    }
    Ok(AudioGraph {
        grid,
        tempo,
        targets,
        bins,
        notes,
        arrangement,
    })
}

/// A looping cell retriggers its finite reader, never the whole source file.
fn audio_bin<'a>(
    clip: &'a crate::project::audio_clip::AudioClip,
    id: &'a str,
    mode: ClipMode,
    track_key: u32,
    order: u32,
    timing: &AudioClock,
) -> Result<AudioBin<'a>, CompileError> {
    let error = |message| CompileError::new("/blueData/clips", message);
    let invalid = || error("Audio launch requires a bounded Original excerpt.");
    let AudioClock {
        reader_offset,
        rate,
        bpm,
        frames: clock,
    } = *timing;
    let audio = clip
        .bounded_source()
        .filter(|a| {
            a.source.channels == 2
                && !a.source.looping
                && a.fades.fade_in == 0.
                && a.fades.fade_out == 0.
        })
        .ok_or_else(|| {
            error("Audio launch needs a stereo Original excerpt without fades or processing.")
        })?;
    let seconds = clip.original_excerpt_seconds().ok_or_else(invalid)?;
    let end = audio.source_end.ok_or_else(invalid)?;
    let offset = audio.source.offset;
    let file = clip.file();
    if file.chars().any(char::is_control) || !file.to_ascii_lowercase().ends_with(".wav") {
        return Err(error("Select a WAV file for audio launch."));
    }
    let sr = f64::from(rate);
    let frames = (seconds * sr).round();
    let beats = seconds / (60. / bpm);
    if [offset, end].iter().any(|t| *t != (*t * sr).round() / sr)
        || offset < 0.
        || !(1. ..=f64::from(i32::MAX)).contains(&frames)
        || (beats * clock.per_beat).round() != frames
        || beats > 65536.
        || clock.block == 0.
    {
        return Err(error(
            "Audio launch requires finite, sample-aligned excerpt boundaries.",
        ));
    }
    super::track_media::qualify_cursor(frames as u64, offset, rate, rate)?;
    let event = PreparedClipEvent {
        key: u64::from(order) + 1,
        source_order: order,
        start_beat: 0.,
        end_beat: beats,
        pfields: vec![
            f64::from(track_key + reader_offset),
            0.,
            beats,
            0.,
            offset,
            0.,
            seconds,
            0.,
            0.,
            0.,
            0.,
            0.,
            0.,
            1.,
        ],
    };
    let looping = mode == ClipMode::Loop;
    // The shared clock rounds each repeat to a control block. A fractional
    // block can leave a gap or truncate the reader. At exactly one block,
    // native beat conversion can round below the engine minimum.
    if looping && (frames < 2. * clock.block || frames % clock.block != 0.) {
        return Err(error(
            "Select an excerpt covering a whole number of control periods (at least two) or choose One Shot.",
        ));
    }
    clock
        .clip(beats, std::slice::from_ref(&event), looping)
        .map_err(error)?;
    Ok(AudioBin {
        looping,
        id,
        track_key,
        file,
        rate,
        offset,
        end,
        frames: frames as u64,
        event,
    })
}

impl ProjectDocument {
    pub fn has_audio_bins(&self) -> bool {
        self.current
            .as_ref()
            .and_then(|p| p.clips.as_ref())
            .is_some_and(|c| c.audio().next().is_some())
    }

    /// A mixed pass needs a preparation worker only when a SoundObject loops.
    pub fn has_sound_object_loops(&self) -> bool {
        self.current
            .as_ref()
            .and_then(|p| p.clips.as_ref())
            .is_some_and(|clips| {
                clips
                    .launch_items()
                    .any(|(_, _, _, _, mode, sound)| mode == ClipMode::Loop && sound.is_some())
            })
    }

    /// Prepare all reader bindings together. Only authorized audio metadata
    /// is requested here. Neither plan starts a performer.
    pub fn prepare_audio_bin(
        &self,
        metering: bool,
        host: &mut CompileHost<'_>,
    ) -> Result<(PreparedClipScore, super::PreparedTrackScore), CompileError> {
        let data = self.compilable()?;
        let tempo = clips_tempo(data)?;
        let data = &on_launch_clock(data, tempo[0].bpm)?;
        let graph = audio_graph(data)?;
        let compiled_graph = graph.refresh_base(self, data)?;
        let AudioGraph {
            grid,
            tempo,
            targets,
            bins,
            notes: mut clips,
            arrangement,
        } = graph;
        let (header, outputs) = super::audio_header(&data.properties, super::Profile::Realtime)?;
        let mut startup = super::track_media::startup(
            data,
            header,
            outputs,
            &targets,
            &HashSet::new(),
            metering,
            arrangement,
        )?;
        EnginePlan::record_bounds(self, &mut startup);
        let mut events = Vec::with_capacity(bins.len());
        clips.reserve(bins.len());
        for bin in bins {
            let media = super::track_media::resolve(host, bin.file)?;
            if media.channels != 2
                || media.sample_rate != bin.rate
                || bin.end > media.seconds
                || (bin.offset * f64::from(bin.rate)).round() as u64 + bin.frames > media.frames
            {
                return Err(CompileError::new(
                    "/blueData/clips",
                    format!(
                        "Bin {:?}. The stereo recording must match the project rate and contain the complete excerpt.",
                        bin.id
                    ),
                ));
            }
            let length = bin.event.end_beat;
            events.push(super::PreparedTrackEvent {
                key: bin.event.key,
                track_key: bin.track_key,
                source_order: bin.event.source_order,
                start_beat: 0.,
                end_beat: length,
                pfields: bin.event.pfields.clone(),
                media_id: bin.event.key,
                stretch: None,
                authored_path: bin.file.into(),
                path: media.path,
                channels: 2,
                sample_rate: bin.rate,
                frames: media.frames,
                rendered_start: 0,
                rendered_end: bin.frames,
                entry_frame: 0,
            });
            clips.push(PreparedClip {
                clip_id: bin.id.into(),
                instance_id: bin.event.key,
                track_key: bin.track_key,
                length_beats: length,
                looping: bin.looping,
                events: vec![bin.event],
            });
        }
        clips.sort_by_key(|clip| clip.instance_id);
        let reader = super::PreparedTrackScore {
            document: self.document.clone(),
            revision: self.revision,
            startup_dependency_signature: startup.csd_text.clone(),
            startup: startup.clone(),
            start_beat: 0.,
            end_beat: events.iter().map(|event| event.end_beat).fold(0., f64::max),
            bounded: true,
            tail_seconds: 0.,
            tempo: tempo.clone(),
            events,
        };
        Ok((
            PreparedClipScore {
                compiled_graph,
                ..PreparedClipScore::from_clips(
                    self.document.clone(),
                    self.revision,
                    startup,
                    tempo,
                    (1..=targets.len() as u32).collect(),
                    clips,
                    grid,
                )
            },
            reader,
        ))
    }
}

struct ScoreHandoff {
    score_track_keys: Vec<u32>,
    events: Vec<PreparedClipEvent>,
    end_beat: f64,
}

impl ProjectDocument {
    /// Use the same timing and public targets for Machine preflight and launch.
    fn score_handoff(
        &self,
        data: &BlueData,
        instrument: impl Fn(&str) -> Option<String>,
        targets: &HashMap<u32, Option<&str>>,
        frames: Frames,
        budget: usize,
        session: &mut Session<'_>,
    ) -> Result<ScoreHandoff, CompileError> {
        let error = |reason: &str| CompileError::new("/blueData/clips", reason);
        let (start_beat, bounded) = clips_range(data)?;
        let mut attributed = data.score.launch_track_events(
            data.score.track_flags_use_mixer(data.mixer.enabled),
            instrument,
            targets,
            budget,
            session,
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
        Ok(ScoreHandoff {
            score_track_keys,
            events,
            end_beat,
        })
    }

    /// Inspect the requested Clips target and its shared dependencies without executing scripts.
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
        if self.has_audio_bins() {
            // Every launch in this session installs the full reader set,
            // even when the selected cell itself contains only notes.
            let message = audio_graph(data).err().map_or_else(
                || "Audio launch requires a project audio grant, a matching stereo WAV and engine reader support. Media was not inspected.".to_owned(),
                |error| error.message,
            );
            return Ok(items
                .into_iter()
                .map(|(_, _, _, id, _, _)| ClipCheckDiagnostic {
                    clip_id: id.to_owned(),
                    kind: ClipCheckKind::AudioUnsupported,
                    message: message.clone(),
                })
                .collect());
        }
        let mut arrangement = std::borrow::Cow::Borrowed(&data.assignment);
        data.prepare_track_instruments(&mut arrangement)?;
        check_startup_numbers(&arrangement)?;
        let targets = numbered_targets(arrangement.iter());
        let private = std::cell::OnceCell::new();
        let mut budget = 8192_usize;
        let tracks: HashSet<_> = data
            .score
            .clip_track_labels()
            .map(|(group, track, _, _)| (group, track))
            .collect();
        // Check the same graph-wide permission boundary as launch without
        // probing other bins for ordinary target-specific checks.
        let score_machine = data
            .score
            .has_track_machine(data.score.track_flags_use_mixer(data.mixer.enabled));
        let machine_error = if score_machine
            || items
                .iter()
                .any(|item| item.5.is_some_and(|o| o.machine_bin()))
        {
            launch_requirements(data, Scan::CheckMachine)
                .and_then(|_| {
                    self.score_handoff(
                        data,
                        |track| {
                            arrangement
                                .iter()
                                .find(|a| a.track.as_deref() == Some(track))
                                .map(|a| a.id.clone())
                        },
                        &targets,
                        frames,
                        budget,
                        &mut Session {
                            live_seed: Some(0),
                            ..Default::default()
                        },
                    )
                })
                .map(|handoff| budget -= handoff.events.len())
                .err()
        } else {
            None
        };
        let mut diagnostics = Vec::new();
        for (group, track, _, id, mode, sound) in items {
            let result = if !tracks.contains(&(group, track)) {
                Err((
                    ClipCheckKind::Track,
                    "The clip references an unavailable Track.".to_owned(),
                ))
            } else if let Some(object) = sound {
                if (score_machine || object.machine_bin())
                    && let Some(error) = &machine_error
                {
                    diagnostics.push(ClipCheckDiagnostic {
                        clip_id: id.to_owned(),
                        kind: ClipCheckKind::Sound,
                        message: error.message.clone(),
                    });
                    continue;
                }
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
                        if object.private_clip_voice().is_some() {
                            if data.mixer.enabled {
                                return Err(CompileError::new(
                                    "/blueData/clips",
                                    "Private Audio Machine clips require a disabled mixer.",
                                ));
                            }
                            let numbers =
                                private.get_or_init(|| private_numbers(data, &arrangement));
                            let number = numbers[id].clone()?;
                            return data
                                .score
                                .launch_private_voice(object, number, &mut Session::default())
                                .map(Some);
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
                    "Audio bins need the audio launcher.".to_owned(),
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
        if startup.requires_send_automation() {
            return Err(CompileError::new(
                "/blueData/clips",
                "This launcher requires its saved Send automation.",
            ));
        }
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
            let granted = match runtime {
                "javascript" => host.javascript,
                "external" => host.external,
                _ => host.java,
            };
            if !granted || host.callback.is_none() {
                return Err(error(&format!(
                    "Clips need a {runtime} runtime for {what}. Allow scripts for this project in Blue first."
                )));
            }
        }
        let tempo = clips_tempo(data)?;
        let frames = Frames::new(data, &tempo)?;
        let (start_beat, bounded) = clips_range(data)?;
        let (clocked, preserves_score) = launch_projection(data, tempo[0].bpm)?;
        let data = &clocked;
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
            callback: if scripted { host.callback } else { None },
            python_processor: scripted && host.java,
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
        check_startup_numbers(&arrangement)?;
        let targets = numbered_targets(arrangement.iter());
        let private = private_numbers(data, &arrangement);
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
            let (length_beats, events) = if let Some(number) = private.get(id) {
                data.score
                    .launch_private_voice(object, number.clone()?, &mut session)
            } else {
                data.score.launch_events(
                    object,
                    data.score.clip_track(group, track),
                    instrument(track).as_deref(),
                    &targets,
                    &mut session,
                )
            }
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
        let ScoreHandoff {
            score_track_keys,
            events,
            end_beat,
        } = self.score_handoff(data, instrument, &targets, frames, budget, &mut session)?;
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
        let compiled_graph = CompiledClipGraph::from_compiled(
            self,
            data,
            tempo[0].bpm,
            &keys,
            &arrangement,
            &emitted,
            events.len(),
            &bins,
            scripted,
        )?;
        let mut plan = self.bind_live_input_plan(runtime.startup.clone())?;
        let mut score = PreparedClipScore {
            automated_launch: None,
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
            compiled_graph: Some(compiled_graph),
        };
        // Binding the plan filled in private effect entry keys on a clone.
        // Seal the score against that same catalog, including its identities.
        if super::super::super::live_mixer::shared_delay_writers(data) {
            score.startup.mixer_gate_bindings = plan.playback.mixer_gate_bindings.clone();
        }
        if plan.stock_mixer_source.is_some()
            && let Some(stamp) = score.mixer_stamp(&plan)
            && let Some(gates) = &plan.playback.mixer_gate_bindings
            && let Some(layout) = &mut plan.playback.live_mixer
            && let Some(startup) = &mut score.startup.live_mixer
        {
            layout.launcher = Some(plan.binding_generation.clone());
            startup.launcher = layout.launcher.clone();
            plan.shared_mixer = Some(Arc::new(crate::project::engine_plan::SharedMixerCatalog {
                stamp,
                preserves_score: preserves_score && !scripted,
                requires_send_automation: false,
                document: plan.document.clone(),
                revision: plan.revision,
                render_start: plan.render_start,
                controls: plan.controls.clone(),
                parameters: plan.playback.parameters.clone(),
                panners: plan.playback.panner_bindings.clone(),
                gates: gates.clone(),
            }));
        }
        Ok((score, plan))
    }

    /// Prepare chosen clips for an already-compiled launcher graph without
    /// running any scripts. Failures are isolated per clip with a reason that
    /// names the clip. Matches instrument identity (not just number), Track,
    /// and tempo against `graph`.
    pub fn prepare_clip_updates(
        &self,
        graph: &CompiledClipGraph,
        clip_ids: Option<&BTreeSet<String>>,
    ) -> Result<ClipUpdateBatch, CompileError> {
        self.prepare_clip_updates_incremental(
            graph,
            clip_ids,
            &graph.clip_fingerprints,
            &graph.clip_used_targets,
        )
    }

    /// Incremental variant that skips clips whose content fingerprint matches
    /// `known_fingerprints` and whose Track/tempo/layout/instrument
    /// dependencies still match `graph`, avoiding false refusals for unedited
    /// scripted clips and avoiding re-rolling unedited unseeded Random clips.
    pub fn prepare_clip_updates_incremental(
        &self,
        graph: &CompiledClipGraph,
        clip_ids: Option<&BTreeSet<String>>,
        known_fingerprints: &BTreeMap<String, u64>,
        known_used_targets: &BTreeMap<String, BTreeSet<u32>>,
    ) -> Result<ClipUpdateBatch, CompileError> {
        if self.document_id() != graph.document {
            return Err(CompileError::new(
                "/blueData/clips",
                "The project changed while preparing clip updates.",
            ));
        }
        let data = self.compilable()?;
        if graph.mixed.is_some() {
            return mixed_updates(self, data, graph, clip_ids);
        }
        let Some(clips) = data.clips.as_ref() else {
            return Ok(ClipUpdateBatch::default());
        };
        let mut batch = ClipUpdateBatch::default();
        fn label_for<'a>(name: &'a str, id: &'a str) -> &'a str {
            let trimmed = name.trim();
            if trimmed.is_empty() { id } else { trimmed }
        }
        let refuse_all = |batch: &mut ClipUpdateBatch, message: &str| {
            for (_, _, _, _, id, name, _, _) in clips.launch_items_detailed() {
                batch.present_clip_ids.insert(id.to_owned());
                if clip_ids.is_some_and(|filter| !filter.contains(id)) {
                    continue;
                }
                let label = label_for(name, id);
                batch.refusals.push(ClipUpdateRefusal {
                    clip_id: id.to_owned(),
                    clip_name: label.to_owned(),
                    reason: format!("Clip \"{label}\": {message}"),
                });
            }
        };
        let tempo = match clips_tempo(data) {
            Ok(tempo) => tempo,
            Err(err) => {
                refuse_all(&mut batch, &err.message);
                return Ok(batch);
            }
        };
        if (tempo[0].bpm - graph.tempo_bpm).abs() > 1e-9 * graph.tempo_bpm.max(1.) {
            refuse_all(
                &mut batch,
                &format!(
                    "tempo changed from {} to {} BPM. Stop and play again to hear it.",
                    graph.tempo_bpm, tempo[0].bpm
                ),
            );
            return Ok(batch);
        }
        let frames = match Frames::new(data, &tempo) {
            Ok(frames) => frames,
            Err(err) => {
                refuse_all(&mut batch, &err.message);
                return Ok(batch);
            }
        };
        let current_sr = data.properties.sample_rate.trim().parse::<f64>().ok();
        let current_ksmps = data.properties.ksmps.trim().parse::<u32>().ok();
        if current_sr != Some(graph.sample_rate) || current_ksmps != Some(graph.ksmps) {
            refuse_all(
                &mut batch,
                "audio layout changed since playback began. Stop and play again to hear it.",
            );
            return Ok(batch);
        }
        let data = match on_launch_clock(data, graph.tempo_bpm) {
            Ok(clocked) => clocked,
            Err(err) => {
                refuse_all(&mut batch, &err.message);
                return Ok(batch);
            }
        };
        let Some(clips) = data.clips.as_ref() else {
            return Ok(batch);
        };

        let machine_error = std::cell::OnceCell::new();
        // Match arrangement instruments by stable identity (NodeId), NOT merely
        // by instrument number, and verify they were compiled into the running graph.
        let mut verified_targets = HashSet::new();
        for (slot, assignment) in data.assignment.iter().enumerate() {
            let voice = &assignment.instrument;
            if !assignment.enabled
                || !(voice.scripted() || voice.blue_x7.is_some() || !voice.text.is_empty())
            {
                continue;
            }
            let Some(number) = assignment
                .id
                .parse::<u32>()
                .ok()
                .filter(|id| id.to_string() == assignment.id)
            else {
                continue;
            };
            let Some(node_id) = self.identities.assignment_key_at(slot) else {
                continue;
            };
            if graph.instruments.get(&number) == Some(&CompiledInstrument::Arrangement(node_id))
                && graph.emitted_targets.contains(&number)
            {
                verified_targets.insert(number);
            }
        }
        // Match Track-owned instruments against their compiled number, kind, and
        // replacement mark. Any added, cleared, or replaced Track instrument
        // invalidates every clip on that Track instead of silently falling
        // through with `track_instrument = None`.
        let marks = track_marks_by_unique_id(self, &data);
        let mut verified_track_numbers: HashMap<&str, u32> = HashMap::new();
        let mut current_track_info: HashMap<&str, (&str, u64)> = HashMap::new();
        let mut changed_track_instruments: HashSet<&str> = HashSet::new();
        for (track_id, voice) in data.score.track_instruments() {
            if !voice.enabled() {
                if graph.track_instruments.contains_key(track_id) {
                    changed_track_instruments.insert(track_id);
                }
                continue;
            }
            let mark = marks.get(track_id).copied().unwrap_or(0);
            current_track_info.insert(track_id, (voice.kind, mark));
            let Some(compiled) = graph.track_instruments.get(track_id) else {
                changed_track_instruments.insert(track_id);
                continue;
            };
            if compiled.kind == voice.kind
                && compiled.mark == mark
                && graph.emitted_targets.contains(&compiled.number)
            {
                verified_track_numbers.insert(track_id, compiled.number);
            } else {
                changed_track_instruments.insert(track_id);
            }
        }
        for compiled_track in graph.track_instruments.keys() {
            if !current_track_info.contains_key(compiled_track.as_str()) {
                changed_track_instruments.insert(compiled_track.as_str());
            }
        }

        // Also build the current candidate target set so we can emit a clearer
        // diagnostic when an event targets a replaced/changed instrument number.
        let mut all_targets = numbered_targets(data.assignment.iter());
        let mut track_instrument_strings: HashMap<&str, String> = HashMap::new();
        for (track_id, &number) in &verified_track_numbers {
            all_targets.insert(number, Some(*track_id));
            track_instrument_strings.insert(*track_id, number.to_string());
        }

        for (group, track, scene_id, _scene_name, id, name, mode, sound) in
            clips.launch_items_detailed()
        {
            batch.present_clip_ids.insert(id.to_owned());
            if clip_ids.is_some_and(|filter| !filter.contains(id)) {
                continue;
            }
            let label = label_for(name, id);
            let refuse = |batch: &mut ClipUpdateBatch, reason: String| {
                batch.refusals.push(ClipUpdateRefusal {
                    clip_id: id.to_owned(),
                    clip_name: label.to_owned(),
                    reason: format!("Clip \"{label}\": {reason}"),
                });
            };
            let Some(&track_key) = graph.tracks.get(&(group.to_owned(), track.to_owned())) else {
                refuse(
                    &mut batch,
                    "Track is not in the running performance. Stop and play again to hear it."
                        .into(),
                );
                continue;
            };
            if changed_track_instruments.contains(track) {
                refuse(
                    &mut batch,
                    "Track instrument changed since playback began. Stop and play again to hear it."
                        .into(),
                );
                continue;
            }
            let Some(object) = sound else {
                refuse(
                    &mut batch,
                    "audio clips are not supported during live clip playback.".into(),
                );
                continue;
            };
            if object.machine_bin() {
                if graph.scripted {
                    refuse(
                        &mut batch,
                        "the running graph used scripts. Stop and play again.".into(),
                    );
                    continue;
                }
                if let Some(error) = machine_error
                    .get_or_init(|| launch_requirements(&data, Scan::MachineDependencies).err())
                {
                    refuse(&mut batch, error.message.clone());
                    continue;
                }
            }
            let verified = |number: &u32| {
                verified_targets.contains(number)
                    || verified_track_numbers.get(track) == Some(number)
            };
            let track_info = current_track_info.get(track).copied();
            let fingerprint = data
                .score
                .clip_content_fingerprint(group, track, mode, object, track_info);
            // A voice belongs only to the bin compiled at startup. Never
            // install replacement notes against a reallocated private ID.
            if object.private_clip_voice().is_some() {
                if !data.mixer.enabled
                    && graph.clip_fingerprints.get(id) == Some(&fingerprint)
                    && known_fingerprints.get(id) == Some(&fingerprint)
                    && let Some(used) = graph.clip_used_targets.get(id)
                    && known_used_targets.get(id) == Some(used)
                {
                    batch.unchanged_clip_ids.insert(id.to_owned());
                    batch.fingerprints.insert(id.to_owned(), fingerprint);
                    batch.used_targets.insert(id.to_owned(), used.clone());
                } else {
                    refuse(
                        &mut batch,
                        "Private Audio Machine changed. Stop and play again to hear it.".into(),
                    );
                }
                continue;
            }
            // Skip clips whose content and dependencies are unchanged so
            // unedited scripted clips are not refused and unedited random clips
            // are not re-rolled.
            if clip_ids.is_none()
                && known_fingerprints.get(id) == Some(&fingerprint)
                && known_used_targets
                    .get(id)
                    .is_some_and(|used| used.iter().all(verified))
            {
                batch.unchanged_clip_ids.insert(id.to_owned());
                batch.fingerprints.insert(id.to_owned(), fingerprint);
                if let Some(used) = known_used_targets.get(id) {
                    batch.used_targets.insert(id.to_owned(), used.clone());
                }
                continue;
            }
            let layer = data.score.clip_track(group, track);
            let mut runtimes = BTreeSet::new();
            if let Err(err) = data.score.clip_runtimes(object, layer, &mut runtimes) {
                refuse(&mut batch, err.message);
                continue;
            }
            if let Some(runtime) = runtimes.iter().next() {
                refuse(
                    &mut batch,
                    format!("needs a {runtime} script runtime. Stop and play again to hear it."),
                );
                continue;
            }
            let track_instrument = track_instrument_strings.get(track).map(String::as_str);
            let mut session = Session {
                live_seed: Some(0),
                ..Default::default()
            };
            let generated = data.score.launch_events_allow_empty(
                object,
                layer,
                track_instrument,
                &all_targets,
                &mut session,
            );
            let (length_beats, events) = match generated {
                Ok(pair) => pair,
                Err(err) => {
                    refuse(&mut batch, err.message);
                    continue;
                }
            };
            if let Some(bad) = events
                .iter()
                .map(|event| event.pfields[0].trunc() as u32)
                .find(|number| !verified(number))
            {
                refuse(
                    &mut batch,
                    format!(
                        "instrument {bad} changed since playback began. Stop and play again to hear it."
                    ),
                );
                continue;
            }
            let looping = mode == ClipMode::Loop;
            if let Err(message) = frames.clip(length_beats, &events, looping) {
                refuse(&mut batch, message.to_owned());
                continue;
            }
            let used: BTreeSet<u32> = events
                .iter()
                .map(|event| event.pfields[0].trunc() as u32)
                .collect();
            batch.fingerprints.insert(id.to_owned(), fingerprint);
            batch.used_targets.insert(id.to_owned(), used);
            batch.updates.push(PreparedClipUpdate {
                clip_id: id.to_owned(),
                scene_id: scene_id.to_owned(),
                clip_name: label.to_owned(),
                track_key,
                length_beats,
                looping,
                events,
            });
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    use crate::project::{
        ArrangementEdit, ClipsEdit, ClipsSlot, NoteProcessorEdit, ProjectOperation,
    };

    fn load(xml: &str) -> ProjectDocument {
        let mut doc = ProjectDocument::default();
        let outcome = doc.load_xml(xml, "clips.blue", "refresh-test");
        assert!(outcome.ok, "{:?}", outcome.diagnostics);
        doc
    }

    fn base_xml(body: &str) -> String {
        format!(
            r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="2" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>Two</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="Track One" uniqueId="t1"/>
        <track name="Track Two" uniqueId="t2"/>
      </tracks>
    </trackLayerGroup>
  </score>
  {body}
</blueData>"##
        )
    }

    #[test]
    fn single_clip_preparation_matches_full_compile_for_generic_piano_pattern_library_and_processor()
     {
        let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="Track One" uniqueId="t1">
          <noteProcessorChain>
            <noteProcessor type="blue.noteProcessor.AddProcessor">
              <pfield>4</pfield><value>10</value>
            </noteProcessor>
          </noteProcessorChain>
        </track>
        <track name="Track Two" uniqueId="t2"/>
      </tracks>
    </trackLayerGroup>
  </score>
  <soundObjectLibrary>
    <soundObject objRefId="lib-1" type="blue.soundObject.GenericScore">
      <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
      <name>LibObj</name><scoreText>i1 0 1 440</scoreText>
    </soundObject>
  </soundObjectLibrary>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c-gen" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>Gen</name><scoreText>i1 0 0.5 220
i1 1 0.5 330</scoreText>
        </soundObject>
      </clip>
      <clip id="c-pat" groupId="group" trackId="t2" mode="oneShot">
        <soundObject type="blue.soundObject.PatternObject">
          <subjectiveDuration>4</subjectiveDuration><startTime>0</startTime>
          <name>Pat</name>
          <patterns><pattern><patternName>Pulse</patternName>
            <patternScore>i1 0 0.1 440 0.2</patternScore>
            <solo>false</solo><values>1000000010000000</values>
          </pattern></patterns>
        </soundObject>
      </clip>
    </scene>
    <scene id="s2" name="Scene 2" color="#404040">
      <clip id="c-inst" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.Instance">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <soundObjectReference soundObjectLibraryID="lib-1"/>
        </soundObject>
      </clip>
      <clip id="c-piano" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.PianoRoll">
          <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
          <subjectiveDuration type="BEATS"><csoundBeats>4</csoundBeats></subjectiveDuration>
          <name>Piano</name><timeBehavior>2</timeBehavior>
          <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; 0.12</noteTemplate>
          <instrumentId>1</instrumentId>
          <scale>
            <scaleName>12-TET</scaleName><baseFrequency>261.6255653005986</baseFrequency><octave>2</octave>
            <ratios><ratio>1</ratio><ratio>1.5</ratio></ratios>
          </scale>
          <pianoNote><octave>0</octave><scaleDegree>0</scaleDegree><start>0</start><duration>1</duration></pianoNote>
        </soundObject>
      </clip>
    </scene>
  </clips>
</blueData>"##;
        let doc = load(xml);
        let (full, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
        let graph = full.compiled_graph.as_ref().unwrap();
        let all_ids: BTreeSet<String> = full.clips.iter().map(|c| c.clip_id.clone()).collect();
        let batch = doc.prepare_clip_updates(graph, Some(&all_ids)).unwrap();
        assert!(batch.refusals.is_empty(), "{:?}", batch.refusals);
        assert_eq!(batch.updates.len(), full.clips.len());
        for full_clip in &full.clips {
            let single = batch
                .updates
                .iter()
                .find(|u| u.clip_id == full_clip.clip_id)
                .unwrap();
            assert_eq!(single.track_key, full_clip.track_key);
            assert_eq!(single.length_beats, full_clip.length_beats);
            assert_eq!(single.looping, full_clip.looping);
            assert_eq!(single.events, full_clip.events);
        }
    }

    #[test]
    fn empty_clip_length_mode_add_remove_and_track_note_processor_updates() {
        let xml = base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>LoopOne</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        );
        let mut doc = load(&xml);
        let (full, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
        let graph = full.compiled_graph.clone().unwrap();

        let slot = ClipsSlot {
            scene_id: "s1".into(),
            group_id: "group".into(),
            track_id: "t1".into(),
        };

        // Remove all notes -> repeats in silence instead of failing.
        let op = ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
            slot: slot.clone(),
            clip_id: "c1".into(),
            text: String::new(),
        }));
        let cleared = doc.submit(op).unwrap().unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(batch.refusals.is_empty(), "{:?}", batch.refusals);
        let c1 = batch.updates.iter().find(|u| u.clip_id == "c1").unwrap();
        assert!(c1.events.is_empty());
        assert_eq!(c1.length_beats, 2.0);
        assert!(c1.looping);

        // Undo restores the note.
        let undone = doc.replay(&cleared.inverse).unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(batch.unchanged_clip_ids.contains("c1"));
        let forced = doc
            .prepare_clip_updates(&graph, Some(&["c1".into()].into_iter().collect()))
            .unwrap();
        assert_eq!(forced.updates[0].events.len(), 1);
        assert_eq!(forced.updates[0].events[0].pfields[3], 440.0);

        // Redo clears it again.
        let redone = doc.replay(&undone.inverse).unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(batch.updates[0].events.is_empty());

        // Undo back to having a note, then switch mode to oneShot.
        doc.replay(&redone.inverse).unwrap();
        let op = ProjectOperation::Clips(doc.clips_patch(ClipsEdit::UpdateClip {
            slot: slot.clone(),
            clip_id: "c1".into(),
            name: None,
            color: None,
            mode: Some(crate::project::ClipMode::OneShot),
        }));
        doc.submit(op).unwrap().unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(!batch.updates[0].looping);

        // Track note processor edit applies to single-clip preparation.
        let layer_target = doc.score_layer_targets()[0].id.clone();
        let patch = doc.note_processor_patch(
            crate::project::NoteProcessorTarget::Layer {
                target: layer_target,
            },
            NoteProcessorEdit::Replace {
                processors: vec![crate::project::NoteProcessor::Add {
                    field: 4,
                    value: 110.,
                }],
                save_preset: None,
            },
        );
        doc.submit(ProjectOperation::NoteProcessors(patch))
            .unwrap()
            .unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(batch.refusals.is_empty(), "{:?}", batch.refusals);
        assert_eq!(batch.updates[0].events[0].pfields[3], 550.0);

        // Remove clip -> absent from present_clip_ids.
        let op = ProjectOperation::Clips(doc.clips_patch(ClipsEdit::ClearCell {
            slot,
            expected: crate::project::ClipsExpected::Clip {
                clip_id: "c1".into(),
            },
        }));
        doc.submit(op).unwrap().unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(!batch.present_clip_ids.contains("c1"));
        assert!(batch.updates.is_empty());
    }

    fn set_instrument_text(doc: &mut ProjectDocument, target: String, text: String) {
        let patch = doc.patch(
            None,
            crate::project::ProjectEdit {
                title: None,
                score_text: None,
                instrument: Some(crate::project::InstrumentEdit {
                    target,
                    text,
                    comment: None,
                    global_orc: None,
                    global_sco: None,
                    always_on: None,
                }),
            },
        );
        doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    }

    #[test]
    fn instrument_identity_mismatch_refuses_only_affected_clip() {
        let xml = base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>ClipA</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
      <clip id="c2" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>ClipB</name><scoreText>i2 0 1 330</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        );
        let mut doc = load(&xml);
        let (full, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
        let graph = full.compiled_graph.clone().unwrap();

        // Replace instrument 1 with a new instrument using the SAME number 1:
        // identity differs -> c1 refused naming ClipA, while c2 STILL updates!
        let inst1 = doc.instrument_targets()[0].id.clone();
        doc.submit(ProjectOperation::Arrangement(
            doc.arrangement_patch(ArrangementEdit::Remove { target: inst1 }),
        ))
        .unwrap()
        .unwrap();
        doc.submit(ProjectOperation::Arrangement(
            doc.arrangement_patch(ArrangementEdit::AddAt { id: "1".into() }),
        ))
        .unwrap()
        .unwrap();
        let new_inst1 = doc
            .instrument_targets()
            .into_iter()
            .find(|t| t.arrangement_id == "1")
            .unwrap()
            .id;
        set_instrument_text(&mut doc, new_inst1, "out oscil 0.3, p4".into());

        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.refusals.len(), 1, "{:?}", batch.refusals);
        assert!(
            batch.refusals[0].reason.contains("ClipA"),
            "{:?}",
            batch.refusals
        );
        assert!(batch.unchanged_clip_ids.contains("c2"));
        let forced = doc
            .prepare_clip_updates(&graph, Some(&["c2".into()].into_iter().collect()))
            .unwrap();
        assert_eq!(forced.updates.len(), 1);
        assert_eq!(forced.updates[0].clip_id, "c2");
    }

    #[test]
    fn instrument_body_edit_does_not_block_clip_updates_and_scripted_clips_run_no_script() {
        let xml = base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>GoodClip</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
      <clip id="c-script" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="false">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>ScriptedClip</name><javaScriptCode>throw new Error("must not run");</javaScriptCode>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        );
        let mut doc = load(&xml);
        // Compile a graph from a version without the scripted clip.
        let base_doc = load(&base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>GoodClip</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        ));
        let (full, _) = base_doc.prepare_clips(false, ClipHost::default()).unwrap();
        let mut graph = full.compiled_graph.clone().unwrap();
        graph.document = doc.document_id().to_owned();

        // Prepare against doc that has a scripted clip: NO script runs,
        // ScriptedClip is refused naming it, while GoodClip still prepares!
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.refusals.len(), 1, "{:?}", batch.refusals);
        assert!(
            batch.refusals[0].reason.contains("ScriptedClip"),
            "{:?}",
            batch.refusals
        );
        assert!(batch.refusals[0].reason.contains("javascript"));
        assert!(batch.unchanged_clip_ids.contains("c1"));

        // Editing instrument 1's body text (same identity, same number) does
        // NOT hold back clip note updates.
        let inst1 = doc.instrument_targets()[0].id.clone();
        set_instrument_text(&mut doc, inst1, "out oscil 0.4, p4".into());
        let slot = ClipsSlot {
            scene_id: "s1".into(),
            group_id: "group".into(),
            track_id: "t1".into(),
        };
        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot,
                clip_id: "c1".into(),
                text: "i1 0 1 880".into(),
            },
        )))
        .unwrap()
        .unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.updates.len(), 1);
        assert_eq!(batch.updates[0].clip_id, "c1");
        assert_eq!(batch.updates[0].events[0].pfields[3], 880.0);

        // Tempo change refuses every clip naming it.
        let mut changed_tempo = graph.clone();
        changed_tempo.tempo_bpm = 90.0;
        let batch = doc.prepare_clip_updates(&changed_tempo, None).unwrap();
        assert!(batch.updates.is_empty());
        assert_eq!(batch.refusals.len(), 2);
        assert!(batch.refusals.iter().any(|r| r.reason.contains("GoodClip")));
        assert!(
            batch
                .refusals
                .iter()
                .any(|r| r.reason.contains("ScriptedClip"))
        );
    }

    #[test]
    fn track_instrument_add_replace_and_clear_refuse_every_clip_on_that_track() {
        use crate::project::{LayerEdit, TrackInstrumentKind};

        let xml = base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>TrackOneClip</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
      <clip id="c2" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>TrackTwoClip</name><scoreText>i2 0 1 330</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        );
        let mut doc = load(&xml);
        let (full, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
        let graph = full.compiled_graph.clone().unwrap();
        let layer1 = doc.score_layer_targets()[0].id.clone();

        // Adding a Track instrument to t1 refuses TrackOneClip (naming it)
        // while TrackTwoClip remains clean.
        let added = doc
            .submit(ProjectOperation::Layer(doc.layer_patch(
                layer1.clone(),
                LayerEdit::NewInstrument {
                    instrument: TrackInstrumentKind::Generic,
                },
            )))
            .unwrap()
            .unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.refusals.len(), 1, "{:?}", batch.refusals);
        assert!(
            batch.refusals[0].reason.contains("TrackOneClip"),
            "{:?}",
            batch.refusals
        );

        // Give the new Track instrument body code so it compiles, then clear
        // and recreate with the SAME kind (different replacement mark!) -> refused!
        let _ = added;
        set_instrument_text(&mut doc, layer1.clone(), "out oscil 0.2, p4".into());
        let (full2, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
        let graph2 = full2.compiled_graph.clone().unwrap();
        doc.submit(ProjectOperation::Layer(
            doc.layer_patch(layer1.clone(), LayerEdit::ClearInstrument),
        ))
        .unwrap()
        .unwrap();
        // Cleared -> refused!
        let cleared_batch = doc.prepare_clip_updates(&graph2, None).unwrap();
        assert_eq!(
            cleared_batch.refusals.len(),
            1,
            "{:?}",
            cleared_batch.refusals
        );
        assert!(cleared_batch.refusals[0].reason.contains("TrackOneClip"));

        // Recreated with SAME kind (different replacement mark!) -> still refused!
        doc.submit(ProjectOperation::Layer(doc.layer_patch(
            layer1,
            LayerEdit::NewInstrument {
                instrument: TrackInstrumentKind::Generic,
            },
        )))
        .unwrap()
        .unwrap();
        let replaced_batch = doc.prepare_clip_updates(&graph2, None).unwrap();
        assert_eq!(
            replaced_batch.refusals.len(),
            1,
            "{:?}",
            replaced_batch.refusals
        );
        assert!(replaced_batch.refusals[0].reason.contains("TrackOneClip"));
    }

    #[test]
    fn unedited_scripted_clip_is_skipped_and_clip_only_processor_classifies_as_clips() {
        let xml = base_xml(
            r##"<clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c-gen" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>Gen</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
      <clip id="c-script" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="false">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>ScriptedClip</name><javaScriptCode>score = 'i1 0 1 440';</javaScriptCode>
        </soundObject>
      </clip>
    </scene>
  </clips>"##,
        );
        let mut doc = load(&xml);
        let mut reply = |_: crate::project::HostRequest| {
            Ok(HostReply::Text {
                text: "i1 0 1 440".into(),
            })
        };
        let (full, _) = doc
            .prepare_clips(
                false,
                ClipHost {
                    javascript: true,
                    callback: Some(&mut reply),
                    ..Default::default()
                },
            )
            .unwrap();
        let graph = full.compiled_graph.clone().unwrap();

        // Edit only c-gen: unedited ScriptedClip is skipped via fingerprint
        // (NO bogus refusal, NO script executed!).
        let slot = ClipsSlot {
            scene_id: "s1".into(),
            group_id: "group".into(),
            track_id: "t1".into(),
        };
        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot,
                clip_id: "c-gen".into(),
                text: "i1 0 1 880".into(),
            },
        )))
        .unwrap()
        .unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert!(batch.refusals.is_empty(), "{:?}", batch.refusals);
        assert!(batch.unchanged_clip_ids.contains("c-script"));
        assert_eq!(batch.updates.len(), 1);
        assert_eq!(batch.updates[0].clip_id, "c-gen");

        // Track note processor edit on a clip-only Track (no Score objects)
        // classifies as LiveEdit::Clips (no false next-Play notice).
        let layer1 = doc.score_layer_targets()[0].id.clone();
        let patch = doc.note_processor_patch(
            crate::project::NoteProcessorTarget::Layer { target: layer1 },
            NoteProcessorEdit::Replace {
                processors: vec![crate::project::NoteProcessor::Add {
                    field: 4,
                    value: 10.,
                }],
                save_preset: None,
            },
        );
        let change = doc
            .submit(ProjectOperation::NoteProcessors(patch))
            .unwrap()
            .unwrap();
        assert_eq!(
            change.inverse.live_edit(),
            Some(crate::project::LiveEdit::Clips)
        );
    }

    #[test]
    fn replace_shared_classifies_clip_only_library_as_clips_and_score_referenced_as_none() {
        use crate::project::SelectionEdit;

        let shared_xml = |freq: f64| {
            format!(
                r#"<soundObject type="blue.soundObject.GenericScore">
  <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
  <name>Shared</name><scoreText>i1 0 1 {freq}</scoreText>
</soundObject>"#
            )
        };
        let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="ClipOnly" uniqueId="t1"/>
        <track name="HasScore" uniqueId="t2">
          <soundObject type="blue.soundObject.Instance">
            <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
            <soundObjectReference soundObjectLibraryID="score-lib"/>
          </soundObject>
        </track>
      </tracks>
    </trackLayerGroup>
  </score>
  <soundObjectLibrary>
    <soundObject objRefId="lib-1" type="blue.soundObject.GenericScore">
      <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
      <name>ClipDash</name><scoreText>i1 0 1 440</scoreText>
    </soundObject>
    <soundObject objRefId="lib_1" type="blue.soundObject.GenericScore">
      <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
      <name>ClipUnderscore</name><scoreText>i1 0 1 330</scoreText>
    </soundObject>
    <soundObject objRefId="score-lib" type="blue.soundObject.GenericScore">
      <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
      <name>ScoreShared</name><scoreText>i1 0 1 220</scoreText>
    </soundObject>
  </soundObjectLibrary>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.Instance">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <soundObjectReference soundObjectLibraryID="lib-1"/>
        </soundObject>
      </clip>
      <clip id="c2" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.Instance">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <soundObjectReference soundObjectLibraryID="lib_1"/>
        </soundObject>
      </clip>
    </scene>
  </clips>
</blueData>"##;
        let mut doc = load(xml);
        for lib_id in ["lib-1", "lib_1"] {
            let patch = doc.selection_patch(SelectionEdit::ReplaceShared {
                id: lib_id.into(),
                xml: shared_xml(880.),
            });
            let change = doc
                .submit(ProjectOperation::Selection(patch))
                .unwrap()
                .unwrap();
            assert_eq!(
                change.inverse.live_edit(),
                Some(crate::project::LiveEdit::Clips),
                "expected LiveEdit::Clips for clip-only library id {lib_id}"
            );
        }
        let patch = doc.selection_patch(SelectionEdit::ReplaceShared {
            id: "score-lib".into(),
            xml: shared_xml(660.),
        });
        let change = doc
            .submit(ProjectOperation::Selection(patch))
            .unwrap()
            .unwrap();
        assert_eq!(change.inverse.live_edit(), None);
    }
}
