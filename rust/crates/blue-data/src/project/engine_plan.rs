//! Bind an ordinary playback pass to its authored controls and audible clock.
//! The numeric projection remains the Electron-compatible result. For the
//! elapsed-time protocol see native/blue-engine/README.md and the MIT
//! @blue/data automation/parameter-runtime.ts reference.
use super::bsb::KnobIdentity;
use super::csd::Strips;
use super::{
    AutomationParameter, CompileError, PlaybackParameter, ProjectDocument, RenderCsdResult,
    csd::authored_tempo, editing::identity::NodeId, instrument::envelope::Envelope,
    mixer::Resolution, score::machine::ownership::MachineSource,
};
use crate::time::{TempoMap, TempoPoint};
use serde::Serialize;
use std::sync::Mutex;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

mod live;
mod machine;
mod stock;
pub use live::{
    EngineAutomationValue, EngineLiveState, EngineLiveUpdate, EngineManualValue, LiveControlError,
};
pub(in crate::project) use live::{add_initializer, replace_initializers};
use machine::MachineCode;
pub use machine::{MachineApplyReport, MachineAudioSource, MachineReplacement};
pub use stock::StockScore;

const CLOCK_PATH: &str = "/blueData/score";
const CONTROL_PATH: &str = "/blueData";

// A saved selector is a literal in the generated orchestra. Its paired
// gain must never be exposed as an independent live writer, even if a
// later edit removes the selector from the authored interface.
// Check the current interface too. A newly enabled selector can
// coexist with an older ordinary writer until the pass is replaced.
// Even an invalid selector must keep its paired controls together.
fn selector_parameters(project: &super::BlueData) -> impl Iterator<Item = &str> {
    project
        .mixer
        .channels()
        .flat_map(|(_, channel)| channel.chains.iter().flatten())
        .filter_map(|entry| match entry {
            super::mixer::Entry::Effect(effect) if effect.interface.requires_string_channels() => {
                Some(effect)
            }
            _ => None,
        })
        .flat_map(|effect| effect.parameters.iter().map(|p| p.id.as_str()))
}

fn knob_bindings(project: &super::BlueData) -> HashMap<String, KnobIdentity> {
    let mut knobs = HashMap::new();
    let mut record = |parameter: &str, widget| {
        knobs.insert(parameter.to_owned(), widget);
    };
    let assignments = project.assignment.iter().map(|a| &a.instrument);
    let tracks = project
        .score
        .instrument_track_layers()
        .filter_map(|(_, _, _, _, layer)| layer.instrument.as_deref());
    for instrument in assignments.chain(tracks) {
        if let Some(interface) = instrument.automation_interface() {
            interface
                .root
                .visit_knob_bindings(instrument.parameters(), &mut record);
        }
    }
    for (_, channel) in project.mixer.channels() {
        for entry in channel.chains.iter().flatten() {
            if let super::mixer::Entry::Effect(effect) = entry
                && !effect.parameters.is_empty()
            {
                effect
                    .interface
                    .root
                    .visit_knob_bindings(&effect.parameters, &mut record);
            }
        }
    }
    knobs
}

#[derive(Debug, Clone)]
pub(super) struct GuardedGain {
    pub(super) binding: super::csd::LiveMixerGain,
    pub(super) owner: String,
    pub(super) channel: String,
    pub(super) clear: bool,
}

/// The original shared writer projection. The graph itself is only needed
/// for startup admission, never to check a knob during playback.
#[derive(Debug)]
pub(super) struct SharedMixerCatalog {
    pub(super) requires_send_automation: bool,
    pub(super) preserves_score: bool,
    pub(super) stamp: u64,
    pub(super) document: String,
    pub(super) revision: u32,
    pub(super) render_start: f64,
    pub(super) controls: Vec<EngineControl>,
    pub(super) parameters: Vec<PlaybackParameter>,
    // Compiled launcher layout only. This does not grant ordinary setting writes.
    pub(super) panners: Option<super::csd::PannerBindings>,
    pub(super) gates: super::MixerGateBindings,
}

/// A single compilation and the host controls qualified against that revision.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnginePlan {
    pub playback: RenderCsdResult,
    pub document: String,
    pub revision: u32,
    pub render_start: f64,
    pub controls: Vec<EngineControl>,
    #[serde(skip)]
    panners: Arc<live::pan::Catalog>,
    #[serde(skip)]
    clock: Arc<PassClock>,
    #[serde(skip)]
    render_end: f64,
    #[serde(skip)]
    clock_source: Arc<ClockSource>,
    #[serde(skip)]
    pub(super) binding_generation: Arc<()>,
    // Keep the original stamp outside the publicly replaceable playback result.
    #[serde(skip)]
    pub(super) stock_mixer_source: Option<u64>,
    // Only prepare_clips can certify the graph paired with a shared Mixer.
    #[serde(skip)]
    pub(super) shared_mixer: Option<Arc<SharedMixerCatalog>>,
    // (Admitted source, current source) after a Machine replacement.
    // Controls may continue on this pass, but startup still needs stock.
    #[serde(skip)]
    pub(super) machine_mixer_source: Option<(u64, u64)>,
    /// The live routing strips of this pass, once prepared.
    #[serde(skip)]
    pub(super) routed: Arc<Mutex<Option<Arc<Strips>>>>,
    #[serde(skip)]
    source_state: super::HistoryState,
    #[serde(skip)]
    publication: super::Publication,
    /// The Track and assignment instruments this pass was compiled with, by control owner.
    #[serde(skip)]
    instrument_marks: Arc<HashMap<String, NodeId>>,
    /// Both parameter and widget IDs may be reused after removing a knob.
    #[serde(skip)]
    knob_bindings: Arc<HashMap<String, KnobIdentity>>,
    #[serde(skip)]
    compiled_selector_gains: Arc<HashSet<String>>,
    #[serde(skip)]
    pub(super) guarded_gain: Option<Arc<GuardedGain>>,
    #[serde(skip)]
    pub(super) track_recordings: std::collections::HashMap<String, super::HostReply>,
    #[serde(skip)]
    live_only: bool,
    /// Authored owners of the private Machine controls, by their channel ID.
    #[serde(skip)]
    machines: Arc<HashMap<String, MachineChannel>>,
    /// What the pass was given for each Machine, for replacing it.
    #[serde(skip)]
    machine_code: Arc<MachineCode>,
}

#[derive(Debug)]
struct MachineChannel {
    source: MachineSource,
    placement: NodeId,
    parameter: String,
    envelope: Option<Envelope>,
}

/// The authored owner of one private Machine channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineChannelOwner {
    pub channel: String,
    /// The placement of the Machine, or `shared:{definition}` for an Instance.
    pub source: String,
    /// The placed object through which it sounds.
    pub placement: String,
    pub parameter_id: String,
}

impl EnginePlan {
    fn same_score_clock(&self, project: &super::BlueData) -> bool {
        self.clock_source.render_start == self.render_start
            && project.render_start == self.render_start
            && project.render_end == self.render_end
            && project.global_sco == self.clock_source.global_score
            && project.score.timing.active_tempos() == self.clock_source.project_tempos
    }

    /// A newly authored control has no compiled channel. Follow the original
    /// Score writer or the sealed launcher's beat clock without creating one.
    pub(super) fn inserted_gain_curve(
        &self,
        project: &super::BlueData,
        parameter: &AutomationParameter,
    ) -> Option<EngineAutomation> {
        let curve = EngineCurve::from_name(&parameter.curve)?;
        if !self.same_score_clock(project)
            || parameter.id.is_empty()
            || self
                .playback
                .parameters
                .iter()
                .any(|p| p.unique_id == parameter.id)
            || self.controls.iter().any(|c| c.parameter_id == parameter.id)
            || !parameter.eligible
            || !parameter.live
            || !parameter.enabled
            || parameter.policy != "continuous"
            || !matches!(curve, EngineCurve::Linear | EngineCurve::Step)
            || (parameter.min, parameter.max) != (0.0, 1.0)
            || parameter.points.len() < 2
            || parameter
                .points
                .windows(2)
                .any(|pair| pair[0].0 >= pair[1].0)
        {
            return None;
        }
        let resolution = exact_resolution(&parameter.resolution)?;
        let quantized = resolution.value > 0.0;
        if self.shared_mixer.is_some() {
            if !self.live_only
                || !self.matches_launcher_catalog()
                || curve != EngineCurve::Linear
                || quantized
            {
                return None;
            }
            return EngineAutomation::project_beats(parameter).ok();
        }
        if self.live_only {
            return None;
        }
        if quantized {
            // Descending segments add 0.99 of a step before flooring. Require
            // unity on the exact grid (a partial last step can exceed it) and
            // leave at least 1e-14 headroom for binary64 interpolation error.
            const MIN_GAIN_STEP: f64 = 1e-12;
            if resolution.value < MIN_GAIN_STEP || resolution.checked_quantize(1., true)? != 1. {
                return None;
            }
        }
        let initial = parameter
            .evaluation_curve()
            .value_at(&parameter.points, self.render_start);
        let automation = project_automation(
            parameter.into(),
            initial,
            curve,
            quantized,
            &self.clock,
            (self.render_start, self.render_end),
        )
        .ok()??;
        // Native interpolation divides by the elapsed duration. A subnormal
        // or overflowing slope would invalidate the rounding bound. A cut
        // can have two zero-time points but no slope between them.
        if quantized && curve == EngineCurve::Linear {
            for pair in automation.points.windows(2) {
                let [(start, a), (end, b)] = [pair[0], pair[1]];
                if start != end && a != b && !((b - a) / (end - start)).is_normal() {
                    return None;
                }
            }
        }
        Some(automation)
    }

    /// A parked live-input catalog cannot own a scheduled Score.
    pub(super) fn is_score_writer(&self) -> bool {
        !self.live_only
    }

    /// The same pass with the code of effects that are off replaced by
    /// passthroughs, to start again when their code is what failed.
    pub fn without_closed_effects(&self) -> Option<Self> {
        let stubbed = self.playback.stubbed.as_ref()?;
        if stubbed.applied {
            return None;
        }
        let mut plan = self.clone();
        plan.playback.csd_text = plan
            .playback
            .csd_text
            .replacen(&stubbed.from, &stubbed.to, 1);
        if plan.playback.csd_text == self.playback.csd_text {
            return None;
        }
        plan.playback.stubbed.as_mut()?.applied = true;
        Some(plan)
    }

    /// Apply the same replacement to a startup derived from this pass.
    pub fn stub_closed_effects(&self, csd_text: &mut String) {
        if let Some(stubbed) = &self.playback.stubbed {
            *csd_text = csd_text.replacen(&stubbed.from, &stubbed.to, 1);
        }
    }

    /// Whether `after` switches on an effect whose code this pass had to
    /// leave out, which only the next Play can sound.
    pub fn switches_on_left_out(&self, before: &EngineLiveState, after: &EngineLiveState) -> bool {
        let Some(stubbed) = self.playback.stubbed.as_ref().filter(|s| s.applied) else {
            return false;
        };
        self.playback
            .mixer_gate_bindings
            .iter()
            .flat_map(|bindings| bindings.gates.iter().enumerate())
            .any(|(ordinal, gate)| {
                stubbed.effects.contains(&gate.locator.entry_identity)
                    && !before.gate_open(ordinal)
                    && after.gate_open(ordinal)
            })
    }

    pub fn source_state(&self) -> &super::HistoryState {
        &self.source_state
    }

    pub fn source_publication(&self) -> super::Publication {
        self.publication.clone()
    }

    /// Whether the project is again the one this pass was compiled from, as
    /// after undoing every later edit.
    pub fn compiled_from(&self, document: &ProjectDocument) -> bool {
        self.document == document.document && self.source_state == document.history_state
    }

    pub(super) fn matches_document(&self, document: &ProjectDocument) -> bool {
        self.document == document.document
            && self.revision == document.revision
            && self.source_state == document.history_state
    }

    /// Whether this plan's control and gate catalog describes `startup`
    /// exactly, without automation or pass-private controls. A shared session
    /// can then accept the plan's live writes.
    pub fn matches_shared_startup(
        &self,
        document: &str,
        revision: u32,
        startup: &RenderCsdResult,
    ) -> bool {
        let routes = |result: &RenderCsdResult| {
            serde_json::to_value((&result.mixer_gate_bindings, &result.panner_bindings)).ok()
        };
        let compiled = &self.playback.parameters;
        !self.requires_send_automation()
            && !startup.requires_send_automation()
            && self.document == document
            && self.revision == revision
            && self.controls.len() == startup.parameters.len()
            && compiled.len() == startup.parameters.len()
            && (self.controls.iter().zip(compiled).zip(&startup.parameters)).all(
                |((control, compiled), shared)| {
                    let mut expected = compiled.clone();
                    expected.bounds = Some((control.min, control.max));
                    control.automation.is_none()
                        && compiled.private.is_none()
                        && !compiled.automation_enabled
                        && expected == *shared
                },
            )
            && routes(&self.playback) == routes(startup)
    }

    /// Record the authored manual ranges on a shared startup's bindings.
    pub(super) fn record_bounds(document: &ProjectDocument, startup: &mut RenderCsdResult) {
        let ranges: HashMap<_, _> = document
            .automation_parameters()
            .into_iter()
            .filter(|parameter| parameter.eligible)
            .map(|parameter| (parameter.id, (parameter.min, parameter.max)))
            .collect();
        for parameter in &mut startup.parameters {
            parameter.bounds = ranges.get(&parameter.unique_id).copied();
        }
    }

    /// Check each observation before an ineligible reader can return to
    /// ordinary playback, even when preparation stops partway through.
    pub fn matches_track_observation(&self, authored: &str, reply: &super::HostReply) -> bool {
        self.track_recordings.get(authored) == Some(reply)
    }

    /// Fallback must have compiled exactly the original recordings used by
    /// the candidate. Include the authored path so aliases cannot be swapped.
    pub fn matches_track_source(&self, score: &super::PreparedTrackScore) -> bool {
        let authored: HashSet<_> = score
            .events
            .iter()
            .map(|event| &event.authored_path)
            .collect();
        self.document == score.document
            && self.revision == score.revision
            && self.render_start == score.start_beat
            && !authored.is_empty()
            && self.track_recordings.len() == authored.len()
            && score.events.iter().all(|event| {
                matches!(
                    self.track_recordings.get(&event.authored_path),
                    Some(super::HostReply::Audio { path, channels, sample_rate, frames })
                        if path == &event.path && *channels == event.channels
                        && *sample_rate == event.sample_rate && *frames == event.frames
                )
            })
    }

    /// Who owns each private Machine channel of this pass, in channel order.
    pub fn machine_channels(&self) -> Vec<MachineChannelOwner> {
        let placement = |id: NodeId| format!("placement:{}", id.score_target_id(&self.document));
        self.controls
            .iter()
            .filter_map(|control| {
                let owner = self.machines.get(&control.parameter_id)?;
                Some(MachineChannelOwner {
                    channel: control.channel.clone(),
                    source: match &owner.source {
                        MachineSource::Placement(id) => placement(*id),
                        MachineSource::Shared(id, _) => format!("shared:{id}"),
                    },
                    placement: placement(owner.placement),
                    parameter_id: owner.parameter.clone(),
                })
            })
            .collect()
    }

    /// Convert pass-relative audible time to the project playhead beat.
    pub fn playhead(&self, elapsed: f64) -> f64 {
        self.render_start + self.clock.map.seconds_to_beats(elapsed.max(0.0))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineControl {
    pub owner: String,
    pub parameter_id: String,
    pub channel: String,
    pub min: f64,
    pub max: f64,
    pub policy: EngineControlPolicy,
    /// Automated controls refuse manual writes, as does a private control
    /// with no authored Machine.
    pub manual_locked: bool,
    pub resolution: String,
    pub value: f64,
    pub automation: Option<EngineAutomation>,
}

impl EngineControl {
    pub fn has_canonical_resolution(&self) -> bool {
        Self::is_canonical_resolution(&self.resolution)
    }

    /// Whether the exact wire value is valid in the supported project scale.
    pub fn is_canonical_resolution(text: &str) -> bool {
        exact_resolution(text).is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineControlPolicy {
    Continuous,
    ActiveNote,
    NextNote,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EngineAutomation {
    pub curve: EngineCurve,
    /// Ordered (time, value) pairs. Time is elapsed seconds on an ordinary
    /// pass and authored project beats on a shared Mixer route.
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EngineCurve {
    Linear,
    Step,
    Exponential,
}

impl EngineControlPolicy {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "continuous" => Some(Self::Continuous),
            "active-note" => Some(Self::ActiveNote),
            "next-note" => Some(Self::NextNote),
            _ => None,
        }
    }
}

impl EngineCurve {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "LINEAR" => Some(Self::Linear),
            "STEP" => Some(Self::Step),
            "EXPONENTIAL" => Some(Self::Exponential),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Linear => "LINEAR",
            Self::Step => "STEP",
            Self::Exponential => "EXPONENTIAL",
        }
    }
}

#[derive(Debug)]
struct ClockSource {
    render_start: f64,
    global_score: String,
    project_tempos: Vec<TempoPoint>,
}

impl ProjectDocument {
    fn instrument_marks(&self) -> HashMap<String, NodeId> {
        let mut marks = self.replaced_track_instruments();
        let document = Arc::from(self.document.as_str());
        for &key in self.identities.assignments() {
            if let Some(mark) = self.identities.assignment_mark(key) {
                marks.insert(
                    super::AssignmentKey::new(&document, key).to_opaque_id(),
                    mark,
                );
            }
        }
        marks
    }

    /// Compile one ordinary, host-free playback pass. Reject bindings or
    /// clock/curve combinations the elapsed-time engine cannot reproduce.
    pub fn to_realtime_engine_plan(&self) -> Result<EnginePlan, CompileError> {
        let playback = self.compilable()?.engine_playback_csd()?;
        self.bind_engine_plan(playback)
    }

    pub(super) fn bind_engine_plan(
        &self,
        mut playback: RenderCsdResult,
    ) -> Result<EnginePlan, CompileError> {
        let data = self
            .project()
            .ok_or_else(|| CompileError::new(CONTROL_PATH, "No project loaded."))?;
        let authored_clock = authored_tempo(&data.global_sco).is_some();
        let project_clock = !data.score.timing.active_tempos().is_empty();
        if authored_clock && project_clock {
            return Err(clock_error(
                "Authored score tempo competes with an active project tempo map.",
            ));
        }
        let clock = PassClock::from_csd(&playback.csd_text, authored_clock || project_clock)?;
        let inventory = self.automation_parameters();
        let mut owners = HashMap::new();
        for parameter in inventory.into_iter().filter(|p| p.eligible) {
            let id = parameter.id.clone();
            if owners.insert(id.clone(), parameter).is_some() {
                return Err(binding_error(&id, "more than one eligible owner"));
            }
        }
        let sites = data.score.machine_sites(&self.identities);
        let mut machines = HashMap::new();
        let mut channels = HashSet::new();
        let mut controls = Vec::with_capacity(playback.parameters.len());
        for playback in &playback.parameters {
            let id = &playback.unique_id;
            let channel = &playback.compilation_var_name;
            if channel.is_empty()
                || channel.len() > 63
                || channel.contains('\0')
                || !channels.insert(channel)
            {
                return Err(binding_error(id, "invalid or duplicate engine channel"));
            }
            let control = if let Some(private) = &playback.private {
                if owners.contains_key(id) {
                    return Err(binding_error(
                        id,
                        "private binding conflicts with an authored owner",
                    ));
                }
                let mut control = EngineControl::bind_private(
                    playback,
                    private.bounds,
                    &private.resolution,
                    &clock,
                    (data.render_start, data.render_end),
                )?;
                // Voices from Pattern sources have no authored editor and
                // stay as compiled.
                if let Some(voice) = private.voice
                    && let Some(site) = sites
                        .iter()
                        .find(|site| site.compiled(voice.machine, voice.placement))
                {
                    // Only the Machine's own automation locks the channel.
                    control.manual_locked = playback.automation_enabled;
                    machines.insert(
                        id.clone(),
                        MachineChannel {
                            source: site.source.clone(),
                            placement: site.placement,
                            parameter: private.parameter.clone(),
                            envelope: voice.envelope,
                        },
                    );
                }
                control
            } else {
                let parameter = owners.remove(id).ok_or_else(|| {
                    binding_error(id, "no unique authored owner for the compiled binding")
                })?;
                EngineControl::bind(
                    parameter,
                    playback,
                    &clock,
                    data.render_start,
                    data.render_end,
                )?
            };
            controls.push(control);
        }
        if let Some(id) = owners.keys().min() {
            return Err(binding_error(id, "eligible owner has no compiled binding"));
        }
        let owned: Vec<_> = controls
            .iter()
            .filter_map(|control| {
                let owner = machines.get(&control.parameter_id)?;
                let MachineSource::Placement(id) = owner.source else {
                    return None;
                };
                Some((
                    format!("placement:{}", id.score_target_id(&self.document)),
                    owner.parameter.clone(),
                    control.channel.clone(),
                ))
            })
            .collect();
        let machine_code = Arc::new(MachineCode::new(
            data,
            &self.document,
            &sites,
            &playback.voices,
            &owned,
            &playback.udos,
        ));
        if let Some(gates) = &mut playback.mixer_gate_bindings {
            gates.bind_entries(&entry_keys(self));
        }
        Ok(EnginePlan {
            machine_code,
            panners: Arc::new(live::pan::Catalog::bind(
                self,
                &data.mixer,
                playback.panner_bindings.as_ref(),
            )),
            machine_mixer_source: None,
            stock_mixer_source: playback.mixer_source_version(),
            shared_mixer: None,
            playback,
            document: self.document.clone(),
            revision: self.revision,
            render_start: data.render_start,
            guarded_gain: self.guarded_gain(data, &controls).map(Arc::new),
            controls,
            clock: Arc::new(clock),
            render_end: data.render_end,
            clock_source: Arc::new(ClockSource {
                render_start: data.render_start,
                global_score: data.global_sco.clone(),
                project_tempos: data.score.timing.active_tempos().to_vec(),
            }),
            binding_generation: Arc::new(()),
            routed: Default::default(),
            source_state: self.history_state.clone(),
            publication: self.publication(),
            instrument_marks: Arc::new(self.instrument_marks()),
            knob_bindings: Arc::new(knob_bindings(data)),
            compiled_selector_gains: Arc::new(
                selector_parameters(data).map(str::to_owned).collect(),
            ),
            track_recordings: Default::default(),
            live_only: false,
            machines: Arc::new(machines),
        })
    }

    pub(super) fn bind_live_input_plan(
        &self,
        mut playback: RenderCsdResult,
    ) -> Result<EnginePlan, CompileError> {
        let data = self
            .project()
            .ok_or_else(|| CompileError::new(CONTROL_PATH, "No project loaded."))?;
        let clock = PassClock {
            map: TempoMap::default(),
            jumps: vec![],
            ramps: vec![],
        };
        let inventory = self.automation_parameters();
        let mut owners = HashMap::new();
        for parameter in inventory.into_iter().filter(|p| p.eligible) {
            let id = parameter.id.clone();
            if owners.insert(id.clone(), parameter).is_some() {
                return Err(binding_error(&id, "more than one eligible owner"));
            }
        }
        let mut channels = HashSet::new();
        let mut controls = Vec::with_capacity(playback.parameters.len());
        for compiled in &playback.parameters {
            let id = &compiled.unique_id;
            let channel = &compiled.compilation_var_name;
            if channel.is_empty()
                || channel.len() > 63
                || channel.contains('\0')
                || !channels.insert(channel)
            {
                return Err(binding_error(id, "invalid or duplicate engine channel"));
            }
            let control = if let Some(private) = &compiled.private {
                if owners.contains_key(id) {
                    return Err(binding_error(
                        id,
                        "private binding conflicts with an authored owner",
                    ));
                }
                let invalid = |reason| binding_error(id, reason);
                let resolution = exact_resolution(&private.resolution)
                    .filter(|resolution| resolution.value == compiled.resolution)
                    .ok_or_else(|| invalid("unsupported private resolution"))?;
                EngineControl {
                    owner: compiled.unique_id.clone(),
                    parameter_id: compiled.unique_id.clone(),
                    channel: compiled.compilation_var_name.clone(),
                    min: private.bounds.0,
                    max: private.bounds.1,
                    policy: EngineControlPolicy::NextNote,
                    manual_locked: true,
                    resolution: resolution.text,
                    value: compiled.value,
                    automation: None,
                }
            } else {
                let parameter = owners.remove(id).ok_or_else(|| {
                    binding_error(id, "no unique authored owner for the compiled binding")
                })?;
                let invalid = |reason| binding_error(&parameter.id, reason);
                let policy = EngineControlPolicy::from_name(&parameter.policy)
                    .ok_or_else(|| invalid("unknown control policy"))?;
                let resolution = exact_resolution(&parameter.resolution)
                    .ok_or_else(|| invalid("unsupported resolution"))?;
                if parameter.name != compiled.name
                    || parameter.enabled != compiled.automation_enabled
                    || parameter.curve != compiled.curve
                    || resolution.value != compiled.resolution
                    || parameter.points != compiled.points
                {
                    return Err(invalid(
                        "authored control differs from its compiled binding",
                    ));
                }
                if !parameter.min.is_finite()
                    || !parameter.max.is_finite()
                    || parameter.min > parameter.max
                    || !compiled.value.is_finite()
                    || (parameter.enabled
                        && !(parameter.min..=parameter.max).contains(&compiled.value))
                {
                    return Err(invalid("invalid bounds or initial value"));
                }
                EngineControl {
                    owner: parameter.owner,
                    parameter_id: parameter.id,
                    channel: compiled.compilation_var_name.clone(),
                    min: parameter.min,
                    max: parameter.max,
                    policy,
                    manual_locked: parameter.enabled,
                    resolution: parameter.resolution,
                    value: compiled.value,
                    automation: None,
                }
            };
            controls.push(control);
        }
        if let Some(id) = owners.keys().min() {
            return Err(binding_error(id, "eligible owner has no compiled binding"));
        }
        if let Some(gates) = &mut playback.mixer_gate_bindings {
            gates.bind_entries(&entry_keys(self));
        }
        Ok(EnginePlan {
            panners: Default::default(),
            machine_mixer_source: None,
            stock_mixer_source: playback.mixer_source_version(),
            shared_mixer: None,
            playback,
            document: self.document.clone(),
            revision: self.revision,
            render_start: data.render_start,
            controls,
            clock: Arc::new(clock),
            render_end: data.render_end,
            clock_source: Arc::new(ClockSource {
                render_start: data.render_start,
                global_score: data.global_sco.clone(),
                project_tempos: data.score.timing.active_tempos().to_vec(),
            }),
            binding_generation: Arc::new(()),
            routed: Default::default(),
            source_state: self.history_state.clone(),
            publication: self.publication(),
            instrument_marks: Arc::new(self.instrument_marks()),
            knob_bindings: Arc::new(knob_bindings(data)),
            compiled_selector_gains: Arc::new(
                selector_parameters(data).map(str::to_owned).collect(),
            ),
            track_recordings: Default::default(),
            guarded_gain: None,
            live_only: true,
            machines: Default::default(),
            machine_code: Default::default(),
        })
    }
}

/// Each Mixer entry's identity by its channel's level, chain and position.
pub(super) fn entry_keys(
    document: &ProjectDocument,
) -> impl Fn(&str, usize, usize) -> Option<NodeId> + '_ {
    let slots: std::collections::HashMap<_, _> = (document.project().into_iter())
        .flat_map(|project| project.mixer.channels())
        .map(|(slot, channel)| (channel.ids[0].clone(), slot))
        .collect();
    move |level, tap, index| {
        let tap = [super::MixerTap::Pre, super::MixerTap::Post][tap];
        let keys = document
            .identities
            .mixer_entry_keys(*slots.get(level)?, tap);
        keys.get(index).copied()
    }
}

fn exact_resolution(text: &str) -> Option<Resolution> {
    Resolution::decimal(text).filter(|decimal| decimal.text == text)
}

impl EngineControl {
    fn bind(
        parameter: AutomationParameter,
        playback: &PlaybackParameter,
        clock: &PassClock,
        start: f64,
        end: f64,
    ) -> Result<Self, CompileError> {
        let invalid = |reason| binding_error(&parameter.id, reason);
        let policy = EngineControlPolicy::from_name(&parameter.policy)
            .ok_or_else(|| invalid("unknown control policy"))?;
        let curve = EngineCurve::from_name(&parameter.curve)
            .ok_or_else(|| invalid("unknown automation curve"))?;
        let resolution = exact_resolution(&parameter.resolution)
            .ok_or_else(|| invalid("unsupported resolution"))?;
        if parameter.name != playback.name
            || parameter.enabled != playback.automation_enabled
            || parameter.curve != playback.curve
            || resolution.value != playback.resolution
            || parameter.points != playback.points
        {
            return Err(invalid(
                "authored control differs from its compiled binding",
            ));
        }
        let automation = project_automation(
            (&parameter).into(),
            playback.value,
            curve,
            resolution.value > 0.0,
            clock,
            (start, end),
        )
        .map_err(invalid)?;
        Ok(Self {
            owner: parameter.owner,
            parameter_id: parameter.id,
            channel: playback.compilation_var_name.clone(),
            min: parameter.min,
            max: parameter.max,
            policy,
            manual_locked: parameter.enabled,
            resolution: parameter.resolution,
            value: playback.value,
            automation,
        })
    }

    fn bind_private(
        playback: &PlaybackParameter,
        bounds: (f64, f64),
        exact: &str,
        clock: &PassClock,
        range: (f64, f64),
    ) -> Result<Self, CompileError> {
        let invalid = |reason| binding_error(&playback.unique_id, reason);
        let curve = EngineCurve::from_name(playback.curve)
            .ok_or_else(|| invalid("unknown private automation curve"))?;
        let resolution = exact_resolution(exact)
            .filter(|resolution| resolution.value == playback.resolution)
            .ok_or_else(|| invalid("unsupported private resolution"))?;
        let automation = project_automation(
            AutomationLine {
                bounds,
                enabled: playback.automation_enabled,
                points: &playback.points,
            },
            playback.value,
            curve,
            resolution.value > 0.,
            clock,
            range,
        )
        .map_err(invalid)?;
        Ok(Self {
            owner: playback.unique_id.clone(),
            parameter_id: playback.unique_id.clone(),
            channel: playback.compilation_var_name.clone(),
            min: bounds.0,
            max: bounds.1,
            policy: EngineControlPolicy::NextNote,
            manual_locked: true,
            resolution: resolution.text,
            value: playback.value,
            automation,
        })
    }
}

struct AutomationLine<'a> {
    bounds: (f64, f64),
    enabled: bool,
    points: &'a [(f64, f64)],
}

impl<'a> From<&'a AutomationParameter> for AutomationLine<'a> {
    fn from(parameter: &'a AutomationParameter) -> Self {
        Self {
            bounds: (parameter.min, parameter.max),
            enabled: parameter.enabled,
            points: &parameter.points,
        }
    }
}

// Shared by startup and live publication so a natural repeat uses exactly
// the definition and seed a fresh compile would produce on the same clock.
fn project_automation(
    line: AutomationLine<'_>,
    value: f64,
    curve: EngineCurve,
    quantized: bool,
    clock: &PassClock,
    (start, end): (f64, f64),
) -> Result<Option<EngineAutomation>, &'static str> {
    let (min, max) = line.bounds;
    let bounds = min..=max;
    if !min.is_finite()
        || !max.is_finite()
        || min > max
        || !value.is_finite()
        || (line.enabled && !bounds.contains(&value))
        || line.points.iter().any(|&(beat, value)| {
            !beat.is_finite() || !value.is_finite() || !bounds.contains(&value)
        })
        || line.points.windows(2).any(|p| p[0].0 > p[1].0)
    {
        return Err("invalid bounds, initial value or points");
    }
    // An enabled line without a projected definition retains automation
    // ownership of its fixed seed.
    if !line.enabled || line.points.len() < 2 {
        return Ok(None);
    }
    let automation = project_curve(line.points, value, curve, quantized, clock, start, end)?;
    if automation
        .as_ref()
        .is_some_and(|a| a.points.iter().any(|&(_, y)| !bounds.contains(&y)))
    {
        return Err("projected point outside the control domain");
    }
    Ok(automation)
}

fn binding_error(id: &str, reason: &str) -> CompileError {
    CompileError::new(
        CONTROL_PATH,
        format!("Engine binding for {id:?}: {reason}."),
    )
}

fn clock_error(message: &str) -> CompileError {
    CompileError::new(CLOCK_PATH, message)
}

#[derive(Debug)]
struct PassClock {
    map: TempoMap,
    jumps: Vec<f64>,
    ramps: Vec<(f64, f64)>,
}

impl PassClock {
    fn from_csd(csd: &str, expects_tempo: bool) -> Result<Self, CompileError> {
        let score = csd
            .split_once("</CsInstruments>\n\n<CsScore>\n\n")
            .and_then(|(_, score)| score.strip_suffix("\n\n</CsScore>\n\n</CsoundSynthesizer>"))
            .ok_or_else(|| clock_error("Missing compiled score clock."))?;
        let mut tempo = None;
        for line in score.lines() {
            let statement = line.split(';').next().unwrap_or("").trim();
            if statement.contains(['#', '$', '\\'])
                || statement.contains("/*")
                || statement.contains("*/")
            {
                return Err(clock_error(
                    "Compiled score contains an unqualified clock directive.",
                ));
            }
            match statement.as_bytes().first() {
                None | Some(b'i' | b'f') => {}
                Some(b'e') if statement == "e" => {}
                Some(b't') if tempo.is_none() => tempo = Some(statement),
                _ => {
                    return Err(clock_error(
                        "Compiled score contains an unqualified clock statement.",
                    ));
                }
            }
        }
        // The project playhead recognizes the active map and a standalone
        // authored table. A clock from another score fragment could otherwise
        // agree with the engine while disagreeing with the playhead.
        if tempo.is_some() != expects_tempo {
            return Err(clock_error(
                "Compiled score clock disagrees with the project playhead.",
            ));
        }
        let Some(tempo) = tempo else {
            // Ordinary Csound uses one second per beat without a tempo table.
            return Ok(Self {
                map: TempoMap::default(),
                jumps: vec![],
                ramps: vec![],
            });
        };
        let map = authored_tempo(tempo).ok_or_else(|| {
            clock_error("Compiled score tempo is not a standalone numeric table.")
        })?;
        let fields = tempo.split_ascii_whitespace().skip(1).collect::<Vec<_>>();
        let points = fields
            .chunks_exact(2)
            .map(|p| Some((p[0].parse::<f64>().ok()?, p[1].parse::<f64>().ok()?)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| clock_error("Invalid compiled tempo point."))?;
        if points.iter().any(|&(beat, bpm)| {
            let rate = 60.0 / bpm;
            !rate.is_finite() || rate <= 0.0 || !map.beats_to_seconds(beat).is_finite()
        }) {
            return Err(clock_error(
                "Compiled score clock exceeds the numeric range.",
            ));
        }
        let jumps = points
            .chunk_by(|left, right| left.0 == right.0)
            .filter_map(|same_beat| {
                let first = same_beat[0];
                (first.1 != same_beat.last()?.1).then_some(first.0)
            })
            .collect();
        let ramps = points
            .windows(2)
            .filter_map(|p| (p[0].0 < p[1].0 && p[0].1 != p[1].1).then_some((p[0].0, p[1].0)))
            .collect();
        Ok(Self { map, jumps, ramps })
    }

    fn crosses_ramp(&self, start: f64, end: f64) -> bool {
        let next = self.ramps.partition_point(|r| r.1 <= start);
        self.ramps.get(next).is_some_and(|r| r.0 < end)
    }

    fn jumps_between(&self, start: f64, end: f64) -> &[f64] {
        let first = self.jumps.partition_point(|&beat| beat <= start);
        let last = self.jumps.partition_point(|&beat| beat < end);
        &self.jumps[first..last.max(first)]
    }
}

fn project_curve(
    authored: &[(f64, f64)],
    initial: f64,
    curve: EngineCurve,
    quantized: bool,
    clock: &PassClock,
    start: f64,
    end: f64,
) -> Result<Option<EngineAutomation>, &'static str> {
    let first_future = authored.partition_point(|p| p.0 <= start);
    if first_future == authored.len() {
        return Ok(None);
    }
    let mut last = authored.len();
    if end > start {
        // The first point after the cut still supplies the preceding segment.
        last = (authored.partition_point(|p| p.0 <= end) + 1).min(last);
    }
    let preceding = authored[first_future.saturating_sub(1)];
    let after = authored[first_future.max(1)];
    let right_at_start = if first_future == 0 {
        // A first point in the future has no incoming segment to extrapolate.
        initial
    } else if preceding.0 == start || preceding.0 == after.0 {
        preceding.1
    } else {
        interpolate(curve, preceding, after, start)?
    };
    let mut projected = vec![(0.0, initial)];
    if right_at_start != initial {
        // The engine uses point zero for elapsed == 0 and the last point at a
        // coincident time for the outgoing segment. Preserve the evaluated
        // initial value and keep the unquantized slope to the next endpoint.
        projected.push((0.0, right_at_start));
    }
    let mut previous = (start, right_at_start);
    let mut append = |(beat, value): (f64, f64), distinct_beat: bool| {
        let elapsed = clock.map.beats_to_seconds(beat - start);
        if !elapsed.is_finite()
            || !value.is_finite()
            || elapsed < 0.0
            || (distinct_beat && elapsed <= projected.last().map_or(0.0, |p| p.0))
        {
            return Err("invalid elapsed automation coordinates");
        }
        projected.push((elapsed, value));
        Ok(())
    };
    for &next in &authored[first_future..last] {
        if next.0 > previous.0 && curve == EngineCurve::Exponential {
            // The engine's exponential fallback differs for nonpositive endpoints.
            interpolate(curve, previous, next, previous.0)?;
        }
        if next.0 > previous.0 && previous.1 != next.1 && curve != EngineCurve::Step {
            if clock.crosses_ramp(previous.0 - start, next.0 - start) {
                return Err("changing continuous automation crosses a tempo ramp");
            }
            // Validate the linear slope even when no clock knot is needed.
            if curve == EngineCurve::Linear {
                interpolate(curve, previous, next, previous.0)?;
            }
            for &jump in clock.jumps_between(previous.0 - start, next.0 - start) {
                if quantized {
                    return Err("quantized continuous automation crosses a tempo step");
                }
                let beat = start + jump;
                let value = interpolate(curve, previous, next, beat)?;
                append((beat, value), true)?;
            }
        }
        append(next, next.0 > previous.0)?;
        previous = next;
    }
    Ok(Some(EngineAutomation {
        curve,
        points: projected,
    }))
}

fn interpolate(
    curve: EngineCurve,
    (begin, left): (f64, f64),
    (end, right): (f64, f64),
    beat: f64,
) -> Result<f64, &'static str> {
    let value = match curve {
        EngineCurve::Linear => (right - left) / (end - begin) * (beat - begin) + left,
        EngineCurve::Step => left,
        EngineCurve::Exponential => {
            let ratio = right / left;
            if left < 0.0001 || right < 0.0001 || !ratio.is_finite() || ratio <= 0.0 {
                return Err("exponential curve lies outside the common model and engine domain");
            }
            left * ratio.powf((beat - begin) / (end - begin))
        }
    };
    value
        .is_finite()
        .then_some(value)
        .ok_or("interpolation exceeds numeric range")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_clock() -> PassClock {
        PassClock {
            map: TempoMap::default(),
            jumps: vec![],
            ramps: vec![],
        }
    }

    #[test]
    fn project_automation_allows_non_automated_out_of_bounds_seed_only() {
        let clock = empty_clock();

        // Disabled parameter with finite value outside [min, max] succeeds with no curve.
        let disabled = AutomationLine {
            bounds: (0.0, 1.0),
            enabled: false,
            points: &[],
        };
        assert!(
            project_automation(
                disabled,
                7.3536,
                EngineCurve::Linear,
                false,
                &clock,
                (0.0, 4.0)
            )
            .unwrap()
            .is_none()
        );

        // Inverted bounds, non-finite values, and enabled out-of-bounds values/points fail.
        for (line, value) in [
            (
                AutomationLine {
                    bounds: (1.0, 0.0),
                    enabled: false,
                    points: &[],
                },
                0.5,
            ),
            (
                AutomationLine {
                    bounds: (0.0, 1.0),
                    enabled: false,
                    points: &[],
                },
                f64::NAN,
            ),
            (
                AutomationLine {
                    bounds: (0.0, 1.0),
                    enabled: false,
                    points: &[],
                },
                f64::INFINITY,
            ),
            (
                AutomationLine {
                    bounds: (f64::NEG_INFINITY, 1.0),
                    enabled: false,
                    points: &[],
                },
                0.5,
            ),
            (
                AutomationLine {
                    bounds: (0.0, 1.0),
                    enabled: true,
                    points: &[],
                },
                7.3536,
            ),
            (
                AutomationLine {
                    bounds: (0.0, 1.0),
                    enabled: true,
                    points: &[(0.0, 0.5), (1.0, 7.3536)],
                },
                0.5,
            ),
        ] {
            let err =
                project_automation(line, value, EngineCurve::Linear, false, &clock, (0.0, 4.0))
                    .unwrap_err();
            assert!(err.contains("invalid bounds"), "{err}");
        }
    }

    #[test]
    fn bind_live_input_plan_enforces_bounds_rules() {
        let base_xml = include_str!("../../../../fixtures/automation-gain.blue");
        let bsb = |min: &str, max: &str, value: &str, enabled: &str| {
            let instrument = format!(
                r#"<instrumentAssignment arrangementId="2">
                  <instrument type="blue.orchestra.BlueSynthBuilder">
                    <name>Bounds</name>
                    <instrumentText>kGain = &lt;gain&gt;</instrumentText>
                    <parameterList><parameter name="gain" uniqueId="oob-gain" min="{min}" max="{max}" value="{value}" bdresolution="-1" automationEnabled="{enabled}">
                      <line min="{min}" max="{max}" version="2"/>
                    </parameter></parameterList>
                    <graphicInterface>
                      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
                        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="oob-slider" version="2">
                          <objectName>gain</objectName><minimum>{min}</minimum><maximum>{max}</maximum><value>{value}</value>
                          <bdresolution>-1</bdresolution><automationAllowed>true</automationAllowed>
                        </bsbObject>
                      </bsbObject>
                    </graphicInterface>
                  </instrument>
                </instrumentAssignment>"#
            );
            base_xml.replace("</arrangement>", &format!("{instrument}</arrangement>"))
        };

        let xml = bsb("0", "1", "7.3536", "false");
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(&xml, "bounds.blue", "test");
        assert!(loaded.ok, "{loaded:?}");
        let base = doc.to_blue_live_csd().unwrap();

        // Non-automated out-of-bounds fixed value succeeds and preserves seed.
        let plan = doc.bind_live_input_plan(base.clone()).unwrap();
        let control = plan
            .controls
            .iter()
            .find(|c| c.parameter_id == "oob-gain")
            .unwrap();
        assert_eq!((control.min, control.max), (0.0, 1.0));
        assert_eq!(control.value, 7.3536);
        assert!(control.automation.is_none());

        // Non-finite value fails.
        let mut non_finite = base.clone();
        non_finite
            .parameters
            .iter_mut()
            .find(|p| p.unique_id == "oob-gain")
            .unwrap()
            .value = f64::NAN;
        let err = doc.bind_live_input_plan(non_finite).unwrap_err();
        assert!(err.message.contains("invalid bounds"), "{err}");

        // Automated parameter with out-of-bounds value fails.
        let enabled_xml = bsb("0", "1", "7.3536", "true");
        let mut enabled_doc = ProjectDocument::default();
        let loaded = enabled_doc.load_xml(&enabled_xml, "enabled.blue", "test");
        assert!(loaded.ok, "{loaded:?}");
        let mut enabled_playback = enabled_doc.to_blue_live_csd().unwrap();
        enabled_playback
            .parameters
            .iter_mut()
            .find(|p| p.unique_id == "oob-gain")
            .unwrap()
            .value = 7.3536;
        let err = enabled_doc
            .bind_live_input_plan(enabled_playback)
            .unwrap_err();
        assert!(err.message.contains("invalid bounds"), "{err}");

        // Inverted bounds (min > max) are rejected at load time.
        let inverted_xml = bsb("1", "0", "0.5", "false");
        let mut inverted_doc = ProjectDocument::default();
        let loaded = inverted_doc.load_xml(&inverted_xml, "inverted.blue", "test");
        assert!(!loaded.ok, "{loaded:?}");
        assert!(
            loaded
                .diagnostics
                .iter()
                .any(|d| d.issue.message.contains("bounds")),
            "{loaded:?}"
        );
    }
}
