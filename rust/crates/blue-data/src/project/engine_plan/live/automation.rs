//! Project an authored automation edit on the original pass clock. The host
//! compares proposals with its last confirmed definitions and owns adoption.
use super::super::{
    EngineAutomation, EngineControl, EngineCurve, EnginePlan, PassClock, project_automation,
};
use super::{EngineLiveState, LiveControlError, add_initializer};
use crate::project::AutomationParameter;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug)]
pub struct EngineAutomationValue {
    pub owner: String,
    pub parameter_id: String,
    pub channel: String,
    pub resolution: String,
    pub automation: EngineAutomation,
    /// Value at the prepared pass origin, used to seed a confirmed repeat.
    pub value: f64,
    authored_points: Vec<(f64, f64)>,
    generation: Arc<()>,
}

#[derive(Debug)]
pub(super) struct AutomationProjection {
    clock: Arc<PassClock>,
    range: (f64, f64),
    bindings: HashMap<String, Binding>,
}

#[derive(Debug)]
struct Binding {
    channel: String,
    resolution: String,
    installed: bool,
    locked: bool,
    seed: f64,
    qualified: bool,
}

#[derive(Debug, PartialEq)]
struct Projected {
    value: f64,
    definition: Option<EngineAutomation>,
}

impl AutomationProjection {
    pub(super) fn new(plan: &EnginePlan) -> Self {
        Self {
            clock: plan.clock.clone(),
            range: (plan.render_start, plan.render_end),
            bindings: HashMap::new(),
        }
    }

    pub(super) fn bind(&mut self, binding: &EngineControl, qualified: bool) {
        self.bindings.insert(
            binding.parameter_id.clone(),
            Binding {
                channel: binding.channel.clone(),
                resolution: binding.resolution.clone(),
                installed: binding.automation.is_some(),
                locked: binding.manual_locked,
                seed: binding.value,
                qualified,
            },
        );
    }

    pub(super) fn installed_lock(&self, id: &str) -> bool {
        self.bindings.get(id).is_some_and(|binding| binding.locked)
    }

    fn project(&self, parameter: &AutomationParameter) -> Result<Projected, LiveControlError> {
        let curve =
            EngineCurve::from_name(&parameter.curve).ok_or(LiveControlError::BindingChanged)?;
        let evaluation = parameter.evaluation_curve();
        let value = if parameter.enabled {
            evaluation.value_at(&parameter.points, self.range.0)
        } else {
            parameter.manual.unwrap_or(parameter.fixed)
        };
        let definition = project_automation(
            parameter.into(),
            value,
            curve,
            evaluation.is_quantized(),
            &self.clock,
            self.range,
        )
        .map_err(LiveControlError::AutomationProjection)?;
        Ok(Projected { value, definition })
    }
}

impl EngineLiveState {
    /// Include every touched owner even if another member of the same
    /// gesture cannot project. The host uses this to fence partial retries.
    pub fn changed_automation_ids(
        &self,
        after: &Self,
    ) -> Result<std::collections::BTreeSet<String>, LiveControlError> {
        self.check_adjacent(after)?;
        Ok(self
            .parameters
            .iter()
            .zip(&after.parameters)
            .filter(|(a, b)| a.enabled != b.enabled || (b.enabled && a.points != b.points))
            .map(|(_, b)| b.id.clone())
            .collect())
    }

    /// Produce one atomic same-installed-definition proposal from a committed
    /// automation-only edit. A retained performance can defer one change and
    /// independently reconcile another. The host must compare delivered values
    /// to its confirmed state and pass all updates in a single request.
    pub fn automation_updates_to(
        &self,
        after: &Self,
    ) -> Result<Vec<EngineAutomationValue>, LiveControlError> {
        self.check_adjacent(after)?;
        if self.gates != after.gates {
            return Err(LiveControlError::BindingChanged);
        }
        let mut proposals = Vec::new();
        for (before, current) in self.parameters.iter().zip(&after.parameters) {
            if before == current {
                continue;
            }
            // Selection and assignment order have no compiled representation.
            // Color and dormant points don't change an engine definition.
            let mut expected = before.clone();
            expected.color = current.color;
            expected.enabled = current.enabled;
            expected.points.clone_from(&current.points);
            if expected != *current {
                return Err(LiveControlError::BindingChanged);
            }
            if before.enabled == current.enabled
                && (!current.enabled || before.points == current.points)
            {
                continue;
            }
            let binding = after
                .automation
                .bindings
                .get(&current.id)
                .ok_or(LiveControlError::BindingChanged)?;
            if current.enabled != binding.locked {
                return Err(LiveControlError::AutomationDefinitionChanged);
            }
            let next = after.automation.project(current)?;
            if next.definition.is_some() != binding.installed {
                return Err(LiveControlError::AutomationDefinitionChanged);
            }
            let Some(definition) = next.definition else {
                // A deferred enable can be undone after a live fader edit.
                // Only a fixed automation seed is frozen at startup.
                if binding.locked && next.value != binding.seed {
                    return Err(LiveControlError::AutomationSeedChanged);
                }
                continue;
            };
            if self.automation.project(before).is_ok_and(|previous| {
                previous.value == next.value && previous.definition.as_ref() == Some(&definition)
            }) {
                continue;
            }
            if !binding.qualified {
                return Err(LiveControlError::UnqualifiedAutomation);
            }
            proposals.push(EngineAutomationValue {
                owner: current.owner.clone(),
                parameter_id: current.id.clone(),
                channel: binding.channel.clone(),
                resolution: binding.resolution.clone(),
                automation: definition,
                value: next.value,
                authored_points: current.points.clone(),
                generation: self.generation.clone(),
            });
        }
        Ok(proposals)
    }
}

impl EnginePlan {
    pub(super) fn restage_automation(
        &mut self,
        proposals: &[EngineAutomationValue],
        replacements: &mut HashMap<String, String>,
    ) -> Result<(), LiveControlError> {
        if proposals.is_empty() {
            return Ok(());
        }
        let mut by_channel: HashMap<_, _> = proposals
            .iter()
            .map(|value| (value.channel.as_str(), value))
            .collect();
        if by_channel.len() != proposals.len() {
            return Err(LiveControlError::BindingChanged);
        }
        for (binding, compiled) in self.controls.iter_mut().zip(&mut self.playback.parameters) {
            let Some(value) = by_channel.remove(binding.channel.as_str()) else {
                continue;
            };
            if !Arc::ptr_eq(&self.binding_generation, &value.generation)
                || binding.owner != value.owner
                || binding.parameter_id != value.parameter_id
                || binding.resolution != value.resolution
                || !binding.manual_locked
                || binding.automation.is_none()
                || !self.live_channels.contains(&binding.channel)
            {
                return Err(LiveControlError::BindingChanged);
            }
            let points = &value.automation.points;
            if points.len() < 2
                || points.first() != Some(&(0.0, value.value))
                || points
                    .iter()
                    .any(|&(x, y)| !x.is_finite() || !(binding.min..=binding.max).contains(&y))
                || points.windows(2).any(|pair| pair[0].0 > pair[1].0)
            {
                return Err(LiveControlError::InvalidValue);
            }
            add_initializer(replacements, &binding.channel, binding.value, value.value);
            binding.value = value.value;
            binding.automation = Some(value.automation.clone());
            compiled.value = value.value;
            compiled.curve = value.automation.curve.name();
            compiled.points.clone_from(&value.authored_points);
        }
        if !by_channel.is_empty() {
            return Err(LiveControlError::BindingChanged);
        }
        Ok(())
    }
}
