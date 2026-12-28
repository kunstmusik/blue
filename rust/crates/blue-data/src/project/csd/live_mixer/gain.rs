//! A warm gain reads a stock Mixer writer. An isolated cold gain reads
//! a separate numeric port allocated by its delivery owner.
//! Its value may change independently of chain adoption and is never a literal.
use super::{Effect, EnginePlan, LiveMixerCandidate, LiveMixerInput, LiveMixerLane};
use crate::project::{
    BsbKind, EngineControl, EngineControlPolicy, bsb::KnobIdentity, engine_plan::GuardedGain,
};

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerGain {
    id: String,
    name: String,
    widget: KnobIdentity,
    bounds: (f64, f64),
    resolution: String,
}

impl super::ProjectDocument {
    // Remember a conflict even if the offending code is later edited out
    // of the document: that code is still compiled in the running pass.
    pub(in crate::project) fn guarded_gain(
        &self,
        project: &super::BlueData,
        controls: &[EngineControl],
    ) -> Option<GuardedGain> {
        let mixer = &project.mixer;
        if !mixer.enabled
            || mixer.panning
            || !mixer.subs.is_empty()
            || !mixer.master.chains[super::MixerTap::Pre.slot()].is_empty()
            || mixer
                .sources
                .iter()
                .any(|c| c.chains.iter().any(|chain| !chain.is_empty()))
        {
            return None;
        }
        let [super::Entry::Effect(effect)] =
            mixer.master.chains[super::MixerTap::Post.slot()].as_slice()
        else {
            return None;
        };
        if !effect.enabled || effect.parameters.is_empty() {
            return None;
        }
        let (_, gain) = super::stereo_lanes(effect)?;
        let binding = gain?;
        let writer = controls.iter().find(|c| c.parameter_id == binding.id)?;
        Some(GuardedGain {
            binding,
            owner: writer.owner.clone(),
            channel: writer.channel.clone(),
            clear: super::delay::bound_gain_ports_clear(project, &writer.channel),
        })
    }
}

impl EnginePlan {
    // Applies to ordinary and pre-admission projections as well as a
    // confirmed dynamic pass. No failed template can retain a preview.
    pub(in crate::project) fn blocked_gain(
        &self,
        doc: &super::ProjectDocument,
        project: &super::BlueData,
    ) -> Option<&str> {
        let guard = self.guarded_gain.as_ref()?;
        let current = doc
            .resolve_mixer_entry(&guard.owner)
            .ok()
            .and_then(|(_, at)| {
                let (_, channel) = project
                    .mixer
                    .channels()
                    .find(|(slot, _)| *slot == at.channel)?;
                let super::Entry::Effect(effect) = channel.chains[at.tap.slot()].get(at.index)?
                else {
                    return None;
                };
                Some(effect)
            });
        (!guard.clear
            || !super::delay::bound_gain_ports_clear(project, &guard.channel)
            || !current.is_some_and(|effect| guard.binding.matches_template(effect)))
        .then_some(guard.binding.id.as_str())
    }
}

impl LiveMixerGain {
    /// The parameter on this entry. Compare the entire binding for ownership:
    /// a replacement knob may have the same serialized parameter ID.
    pub fn parameter_id(&self) -> &str {
        &self.id
    }

    /// Only after stereo_lanes has proved the exact manual knob and code.
    pub(super) fn cold_value(&self, effect: &Effect) -> Option<f64> {
        let [parameter] = effect.parameters.as_slice() else {
            return None;
        };
        let value = parameter.automation.fixed;
        (parameter.id == self.id
            && !self.id.is_empty()
            && !parameter.automation.enabled
            && self.bounds == (0.0, 1.0)
            && (0.0..=1.0).contains(&value))
        .then_some(value)
    }

    pub(super) fn matches_template(&self, effect: &Effect) -> bool {
        // Automation can take over only the original manual template.
        let mut manual;
        let effect = if matches!(effect.parameters.as_slice(), [p] if p.automation.enabled) {
            manual = effect.clone();
            manual.parameters[0].automation.enabled = false;
            &manual
        } else {
            effect
        };
        super::stereo_lanes(effect).is_some_and(|(_, gain)| gain.as_ref() == Some(self))
    }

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
        if plan
            .guarded_gain
            .as_ref()
            .is_some_and(|guard| guard.binding.id == self.id && !guard.clear)
        {
            return None;
        }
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
