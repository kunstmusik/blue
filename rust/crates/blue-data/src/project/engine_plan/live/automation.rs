//! Project an authored automation edit on the original pass clock. The host
//! compares proposals with its last confirmed owners and owns adoption.
use super::super::{
    EngineAutomation, EngineControl, EngineCurve, EnginePlan, PassClock, project_automation,
};
use super::{EngineLiveState, EngineManualValue, LiveControlError};
use crate::project::{AutomationParameter, PlaybackParameter};
use std::{collections::HashMap, sync::Arc};

/// The wanted owner of one channel.
#[derive(Clone, Debug)]
pub struct EngineAutomationValue {
    pub owner: String,
    pub parameter_id: String,
    pub channel: String,
    pub resolution: String,
    /// Automation holds the channel, with or without a definition.
    pub owned: bool,
    pub automation: Option<EngineAutomation>,
    /// The value at the pass origin, or the control's own value when released.
    pub value: f64,
    authored_points: Vec<(f64, f64)>,
    curve: EngineCurve,
    level: bool,
    generation: Arc<()>,
}

impl EngineAutomationValue {
    /// The write that hands a released channel its control's value.
    pub fn manual_value(&self) -> EngineManualValue {
        EngineManualValue {
            owner: self.owner.clone(),
            parameter_id: self.parameter_id.clone(),
            channel: self.channel.clone(),
            value: self.value,
            level: self.level,
            generation: self.generation.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct AutomationProjection {
    clock: Arc<PassClock>,
    range: (f64, f64),
    /// A live input pass has no transport to drive a definition.
    live_only: bool,
    bindings: HashMap<String, Binding>,
}

#[derive(Clone, Debug)]
struct Binding {
    channel: String,
    resolution: String,
    compiled: Option<EngineAutomation>,
    /// Its owner is enabled, so the pass reads the channel.
    live: bool,
}

#[derive(Debug, PartialEq)]
struct Projected {
    value: f64,
    definition: Option<EngineAutomation>,
    curve: EngineCurve,
}

impl AutomationProjection {
    pub(super) fn new(plan: &EnginePlan) -> Self {
        Self {
            clock: plan.clock.clone(),
            range: (plan.render_start, plan.render_end),
            live_only: plan.live_only,
            bindings: HashMap::new(),
        }
    }

    pub(super) fn bind(&mut self, binding: &EngineControl, live: bool) {
        self.bindings.insert(
            binding.parameter_id.clone(),
            Binding {
                channel: binding.channel.clone(),
                resolution: binding.resolution.clone(),
                compiled: binding.automation.clone(),
                live,
            },
        );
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
        let mut definition = project_automation(
            parameter.into(),
            value,
            curve,
            evaluation.is_quantized(),
            &self.clock,
            self.range,
        )
        .map_err(LiveControlError::AutomationProjection)?;
        if self.live_only {
            definition = None;
        }
        Ok(Projected {
            value,
            definition,
            curve,
        })
    }
}

/// The parameters both projections hold, by identity.
fn matched<'a>(
    before: &'a EngineLiveState,
    after: &'a EngineLiveState,
) -> impl Iterator<Item = (&'a AutomationParameter, &'a AutomationParameter)> {
    let old: HashMap<_, _> = before
        .parameters
        .iter()
        .map(|p| ((p.owner.as_str(), p.id.as_str()), p))
        .collect();
    after.parameters.iter().filter_map(move |current| {
        let key = (current.owner.as_str(), current.id.as_str());
        Some((*old.get(&key)?, current))
    })
}

impl EngineLiveState {
    /// Include every touched owner even if another member of the same
    /// gesture cannot project. The host uses this to fence partial retries.
    pub fn changed_automation_ids(
        &self,
        after: &Self,
    ) -> Result<std::collections::BTreeSet<String>, LiveControlError> {
        self.check_successor(after)?;
        Ok(matched(self, after)
            .filter(|(a, b)| a.enabled != b.enabled || (b.enabled && a.points != b.points))
            .map(|(_, b)| b.id.clone())
            .collect())
    }

    /// Produce the wanted owners after a committed automation-only edit. The
    /// host compares them with its confirmed owners and orders the changes.
    pub fn automation_updates_to(
        &self,
        after: &Self,
    ) -> Result<Vec<EngineAutomationValue>, LiveControlError> {
        self.check_successor(after)?;
        let mut proposals = Vec::new();
        for (before, current) in matched(self, after) {
            if before == current {
                continue;
            }
            // Selection and assignment order have no compiled representation.
            // Color and dormant points don't change an engine definition.
            let mut expected = before.clone();
            super::ignore_live_fields(&mut expected, current);
            if expected != *current {
                return Err(LiveControlError::BindingChanged);
            }
            if before.enabled == current.enabled
                && (!current.enabled || before.points == current.points)
            {
                continue;
            }
            let Some(binding) = after.automation.bindings.get(&current.id) else {
                // A disabled or blocked owner has no channel to hand over.
                if !current.eligible {
                    continue;
                }
                return Err(LiveControlError::BindingChanged);
            };
            let next = after.automation.project(current)?;
            if before.enabled
                && current.enabled
                && self.automation.project(before).is_ok_and(|p| p == next)
            {
                continue;
            }
            // The compiled definition can always return. A disabled owner and a
            // routed Send take no other.
            if next.definition.is_some()
                && next.definition != binding.compiled
                && (!binding.live
                    || after
                        .routed_sends
                        .as_ref()
                        .is_some_and(|sends| sends.contains(&current.owner)))
            {
                return Err(LiveControlError::UnqualifiedAutomation);
            }
            proposals.push(EngineAutomationValue {
                owner: current.owner.clone(),
                parameter_id: current.id.clone(),
                channel: binding.channel.clone(),
                resolution: binding.resolution.clone(),
                owned: current.enabled,
                automation: next.definition,
                value: next.value,
                authored_points: current.points.clone(),
                curve: next.curve,
                level: current.kind == "mixer",
                generation: self.generation.clone(),
            });
        }
        Ok(proposals)
    }
}

impl EnginePlan {
    /// Give a repeat the confirmed owner and seed of one channel.
    pub(super) fn restage_lane(
        &self,
        binding: &mut EngineControl,
        compiled: &mut PlaybackParameter,
        lane: &EngineAutomationValue,
    ) -> Result<f64, LiveControlError> {
        if !Arc::ptr_eq(&self.binding_generation, &lane.generation)
            || binding.owner != lane.owner
            || binding.parameter_id != lane.parameter_id
            || binding.resolution != lane.resolution
            || compiled.private.is_some()
        {
            return Err(LiveControlError::BindingChanged);
        }
        if let Some(automation) = &lane.automation {
            let points = &automation.points;
            if !lane.owned
                || points.len() < 2
                || points.first() != Some(&(0.0, lane.value))
                || points
                    .iter()
                    .any(|&(x, y)| !x.is_finite() || !(binding.min..=binding.max).contains(&y))
                || points.windows(2).any(|pair| pair[0].0 > pair[1].0)
            {
                return Err(LiveControlError::InvalidValue);
            }
        }
        binding.manual_locked = lane.owned;
        binding.automation.clone_from(&lane.automation);
        compiled.automation_enabled = lane.owned;
        if lane.owned {
            compiled.curve = lane.curve.name();
            compiled.points.clone_from(&lane.authored_points);
        }
        Ok(lane.value)
    }
}
