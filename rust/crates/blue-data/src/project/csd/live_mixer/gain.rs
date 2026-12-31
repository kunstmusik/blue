//! A warm gain reads a stock Mixer writer. An isolated cold gain reads
//! a separate numeric port allocated by its delivery owner.
//! Its value may change independently of chain adoption and is never a literal.
use super::{
    Effect, EnginePlan, LiveMixerCandidate, LiveMixerInput, LiveMixerLane, LiveMixerProcessor,
    MixerChannelSlot, MixerTap,
};
use crate::project::{
    BsbKind, BsbOrientation, BsbResolution, BsbWidget, EngineControl, EngineControlPolicy,
    bsb::WidgetIdentity, engine_plan::GuardedGain,
};

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerGain(Binding);

#[derive(Clone, Debug, PartialEq)]
enum Binding {
    Shared(GainDial),
    Selector(GainDial, WidgetIdentity),
    // Each flattened preview handle must prove its port and both dial
    // incarnations, even when the sibling alone has been replaced.
    Port(std::sync::Arc<[GainDial; 2]>, usize),
    Independent(Box<[LiveMixerGain; 2]>),
}

#[derive(Clone, Debug, PartialEq)]
struct GainDial {
    id: String,
    name: String,
    widget: WidgetIdentity,
    grid: Option<BsbResolution>,
    bounds: (f64, f64),
    resolution: String,
}

/// Proposal on its original playback clock. No native token, channel or
/// permission to publish the effect or write its control.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerGainAutomation {
    pub owner: String,
    /// Authored strip ordinal times two, plus zero for Pre or one for Post.
    /// This is not an allocated engine site.
    pub site: usize,
    /// Number of preceding Sends, including bypassed Sends.
    pub before: usize,
    /// Includes the dial incarnation, independent of its serialized ID.
    pub binding: LiveMixerGain,
    pub automation: crate::project::EngineAutomation,
    /// Some only after release to a checked fixed amount. The original
    /// curve is retained for restoration by the same private writer.
    pub manual_value: Option<f64>,
    // A playback cut can hide changes before or after the projected curve.
    pub(super) authored_points: Vec<(f64, f64)>,
    // Identical points from another launcher cannot establish clock ownership.
    pub(super) shared_clock: Option<super::LiveMixerRoutingBinding>,
}

impl LiveMixerGainAutomation {
    /// Shared launcher points use authored beats. Ordinary Score points use
    /// elapsed seconds relative to the original render cut.
    pub fn uses_project_beats(&self) -> bool {
        self.shared_clock.is_some()
    }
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
        let writer = controls
            .iter()
            .find(|c| c.parameter_id == binding.parameter_id())?;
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
        .then_some(guard.binding.parameter_id())
    }
}

impl LiveMixerGain {
    /// The first parameter of a processor, or the individual parameter
    /// for an element of manual_bindings(). Compare the entire owner before
    /// reuse: a replacement dial may have the same serialized parameter ID.
    pub fn parameter_id(&self) -> &str {
        &self.primary_dial().id
    }

    /// Exact authored automation grid for the same parameter as parameter_id().
    pub fn resolution(&self) -> &str {
        &self.primary_dial().resolution
    }

    /// Slider steps belong to the widget, even when its automation parameter
    /// is continuous. Never round an independent preview or staged write here.
    pub fn accepts_manual_value(&self, value: f64) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.primary_dial()
            .grid
            .as_ref()
            .is_none_or(|grid| grid.snap_slider(value, 0.0, 1.0) == Some(value))
    }

    fn primary_dial(&self) -> &GainDial {
        match &self.0 {
            Binding::Shared(knob) | Binding::Selector(knob, _) => knob,
            Binding::Port(pair, lane) => &pair[*lane],
            Binding::Independent(pair) => pair[0].primary_dial(),
        }
    }

    pub(super) fn controls(&self) -> &[Self] {
        match &self.0 {
            Binding::Shared(_) | Binding::Selector(..) | Binding::Port(..) => {
                std::slice::from_ref(self)
            }
            Binding::Independent(pair) => pair.as_slice(),
        }
    }

    /// Only after qualification has proved the exact manual dial and code.
    pub(super) fn cold_value(&self, effect: &Effect) -> Option<f64> {
        let knob = match &self.0 {
            Binding::Shared(knob) | Binding::Selector(knob, _) => knob,
            Binding::Port(pair, lane) => &pair[*lane],
            Binding::Independent(_) => return None,
        };
        let parameter = effect.parameters.iter().find(|p| p.id == knob.id)?;
        let value = parameter.automation.fixed;
        (!knob.id.is_empty()
            && !parameter.automation.enabled
            && knob.bounds == (0.0, 1.0)
            && self.accepts_manual_value(value))
        .then_some(value)
    }

    pub(super) fn matches_template(&self, effect: &Effect) -> bool {
        // Automation can take over only the original manual template.
        Self::template(effect).as_ref() == Some(self)
    }

    /// Prove the formula and widget independently of automation ownership.
    /// Only this detached copy can pass the manual template check.
    pub(super) fn template(effect: &Effect) -> Option<Self> {
        let mut manual;
        let effect = if matches!(effect.parameters.as_slice(), [p] if p.automation.enabled) {
            manual = effect.clone();
            manual.parameters[0].automation.enabled = false;
            &manual
        } else {
            effect
        };
        super::stereo_lanes(effect)?.1
    }

    pub(super) fn qualify(effect: &Effect) -> Option<Self> {
        Self::manual(effect, false)
    }

    // A pair is admitted only on an empty-start Score pass. Never infer
    // a second compiled startup writer from the first knob.
    pub(super) fn cold_pair(effect: &Effect) -> Option<Self> {
        if effect.inputs != 2
            || effect.outputs != 2
            || effect.opcodes.len() != 0
            || effect.interface.requires_string_channels()
        {
            return None;
        }
        Self::manual(effect, true)
    }

    /// The numeric preview handle also authenticates the selector incarnation.
    /// Its current string is carried by the complete routing image, never by this owner.
    pub fn has_selector(&self) -> bool {
        matches!(self.0, Binding::Selector(..))
    }

    pub(in crate::project) fn selector_site(strip: MixerChannelSlot, tap: MixerTap) -> bool {
        matches!(
            (strip, tap),
            (MixerChannelSlot::Source(_), MixerTap::Pre)
                | (MixerChannelSlot::Master, MixerTap::Pre | MixerTap::Post)
        )
    }

    /// A closed string comparison. Neither Csound source nor file access is
    /// derived from the selector text. Restrict the values to the verified pair.
    pub(in crate::project) fn cold_selector(effect: &Effect) -> Option<(Self, &'static str)> {
        if !effect.enabled
            || effect.inputs != 2
            || effect.outputs != 2
            || effect.opcodes.len() != 0
            || effect.parameters.len() != 1
            || !effect
                .code
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .eq([
                    r#"kDiff strcmpk <filePath>, "new.wav""#,
                    "kFile = (kDiff == 0 ? 0.5 : 1)",
                    "aout1 = ain2 * <gain> * kFile",
                    "aout2 = ain2",
                ])
        {
            return None;
        }
        let root = &effect.interface.root;
        let interface = root
            .projection(&effect.parameters, None, vec![], effect.interface.grid())
            .ok()?;
        let mut controls = interface
            .widgets
            .iter()
            .filter(|w| !matches!(w.kind, BsbKind::Label { .. }));
        let (first, second) = (controls.next()?, controls.next()?);
        if controls.next().is_some() || first.id == second.id {
            return None;
        }
        let (dial, file) = match (first.name.as_str(), second.name.as_str()) {
            ("gain", "filePath") => (first, second),
            ("filePath", "gain") => (second, first),
            _ => return None,
        };
        let BsbKind::FileSelector {
            path,
            string_channel_enabled: true,
            lock: None,
            ..
        } = &file.kind
        else {
            return None;
        };
        let value = match path.as_str() {
            "old.wav" => "old.wav",
            "new.wav" => "new.wav",
            _ => return None,
        };
        let gain = Self(Binding::Selector(
            Self::manual_dial(effect, dial)?,
            root.selector_control_identity(&file.id)?,
        ));
        gain.cold_value(effect)?;
        Some((gain, value))
    }

    fn manual_dial(effect: &Effect, dial: &BsbWidget) -> Option<GainDial> {
        let parameter = effect.parameters.iter().find(|p| p.name == dial.name)?;
        let root = &effect.interface.root;
        let (min, max, value, binding, widget, grid) = match &dial.kind {
            BsbKind::Knob {
                min,
                max,
                value,
                binding,
                ..
            } => (
                min,
                max,
                value,
                binding,
                root.bound_knob(parameter, &dial.id)?,
                None,
            ),
            BsbKind::Slider {
                orientation: BsbOrientation::Horizontal,
                min,
                max,
                value,
                binding,
                resolution,
                ..
            } => (
                min,
                max,
                value,
                binding,
                root.selector_control_identity(&dial.id)?,
                Some(resolution.clone()),
            ),
            _ => return None,
        };
        if binding.manual_id() != Some(parameter.id.as_str())
            || parameter.control().bounds != (*min, *max)
            || *value != parameter.automation.fixed
            || !(*min..=*max).contains(value)
            || dial.name.is_empty()
            || !dial
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        Some(GainDial {
            id: parameter.id.clone(),
            widget,
            grid,
            name: parameter.name.clone(),
            bounds: parameter.control().bounds,
            resolution: parameter.automation.resolution_text().into(),
        })
    }

    fn manual(effect: &Effect, independent: bool) -> Option<Self> {
        let count = if independent { 2 } else { 1 };
        if effect.parameters.len() != count {
            return None;
        }
        let interface = effect
            .interface
            .root
            .projection(&effect.parameters, None, vec![], effect.interface.grid())
            .ok()?;
        let controls = interface
            .widgets
            .iter()
            .filter(|widget| !matches!(widget.kind, BsbKind::Label { .. }))
            .collect::<Vec<_>>();
        if controls.len() != count {
            return None;
        }
        let mut lines = effect
            .code
            .lines()
            .map(|line| line.split(';').next().unwrap_or_default().trim())
            .filter(|line| !line.is_empty());
        // Formula order fixes the ports, irrespective of parameter or widget order.
        let mut lane = |number: &str| {
            let (output, expression) = lines.next()?.split_once('=')?;
            let (input, scale) = expression.split_once('*')?;
            if output.trim() != format!("aout{number}") || input.trim() != format!("ain{number}") {
                return None;
            }
            let name = scale.trim().strip_prefix('<')?.strip_suffix('>')?;
            let knob = controls.iter().find(|widget| widget.name == name)?;
            if !matches!(knob.kind, BsbKind::Knob { .. }) {
                return None;
            }
            Self::manual_dial(effect, knob)
        };
        let left = lane("1")?;
        let right = lane("2")?;
        if lines.next().is_some() {
            return None;
        }
        if independent {
            if left.id == right.id {
                return None;
            }
            let pair = std::sync::Arc::new([left, right]);
            let controls = [0, 1].map(|lane| Self(Binding::Port(pair.clone(), lane)));
            Some(Self(Binding::Independent(Box::new(controls))))
        } else {
            Some(Self(Binding::Shared(left)))
        }
    }

    pub(super) fn lanes() -> [LiveMixerLane; 2] {
        [LiveMixerInput::Left, LiveMixerInput::Right]
            .map(|input| LiveMixerLane { input, gain: 1.0 })
    }

    /// Check the actual writer and generated symbol at its original ordinal.
    /// No authored text or caller-provided channel name becomes Csound code.
    pub(super) fn channel<'a>(&self, plan: &'a EnginePlan, key: &str) -> Option<&'a str> {
        let Binding::Shared(knob) = &self.0 else {
            return None;
        };
        if plan
            .guarded_gain
            .as_ref()
            .is_some_and(|guard| guard.binding.parameter_id() == knob.id && !guard.clear)
        {
            return None;
        }
        let mut writers = plan
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.parameter_id == knob.id);
        let (index, writer) = writers.next()?;
        let compiled = plan.playback.parameters.get(index)?;
        (writers.next().is_none()
            && writer.owner == key
            && writer.policy == EngineControlPolicy::Continuous
            && !writer.manual_locked
            && writer.automation.is_none()
            && writer.value == compiled.value
            && (writer.min, writer.max) == knob.bounds
            && writer.resolution == knob.resolution
            && writer.channel == format!("gk_blue_auto{index}")
            && compiled.compilation_var_name == writer.channel
            && compiled.unique_id == knob.id
            && compiled.name == knob.name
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

impl LiveMixerProcessor {
    /// One shared knob, or two independent knobs ordered by output lane.
    pub fn manual_bindings(&self) -> &[LiveMixerGain] {
        self.binding.as_ref().map_or(&[], LiveMixerGain::controls)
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
