//! Resolve committed changes against one performance and reseed its prepared
//! material for a natural repeat. The host owns admission, ordered receipts
//! and the distinction between confirmed values and transient previews.
use super::{EngineControl, EngineControlPolicy, EnginePlan};
use crate::project::{
    AutomationParameter, LiveMixerGain, LiveMixerRoutingCandidate, ProjectDocument,
    csd::running_gates,
    editing::identity::NodeId,
    format::blue_number,
    mixer::{Channel, Entry, Mixer, MixerChannelSlot, gates::destination},
    score::machine::ownership::MachineSource,
};
use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::Arc,
};

/// The parameter kind that marks a private Machine channel.
const MACHINE: &str = "machine";

mod automation;
pub(super) mod pan;
pub use automation::EngineAutomationValue;
use automation::{AutomationProjection, Placement};

#[derive(Clone, Debug)]
pub struct EngineManualValue {
    pub owner: String,
    pub parameter_id: String,
    pub channel: String,
    pub value: f64,
    /// A Mixer level or panner setting. A declined one holds back gate openings.
    pub level: bool,
    /// The Machine whose channels belong in one batch with this one.
    pub machine: Option<String>,
    generation: Arc<()>,
}

impl EngineManualValue {
    pub(in crate::project) fn belongs_to(&self, generation: &Arc<()>) -> bool {
        Arc::ptr_eq(&self.generation, generation)
    }
}

#[derive(Debug)]
pub struct EngineLiveUpdate {
    pub values: Vec<EngineManualValue>,
    /// The entire effective vector in the original compile's gate order.
    pub gates: Option<Vec<u8>>,
    /// Why a changed value has no write on this pass, if any has none.
    pub deferred: Option<LiveControlError>,
    /// Channels whose knob changed beneath an unchanged curve. It is silent
    /// only if the pass really holds that curve, which the host knows.
    pub curved: Vec<String>,
}

#[derive(Clone, Debug)]
struct Switch {
    source: Option<NodeId>,
    muted: bool,
    solo: bool,
    /// The pass has a gate that follows it.
    heard: bool,
    /// All that a channel the pass never compiled would sound like.
    unheard_sound: Option<String>,
}

/// Routes by identity and no names, so that a rename says nothing.
fn sound(mixer: &Mixer, channel: &Channel) -> String {
    let entries: Vec<_> = (channel.chains.iter().flatten())
        .map(|entry| match entry {
            Entry::Send(send) => {
                let target = destination(mixer, &send.target);
                format!("{}:{target}:{}:{}", send.id, send.level, send.enabled)
            }
            Entry::Effect(fx) => format!("{}:{}", fx.enabled, fx.code),
        })
        .collect();
    let output = destination(mixer, &channel.output);
    format!("{output} {:?} {entries:?}", channel.values)
}

impl Switch {
    fn new(mixer: &Mixer, channel: &Channel, heard: bool, source: Option<NodeId>) -> Self {
        Self {
            source,
            muted: channel.muted,
            solo: channel.solo,
            heard,
            unheard_sound: (!heard).then(|| sound(mixer, channel)),
        }
    }

    fn value(&self) -> (bool, bool) {
        (self.muted, self.solo)
    }
}

/// Qualification of this projection. The host owns the independent audio receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DynamicRoutes {
    None,
    Shared {
        publishable: bool,
    },
    /// Automation prevents publication, but unrelated previews remain valid.
    Ordinary {
        startup_strips: usize,
        startup_sends: usize,
        publishable: bool,
    },
}

impl DynamicRoutes {
    fn preview_only(self) -> bool {
        matches!(
            self,
            Self::Ordinary {
                publishable: false,
                ..
            } | Self::Shared { publishable: false }
        )
    }

    fn previews(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Small authored projection for a live candidate revision. No document,
/// score, host request or script is retained or evaluated.
#[derive(Clone, Debug)]
pub struct EngineLiveState {
    generation: Arc<()>,
    revision: u32,
    pan: pan::Settings,
    parameters: Vec<AutomationParameter>,
    writable: HashMap<(String, String), EngineControl>,
    has_private_controls: bool,
    automation: AutomationProjection,
    gates: Option<Vec<u8>>,
    /// Each channel's Mute and Solo, by level identity.
    switches: HashMap<String, Switch>,
    /// Effects and Sends that are on and have no code in the pass.
    uncompiled: Vec<String>,
    waiting_rack: Option<u64>,
    routed_sends: Option<Arc<HashSet<String>>>,
    /// Only Subchannels added during playback use these native writers.
    routed_levels: HashMap<String, String>,
    // Committed amounts still travel with the route image, even during bypass.
    routed_gains: HashMap<(String, String), (LiveMixerGain, f64)>,
    // Only position has a native writer. Width, left and right are
    // stored for inactive modes on this qualified Balance owner.
    routed_pans: HashMap<String, [String; 4]>,
    dynamic_routes: DynamicRoutes,
    guarded_gain: Option<Arc<super::GuardedGain>>,
    /// Only startup owners still on their compiled strip and tap may preview.
    previewable_sends: HashSet<String>,
    machines: Arc<Machines>,
}

/// What a revision says about the Machines of its score.
#[derive(Debug, Default)]
struct Machines {
    sounds: HashMap<MachineSource, MachineSound>,
    /// The private channel IDs of a placed Machine, by its target and parameter.
    channels: HashMap<(String, String), Vec<String>>,
    /// The Machine that owns each private channel ID.
    owners: HashMap<String, MachineSource>,
}

#[derive(Debug)]
struct MachineSound {
    /// Every audible setting of its parameters.
    controls: Vec<ControlSound>,
    score_text: Option<String>,
    /// Some placement of it has no channel in the pass.
    unheard: bool,
}

/// A parameter's ID, fixed value and enabled curve with its shape.
type ControlSound = (String, f64, Option<CurveSound>);
type CurveSound = (Vec<(f64, f64)>, &'static str, String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveControlError {
    /// The run must retire. No fallback can reconstruct its last gates.
    StateUnavailable,
    StaleDocument,
    ClockChanged,
    BindingChanged,
    UnqualifiedAutomation,
    AutomationProjection(&'static str),
    /// Compiling the project would refuse this curve too.
    UnplayableCurve(&'static str),
    Unsupported,
    Automated,
    InvalidValue,
    InvalidPreparedPass,
}

impl fmt::Display for LiveControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StateUnavailable => {
                "Live mixer state is unavailable. Stop playback and play again."
            }
            Self::StaleDocument => "The project revision is outside the active performance.",
            Self::ClockChanged => "The project playback clock or render range has changed.",
            Self::BindingChanged => "The active engine binding has changed.",
            Self::UnqualifiedAutomation => "This parameter's update policy requires replay.",
            Self::AutomationProjection(reason) => reason,
            Self::UnplayableCurve(reason) => {
                return write!(f, "{} {reason}", Self::UNPLAYABLE);
            }
            Self::Unsupported => "This control requires replay.",
            Self::Automated => "Automation owns this control.",
            Self::InvalidValue => "The control value is outside its compiled domain.",
            Self::InvalidPreparedPass => "The prepared pass has ambiguous initializers.",
        })
    }
}

impl std::error::Error for LiveControlError {}

impl LiveControlError {
    pub const UNPLAYABLE: &str = "This curve can't be played for this placement.";
}

impl EnginePlan {
    /// Project authored values without compiling or running scripts. Callers
    /// must also require compatible typed change metadata for each transition.
    pub fn live_state(
        &self,
        document: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.project_controls(document, false)
    }

    /// Project a later revision onto a running pass. Owners and gate layouts
    /// the pass never compiled are left out instead of refusing the rest, so
    /// an edit that waits for the next Play can't block the ones after it.
    pub fn running_state(
        &self,
        document: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.project_controls(document, true)
    }

    fn project_controls(
        &self,
        document: &ProjectDocument,
        running: bool,
    ) -> Result<EngineLiveState, LiveControlError> {
        // Serialize through the routing owner before taking strip, rack, then
        // gate memory. Nothing below invokes a host or an engine callback.
        let owner = self
            .routed
            .lock()
            .map_err(|_| LiveControlError::StateUnavailable)?;
        let staged = owner
            .as_ref()
            .map(|strips| strips.stage(document))
            .transpose()?;
        let state = self.validate_controls(document, None, running)?;
        if let Some(staged) = staged {
            staged.publish();
        }
        Ok(state)
    }

    pub(in crate::project) fn validate_controls(
        &self,
        document: &ProjectDocument,
        startup_sends: Option<&HashMap<String, bool>>,
        running: bool,
    ) -> Result<EngineLiveState, LiveControlError> {
        if self.shared_mixer.is_some() && !self.matches_launcher_catalog() {
            return Err(LiveControlError::StaleDocument);
        }
        let project = document
            .project()
            .filter(|_| !document.load_failed)
            .filter(|_| document.document == self.document && document.revision >= self.revision)
            .ok_or(LiveControlError::StaleDocument)?;
        // A running pass keeps its own clock, so a changed range or tempo is
        // only heard at the next Play and never takes its controls away.
        if !running && !self.live_only && !self.same_score_clock(project) {
            return Err(LiveControlError::ClockChanged);
        }
        let mixer = &project.mixer;
        let mut parameters = document.automation_parameters();
        // A Track or assignment can keep its key across replacement. Even
        // identical parameter IDs then belong to a different instrument.
        let marks = document.instrument_marks();
        let knobs = (!self.knob_bindings.is_empty()).then(|| super::knob_bindings(project));
        let same_knob = |id: &str| {
            self.knob_bindings.get(id).is_none_or(|widget| {
                knobs.as_ref().and_then(|current| current.get(id)) == Some(widget)
            })
        };
        if running {
            parameters.retain(|p| {
                marks.get(&p.owner) == self.instrument_marks.get(&p.owner) && same_knob(&p.id)
            });
        }
        // A control the pass compiled, still on the owner it compiled.
        let compiled_controls: HashSet<_> = self
            .controls
            .iter()
            .map(|c| (c.owner.as_str(), c.parameter_id.as_str()))
            .collect();
        let held: HashSet<_> = parameters
            .iter()
            .filter(|p| compiled_controls.contains(&(p.owner.as_str(), p.id.as_str())))
            .map(|p| p.id.as_str())
            .collect();
        // A running pass keeps the Mixer switch it started with, so mutes
        // and solos still apply after the Mixer is turned off.
        let sounding = self.playback.mixer_gate_bindings.as_ref();
        let mut memory = sounding.map(|s| s.memory()).transpose()?;
        let mut last_on = memory
            .as_ref()
            .map(|m| m.values.clone())
            .unwrap_or_default();
        let heard = sounding
            .map(|sounding| {
                let keys = super::entry_keys(document);
                running_gates(
                    mixer,
                    sounding,
                    &|id| held.contains(id),
                    &keys,
                    running,
                    &mut last_on,
                    startup_sends,
                )
            })
            .transpose()?;
        let switches = heard.as_ref().map_or_else(HashMap::new, |heard| {
            mixer
                .channels()
                .map(|(slot, channel)| {
                    let source = matches!(slot, MixerChannelSlot::Source(_))
                        .then(|| document.identities.mixer_channel_key(slot));
                    let id = channel.ids[0].clone();
                    // A channel of the pass is never one it lacks, even when
                    // its routes no longer match.
                    let mut switch = Switch::new(mixer, channel, heard.heard.contains(&id), source);
                    switch.heard &= heard.values.is_some();
                    (id, switch)
                })
                .collect()
        });
        let (mut gates, uncompiled) =
            heard.map_or_else(Default::default, |heard| (heard.values, heard.uncompiled));
        if !running && !mixer.enabled {
            gates = None;
        }
        let expected = sounding.is_some() || mixer.enabled;
        if !running && expected && gates.is_none() {
            return Err(LiveControlError::BindingChanged);
        }
        let mut by_id: HashMap<_, _> = parameters
            .iter()
            .filter(|p| running || p.eligible)
            .map(|p| (p.id.as_str(), p))
            .collect();
        let mut writable = HashMap::new();
        let mut automation = AutomationProjection::new(self);
        let blocked_gain = self.blocked_gain(document, project);
        let selectors: HashSet<_> = super::selector_parameters(project).collect();
        let mut has_private_controls = false;
        for (binding, compiled) in self.controls.iter().zip(&self.playback.parameters) {
            if compiled.private.is_some() {
                // Private score render instances belong to this pass, and
                // only their own Machine reaches them.
                has_private_controls = true;
                continue;
            }
            // A running pass leaves out what has left it, including a new
            // owner that reuses the identity.
            let Some(p) = by_id
                .remove(binding.parameter_id.as_str())
                .filter(|p| !running || p.owner == binding.owner)
            else {
                if running {
                    continue;
                }
                return Err(LiveControlError::BindingChanged);
            };
            if blocked_gain == Some(binding.parameter_id.as_str())
                || self.compiled_selector_gains.contains(&binding.parameter_id)
                || selectors.contains(binding.parameter_id.as_str())
            {
                continue;
            }
            // A running pass leaves out a control that no longer fits what it
            // compiled, and keeps the rest.
            if p.owner != binding.owner
                || (!running
                    && (marks.get(&p.owner) != self.instrument_marks.get(&p.owner)
                        || !same_knob(&p.id)))
                || p.name != compiled.name
                || p.min != binding.min
                || p.max != binding.max
                || p.resolution != binding.resolution
                || EngineControlPolicy::from_name(&p.policy) != Some(binding.policy)
            {
                if running {
                    continue;
                }
                return Err(LiveControlError::BindingChanged);
            }
            // A running pass keeps reading what it compiled, whatever has
            // been switched off since.
            let live = running || p.live;
            automation.bind(binding, live, Placement::Score);
            // Every channel in the pass takes writes, however the Csound reads
            // it. The host tracks which channels a definition still holds.
            if live {
                writable.insert((p.owner.clone(), p.id.clone()), binding.clone());
            }
        }
        if !running && !by_id.is_empty() {
            return Err(LiveControlError::BindingChanged);
        }
        drop(by_id);
        let machines =
            self.machine_state(document, &mut parameters, &mut writable, &mut automation);
        if running
            && let Some(memory) = memory.as_mut()
            && document.revision >= memory.revision
        {
            memory.values = last_on;
            memory.revision = document.revision;
        }
        Ok(EngineLiveState {
            pan: pan::Settings::new(document, mixer),
            machines: Arc::new(machines),
            generation: self.binding_generation.clone(),
            revision: document.revision,
            parameters,
            writable,
            has_private_controls,
            automation,
            gates,
            switches,
            uncompiled,
            waiting_rack: None,
            routed_sends: None,
            routed_levels: HashMap::new(),
            routed_gains: HashMap::new(),
            routed_pans: HashMap::new(),
            dynamic_routes: DynamicRoutes::None,
            guarded_gain: self.guarded_gain.clone(),
            previewable_sends: HashSet::new(),
        })
    }

    /// Offer each private channel the current parameter of its Machine,
    /// placed over that voice as compilation places it.
    fn machine_state(
        &self,
        document: &ProjectDocument,
        parameters: &mut Vec<AutomationParameter>,
        writable: &mut HashMap<(String, String), EngineControl>,
        automation: &mut AutomationProjection,
    ) -> Machines {
        let mut state = Machines::default();
        let Some(project) = document.project() else {
            return state;
        };
        let sites = project.score.machine_sites(&document.identities);
        let heard: HashSet<_> = self
            .machines
            .values()
            .map(|channel| (&channel.source, channel.placement))
            .collect();
        for site in &sites {
            let sound = state
                .sounds
                .entry(site.source.clone())
                .or_insert_with(|| MachineSound {
                    controls: (site.template().parameters().iter())
                        .map(|p| {
                            let lane = &p.automation;
                            (
                                p.id.clone(),
                                lane.fixed,
                                lane.enabled.then(|| {
                                    (
                                        lane.points.clone(),
                                        lane.curve_name(),
                                        lane.resolution_text().into(),
                                    )
                                }),
                            )
                        })
                        .collect(),
                    score_text: site.score_text(),
                    unheard: false,
                });
            sound.unheard |= !heard.contains(&(&site.source, site.placement));
        }
        let templates: HashMap<_, _> = sites.iter().map(|site| (&site.source, site)).collect();
        for (binding, compiled) in self.controls.iter().zip(&self.playback.parameters) {
            let Some(channel) = self.machines.get(&binding.parameter_id) else {
                continue;
            };
            let Some(p) = templates.get(&channel.source).and_then(|site| {
                (site.template().parameters().iter()).find(|p| p.id == channel.parameter)
            }) else {
                continue;
            };
            let bounds = p.control().bounds;
            let mut lane = p.automation.clone();
            let placement = match channel.envelope {
                Some(envelope) if envelope.place(&mut lane).is_ok() => {
                    Placement::Voice(envelope.start, envelope.end)
                }
                _ => Placement::Unplaced,
            };
            let id = binding.parameter_id.clone();
            parameters.push(AutomationParameter {
                owner: binding.owner.clone(),
                owner_label: String::new(),
                mixer_channel: None,
                mixer_entry_index: None,
                semantic_group: None,
                path: vec![],
                name: compiled.name.clone(),
                label: compiled.name.clone(),
                unit: String::new(),
                min: bounds.0,
                max: bounds.1,
                id: id.clone(),
                enabled: lane.enabled,
                points: lane.points.clone(),
                color: None,
                resolution: lane.resolution_text().into(),
                curve: lane.curve_name().into(),
                fixed: lane.fixed,
                manual: None,
                eligible: true,
                menu: false,
                track: None,
                kind: MACHINE.into(),
                policy: "next-note".into(),
                live: true,
            });
            automation.bind(binding, true, placement);
            writable.insert((binding.owner.clone(), id.clone()), binding.clone());
            state.owners.insert(id.clone(), channel.source.clone());
            if let MachineSource::Placement(node) = channel.source {
                let target = node.score_target_id(&self.document);
                state
                    .channels
                    .entry((format!("placement:{target}"), channel.parameter.clone()))
                    .or_default()
                    .push(id);
            }
        }
        state
    }

    /// Resolve a preview from current authored and sounding authorities. Hosts
    /// can retain EngineLiveState to resolve subsequent positions in a gesture.
    pub fn manual_preview(
        &self,
        document: &ProjectDocument,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Result<EngineManualValue, LiveControlError> {
        self.live_state(document)?
            .manual_preview(owner, parameter_id, value)
    }

    /// Seed a fresh pass from the last ordered, confirmed commits. The host
    /// supplies neither deferred edits nor transient previews. Selection,
    /// score, meters and automation remain those of the prepared performance.
    pub fn restage(
        &self,
        confirmed: &[EngineManualValue],
        gates: Option<&[u8]>,
    ) -> Result<Self, LiveControlError> {
        self.restage_with_automation(confirmed, gates, &[])
    }

    /// Seed a fresh pass with only the host's confirmed manual, routing and
    /// automation values. The original clock and prepared score are retained.
    pub fn restage_with_automation(
        &self,
        confirmed: &[EngineManualValue],
        gates: Option<&[u8]>,
        automation: &[EngineAutomationValue],
    ) -> Result<Self, LiveControlError> {
        let mut next = self.clone();
        let by_channel: HashMap<_, _> = confirmed.iter().map(|p| (p.channel.as_str(), p)).collect();
        let mut lanes: HashMap<_, _> = automation.iter().map(|p| (p.channel.as_str(), p)).collect();
        if by_channel.len() != confirmed.len() || lanes.len() != automation.len() {
            return Err(LiveControlError::BindingChanged);
        }
        let mut replacements = HashMap::new();
        let mut used = Arc::make_mut(&mut next.panners).restage(
            &self.binding_generation,
            &by_channel,
            &mut replacements,
        )?;
        for (binding, compiled) in next.controls.iter_mut().zip(&mut next.playback.parameters) {
            let seed = binding.value;
            let mut target = seed;
            if let Some(lane) = lanes.remove(binding.channel.as_str()) {
                target = self.restage_lane(binding, compiled, lane)?;
            }
            if let Some(value) = by_channel.get(binding.channel.as_str()) {
                used += 1;
                if !Arc::ptr_eq(&self.binding_generation, &value.generation)
                    || binding.owner != value.owner
                    || binding.parameter_id != value.parameter_id
                    || (compiled.private.is_some()
                        && !self.machines.contains_key(&binding.parameter_id))
                {
                    return Err(LiveControlError::BindingChanged);
                }
                if binding.manual_locked {
                    return Err(LiveControlError::Automated);
                }
                check_manual_value(binding, value.value)?;
                target = value.value;
            }
            add_initializer(&mut replacements, &binding.channel, seed, target);
            binding.value = target;
            compiled.value = target;
        }
        if used != confirmed.len() || !lanes.is_empty() {
            return Err(LiveControlError::BindingChanged);
        }
        if let Some(values) = gates {
            let bindings = next
                .playback
                .mixer_gate_bindings
                .as_mut()
                .filter(|bindings| bindings.gates.len() == values.len())
                .ok_or(LiveControlError::BindingChanged)?;
            for (binding, &value) in bindings.gates.iter_mut().zip(values) {
                if value > 1 {
                    return Err(LiveControlError::InvalidValue);
                }
                for symbol in &binding.bank_symbols {
                    add_initializer(
                        &mut replacements,
                        symbol,
                        binding.initial.into(),
                        value.into(),
                    );
                }
                // Begin with the audible level already adopted. Just seeding the
                // bank would replay the previous gate's five millisecond ramp.
                add_initializer(
                    &mut replacements,
                    &format!("kMixGateState_{}", binding.ordinal),
                    binding.initial.into(),
                    value.into(),
                );
                binding.initial = value;
            }
        }
        if !replacements.is_empty() {
            next.playback.csd_text = replace_initializers(&self.playback.csd_text, replacements)?;
        }
        Ok(next)
    }
}

impl EngineLiveState {
    pub(super) fn gate_open(&self, ordinal: usize) -> bool {
        self.gates
            .as_ref()
            .is_some_and(|gates| gates.get(ordinal) == Some(&1))
    }

    /// Whether the editable project has controls, gates or automation that
    /// need the ordinary engine's live writer for this playback pass.
    pub fn at_revision(&self, revision: u32) -> Self {
        Self {
            revision,
            ..self.clone()
        }
    }

    pub fn requires_ordinary_writer(&self) -> bool {
        self.has_private_controls
            || !self.writable.is_empty()
            || self.gates.is_some()
            || self.parameters.iter().any(|p| p.enabled)
    }

    pub fn manual_preview(
        &self,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Result<EngineManualValue, LiveControlError> {
        let parameter = self
            .parameters
            .iter()
            // A private channel is never reached by its own name.
            .find(|p| p.owner == owner && p.id == parameter_id && p.kind != MACHINE)
            .ok_or(LiveControlError::Unsupported)?;
        self.value(parameter, value)
    }

    /// The writes of one authored control: one, or every channel of a Machine.
    pub fn preview_values(
        &self,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Result<Vec<EngineManualValue>, LiveControlError> {
        let key = (owner.to_owned(), parameter_id.to_owned());
        let Some(channels) = self.machines.channels.get(&key) else {
            return Ok(vec![self.manual_preview(owner, parameter_id, value)?]);
        };
        self.parameters
            .iter()
            .filter(|p| p.kind == MACHINE && channels.contains(&p.id))
            .map(|p| self.value(p, value))
            .collect()
    }

    /// Qualify the authored gain and its restoration value. The host must
    /// independently match the confirmed owner, binding and sounding value.
    pub fn manual_gain_preview(
        &self,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Option<(&LiveMixerGain, f64)> {
        let (binding, fixed) = self
            .routed_gains
            .get(&(owner.to_owned(), parameter_id.to_owned()))?;
        if !matches!(
            self.dynamic_routes,
            DynamicRoutes::Ordinary {
                publishable: true,
                ..
            }
        ) || !binding.accepts_manual_value(value)
        {
            return None;
        }
        self.parameters
            .iter()
            .any(|p| {
                p.owner == owner
                    && p.id == parameter_id
                    && p.kind == "mixer"
                    && p.live
                    && p.eligible
                    && !p.enabled
                    && p.fixed == *fixed
            })
            .then_some((binding, *fixed))
    }

    /// Validate the current author's side of a transient route gesture.
    /// The host must also match its own confirmed, pass-local handle.
    pub fn dynamic_preview(&self, owner: &str, parameter_id: &str, value: f64) -> bool {
        if !self.dynamic_routes.previews() || !value.is_finite() || parameter_id.is_empty() {
            return false;
        }
        let level = self
            .routed_levels
            .get(owner)
            .is_some_and(|id| id == parameter_id);
        let pan = self
            .routed_pans
            .get(owner)
            .is_some_and(|[position, ..]| position == parameter_id);
        let send = self
            .routed_sends
            .as_ref()
            .is_some_and(|s| s.contains(owner));
        let valid = (level && (-96.0..=12.0).contains(&value))
            || ((send || pan) && (0.0..=1.0).contains(&value));
        valid
            && self.parameters.iter().any(|p| {
                p.owner == owner
                    && p.id == parameter_id
                    && p.kind == "mixer"
                    && p.eligible
                    && !p.enabled
                    && (p.min..=p.max).contains(&value)
            })
    }

    /// Validate a transient preview value for a routed Send amount.
    pub fn send_preview(
        &self,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Result<f64, LiveControlError> {
        if !self.previewable_sends.contains(owner) {
            return Err(LiveControlError::Unsupported);
        }
        let parameter = self
            .parameters
            .iter()
            .find(|p| p.owner == owner && p.id == parameter_id)
            .ok_or(LiveControlError::Unsupported)?;
        if parameter.enabled {
            return Err(LiveControlError::Automated);
        }
        if !value.is_finite()
            || !(parameter.min..=parameter.max).contains(&value)
            || !(0.0..=1.0).contains(&value)
        {
            return Err(LiveControlError::InvalidValue);
        }
        Ok(value)
    }

    fn value(
        &self,
        parameter: &AutomationParameter,
        value: f64,
    ) -> Result<EngineManualValue, LiveControlError> {
        if parameter.enabled {
            return Err(LiveControlError::Automated);
        }
        self.bound_value(parameter, value)
    }

    /// A write checked against the running pass alone.
    fn bound_value(
        &self,
        parameter: &AutomationParameter,
        value: f64,
    ) -> Result<EngineManualValue, LiveControlError> {
        let binding = self
            .writable
            .get(&(parameter.owner.clone(), parameter.id.clone()))
            .ok_or(LiveControlError::Unsupported)?;
        check_manual_value(binding, value)?;
        Ok(EngineManualValue {
            owner: binding.owner.clone(),
            parameter_id: binding.parameter_id.clone(),
            channel: binding.channel.clone(),
            value,
            level: parameter.kind == "mixer",
            machine: (parameter.kind == MACHINE)
                .then(|| self.machines.owners.get(&parameter.id))
                .flatten()
                .map(|source| format!("{source:?}")),
            generation: self.generation.clone(),
        })
    }

    /// Only a verified decrease on the same compiled manual strip can
    /// precede an atomic gate change. Pan, Sends and unknown owners stay back.
    pub fn is_mixer_attenuation(&self, value: &EngineManualValue) -> bool {
        value.level
            && Arc::ptr_eq(&self.generation, &value.generation)
            && self.switches.contains_key(&value.parameter_id)
            && self.parameters.iter().any(|previous| {
                previous.kind == "mixer"
                    && previous.mixer_entry_index.is_none()
                    && !previous.enabled
                    && previous.owner == value.owner
                    && previous.id == value.parameter_id
                    && previous.manual.unwrap_or(previous.fixed) > value.value
                    // An absent compiled strip keeps this comparison value
                    // across Undo, but has no writable channel until restored.
                    && self.writable.get(&(value.owner.clone(), value.parameter_id.clone()))
                        .is_none_or(|bound| bound.channel == value.channel)
            })
    }

    /// A folded edit may change a strip switch while its new routing
    /// cannot be installed. Losing or restoring a soloed source needs a
    /// gate proposal even when a replacement reuses the level identifier.
    pub fn mixer_switches_changed(&self, after: &Self) -> bool {
        if !Arc::ptr_eq(&self.generation, &after.generation) {
            return false;
        }
        let source_changed = |switch: &Switch, other: Option<&Switch>| {
            switch.source.is_some() && other.and_then(|s| s.source) != switch.source
        };
        self.switches.iter().any(|(id, old)| {
            let now = after.switches.get(id);
            now.is_some_and(|new| old.value() != new.value())
                || old.solo && source_changed(old, now)
        }) || after
            .switches
            .iter()
            .any(|(id, now)| now.solo && source_changed(now, self.switches.get(id)))
    }

    /// Compare a later projection of this pass, keeping no traffic for a
    /// return to the same effective gate vector. Read values only from the
    /// later state. A value without a write is reported, never a reason to
    /// drop the others.
    pub fn update_to(&self, after: &Self) -> Result<EngineLiveUpdate, LiveControlError> {
        Ok(self.advance_to(after)?.0)
    }

    /// The writes that bring a pass holding `self` to `after`, and what it
    /// holds once they land. A value it can't take keeps its old fields, so a
    /// later projection asks for it again.
    pub fn advance_to(&self, after: &Self) -> Result<(EngineLiveUpdate, Self), LiveControlError> {
        self.advance(after, true)
    }

    /// A shared launcher can temporarily lose a compiled strip during startup or playback.
    /// Carry its comparison values through the gap, without granting any
    /// preview or write authority until the same control is projected again.
    pub fn advance_held_mixer_to(
        &self,
        after: &Self,
        plan: &EnginePlan,
    ) -> Result<(EngineLiveUpdate, Self), LiveControlError> {
        if !Arc::ptr_eq(&self.generation, &plan.binding_generation) {
            return Err(LiveControlError::StaleDocument);
        }
        let catalog = plan
            .shared_mixer
            .as_ref()
            .ok_or(LiveControlError::Unsupported)?;
        let (update, mut held) = self.advance_to(after)?;
        for old in &self.parameters {
            if old.kind != "mixer"
                || old.mixer_entry_index.is_some()
                || old.enabled
                || !self.switches.contains_key(&old.id)
                || held.switches.contains_key(&old.id)
                || !catalog
                    .controls
                    .iter()
                    .any(|c| c.owner == old.owner && c.parameter_id == old.id)
            {
                continue;
            }
            held.switches
                .insert(old.id.clone(), self.switches[&old.id].clone());
            held.parameters.push(old.clone());
        }
        Ok((update, held))
    }

    /// Compare an individual edit for user feedback. Automation can take
    /// over a compiled control even when that makes a replacement rack
    /// ineligible. This edit does not request a replacement. Delivery and
    /// other pending controls still report their own failures.
    pub fn update_for_edit(
        &self,
        after: &Self,
        edit: crate::project::LiveEdit,
    ) -> Result<EngineLiveUpdate, LiveControlError> {
        self.advance(after, edit != crate::project::LiveEdit::Automation)
            .map(|(change, _)| change)
    }

    fn advance(
        &self,
        after: &Self,
        report_rack: bool,
    ) -> Result<(EngineLiveUpdate, Self), LiveControlError> {
        self.check_successor(after)?;
        let before: HashMap<_, _> = self
            .parameters
            .iter()
            .map(|p| ((p.owner.as_str(), p.id.as_str()), p))
            .collect();
        let mut held = after.clone();
        let mut values = vec![];
        let mut deferred = None;
        self.pan
            .changes(after, &self.generation, &mut values, &mut deferred);
        let mut curved = vec![];
        for current in &mut held.parameters {
            let Some(&old) = before.get(&(current.owner.as_str(), current.id.as_str())) else {
                continue;
            };
            // A knob under a curve writes the curve. Its fallback stays
            // unsaid, so that releasing the channel writes it.
            if current.enabled && current.kind == MACHINE {
                if (old.fixed, old.manual) != (current.fixed, current.manual)
                    && automation::same_lane(old, current)
                    && let Some(binding) = self
                        .writable
                        .get(&(current.owner.clone(), current.id.clone()))
                {
                    curved.push(binding.channel.clone());
                }
                (current.fixed, current.manual) = (old.fixed, old.manual);
                continue;
            }
            let value = current.manual.unwrap_or(current.fixed);
            if old.manual.unwrap_or(old.fixed) == value {
                continue;
            }
            if after.routed_levels.get(&current.owner) == Some(&current.id)
                || after
                    .routed_gains
                    .contains_key(&(current.owner.clone(), current.id.clone()))
                || after
                    .routed_pans
                    .get(&current.owner)
                    .is_some_and(|ids| ids.contains(&current.id))
                || after
                    .routed_sends
                    .as_ref()
                    .is_some_and(|sends| sends.contains(&current.owner))
            {
                // Committed dynamic amounts travel with the full routing image.
                // A restored preview does not mean that image was published.
                if after.dynamic_routes.preview_only() {
                    deferred = Some(LiveControlError::Unsupported);
                }
                continue;
            }
            let mut expected = old.clone();
            ignore_live_fields(&mut expected, current);
            // A route-only move does not advance the handed-over values.
            // The retained knob can therefore still carry its old strip on
            // the first actual write. Only a qualified dynamic projection
            // with the same compiled owner and writable channel may follow.
            if expected.mixer_channel != current.mixer_channel
                && after.dynamic_routes.previews()
                && let Some(gain) = &after.guarded_gain
                && gain.owner == current.owner
                && after
                    .writable
                    .get(&(current.owner.clone(), current.id.clone()))
                    .is_some_and(|writer| writer.channel == gain.channel)
            {
                expected.mixer_channel.clone_from(&current.mixer_channel);
            }
            let next = if expected != *current {
                Err(LiveControlError::BindingChanged)
            } else if current.enabled && current.semantic_group.is_some() {
                // A whole BlueX7 voice also moves automated fallbacks.
                Err(LiveControlError::Automated)
            } else {
                after.value(current, value)
            };
            match next {
                Ok(next) => values.push(next),
                Err(error) => {
                    if !(current.enabled && current.semantic_group.is_some()) {
                        deferred = Some(error);
                    }
                    (current.fixed, current.manual) = (old.fixed, old.manual);
                }
            }
        }
        // A Machine value with no channel waits for the next Play: Score text,
        // and placements the pass never compiled.
        for (source, now) in &after.machines.sounds {
            if let Some(old) = self.machines.sounds.get(source)
                && (old.score_text != now.score_text || now.unheard && old.controls != now.controls)
            {
                deferred = Some(LiveControlError::Unsupported);
            }
        }
        if after
            .uncompiled
            .iter()
            .any(|switch| !self.uncompiled.contains(switch))
            || (report_rack
                && after.waiting_rack.is_some()
                && after.waiting_rack != self.waiting_rack)
        {
            deferred = Some(LiveControlError::Unsupported);
        }
        // A switch that the pass has no gate for waits, and says so.
        if after.switches.iter().any(|(id, now)| {
            let before = self.switches.get(id);
            !now.heard
                && (now.value() != before.map_or((false, false), Switch::value)
                    // Its arrival is announced by the edit that added it.
                    || before.is_some_and(|before| before.unheard_sound != now.unheard_sound))
        }) {
            deferred = Some(LiveControlError::Unsupported);
        }
        let gates = if after.routed_sends.is_none() && after.gates.is_some() {
            held.gates.clone().filter(|_| self.gates != held.gates)
        } else {
            None
        };
        if after.gates.is_none() {
            held.gates.clone_from(&self.gates);
        }
        Ok((
            EngineLiveUpdate {
                values,
                gates,
                deferred,
                curved,
            },
            held,
        ))
    }

    /// Count what `after` leaves waiting as already said. Its writes stay to
    /// be offered again.
    pub fn told(mut self, after: &Self) -> Self {
        self.uncompiled.clone_from(&after.uncompiled);
        self.waiting_rack = after.waiting_rack;
        // Keep pending parameter values for the next commit, but a deferred
        // edit can revoke a binding even when its public IDs have not changed.
        // A new preview may use only writers still authorized on this pass.
        self.writable.retain(|key, control| {
            Arc::ptr_eq(&self.generation, &after.generation)
                && after.writable.get(key) == Some(control)
        });
        // Send previews must also match the current owners and tap positions.
        self.previewable_sends.clone_from(&after.previewable_sends);
        // A deferred move can leave a valid numeric control on the wrong
        // tap. Only a fresh qualifying projection can re-enable preview.
        self.dynamic_routes = DynamicRoutes::None;
        self.switches.clone_from(&after.switches);
        self
    }

    /// Routes that the pass can't express. A new one says so.
    pub(in crate::project) fn with_waiting(
        mut self,
        routes: Vec<String>,
        rack: Option<u64>,
    ) -> Self {
        self.waiting_rack = rack;
        self.uncompiled.extend(routes);
        self
    }

    /// Applied only after the entire authored routing candidate qualifies.
    /// The graph takes all Sends, all switches and the new Subchannels’ levels and Balance.
    /// Keep their parameters for identity and automation comparisons without
    /// inventing any preview channels or ordinary control writers.
    pub(in crate::project) fn with_dynamic_routes(
        mut self,
        sends: HashSet<String>,
        levels: HashMap<String, String>,
        pans: HashMap<String, [String; 4]>,
        candidate: &LiveMixerRoutingCandidate,
        publishable: bool,
        ordinary: Option<(usize, usize)>,
    ) -> Self {
        self.dynamic_routes = match ordinary {
            Some((startup_strips, startup_sends)) => DynamicRoutes::Ordinary {
                startup_strips,
                startup_sends,
                publishable,
            },
            None => DynamicRoutes::Shared { publishable },
        };
        self.routed_levels = levels;
        self.routed_pans = pans;
        self.routed_gains = candidate
            .cold_manual_gains()
            .into_iter()
            .map(|(key, gain, fixed)| {
                (
                    (key.to_owned(), gain.parameter_id().to_owned()),
                    (gain.clone(), fixed),
                )
            })
            .collect();
        if candidate.inserted_gain_amount_only()
            && let Some(lane) = candidate.inserted_gain_automation()
            && let Some(value) = lane.manual_value
        {
            self.routed_gains.insert(
                (lane.owner.clone(), lane.binding.parameter_id().to_owned()),
                (lane.binding.clone(), value),
            );
        }
        let inserts = !candidate.retain_effect() && !candidate.effect().processors.is_empty();
        // The route projection validates every non-Master effect before
        // taking responsibility for its switch. Keep all other diagnostics.
        self.uncompiled.retain(|entry| {
            !(entry.starts_with("send:") || inserts && entry.starts_with("effect:"))
        });
        for switch in self.switches.values_mut() {
            switch.heard = true;
            switch.unheard_sound = None;
        }
        self.with_native_routes(Arc::new(sends), HashSet::new())
    }

    pub(in crate::project) fn with_native_routes(
        mut self,
        sends: Arc<HashSet<String>>,
        previewable: HashSet<String>,
    ) -> Self {
        self.previewable_sends = previewable;
        self.writable.retain(|(owner, _), _| !sends.contains(owner));
        // Keep the stock gate image for automation admission, including the
        // first edit after native Bind. The route owner publishes gate writes.
        self.routed_sends = Some(sends);
        self
    }

    fn check_successor(&self, after: &Self) -> Result<(), LiveControlError> {
        if !Arc::ptr_eq(&self.generation, &after.generation) || self.revision > after.revision {
            return Err(LiveControlError::StaleDocument);
        }
        Ok(())
    }
}

/// Take over what a live pass may change, leaving the compiled identity and
/// domain to compare.
fn ignore_live_fields(expected: &mut AutomationParameter, current: &AutomationParameter) {
    // Names, numbers and positions only describe the control.
    expected.owner_label.clone_from(&current.owner_label);
    expected.label.clone_from(&current.label);
    expected.path.clone_from(&current.path);
    expected.mixer_entry_index = current.mixer_entry_index;
    expected.track.clone_from(&current.track);
    expected.menu = current.menu;
    expected.fixed = current.fixed;
    expected.manual = current.manual;
    expected.enabled = current.enabled;
    expected.points.clone_from(&current.points);
    expected.color = current.color;
    expected.live = current.live;
    expected.eligible = current.eligible;
    // A Machine's curve is projected from the parameter as it now stands.
    if current.kind == MACHINE {
        expected.curve.clone_from(&current.curve);
        expected.resolution.clone_from(&current.resolution);
    }
}

fn check_manual_value(binding: &EngineControl, value: f64) -> Result<(), LiveControlError> {
    if !value.is_finite() || !(binding.min..=binding.max).contains(&value) {
        return Err(LiveControlError::InvalidValue);
    }
    Ok(())
}

pub(in crate::project) fn add_initializer(
    replacements: &mut HashMap<String, String>,
    symbol: &str,
    before: f64,
    after: f64,
) {
    if before != after {
        replacements.insert(
            format!("{symbol} init {}\n", blue_number(before)),
            format!("{symbol} init {}\n", blue_number(after)),
        );
    }
}

pub(in crate::project) fn replace_initializers(
    text: &str,
    mut replacements: HashMap<String, String>,
) -> Result<String, LiveControlError> {
    let (before, body) = text
        .split_once("<CsInstruments>\n")
        .ok_or(LiveControlError::InvalidPreparedPass)?;
    let (body, after) = body
        .split_once("</CsInstruments>")
        .ok_or(LiveControlError::InvalidPreparedPass)?;
    let mut next = String::with_capacity(text.len());
    next.push_str(before);
    next.push_str("<CsInstruments>\n");
    let mut replaced = HashSet::new();
    for line in body.split_inclusive('\n') {
        if let Some(replacement) = replacements.remove(line) {
            replaced.insert(line);
            next.push_str(&replacement);
        } else if replaced.contains(line) {
            return Err(LiveControlError::InvalidPreparedPass);
        } else {
            next.push_str(line);
        }
    }
    if !replacements.is_empty() {
        return Err(LiveControlError::InvalidPreparedPass);
    }
    next.push_str("</CsInstruments>");
    next.push_str(after);
    Ok(next)
}
