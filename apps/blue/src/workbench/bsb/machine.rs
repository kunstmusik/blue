//! A Machine's controls read the authenticated placement on the project clock.
//! Its edits change the Machine; playback reconciles them from the project.
use super::{Binding, BsbSurface, Source, layout::Placed};
use crate::workbench::{
    Playback,
    transport::format::{PlayheadClock, display_position},
};
use blue_data::project::{
    AutomationCurve, BsbBinding, BsbBindingLock, BsbEdit, BsbInterface, BsbKind, BsbWidget,
    MachineParameter,
};
use gpui_kit::App;
use std::{borrow::Cow, collections::HashMap, rc::Rc};

#[derive(Default)]
pub(super) struct MachineCurves(HashMap<String, Curve>);

struct Curve {
    parameter_id: String,
    curve: AutomationCurve,
    points: Vec<(f64, f64)>,
    fixed: f64,
}

impl MachineCurves {
    pub fn new(parameters: &[MachineParameter]) -> Self {
        Self(
            parameters
                .iter()
                .filter(|parameter| parameter.enabled)
                .map(|parameter| {
                    (
                        parameter.name.clone(),
                        Curve {
                            parameter_id: parameter.id.clone(),
                            curve: AutomationCurve::from_snapshot(
                                &parameter.curve,
                                &parameter.resolution,
                            ),
                            points: parameter
                                .points
                                .iter()
                                .map(|point| (point.x, point.y))
                                .collect(),
                            fixed: parameter.value,
                        },
                    )
                })
                .collect(),
        )
    }

    fn curve(&self, binding: &BsbBinding) -> Option<&Curve> {
        if !binding.automation_enabled || binding.lock == Some(BsbBindingLock::Ambiguous) {
            return None;
        }
        let id = binding.parameter_id.as_deref()?;
        self.0
            .get(&binding.name)
            .filter(|entry| entry.parameter_id == id)
    }
}

pub(super) struct Preview {
    curves: Rc<MachineCurves>,
    pub phase: f64,
}

impl Preview {
    fn value(&self, binding: &BsbBinding) -> Option<f64> {
        let sample = self.curves.curve(binding)?;
        if sample.points.is_empty() {
            return Some(sample.fixed);
        }
        let value = sample.curve.value_at(&sample.points, self.phase);
        value.is_finite().then_some(value)
    }

    pub(super) fn item<'a>(&self, stored: &'a Placed) -> Cow<'a, Placed> {
        use BsbKind::*;
        let curves = self.curves.as_ref();
        let has_automation = |binding: &BsbBinding| curves.curve(binding).is_some();
        let automated = match &stored.widget.kind {
            Knob { binding, .. }
            | Slider { binding, .. }
            | Value { binding, .. }
            | CheckBox { binding, .. }
            | Dropdown { binding, .. } => has_automation(binding),
            SliderBank { sliders, .. } => {
                sliders.iter().any(|slider| has_automation(&slider.binding))
            }
            XyController { x_axis, y_axis, .. } => {
                has_automation(&x_axis.binding) || has_automation(&y_axis.binding)
            }
            _ => false,
        };
        if !automated {
            return Cow::Borrowed(stored);
        }
        let mut sampled = stored.clone();
        match &mut sampled.widget.kind {
            Knob { value, binding, .. }
            | Slider { value, binding, .. }
            | Value { value, binding, .. } => {
                if let Some(next) = self.value(binding) {
                    *value = next;
                }
            }
            CheckBox {
                selected, binding, ..
            } => {
                if let Some(next) = self.value(binding) {
                    *selected = next >= 0.5;
                }
            }
            Dropdown {
                selected_index,
                items,
                binding,
                ..
            } => {
                if let Some(next) = self.value(binding) {
                    *selected_index = (next.round() as usize).min(items.len().saturating_sub(1));
                }
            }
            SliderBank { sliders, .. } => {
                for slider in sliders {
                    if let Some(next) = self.value(&slider.binding) {
                        slider.value = next;
                    }
                }
            }
            XyController { x_axis, y_axis, .. } => {
                if let Some(next) = self.value(&x_axis.binding) {
                    x_axis.value = next;
                }
                if let Some(next) = self.value(&y_axis.binding) {
                    y_axis.value = next;
                }
            }
            _ => {}
        }
        Cow::Owned(sampled)
    }
}

impl BsbSurface {
    pub(super) fn machine_preview(&self, phase: Option<f64>) -> Option<Preview> {
        let Source::Machine { mount, .. } = &self.source else {
            return None;
        };
        let phase = phase?;
        (mount.as_ref().is_some_and(|mount| mount.active)
            && !self.designer.active
            && !self.machine_curves.0.is_empty())
        .then(|| Preview {
            curves: self.machine_curves.clone(),
            phase,
        })
    }

    pub(super) fn machine_display_preview(&self, cx: &App) -> Option<Preview> {
        if self.machine_curves.0.is_empty() || self.designer.active {
            return None;
        }
        let binding = self.binding.as_ref()?;
        self.machine_preview(self.machine_phase(binding, cx))
    }

    /// The playback position within a placement, only while this placement
    /// follows the project clock and playback is inside it.
    pub(in crate::workbench) fn machine_cursor(&self, target: &str, cx: &App) -> Option<f64> {
        let project = self.project.read(cx);
        let transport = project.transport()?;
        let (start, end) = self.document(cx)?.machine_timeline_range(target)?;
        let owner = self.owner.upgrade()?;
        let owner = owner.read(cx);
        if !matches!(&owner.playback, Playback::Project(project) if project == &self.project)
            || !owner.player.read(cx).active()
        {
            return None;
        }
        let clock = owner.machine_playhead_clock(target, cx);
        if matches!(clock, PlayheadClock::Idle) {
            return None;
        }
        let (beat, _) = display_position(transport, transport.patch.range.start, clock);
        let map = owner.player.read(cx).pass_transport().unwrap_or(transport);
        let start = map.project_seconds_at(start);
        let phase = (map.project_seconds_at(beat) - start) / (map.project_seconds_at(end) - start);
        (0. ..=1.).contains(&phase).then_some(phase)
    }

    pub(super) fn machine_phase(&self, binding: &Binding, cx: &App) -> Option<f64> {
        let fence = binding.machine.as_ref()?;
        let project = self.project.read(cx);
        let transport = project.transport()?;
        if transport.patch.document != fence.document
            || transport.patch.revision != binding.revision
        {
            return None;
        }
        let document = self.document(cx)?;
        let Some((start, end)) = document.machine_timeline_range(&binding.target) else {
            return Some(0.);
        };
        let owner = self.owner.upgrade()?;
        let owner = owner.read(cx);
        if !matches!(&owner.playback, Playback::Project(project) if project == &self.project) {
            return None;
        }
        let player = owner.player.read(cx);
        let clock = if player.active() {
            owner.machine_playhead_clock(&binding.target, cx)
        } else {
            PlayheadClock::Idle
        };
        let (beat, _) = display_position(transport, transport.patch.range.start, clock);
        // A sounding placement is read on the tempo that it sounds with.
        let map = (player.pass_transport())
            .filter(|_| !matches!(clock, PlayheadClock::Idle))
            .unwrap_or(transport);
        Some(bounded_phase(
            map.project_seconds_at(start),
            map.project_seconds_at(end),
            map.project_seconds_at(beat),
        ))
    }
}

fn bounded_phase(start: f64, end: f64, at: f64) -> f64 {
    if end > start && start.is_finite() && end.is_finite() && at.is_finite() {
        ((at - start) / (end - start)).clamp(0., 1.)
    } else {
        0.
    }
}

pub(super) fn supports_phase(edit: &BsbEdit) -> bool {
    matches!(
        edit,
        BsbEdit::SetValue { .. }
            | BsbEdit::SetChecked { .. }
            | BsbEdit::SelectItem { .. }
            | BsbEdit::SetSlider { .. }
            | BsbEdit::SetX { .. }
            | BsbEdit::SetY { .. }
            | BsbEdit::SetXy { .. }
    )
}

/// Use the shared input mapping for privately automated numeric controls.
/// The model still checks the phase and the exact parameter binding.
pub(super) fn performance_interface(interface: &BsbInterface) -> BsbInterface {
    let mut view = interface.clone();
    expose_private_automation(&mut view.widgets);
    view
}

fn expose_private_automation(widgets: &mut [BsbWidget]) {
    fn expose(binding: &mut BsbBinding) {
        if binding.automation_enabled
            && binding.automation_allowed
            && binding.parameter_id.is_some()
            && binding.lock == Some(BsbBindingLock::Automated)
        {
            binding.lock = None;
        }
    }

    for widget in widgets {
        match &mut widget.kind {
            BsbKind::Group { children, .. } => expose_private_automation(children),
            BsbKind::Knob { binding, .. }
            | BsbKind::Slider { binding, .. }
            | BsbKind::Dropdown { binding, .. }
            | BsbKind::CheckBox { binding, .. } => expose(binding),
            BsbKind::SliderBank { sliders, .. } => {
                for slider in sliders {
                    expose(&mut slider.binding);
                }
            }
            BsbKind::XyController { x_axis, y_axis, .. } => {
                expose(&mut x_axis.binding);
                expose(&mut y_axis.binding);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::bounded_phase;

    #[test]
    fn machine_phase_uses_elapsed_local_seconds_and_clamps_to_placement() {
        assert_eq!(bounded_phase(2., 10., 4.), 0.25);
        assert_eq!(bounded_phase(2., 10., 1.), 0.);
        assert_eq!(bounded_phase(2., 10., 16.), 1.);
        assert_eq!(bounded_phase(2., 2., 4.), 0.);
        assert_eq!(bounded_phase(2., 10., f64::NAN), 0.);
    }
}
