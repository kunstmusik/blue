//! Resolve committed changes against one performance and reseed its prepared
//! material for a natural repeat. The host owns admission, ordered receipts
//! and the distinction between confirmed values and transient previews.
use super::{EngineControl, EngineControlPolicy, EnginePlan};
use crate::project::{
    AutomationParameter, ProjectDocument, csd::authored_gates, format::blue_number, mixer::Mixer,
};
use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::Arc,
};

mod automation;
use automation::AutomationProjection;
pub use automation::EngineAutomationValue;

#[derive(Clone, Debug)]
pub struct EngineManualValue {
    pub owner: String,
    pub parameter_id: String,
    pub channel: String,
    pub value: f64,
    generation: Arc<()>,
}

#[derive(Debug)]
pub struct EngineLiveUpdate {
    pub values: Vec<EngineManualValue>,
    /// The entire effective vector in the original compile's gate order.
    pub gates: Option<Vec<u8>>,
}

/// Small authored projection for a live candidate revision. No document,
/// score, host request or script is retained or evaluated.
#[derive(Debug)]
pub struct EngineLiveState {
    generation: Arc<()>,
    revision: u32,
    parameters: Vec<AutomationParameter>,
    writable: HashMap<(String, String), EngineControl>,
    has_private_controls: bool,
    automation: AutomationProjection,
    gates: Option<Vec<u8>>,
    routed_sends: Option<Arc<HashSet<String>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveControlError {
    StaleDocument,
    ClockChanged,
    BindingChanged,
    AutomationDefinitionChanged,
    AutomationSeedChanged,
    UnqualifiedAutomation,
    AutomationProjection(&'static str),
    Unsupported,
    Automated,
    InvalidValue,
    InvalidPreparedPass,
}

impl fmt::Display for LiveControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StaleDocument => "The project revision is outside the active performance.",
            Self::ClockChanged => "The project playback clock or render range has changed.",
            Self::BindingChanged => "The active engine binding has changed.",
            Self::AutomationDefinitionChanged => {
                "Changing installed automation ownership requires replay."
            }
            Self::AutomationSeedChanged => {
                "Changing an automation-owned fixed value requires replay."
            }
            Self::UnqualifiedAutomation => "This parameter's update policy requires replay.",
            Self::AutomationProjection(reason) => reason,
            Self::Unsupported => "This control requires replay.",
            Self::Automated => "Automation owns this control.",
            Self::InvalidValue => "The control value is outside its compiled domain.",
            Self::InvalidPreparedPass => "The prepared pass has ambiguous initializers.",
        })
    }
}

impl std::error::Error for LiveControlError {}

impl EnginePlan {
    /// Project authored values without compiling or running scripts. Callers
    /// must also require compatible typed change metadata for each transition.
    pub fn live_state(
        &self,
        document: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.live_state_with_gate_mixer(document, None)
    }

    // The qualified routing profile can restore its startup outputs for
    // gate binding comparison while keeping authored controls and revision.
    pub(in crate::project) fn live_state_with_gate_mixer(
        &self,
        document: &ProjectDocument,
        gate_mixer: Option<&Mixer>,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.project_controls(document, gate_mixer, false)
    }

    /// A qualified fixed Master Post chain has no parameter bindings. An
    /// incompatible paste may add new ones that cannot sound on this pass.
    /// Never expose those to the writer, or relax any existing binding.
    pub fn live_master_controls(
        &self,
        document: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.project_controls(document, None, true)
    }

    pub(in crate::project) fn project_controls(
        &self,
        document: &ProjectDocument,
        gate_mixer: Option<&Mixer>,
        defer_post: bool,
    ) -> Result<EngineLiveState, LiveControlError> {
        let project = document
            .project()
            .filter(|_| !document.load_failed)
            .filter(|_| document.document == self.document && document.revision >= self.revision)
            .ok_or(LiveControlError::StaleDocument)?;
        if !self.live_only
            && (project.render_start != self.render_start
                || project.render_end != self.render_end
                || project.global_sco != self.clock_source.global_score
                || project.score.timing.active_tempos() != self.clock_source.project_tempos)
        {
            return Err(LiveControlError::ClockChanged);
        }
        let mixer = gate_mixer.unwrap_or(&project.mixer);
        let gates = match (
            self.playback.mixer_gate_bindings.as_ref(),
            authored_gates(mixer).map_err(|_| LiveControlError::BindingChanged)?,
        ) {
            (None, None) => None,
            (Some(expected), Some(current)) if expected.signature == current.signature => {
                Some(current.gates.iter().map(|gate| gate.initial).collect())
            }
            _ => return Err(LiveControlError::BindingChanged),
        };
        let mut parameters = document.automation_parameters();
        if defer_post {
            use crate::project::{MixerTap, mixer::MixerChannelSlot};
            let post: HashSet<_> = document
                .identities
                .mixer_entry_keys(MixerChannelSlot::Master, MixerTap::Post)
                .iter()
                .map(|key| document.mixer_entry_id(*key))
                .collect();
            parameters.retain(|p| !post.contains(&p.owner));
        }
        let mut by_id: HashMap<_, _> = parameters
            .iter()
            .filter(|p| p.eligible)
            .map(|p| (p.id.as_str(), p))
            .collect();
        let mut writable = HashMap::new();
        let mut automation = AutomationProjection::new(self);
        let mut has_private_controls = false;
        for (binding, compiled) in self.controls.iter().zip(&self.playback.parameters) {
            if compiled.private.is_some() {
                // Private score render instances belong to this pass. They
                // are not writable from the current authored owner catalog.
                has_private_controls = true;
                continue;
            }
            let p = by_id
                .remove(binding.parameter_id.as_str())
                .ok_or(LiveControlError::BindingChanged)?;
            if p.owner != binding.owner
                || p.name != compiled.name
                || p.min != binding.min
                || p.max != binding.max
                || p.resolution != binding.resolution
                || EngineControlPolicy::from_name(&p.policy) != Some(binding.policy)
            {
                return Err(LiveControlError::BindingChanged);
            }
            let qualified = p.live && self.live_channels.contains(&binding.channel);
            automation.bind(binding, qualified);
            if qualified && !binding.manual_locked {
                // Writable targets have no automation definitions to clone.
                writable.insert((p.owner.clone(), p.id.clone()), binding.clone());
            }
        }
        if !by_id.is_empty() {
            return Err(LiveControlError::BindingChanged);
        }
        Ok(EngineLiveState {
            generation: self.binding_generation.clone(),
            revision: document.revision,
            parameters,
            writable,
            has_private_controls,
            automation,
            gates,
            routed_sends: None,
        })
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
        if by_channel.len() != confirmed.len() {
            return Err(LiveControlError::BindingChanged);
        }
        let mut replacements = HashMap::new();
        let mut used = 0;
        for (binding, compiled) in next.controls.iter_mut().zip(&mut next.playback.parameters) {
            let Some(value) = by_channel.get(binding.channel.as_str()) else {
                continue;
            };
            used += 1;
            if !Arc::ptr_eq(&self.binding_generation, &value.generation)
                || binding.owner != value.owner
                || binding.parameter_id != value.parameter_id
                || !self.live_channels.contains(&binding.channel)
            {
                return Err(LiveControlError::BindingChanged);
            }
            check_manual_value(binding, value.value)?;
            add_initializer(
                &mut replacements,
                &binding.channel,
                binding.value,
                value.value,
            );
            binding.value = value.value;
            compiled.value = value.value;
        }
        if used != confirmed.len() {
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
        next.restage_automation(automation, &mut replacements)?;
        if !replacements.is_empty() {
            next.playback.csd_text = replace_initializers(&self.playback.csd_text, replacements)?;
        }
        Ok(next)
    }
}

impl EngineLiveState {
    /// Whether the editable project has controls, gates or automation that
    /// need the ordinary engine's live writer for this playback pass.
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
            .find(|p| p.owner == owner && p.id == parameter_id)
            .ok_or(LiveControlError::Unsupported)?;
        self.value(parameter, value)
    }

    /// Validate a transient preview value for a routed post-fader Send amount.
    pub fn send_preview(
        &self,
        owner: &str,
        parameter_id: &str,
        value: f64,
    ) -> Result<f64, LiveControlError> {
        if !self
            .routed_sends
            .as_ref()
            .is_some_and(|sends| sends.contains(owner))
        {
            return Err(LiveControlError::Unsupported);
        }
        let parameter = self
            .parameters
            .iter()
            .find(|p| p.owner == owner && p.id == parameter_id)
            .ok_or(LiveControlError::Unsupported)?;
        if parameter.enabled || self.automation.installed_lock(&parameter.id) {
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
        if parameter.enabled || self.automation.installed_lock(&parameter.id) {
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
            generation: self.generation.clone(),
        })
    }

    /// Compare adjacent committed revisions, keeping no traffic for a return
    /// to the same effective gate vector. Read values only from the later state.
    pub fn update_to(&self, after: &Self) -> Result<EngineLiveUpdate, LiveControlError> {
        self.check_adjacent(after)?;
        let mut values = vec![];
        for (before, current) in self.parameters.iter().zip(&after.parameters) {
            if before == current
                || (before.owner == current.owner
                    && before.id == current.id
                    && after
                        .routed_sends
                        .as_ref()
                        .is_some_and(|sends| sends.contains(&current.owner)))
            {
                continue;
            }
            let mut expected = before.clone();
            expected.fixed = current.fixed;
            expected.manual = current.manual;
            if expected != *current {
                return Err(LiveControlError::BindingChanged);
            }
            let value = current.manual.unwrap_or(current.fixed);
            // A whole BlueX7 voice also moves automated fallbacks. The running
            // pass decides which channels its automation holds, because a
            // deferred change can leave the document disagreeing with it.
            if current.semantic_group.is_some() {
                if !after.automation.installed_lock(&current.id) {
                    values.push(after.bound_value(current, value)?);
                }
                continue;
            }
            // Both authorities must permit the write, including restoration
            // via undo when the destination happens to equal the compile seed.
            self.value(before, value)?;
            values.push(after.value(current, value)?);
        }
        Ok(EngineLiveUpdate {
            values,
            gates: if after.routed_sends.is_none() && self.gates != after.gates {
                after.gates.clone()
            } else {
                None
            },
        })
    }

    pub(in crate::project) fn with_native_routes(mut self, sends: Arc<HashSet<String>>) -> Self {
        self.writable.retain(|(owner, _), _| !sends.contains(owner));
        // Keep the stock gate image for automation admission, including the
        // first edit after native Bind. The route owner publishes gate writes.
        self.routed_sends = Some(sends);
        self
    }

    fn check_adjacent(&self, after: &Self) -> Result<(), LiveControlError> {
        if !Arc::ptr_eq(&self.generation, &after.generation)
            || self.revision.checked_add(1) != Some(after.revision)
        {
            return Err(LiveControlError::StaleDocument);
        }
        if self.parameters.len() != after.parameters.len() {
            return Err(LiveControlError::BindingChanged);
        }
        Ok(())
    }
}

fn check_manual_value(binding: &EngineControl, value: f64) -> Result<(), LiveControlError> {
    if binding.manual_locked {
        return Err(LiveControlError::Automated);
    }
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
