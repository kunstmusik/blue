//! Project an authored automation edit on the original pass clock. The host
//! compares proposals with its last confirmed owners and owns adoption.
use super::super::{
    EngineAutomation, EngineControl, EngineCurve, EnginePlan, PassClock, project_automation,
};
use super::{DynamicRoutes, EngineLiveState, EngineManualValue, LiveControlError};
use crate::project::{
    AutomationParameter, DynamicMixerKind, DynamicMixerTarget, PlaybackParameter, ProjectDocument,
};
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
            machine: None,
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
    // A launcher remains parked for ordinary automation. Only the installed
    // dynamic Mixer controls of a verified shared pass use project beats.
    shared_routes: Option<SharedRoutes>,
    /// By owner and parameter, since a public ID may resemble a private one.
    bindings: HashMap<(String, String), Binding>,
}

#[derive(Clone, Debug)]
struct SharedRoutes {
    binding: Arc<()>,
    startup_strips: usize,
    startup_sends: Arc<HashMap<String, u16>>,
    attached: Vec<DynamicMixerTarget>,
    saved_level: Option<Arc<EngineControl>>,
}

#[derive(Clone, Debug)]
struct Binding {
    /// The compiled domain of the channel.
    bounds: (f64, f64),
    channel: String,
    resolution: String,
    compiled: Option<EngineAutomation>,
    /// Its owner is enabled, so the pass reads the channel.
    live: bool,
    placement: Placement,
}

/// Where a binding's curve sits in the score.
#[derive(Clone, Copy, Debug)]
pub(super) enum Placement {
    /// An authored line already in score beats.
    Score,
    /// A private voice sounding between two beats.
    Voice(f64, f64),
    /// A private voice with no single interval, which takes no curve.
    Unplaced,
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
            shared_routes: None,
            bindings: HashMap::new(),
        }
    }

    pub(super) fn bind(&mut self, binding: &EngineControl, live: bool, placement: Placement) {
        self.bindings.insert(
            (binding.owner.clone(), binding.parameter_id.clone()),
            Binding {
                bounds: (binding.min, binding.max),
                channel: binding.channel.clone(),
                resolution: binding.resolution.clone(),
                compiled: binding.automation.clone(),
                live,
                placement,
            },
        );
    }

    fn binding(&self, parameter: &AutomationParameter) -> Option<&Binding> {
        self.bindings
            .get(&(parameter.owner.clone(), parameter.id.clone()))
    }

    fn project(&self, parameter: &AutomationParameter) -> Result<Projected, LiveControlError> {
        let mut at = self.range.0;
        match self.binding(parameter).map(|b| b.placement) {
            Some(Placement::Voice(start, end)) => at = at.clamp(start, end),
            Some(Placement::Unplaced) if parameter.enabled && !parameter.points.is_empty() => {
                return Err(LiveControlError::AutomationProjection(
                    "This Machine placement cannot take automation.",
                ));
            }
            _ => {}
        }
        let curve =
            EngineCurve::from_name(&parameter.curve).ok_or(LiveControlError::BindingChanged)?;
        let evaluation = parameter.evaluation_curve();
        let value = if parameter.enabled {
            evaluation.value_at(&parameter.points, at)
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
    after: &'a [AutomationParameter],
) -> impl Iterator<Item = (&'a AutomationParameter, &'a AutomationParameter)> {
    let old: HashMap<_, _> = before
        .parameters
        .iter()
        .map(|p| ((p.owner.as_str(), p.id.as_str()), p))
        .collect();
    after.iter().filter_map(move |current| {
        let key = (current.owner.as_str(), current.id.as_str());
        Some((*old.get(&key)?, current))
    })
}

/// Whether two revisions of a parameter ask the same definition of the engine.
pub(super) fn same_lane(before: &AutomationParameter, after: &AutomationParameter) -> bool {
    before.enabled == after.enabled
        && (!after.enabled
            || before.points == after.points
                && (after.kind != super::MACHINE
                    || before.curve == after.curve && before.resolution == after.resolution))
}

impl EngineLiveState {
    /// A preview-only or missing route projection cannot publish a changed
    /// amount. Compare authored revisions: an earlier graph can still land
    /// after this edit, so comparing only to the last receipt is insufficient.
    pub fn deferred_dynamic_manual_to(&self, after: &Self) -> bool {
        (after.dynamic_routes.preview_only() || matches!(after.dynamic_routes, DynamicRoutes::None))
            && self.changed_route_amount(&after.parameters, &after.automation)
    }

    /// Only for a rejected routing edit with no usable successor projection.
    /// Preserve pending route identities even when a sibling invalidated the plan.
    pub fn unprojected_dynamic_manual_to(&self, doc: &ProjectDocument) -> bool {
        self.changed_route_amount(&doc.automation_parameters(), &self.automation)
    }

    fn changed_route_amount(
        &self,
        parameters: &[AutomationParameter],
        bindings: &AutomationProjection,
    ) -> bool {
        // Strip faders and Sends have independent manual values. Effect
        // parameters do not. Startup strip faders retain compiled writers,
        // while all Sends travel in the routing image after admission.
        matched(self, parameters).any(|(old, current)| {
            current.kind == "mixer"
                && current.manual.is_some()
                && old.manual != current.manual
                && (current.mixer_entry_index.is_some() || bindings.binding(current).is_none())
        })
    }

    /// Include every touched owner even if another member of the same
    /// gesture cannot project. The host uses this to fence partial retries.
    pub fn changed_automation_ids(
        &self,
        after: &Self,
    ) -> Result<std::collections::BTreeSet<String>, LiveControlError> {
        self.check_successor(after)?;
        Ok(matched(self, &after.parameters)
            .filter(|(a, b)| !same_lane(a, b))
            .map(|(_, b)| b.id.clone())
            .collect())
    }

    /// Only strip controls retain ordinary writers after routing admission.
    /// A startup Send's compiled amount no longer controls its routed token.
    pub(in crate::project) fn has_compiled_strip_lane(&self, owner: &str, id: &str) -> bool {
        (!self.automation.live_only
            || self.automation.shared_routes.as_ref().is_some_and(|clock| {
                clock
                    .saved_level
                    .as_ref()
                    .is_some_and(|c| c.owner == owner && c.parameter_id == id)
            }))
            && self.parameters.iter().any(|p| {
                p.owner == owner
                    && p.id == id
                    && p.kind == "mixer"
                    && p.mixer_entry_index.is_none()
                    && p.enabled
                    && p.eligible
                    && p.live
                    && self
                        .automation
                        .binding(p)
                        .is_some_and(|binding| binding.live)
            })
    }

    /// Only a saved Send in the shared routing companion can hand a
    /// compiled parameter to a route. The candidate must also prove its site.
    fn route_parameter(
        &self,
        kind: DynamicMixerKind,
        owner: &str,
        id: &str,
        amount: f64,
    ) -> Option<&AutomationParameter> {
        let saved_send = kind == DynamicMixerKind::Send
            && self
                .automation
                .shared_routes
                .as_ref()
                .is_some_and(|clock| clock.startup_sends.contains_key(owner));
        self.parameters.iter().find(|p| {
            p.owner == owner
                && p.id == id
                && !id.is_empty()
                && p.kind == "mixer"
                && p.live
                && p.eligible
                && p.policy == "continuous"
                && (p.min..=p.max) == kind.range()
                && p.resolution == "-1"
                && p.manual == Some(amount)
                && self.automation.binding(p).is_some() == saved_send
        })
    }

    pub(in crate::project) fn bind_shared_route_clock(
        &mut self,
        binding: Arc<()>,
        startup_strips: usize,
        startup_sends: Arc<HashMap<String, u16>>,
        saved_level: Option<Arc<EngineControl>>,
    ) {
        if let Some(control) = &saved_level {
            self.writable
                .remove(&(control.owner.clone(), control.parameter_id.clone()));
        }
        self.automation.shared_routes = Some(SharedRoutes {
            binding,
            startup_strips,
            startup_sends,
            attached: Vec::new(),
            saved_level,
        });
    }

    pub(in crate::project) fn bind_shared_send(&mut self, target: DynamicMixerTarget) {
        if let Some(clock) = &mut self.automation.shared_routes {
            clock.attached.push(target);
        }
    }

    pub(in crate::project) fn can_automate_route(
        &self,
        kind: DynamicMixerKind,
        owner: &str,
        id: &str,
        amount: f64,
    ) -> bool {
        (!self.automation.live_only
            || self.automation.shared_routes.is_some() && kind != DynamicMixerKind::Pan)
            && self
                .route_parameter(kind, owner, id, amount)
                .is_some_and(|p| p.enabled)
    }

    /// Project one changed dynamic control in elapsed seconds for ordinary
    /// playback or project beats for shared Score and Clips. The caller must
    /// supply the confirmed target and verify the receipt again on delivery.
    /// Resolution is continuous (-1). None hands back the confirmed amount.
    pub fn dynamic_automation_to(
        &self,
        after: &Self,
        target: &DynamicMixerTarget,
    ) -> Result<Option<EngineAutomation>, LiveControlError> {
        self.project_route_automation(after, target, false)
    }

    /// Reconcile an existing automation owner after an unrelated routing
    /// refusal. The caller must match the confirmed or pending endpoint,
    /// incarnation and tap against the current project before using this path.
    /// The preceding projection may contain a rejected move observed by a gate.
    pub fn retained_dynamic_automation_to(
        &self,
        after: &Self,
        target: &DynamicMixerTarget,
    ) -> Result<Option<EngineAutomation>, LiveControlError> {
        self.project_route_automation(after, target, true)
    }

    fn supports_route(&self, target: &DynamicMixerTarget) -> bool {
        let (strips, sends) = match (self.dynamic_routes, &self.automation.shared_routes) {
            (
                DynamicRoutes::Ordinary {
                    startup_strips,
                    startup_sends,
                    ..
                },
                None,
            ) if !self.automation.live_only => (startup_strips, startup_sends),
            (DynamicRoutes::Shared { .. }, Some(clock)) if target.kind != DynamicMixerKind::Pan => {
                // Never let a forged fresh token bypass the startup owner.
                if clock.startup_sends.contains_key(&target.owner) {
                    return clock.attached.contains(target);
                }
                (clock.startup_strips, clock.startup_sends.len())
            }
            _ => return false,
        };
        if !target.is_new_control(strips, sends) || !target.accepts(target.amount) {
            return false;
        }
        match target.kind {
            DynamicMixerKind::Level => {
                self.routed_levels.get(&target.owner) == Some(&target.parameter_id)
            }
            DynamicMixerKind::Pan => self
                .routed_pans
                .get(&target.owner)
                .is_some_and(|[position, ..]| position == &target.parameter_id),
            DynamicMixerKind::Send => self
                .routed_sends
                .as_ref()
                .is_some_and(|sends| sends.contains(&target.owner)),
        }
    }

    /// Project the current authored definition even when this revision edits
    /// only routing. A rejected edit can differ from the sounding curve.
    pub fn enabled_dynamic_automation(
        &self,
        target: &DynamicMixerTarget,
    ) -> Result<EngineAutomation, LiveControlError> {
        if !self.supports_route(target) {
            return Err(LiveControlError::UnqualifiedAutomation);
        }
        let current = self
            .route_parameter(
                target.kind,
                &target.owner,
                &target.parameter_id,
                target.amount,
            )
            .filter(|p| p.enabled)
            .ok_or(LiveControlError::BindingChanged)?;
        self.route_definition(current)
    }

    fn project_route_automation(
        &self,
        after: &Self,
        target: &DynamicMixerTarget,
        retained: bool,
    ) -> Result<Option<EngineAutomation>, LiveControlError> {
        self.check_successor(after)?;
        if let Some(clock) = &after.automation.shared_routes
            && !self
                .automation
                .shared_routes
                .as_ref()
                .is_some_and(|old| Arc::ptr_eq(&old.binding, &clock.binding))
        {
            return Err(LiveControlError::StaleDocument);
        }
        if !after.supports_route(target) || (!retained && !self.supports_route(target)) {
            return Err(LiveControlError::UnqualifiedAutomation);
        }
        let current = after
            .route_parameter(
                target.kind,
                &target.owner,
                &target.parameter_id,
                target.amount,
            )
            .ok_or(LiveControlError::BindingChanged)?;
        let before = if retained {
            // told() revokes previews but retains the qualified attachments.
            // A compiled Send must still match the same shared clock and
            // original site, token and incarnation on both sides.
            let saved = target.kind == DynamicMixerKind::Send
                && after.automation.shared_routes.is_some()
                && self.automation.shared_routes.as_ref().is_some_and(|clock| {
                    clock.startup_sends.get(&target.owner) == Some(&target.token)
                        && clock.attached.contains(target)
                });
            // Never use this exception to assign a new lane.
            self.parameters.iter().find(|p| {
                p.enabled
                    && p.kind == "mixer"
                    && p.owner == target.owner
                    && p.id == target.parameter_id
                    && self.automation.binding(p).is_some() == saved
            })
        } else {
            self.route_parameter(
                target.kind,
                &target.owner,
                &target.parameter_id,
                target.amount,
            )
            .filter(|p| {
                p.mixer_channel == current.mixer_channel
                    && p.mixer_entry_index == current.mixer_entry_index
                    && p.path == current.path
            })
        }
        .ok_or(LiveControlError::BindingChanged)?;
        if same_lane(before, current) || before.curve != current.curve {
            return Err(LiveControlError::BindingChanged);
        }
        if !current.enabled {
            return Ok(None);
        }
        after.route_definition(current).map(Some)
    }

    fn route_definition(
        &self,
        current: &AutomationParameter,
    ) -> Result<EngineAutomation, LiveControlError> {
        if self.automation.shared_routes.is_some() {
            return EngineAutomation::project_beats(current);
        }
        let next = self.automation.project(current)?;
        // A single point or a curve ending before the pass is still owned.
        // The route protocol needs a definition even for a constant hold.
        Ok(next.definition.unwrap_or_else(|| EngineAutomation {
            curve: EngineCurve::Linear,
            points: vec![(0., next.value), (1., next.value)],
        }))
    }

    /// Produce the wanted owners after a committed automation-only edit. The
    /// host compares them with its confirmed owners and orders the changes.
    pub fn automation_updates_to(
        &self,
        after: &Self,
    ) -> Result<Vec<EngineAutomationValue>, LiveControlError> {
        self.check_successor(after)?;
        let mut proposals = Vec::new();
        for (before, current) in matched(self, &after.parameters) {
            if before == current {
                continue;
            }
            // Selection and assignment order have no compiled representation.
            // Color and dormant points don't change an engine definition.
            let machine = current.kind == super::MACHINE;
            // A Machine's other settings can't hold up an unchanged lane.
            if machine && same_lane(before, current) {
                continue;
            }
            let mut expected = before.clone();
            super::ignore_live_fields(&mut expected, current);
            // Handing a Machine's channel back needs only the channel.
            if expected != *current && !(machine && before.enabled && !current.enabled) {
                return Err(LiveControlError::BindingChanged);
            }
            if same_lane(before, current) {
                continue;
            }
            if after
                .automation
                .shared_routes
                .as_ref()
                .is_some_and(|clock| {
                    clock.startup_sends.contains_key(&current.owner)
                        || clock
                            .saved_level
                            .as_ref()
                            .is_some_and(|c| c.parameter_id == current.id)
                })
            {
                return Err(LiveControlError::UnqualifiedAutomation);
            }
            let Some(binding) = after.automation.binding(current) else {
                // A disabled or blocked owner has no channel to hand over.
                if !current.eligible {
                    continue;
                }
                return Err(LiveControlError::BindingChanged);
            };
            let next = after
                .automation
                .project(current)
                .map_err(|error| match error {
                    LiveControlError::AutomationProjection(reason) if machine => {
                        LiveControlError::UnplayableCurve(reason)
                    }
                    error => error,
                })?;
            if before.enabled
                && current.enabled
                // A definition also carries its resolution.
                && (!machine || before.resolution == current.resolution)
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
            // A layout edit can widen a knob past what the pass compiled.
            if let Some(definition) = &next.definition
                && (definition.points.iter())
                    .any(|&(_, y)| !(binding.bounds.0..=binding.bounds.1).contains(&y))
            {
                return Err(LiveControlError::InvalidValue);
            }
            proposals.push(EngineAutomationValue {
                owner: current.owner.clone(),
                parameter_id: current.id.clone(),
                channel: binding.channel.clone(),
                resolution: if machine {
                    current.resolution.clone()
                } else {
                    binding.resolution.clone()
                },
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

impl EngineAutomation {
    pub(in crate::project) fn project_beats(
        current: &AutomationParameter,
    ) -> Result<Self, LiveControlError> {
        // The native shared writer evaluates the project beat, even while
        // parked. Never trim at render start or apply the Score tempo twice.
        let points = &current.points;
        if points.first().is_none_or(|p| p.0 != 0.)
            || points.iter().any(|&(beat, value)| {
                !beat.is_finite() || !(current.min..=current.max).contains(&value)
            })
            || points.windows(2).any(|pair| pair[0].0 > pair[1].0)
        {
            return Err(LiveControlError::InvalidValue);
        }
        if let [(_, value)] = points.as_slice() {
            return Ok(EngineAutomation {
                curve: EngineCurve::Linear,
                points: vec![(0., *value), (1., *value)],
            });
        }
        let curve =
            EngineCurve::from_name(&current.curve).ok_or(LiveControlError::BindingChanged)?;
        for pair in points.windows(2) {
            if pair[0].0 < pair[1].0 {
                super::super::interpolate(curve, pair[0], pair[1], pair[0].0)
                    .map_err(LiveControlError::AutomationProjection)?;
            }
        }
        Ok(EngineAutomation {
            curve,
            points: points.clone(),
        })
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
        // A Machine lane carries the resolution it was last given.
        let machine = self.machines.contains_key(&binding.parameter_id);
        if !Arc::ptr_eq(&self.binding_generation, &lane.generation)
            || binding.owner != lane.owner
            || binding.parameter_id != lane.parameter_id
            || !machine && binding.resolution != lane.resolution
            || compiled.private.is_some() && !machine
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
        binding.resolution.clone_from(&lane.resolution);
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
