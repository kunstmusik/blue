//! Realtime, disk, playback and Blue Live CSD generation. No engine or filesystem access.
//! Follows @blue/data blue-data/csd-policy.ts and csd-parameter-score.ts (MIT).
mod live_mixer;
mod meters;
pub(in crate::project) use live_mixer::Strips;
pub use live_mixer::{
    AutomatedLauncherBinding, DynamicMixerKind, DynamicMixerTarget, LiveMixerCandidate,
    LiveMixerDelay, LiveMixerGain, LiveMixerGainAutomation, LiveMixerInput, LiveMixerLane,
    LiveMixerPrivateGainOwner, LiveMixerProcessor, LiveMixerRouteSend, LiveMixerRouteStrip,
    LiveMixerRoutingBinding, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingOwners, LiveMixerRoutingStartup, LiveMixerStartup, LiveMixerStateful,
    MAX_LIVE_MIXER_PROCESSORS, PreparedAutomatedLauncher,
};
mod orchestra;
mod playback;
pub(in crate::project) use playback::clip_requirements;
mod tempo;
pub use meters::{MeterBindingMap, MeterChannelBinding, MeterChannelKind};
pub(super) use orchestra::{CompiledVoice, mixer_calls, runs_once, track_clip_output};
pub use playback::{
    BlueX7Binding, ChannelPannerBinding, ClipHost, ClipUpdateBatch, ClipUpdateRefusal,
    CompiledClipGraph, CompiledInstrument, CompiledTrackInstrument, GateLocator,
    LiveOrchestraOwner, LiveOrchestraOwnerChange, LiveOrchestraPlan, MidiInstrumentTarget,
    MixerGate, MixerGateBindings, PannerBindings, PlaybackParameter, PreparedClip,
    PreparedClipEvent, PreparedClipScore, PreparedClipUpdate, PreparedTrackEvent,
    PreparedTrackScore, PreparedTrackStretch, RenderCsdResult, RuntimeScoreCsd, ScheduledNoteMove,
    ScheduledScore, ScheduledScoreEvent, ScheduledTempoPoint, SharedLiveOrchestraPlan,
    SharedOrchestraBank, SharedOrchestraMove, SharedOrchestraOwnerChange, StringChannelBinding,
};
pub(super) use playback::{authored_tempo, gates::GateHistory, running_gates};

// Keep the CSD banner independent of the project XML format.
const GENERATOR_VERSION: &str = "2.10.1";

/// What the pass prints when an effect that was off fails to start.
pub const EFFECT_FAILED: &str =
    "Blue: an effect could not start. It stays bypassed until the next Play.";

use super::{
    BlueData, ProjectDocument, java_double,
    properties::{Properties, channel_count, valid_block_size, valid_positive_number},
};
use std::{
    collections::HashMap,
    fmt::{self, Write},
};

/// A generation failure associated with the responsible part of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub path: &'static str,
    pub message: String,
}

impl CompileError {
    pub(super) fn new(path: &'static str, message: impl Into<String>) -> Self {
        Self {
            path,
            message: message.into(),
        }
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

impl std::error::Error for CompileError {}

/// Explicit generation requests for a disposable CSD.
#[derive(Debug, Clone, Copy, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct CsdOptions {
    /// Generate mixer output taps for realtime, Playback or Blue Live.
    /// This request is independent of the saved mixer presentation settings.
    pub emit_metering: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Realtime,
    Disk,
    Playback,
    Live,
}

impl ProjectDocument {
    pub fn compile_with_host<'a>(
        &self,
        disk: bool,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.compile_with_host_options(disk, false, host)
    }

    /// Enable typed PythonProcessor requests only when the host supports them.
    pub fn compile_with_host_options<'a>(
        &self,
        disk: bool,
        python_processor: bool,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.compile_with_host_audio_layout(disk, python_processor, &HashMap::new(), host)
    }

    /// Seed layout for clips outside the render range. Playback still resolves
    /// each rendered clip through the host and uses the fresh count.
    pub fn compile_with_host_audio_layout<'a>(
        &self,
        disk: bool,
        python_processor: bool,
        channels: &HashMap<String, u32>,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.compile_with_host_audio_layout_and_options(
            disk,
            python_processor,
            channels,
            CsdOptions::default(),
            host,
        )
        .map(|result| result.csd_text)
    }

    /// Compile the standalone score using host services and return its meter bindings.
    /// The CSD carries the same score and initial controls as the string-only method.
    pub fn compile_with_host_audio_layout_and_options<'a>(
        &self,
        disk: bool,
        python_processor: bool,
        channels: &HashMap<String, u32>,
        options: CsdOptions,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<RenderCsdResult, CompileError> {
        let profile = if disk {
            Profile::Disk
        } else {
            Profile::Realtime
        };
        self.compile_host_profile(profile, python_processor, channels, options, host)
            .map(|(render, _)| render)
    }

    /// Compile one ordinary playback pass with the supplied host services.
    /// Its Score, controls, clock and meters all come from this compilation.
    pub fn compile_playback_with_host<'a>(
        &self,
        python_processor: bool,
        channels: &HashMap<String, u32>,
        options: CsdOptions,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<super::EnginePlan, CompileError> {
        let (playback, recordings) = self.compile_host_profile(
            Profile::Playback,
            python_processor,
            channels,
            options,
            host,
        )?;
        let mut plan = self.bind_engine_plan(playback)?;
        plan.track_recordings = recordings;
        Ok(plan)
    }

    fn compile_host_profile<'a>(
        &self,
        profile: Profile,
        python_processor: bool,
        channels: &HashMap<String, u32>,
        options: CsdOptions,
        host: &'a mut super::CompileHost<'a>,
    ) -> Result<(RenderCsdResult, HashMap<String, super::HostReply>), CompileError> {
        let project = self.compilable()?;
        let mut session = super::host::Session {
            callback: Some(host),
            python_processor,
            track_channels: HashMap::new(),
            resolved_audio: HashMap::new(),
            ..Default::default()
        };
        project
            .score
            .on_load(project.live.sounds(), &mut session, true)?;
        // Only an engine pass compiles this way.
        let switches = profile == Profile::Playback;
        let render = project.compile_session(profile, options, &mut session, channels, switches)?;
        // Keep the actual playback resolution, never a layout hint. A
        // symlink may be retargeted between compilation and preparation.
        let recordings = session
            .resolved_audio
            .into_iter()
            .filter_map(|(file, (path, sample_rate, frames))| {
                let channels = *session.track_channels.get(&file)?;
                Some((
                    file,
                    super::HostReply::Audio {
                        path,
                        channels,
                        sample_rate,
                        frames,
                    },
                ))
            })
            .collect();
        Ok((render, recordings))
    }

    pub(super) fn compilable(&self) -> Result<&BlueData, CompileError> {
        if self.load_failed {
            return Err(CompileError::new(
                "/blueData",
                "The latest project load failed. Reload a valid project before compiling.",
            ));
        }
        self.project()
            .ok_or_else(|| CompileError::new("/blueData", "No project loaded."))
    }

    /// Build a realtime snapshot only if the latest load succeeded.
    pub fn to_csd(&self) -> Result<String, CompileError> {
        self.compilable()?.to_csd()
    }

    /// Build a standalone realtime CSD and its requested meter bindings.
    pub fn to_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compilable()?.to_csd_with_options(options)
    }

    /// Build a disk-render snapshot only if the latest load succeeded.
    pub fn to_disk_csd(&self) -> Result<String, CompileError> {
        self.compilable()?.to_disk_csd()
    }

    /// Build a disk-render CSD. Disk always suppresses meter generation.
    pub fn to_disk_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compilable()?.to_disk_csd_with_options(options)
    }
}

impl BlueData {
    /// Generate an owned realtime CSD without executing code or changing this model.
    pub fn to_csd(&self) -> Result<String, CompileError> {
        self.to_csd_with_options(CsdOptions::default())
            .map(|result| result.csd_text)
    }

    /// Generate a standalone realtime CSD and its requested meter bindings.
    pub fn to_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compile(Profile::Realtime, options)
    }

    /// Use the disk audio settings and optionally render the entire project.
    pub fn to_disk_csd(&self) -> Result<String, CompileError> {
        self.to_disk_csd_with_options(CsdOptions::default())
            .map(|result| result.csd_text)
    }

    /// Generate a disk-render CSD. Disk always suppresses meter generation.
    pub fn to_disk_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compile(Profile::Disk, options)
    }

    fn compile(
        &self,
        profile: Profile,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compile_session(
            profile,
            options,
            &mut super::host::Session::default(),
            &HashMap::new(),
            false,
        )
    }
    /// The ordinary playback CSD with the closed gates an engine pass needs.
    pub(super) fn engine_playback_csd(&self) -> Result<RenderCsdResult, CompileError> {
        self.compile_session(
            Profile::Playback,
            CsdOptions::default(),
            &mut super::host::Session::default(),
            &HashMap::new(),
            true,
        )
    }

    fn compile_session(
        &self,
        profile: Profile,
        options: CsdOptions,
        session: &mut super::host::Session<'_>,
        layout: &HashMap<String, u32>,
        switches: bool,
    ) -> Result<RenderCsdResult, CompileError> {
        let props = &self.properties;
        let (start, end) = if profile == Profile::Disk && props.disk_entire {
            (0.0, -1.0)
        } else {
            // Legacy equal endpoints denote an open range for both notes and tempo.
            (
                self.render_start,
                if self.render_end > self.render_start {
                    self.render_end
                } else {
                    -1.
                },
            )
        };
        let (header, count) = audio_header(props, profile)?;
        if self.mixer.enabled && self.mixer.panning && count > 2 {
            return Err(CompileError::new(
                "/blueData/projectProperties",
                format!(
                    "Unsupported project output channel count ({count}). Mixer panning requires mono or stereo output."
                ),
            ));
        }
        let mut arrangement = std::borrow::Cow::Borrowed(&self.assignment);
        self.prepare_track_instruments(&mut arrangement)?;
        let timeline = if profile == Profile::Live {
            None
        } else {
            let tables = self.timeline_table_numbers(&arrangement);
            let rate = if profile == Profile::Disk {
                &props.disk_sample_rate
            } else {
                &props.sample_rate
            };
            let sample_rate = rate
                .trim()
                .parse()
                .expect("validated audio header sample rate");
            Some(self.score.render_timeline(
                start,
                end,
                Some(&self.mixer),
                Some((&mut arrangement, tables)),
                session,
                (count, sample_rate),
            )?)
        };
        // Timeline generation appends private voices. Allocate controls and
        // merge local opcodes in the same order as the rendered orchestra.
        let (arrangement, opcodes) = self.compile_opcodes(arrangement, Some(session))?;
        let mono_tracks = if self.mixer.enabled && self.mixer.panning && count == 2 {
            // Layout hints for clips outside this render can guide stock pan
            // generation. They must never become Track observations, even
            // when a different SoundObject resolves the same path.
            if layout.is_empty() {
                self.mono_track_associations(&session.track_channels)
            } else {
                let mut channels = session.track_channels.clone();
                for (path, count) in layout {
                    channels.entry(path.clone()).or_insert(*count);
                }
                self.mono_track_associations(&channels)
            }
        } else {
            Default::default()
        };
        self.validate_automation_bindings(&arrangement)?;
        let render = |opcodes, stub| {
            orchestra::render(
                &arrangement,
                &self.mixer,
                opcodes,
                orchestra::OutputLayout {
                    count,
                    mono_tracks: &mono_tracks,
                    emit_metering: profile != Profile::Disk && options.emit_metering,
                    switches,
                    stub,
                    definitions: &self.global_orc,
                },
                profile == Profile::Disk,
                start,
                false,
            )
        };
        let original = opcodes.clone();
        let mut instruments = render(opcodes, false)?;
        let opcodes = opcode_section(&instruments.opcodes.render(), &instruments.effect_opcodes);
        let mut generated_tables = String::new();
        let (score, prelude) = if let Some(mut notes) = timeline {
            generated_tables = std::mem::take(&mut notes.generated_tables);
            if super::TableNumbers::conflicts_with_globals(
                &generated_tables,
                &instruments.global_sco,
                &instruments.global_orc,
            ) {
                return Err(CompileError::new(
                    "/blueData/score",
                    "LineObject table conflicts with a private instrument global.",
                ));
            }
            if notes.stretched_audio
                && [&self.tables, &self.global_sco, &instruments.global_sco]
                    .into_iter()
                    .any(|score| !super::TableNumbers::static_audio_score_tables(score))
            {
                return Err(CompileError::new(
                    "/blueData/score",
                    "AudioClip stretching requires explicit integer Score table numbers.",
                ));
            }
            if super::TableNumbers::audio_conflicts_with_globals(
                &notes.stretch_tables,
                &instruments.global_sco,
                &instruments.global_orc,
            ) {
                return Err(CompileError::new(
                    "/blueData/score",
                    "AudioClip table conflicts with a private instrument global.",
                ));
            }
            (
                self.timeline_score(&mut instruments, start, end, profile, notes)?,
                &instruments.prelude,
            )
        } else {
            (
                self.live_score(&mut instruments, &arrangement)?,
                &instruments.live_prelude,
            )
        };
        let mut global = self.global_orc.clone();
        if profile != Profile::Live
            && !global.is_empty()
            && !global.ends_with('\n')
            && !prelude.is_empty()
        {
            global.push('\n');
        }
        global.push_str(prelude);
        let mut output = project_info(props);
        output.push_str("<CsoundSynthesizer>\n\n<CsInstruments>\n");
        for section in [
            header.as_str(),
            &global,
            if profile == Profile::Live {
                &instruments.live_global_orc
            } else {
                &instruments.global_orc
            },
            &opcodes,
        ] {
            output.push_str(section);
            output.push_str("\n\n");
        }
        let live_mixer = (profile == Profile::Playback)
            .then_some(instruments.live_mixer.take())
            .flatten()
            .map(|layout| layout.offset(output.len()));
        output.push_str(&instruments.body);
        output.push_str("\n\n</CsInstruments>\n\n<CsScore>\n\n");
        output.push_str(&self.tables);
        if !generated_tables.is_empty() {
            if !self.tables.is_empty() {
                output.push('\n');
            }
            output.push_str(&generated_tables);
        }
        output.push_str("\n\n");
        output.push_str(&score);
        output.push_str("\n\n</CsScore>\n\n</CsoundSynthesizer>");
        let mut result = RenderCsdResult::new(output);
        if !instruments.closed_effects.is_empty() {
            let stubbed = render(original, true)?;
            result.stubbed = Some(playback::Stubbed {
                from: opcodes,
                to: opcode_section(&stubbed.opcodes.render(), &stubbed.effect_opcodes),
                effects: std::mem::take(&mut instruments.closed_effects),
                applied: false,
            });
        }
        if matches!(profile, Profile::Playback | Profile::Live) {
            self.bind_playback(&mut result, &arrangement, &instruments, profile)?;
        }
        result.live_mixer = live_mixer;
        result.voices = std::mem::take(&mut instruments.voices);
        result.udos = instruments.opcodes.definitions().to_vec();
        result.meter_binding_map = instruments.meter_binding_map;
        result.string_channels = std::mem::take(&mut instruments.string_channels);
        Ok(result)
    }

    fn prepare_track_instruments(
        &self,
        arrangement: &mut std::borrow::Cow<'_, super::instrument::Arrangement>,
    ) -> Result<(), CompileError> {
        let mut instruments = self
            .score
            .track_instruments()
            .filter(|(_, voice)| voice.enabled());
        let Some(first) = instruments.next() else {
            return Ok(());
        };
        // Disabled authored assignments still reserve their numeric IDs.
        let mut last = arrangement
            .iter()
            .filter_map(|a| a.number())
            .max()
            .unwrap_or(0);
        let arrangement = arrangement.to_mut();
        for (track, voice) in std::iter::once(first).chain(instruments) {
            last = last
                .checked_add(1)
                .filter(|&id| id < u32::MAX)
                .ok_or_else(|| {
                    CompileError::new(
                        "/blueData/score/trackLayerGroup",
                        "Track instrument ID overflow.",
                    )
                })?;
            arrangement.append_track(last, track, voice);
        }
        Ok(())
    }

    fn timeline_score(
        &self,
        instruments: &mut orchestra::Orchestra,
        start: f64,
        end: f64,
        profile: Profile,
        mut notes: super::score::RenderedNotes,
    ) -> Result<String, CompileError> {
        if notes.qualified_track_audio || notes.stretched_audio {
            for (path, score) in [
                ("/blueData/tables", self.tables.as_str()),
                ("/blueData/globalOrcSco/globalSco", self.global_sco.as_str()),
                ("/blueData/arrangement", instruments.global_sco.as_str()),
            ] {
                if !uses_project_track_clock(score) {
                    return Err(CompileError::new(
                        path,
                        "AudioClip playback requires the project tempo map and a single Score section.",
                    ));
                }
            }
            let points = self.score.timing.active_tempos();
            if matches!(points, [first, next, ..]
                if start < first.beat && first.curve == crate::time::Curve::Linear
                    && first.bpm != next.bpm)
            {
                return Err(CompileError::new(
                    "/blueData/score/timeContext/tempoMap",
                    "AudioClip playback cannot start before the first point of a tempo ramp.",
                ));
            }
        }
        if end > start {
            let id = instruments.append_end_marker();
            notes
                .lines
                .push(format!("i{id}\t{}\t0.1", java_double(end - start)));
            notes.duration = notes.duration.max(end - start + 0.1);
        }
        let tempos = if profile == Profile::Playback
            && instruments.global_sco.trim().is_empty()
            && playback::standalone_tempo(&self.global_sco)
        {
            &[][..]
        } else {
            self.score.timing.active_tempos()
        };
        // The launcher starts with zero duration. Remember substitutions in
        // either Global Score after instrument expansion, before replacing them.
        if let Some(layout) = &mut instruments.live_mixer {
            layout.uses_score_duration = self.global_sco.contains("<TOTAL_DUR>")
                || instruments.global_sco.contains("<TOTAL_DUR>");
        }
        let global_sco = tempo::global_score(
            &self.global_sco,
            &instruments.global_sco,
            tempos,
            start,
            end,
            notes.duration,
        )?;
        instruments.finish_mixer(&mut notes.lines, &mut notes.duration)?;
        let mut score = format!("{}\n\n", global_sco.trim_end());
        for line in notes.lines {
            writeln!(score, "{line}").unwrap();
        }
        score.push('e');
        Ok(score)
    }
}

fn uses_project_track_clock(score: &str) -> bool {
    // Authored events and tables do not change the project clock. Qualify
    // only single-line score text with no preprocessing or section control.
    score.split(['\r', '\n']).all(|line| {
        let line = line.trim_start_matches([' ', '\t']);
        line.is_empty()
            || line.starts_with([';', 'c'])
            || line.starts_with("//")
            || (line.starts_with(['i', 'f'])
                && !line.contains(['#', '$', '\\', '{', '}', '<', '\0'])
                && closed_inline_comments(line)
                && line.bytes().filter(|&byte| byte == b'"').count() % 2 == 0)
    })
}

// Table numbers can follow an inline comment, as in f/*name*/1.
// A comment spanning lines could hide a clock or a section statement.
fn closed_inline_comments(mut line: &str) -> bool {
    while let Some((_, tail)) = line.split_once("/*") {
        let Some((_, rest)) = tail.split_once("*/") else {
            return false;
        };
        line = rest;
    }
    true
}

fn opcode_section(project: &str, effects: &str) -> String {
    let mut text = project.trim().to_string();
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(effects);
    text
}

fn project_info(props: &Properties) -> String {
    let notes = props.notes.replace('\n', "\n; ");
    format!(
        ";\n; \"{}\"\n; by {}\n;\n; {notes}\n;\n; Generated by blue {GENERATOR_VERSION} (http://blue.kunstmusik.com)\n;\n\n",
        props.title, props.author
    )
}

// Editable XML settings are strings. Validate the active profile here so
// an invalid disk setting cannot disable a valid realtime preview or vice versa.
fn audio_header(p: &Properties, profile: Profile) -> Result<(String, u32), CompileError> {
    let (rate, block, channels, scale) = match profile {
        Profile::Realtime | Profile::Playback | Profile::Live => (
            &p.sample_rate,
            &p.ksmps,
            &p.channels,
            p.use_zero_db.then_some(&p.zero_db),
        ),
        Profile::Disk => (
            &p.disk_sample_rate,
            &p.disk_ksmps,
            &p.disk_channels,
            p.disk_use_zero_db.then_some(&p.disk_zero_db),
        ),
    };
    let invalid = |name: &str, value: &str| {
        let kind = if profile == Profile::Disk {
            "disk"
        } else {
            "realtime"
        };
        CompileError::new(
            "/blueData/projectProperties",
            format!("Invalid {kind} {name} value {value:?}."),
        )
    };
    if !valid_positive_number(rate) {
        return Err(invalid("sample rate", rate));
    }
    let count = channel_count(channels).ok_or_else(|| invalid("channel count", channels))?;
    if !valid_block_size(block, count) {
        return Err(invalid("ksmps", block));
    }
    let mut header = format!("sr={rate}\nksmps={block}\nnchnls={count}");
    if let Some(value) = scale {
        if !valid_positive_number(value) {
            return Err(invalid("0dbfs", value));
        }
        write!(header, "\n0dbfs={value}").unwrap();
    }
    Ok((header, count))
}
