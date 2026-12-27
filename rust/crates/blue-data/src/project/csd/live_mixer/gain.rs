//! A warm gain reads the existing control from the stock Mixer compilation.
//! Its value may change independently of chain adoption and is never a literal.
use super::{Effect, EnginePlan, LiveMixerCandidate, LiveMixerInput, LiveMixerLane};
use crate::project::{BsbKind, EngineControlPolicy, bsb::KnobIdentity};

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerGain {
    id: String,
    name: String,
    widget: KnobIdentity,
    bounds: (f64, f64),
    resolution: String,
}

impl LiveMixerGain {
    pub(super) fn qualify(effect: &Effect) -> Option<Self> {
        let [parameter] = effect.parameters.as_slice() else {
            return None;
        };
        let interface = effect
            .interface
            .root
            .projection(&effect.parameters, None, vec![], effect.interface.grid())
            .ok()?;
        let mut controls = interface
            .widgets
            .iter()
            .filter(|widget| !matches!(widget.kind, BsbKind::Label { .. }));
        let knob = controls.next()?;
        let BsbKind::Knob {
            min,
            max,
            value,
            binding,
            ..
        } = &knob.kind
        else {
            return None;
        };
        if controls.next().is_some()
            || binding.manual_id() != Some(parameter.id.as_str())
            || parameter.control().bounds != (*min, *max)
            || *value != parameter.automation.fixed
            || !(*min..=*max).contains(value)
            || knob.name != parameter.name
            || knob.name.is_empty()
            || !knob
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        let token = format!("<{}>", knob.name);
        let mut lines = effect
            .code
            .lines()
            .map(|line| line.split(';').next().unwrap_or_default().trim())
            .filter(|line| !line.is_empty());
        for lane in ["1", "2"] {
            let (output, expression) = lines.next()?.split_once('=')?;
            let (input, scale) = expression.split_once('*')?;
            if output.trim() != format!("aout{lane}")
                || input.trim() != format!("ain{lane}")
                || scale.trim() != token
            {
                return None;
            }
        }
        if lines.next().is_some() {
            return None;
        }
        Some(Self {
            id: parameter.id.clone(),
            widget: effect.interface.root.bound_knob(parameter, &knob.id)?,
            name: parameter.name.clone(),
            bounds: parameter.control().bounds,
            resolution: parameter.automation.resolution_text().into(),
        })
    }

    pub(super) fn lanes() -> [LiveMixerLane; 2] {
        [LiveMixerInput::Left, LiveMixerInput::Right]
            .map(|input| LiveMixerLane { input, gain: 1.0 })
    }

    /// Check the actual writer and generated symbol at its original ordinal.
    /// No authored text or caller-provided channel name becomes Csound code.
    pub(super) fn channel<'a>(&self, plan: &'a EnginePlan, key: &str) -> Option<&'a str> {
        let mut writers = plan
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.parameter_id == self.id);
        let (index, writer) = writers.next()?;
        let compiled = plan.playback.parameters.get(index)?;
        (writers.next().is_none()
            && writer.owner == key
            && writer.policy == EngineControlPolicy::Continuous
            && !writer.manual_locked
            && writer.automation.is_none()
            && writer.value == compiled.value
            && (writer.min, writer.max) == self.bounds
            && writer.resolution == self.resolution
            && writer.channel == format!("gk_blue_auto{index}")
            && compiled.compilation_var_name == writer.channel
            && compiled.unique_id == self.id
            && compiled.name == self.name
            && !compiled.automation_enabled
            && compiled.private.is_none()
            && !plan
                .controls
                .iter()
                .enumerate()
                .any(|(i, c)| i != index && c.channel == writer.channel))
        .then_some(writer.channel.as_str())
    }
}

impl LiveMixerCandidate {
    /// Keep each warm writer in the chain, even while bypassed. Removing it
    /// would leave no way to reconstruct it in the cold rack on undo.
    pub(super) fn retains_writers(&self, previous: &Self) -> bool {
        let bound = |chain: &Self| {
            chain
                .processors
                .iter()
                .filter(|p| p.binding.is_some())
                .count()
        };
        bound(self) == bound(previous)
            && previous
                .processors
                .iter()
                .filter(|p| p.binding.is_some())
                .all(|prior| {
                    self.processors
                        .iter()
                        .any(|p| p.key == prior.key && p.binding == prior.binding)
                })
    }
}
