//! A saved Send is a required part of this launch. A host may publish the
//! parked performer only after installing the exact curve at the confirmed site.
use super::*;
use crate::project::{
    ClipHost, EngineAutomation, PreparedClipScore, RenderCsdResult, csd::clip_requirements,
};

#[derive(Clone, Debug)]
pub struct PreparedAutomatedLauncher {
    score: PreparedClipScore,
    plan: Arc<EnginePlan>,
    routing: Arc<LiveMixerRoutingStartup>,
    state: Arc<EngineLiveState>,
    target: DynamicMixerTarget,
    curve: EngineAutomation,
}

impl PreparedAutomatedLauncher {
    pub fn score(&self) -> &PreparedClipScore {
        &self.score
    }
    pub fn plan(&self) -> &Arc<EnginePlan> {
        &self.plan
    }
    pub fn routing(&self) -> &Arc<LiveMixerRoutingStartup> {
        &self.routing
    }
    pub fn state(&self) -> &Arc<EngineLiveState> {
        &self.state
    }
    pub fn target(&self) -> &DynamicMixerTarget {
        &self.target
    }
    pub fn curve(&self) -> &EngineAutomation {
        &self.curve
    }

    /// Before admission only. Later edits use the admitted control owners.
    pub fn matches(&self, doc: &ProjectDocument) -> bool {
        self.plan.matches_document(doc)
            && self.routing.matches_shared_plan(&self.score, &self.plan)
            && self.routing.matches_shared_startup_layout(doc)
            && self
                .routing
                .shared_state_with_automation(&self.plan, doc)
                .ok()
                .and_then(|state| state.enabled_dynamic_automation(&self.target).ok())
                .as_ref()
                == Some(&self.curve)
    }
}

// Keep the obligation on each independently cloneable startup handle. The
// marker is private, process-local and never added to the serialized score.
impl RenderCsdResult {
    pub fn requires_send_automation(&self) -> bool {
        self.live_mixer
            .as_ref()
            .is_some_and(|layout| layout.requires_send_automation)
    }
}

/// Identity of a single prepared performer, independent of clip revisions.
#[derive(Clone, Debug)]
pub struct AutomatedLauncherBinding(Arc<()>);

impl PartialEq for AutomatedLauncherBinding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for AutomatedLauncherBinding {}

impl PreparedClipScore {
    /// Incremental updates may drop the refresh graph, but cannot exchange
    /// the startup or a retained graph with a different compilation.
    pub fn automated_launch(&self) -> Option<AutomatedLauncherBinding> {
        let tag = self.automated_launch.as_ref()?;
        let layout = self.startup.live_mixer.as_ref()?;
        if !layout.requires_send_automation
            || !Arc::ptr_eq(tag, layout.launcher.as_ref()?)
            || self.compiled_graph.as_ref().is_some_and(|graph| {
                !graph
                    .automated_launch
                    .as_ref()
                    .is_some_and(|other| Arc::ptr_eq(tag, other))
            })
        {
            return None;
        }
        Some(AutomatedLauncherBinding(tag.clone()))
    }

    pub fn requires_send_automation(&self) -> bool {
        self.automated_launch.is_some()
            || self.startup.requires_send_automation()
            || self
                .compiled_graph
                .as_ref()
                .is_some_and(|graph| graph.automated_launch.is_some())
    }
}

impl EnginePlan {
    pub fn requires_send_automation(&self) -> bool {
        self.playback.requires_send_automation()
            || self
                .shared_mixer
                .as_ref()
                .is_some_and(|catalog| catalog.requires_send_automation)
    }
}

impl LiveMixerRoutingStartup {
    pub fn requires_send_automation(&self) -> bool {
        self.required_send.is_some()
    }
}

fn unsupported() -> CompileError {
    error(
        "Shared launch needs exactly one enabled, assigned source Send curve on its original Mixer route, with playable Score and Clips events.",
    )
}

impl ProjectDocument {
    /// Cheap selection hint only. Preparation validates the entire pass.
    pub fn has_automated_send(&self) -> bool {
        self.project().is_some_and(|p| {
            p.mixer
                .sources
                .iter()
                .flat_map(fixed_sends)
                .any(|send| send.automation.enabled)
        })
    }

    /// Build a parked Clips-first pass, never a substitute for an ordinary
    /// Score writer. The caller must use the automated host admission path.
    pub fn prepare_automated_launcher(
        &self,
        metering: bool,
        host: ClipHost<'_>,
    ) -> Result<PreparedAutomatedLauncher, CompileError> {
        let project = self.compilable()?;
        let mut sends = project.mixer.sources.iter().flat_map(fixed_sends);
        let send = sends
            .next()
            .filter(|s| s.enabled && s.automation.enabled && !s.id.is_empty())
            .ok_or_else(unsupported)?;
        // The private manual view below also supports idle and nested
        // Subchannels. Keep the automated launch on its single direct path.
        if sends.next().is_some()
            || project.mixer.subs.len() != 1
            || project
                .mixer
                .channels()
                .any(|(_, channel)| channel.output != "Master")
            || self.has_audio_bins()
            || !clip_requirements(project)?.is_empty()
        {
            return Err(unsupported());
        }
        let snapshot = self.automation_snapshot();
        let mut active = snapshot.parameters.iter().filter(|p| p.enabled);
        let lane = active
            .next()
            .filter(|p| p.id == send.id && p.eligible)
            .ok_or_else(unsupported)?;
        let mut assignments = snapshot.layers.iter().flat_map(|layer| {
            layer
                .ids
                .iter()
                .filter(|id| **id == send.id)
                .map(move |_| layer)
        });
        if active.next().is_some()
            || project.other_automation_reference(&send.id)
            || snapshot
                .parameters
                .iter()
                .filter(|p| p.id == send.id)
                .count()
                != 1
            || !assignments.next().is_some_and(|layer| layer.accepts(lane))
            || assignments.next().is_some()
        {
            return Err(unsupported());
        }

        // A private compilation view preserves runtime keys, revision, history
        // and the stored manual value. No project edits or serialized copies.
        let mut manual = self.clone();
        let data = manual.current.as_mut().ok_or_else(unsupported)?;
        for entry in data
            .mixer
            .sources
            .iter_mut()
            .flat_map(|ch| &mut ch.chains)
            .flatten()
        {
            if let Entry::Send(s) = entry {
                s.automation.enabled = false;
            }
        }
        let (mut score, mut plan) = manual.prepare_clips(metering, host)?;
        if score.events.is_empty()
            || !score.clips.iter().any(|clip| !clip.events.is_empty())
            || !plan.matches_document(self)
        {
            return Err(unsupported());
        }
        let mut routing = manual.prepare_shared_mixer_routing(&score, &plan)?;
        let catalog = plan
            .shared_mixer
            .as_mut()
            .and_then(Arc::get_mut)
            .filter(|catalog| catalog.preserves_score)
            .ok_or_else(unsupported)?;
        catalog.requires_send_automation = true;
        score.automated_launch = Some(plan.binding_generation.clone());
        score
            .compiled_graph
            .as_mut()
            .ok_or_else(unsupported)?
            .automated_launch = score.automated_launch.clone();
        for startup in [&mut score.startup, &mut plan.playback] {
            startup
                .live_mixer
                .as_mut()
                .ok_or_else(unsupported)?
                .requires_send_automation = true;
        }
        routing.required_send = Some(send.id.clone());
        if !routing.matches_shared_plan(&score, &plan)
            || !routing.matches_shared_startup_layout(self)
        {
            return Err(unsupported());
        }

        // Validate against the original, never against the manual view. This
        // is the same site/epoch proof used for a live assignment.
        let initial = routing.dynamic_owners().ok_or_else(unsupported)?;
        let [target] = initial.controls() else {
            return Err(unsupported());
        };
        let (state, proposal) = routing
            .controls(&plan, self, ControlPolicy::RetainSharedAutomation)
            .map_err(|err| match err {
                LiveControlError::StateUnavailable => CompileError::unavailable(),
                _ => unsupported(),
            })?;
        let mut proposal = proposal.ok_or_else(unsupported)?;
        let checked = proposal.resolve_dynamic(
            &initial,
            routing.graph.strips.len(),
            routing.graph.sends.len(),
        )?;
        if target.kind != DynamicMixerKind::Send
            || target.owner != lane.owner
            || target.parameter_id != send.id
            || target.amount != send.level
            || proposal.graph() != &routing.graph
            || checked.required_automation() != std::slice::from_ref(target)
            || !checked.retains_automation_site(&initial, target)
        {
            return Err(unsupported());
        }
        let curve = state
            .enabled_dynamic_automation(target)
            .map_err(|_| unsupported())?;
        Ok(PreparedAutomatedLauncher {
            score,
            plan: Arc::new(plan),
            routing: Arc::new(routing),
            state: Arc::new(state),
            target: target.clone(),
            curve,
        })
    }
}
