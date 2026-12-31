//! Publish the parked performer only after installing every saved Send
//! curve at its confirmed site.
use super::*;
use crate::project::{
    ClipHost, EngineAutomation, EngineControl, PreparedClipScore, RenderCsdResult,
    csd::clip_requirements,
};

#[derive(Clone, Debug)]
pub struct PreparedAutomatedLauncher {
    score: PreparedClipScore,
    plan: Arc<EnginePlan>,
    routing: Arc<LiveMixerRoutingStartup>,
    state: Arc<EngineLiveState>,
    targets: Vec<DynamicMixerTarget>,
    curves: Vec<(DynamicMixerTarget, EngineAutomation)>,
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
    /// Full admission receipt, including independently manual Sends.
    pub fn targets(&self) -> &[DynamicMixerTarget] {
        &self.targets
    }
    /// All required owners in native receipt order. Always nonempty.
    pub fn curves(&self) -> &[(DynamicMixerTarget, EngineAutomation)] {
        &self.curves
    }
    /// First owner for single-Send callers.
    pub fn target(&self) -> &DynamicMixerTarget {
        &self.curves[0].0
    }
    pub fn curve(&self) -> &EngineAutomation {
        &self.curves[0].1
    }

    /// Before admission only. Later edits use the admitted control owners.
    pub fn matches(&self, doc: &ProjectDocument) -> bool {
        self.plan.matches_document(doc)
            && self.routing.matches_shared_plan(&self.score, &self.plan)
            && self.routing.matches_shared_startup_layout(doc)
            && self
                .routing
                .shared_state_with_automation(&self.plan, doc)
                .is_ok_and(|state| {
                    self.curves.iter().all(|(target, curve)| {
                        state.enabled_dynamic_automation(target).as_ref() == Ok(curve)
                    })
                })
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
pub struct AutomatedLauncherBinding(Arc<()>, Option<Arc<EngineControl>>);

impl AutomatedLauncherBinding {
    pub fn has_saved_level(&self) -> bool {
        self.1.is_some()
    }
}

impl PartialEq for AutomatedLauncherBinding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            && match (&self.1, &other.1) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}
impl Eq for AutomatedLauncherBinding {}

impl PreparedClipScore {
    /// Immutable project-beat writer. Every shared refresh carries the
    /// same sealed definition, including after shedding the refresh graph.
    pub fn saved_subchannel_level(&self) -> Option<&EngineControl> {
        self.automated_launch()?;
        self.startup.live_mixer.as_ref()?.saved_level.as_deref()
    }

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
        Some(AutomatedLauncherBinding(
            tag.clone(),
            layout.saved_level.clone(),
        ))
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
    /// Independent of the manual seed catalog and dynamic Send handles.
    pub fn saved_subchannel_level(&self) -> Option<&EngineControl> {
        self.playback.live_mixer.as_ref()?.saved_level.as_deref()
    }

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
        self.required_sends.is_some()
    }
}

fn unsupported() -> CompileError {
    error(
        "Shared launch needs one or two enabled, assigned source Send curves on their original Mixer routes, with playable Score and Clips events.",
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
        let sends: Vec<_> = project.mixer.sources.iter().flat_map(fixed_sends).collect();
        if !(1..=2).contains(&sends.len())
            || sends.iter().any(|s| !s.enabled || s.id.is_empty())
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
        let sub = &project.mixer.subs[0];
        let level = sub.automation[LEVEL_INDEX].enabled;
        let automated = sends.iter().filter(|s| s.automation.enabled).count();
        if automated == 0
            || (level && sends.len() != 2)
            || snapshot.parameters.iter().filter(|p| p.enabled).count()
                != automated + usize::from(level)
        {
            return Err(unsupported());
        }
        let mut lanes = HashMap::new();
        for send in &sends {
            let mut parameters = snapshot.parameters.iter().filter(|p| p.id == send.id);
            let lane = parameters
                .next()
                .filter(|p| p.enabled == send.automation.enabled && p.eligible)
                .ok_or_else(unsupported)?;
            let mut assignments = snapshot.layers.iter().flat_map(|layer| {
                layer
                    .ids
                    .iter()
                    .filter(|id| **id == send.id)
                    .map(move |_| layer)
            });
            if parameters.next().is_some()
                || project.other_automation_reference(&send.id)
                || (lane.enabled && !assignments.next().is_some_and(|layer| layer.accepts(lane)))
                || assignments.next().is_some()
                || lanes.insert(&send.id, (lane, send.level)).is_some()
            {
                return Err(unsupported());
            }
        }

        // A private compilation view preserves runtime keys, revision, history
        // and the stored manual value. No project edits or serialized copies.
        let mut manual = self.clone();
        let data = manual.current.as_mut().ok_or_else(unsupported)?;
        data.mixer.subs[0].automation[LEVEL_INDEX].enabled = false;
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
        if level {
            // The routed Subchannel retains its stock compiled fader.
            // Validate the sole assignment and bind only its exact channel.
            let id = &sub.ids[LEVEL_INDEX];
            let owner = self.mixer_channel_id(
                self.identities
                    .mixer_channel_key(MixerChannelSlot::Submix(0)),
            );
            let mut params = snapshot.parameters.iter().filter(|p| &p.id == id);
            let lane = params.next().ok_or_else(unsupported)?;
            let mut assignments = snapshot.layers.iter().flat_map(|layer| {
                layer
                    .ids
                    .iter()
                    .filter(|key| *key == id)
                    .map(move |_| layer)
            });
            if id.is_empty()
                || params.next().is_some()
                || lane.owner != owner
                || !lane.enabled
                || !lane.live
                || !lane.eligible
                || lane.resolution != "-1"
                || lane.manual != Some(sub.values[LEVEL_INDEX])
                || (lane.min, lane.max) != (-96., 12.)
                || lane.points.len() > 65536
                || lane.points.windows(2).any(|pair| pair[0].0 >= pair[1].0)
                || project.other_automation_reference(id)
                || !assignments.next().is_some_and(|layer| layer.accepts(lane))
                || assignments.next().is_some()
            {
                return Err(unsupported());
            }
            let mut matches = plan.controls.iter().filter(|c| &c.parameter_id == id);
            let mut control = matches.next().ok_or_else(unsupported)?.clone();
            if matches.next().is_some()
                || control.owner != owner
                || control.resolution != lane.resolution
                || (control.min, control.max) != (lane.min, lane.max)
                || control.manual_locked
                || control.value != sub.values[LEVEL_INDEX]
                || control.automation.is_some()
                || control.channel.is_empty()
                || control.channel.len() > 63
                || control.channel.contains('\0')
                || plan
                    .controls
                    .iter()
                    .filter(|c| c.channel == control.channel)
                    .count()
                    != 1
            {
                return Err(unsupported());
            }
            control.manual_locked = true;
            control.automation =
                Some(EngineAutomation::project_beats(lane).map_err(|_| unsupported())?);
            routing.saved_level = Some(Arc::new(control));
        }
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
            let layout = startup.live_mixer.as_mut().ok_or_else(unsupported)?;
            layout.requires_send_automation = true;
            layout.saved_level = routing.saved_level.clone();
        }
        routing.required_sends = Some(sends.iter().map(|s| s.id.clone()).collect());
        if !routing.matches_shared_plan(&score, &plan)
            || !routing.matches_shared_startup_layout(self)
        {
            return Err(unsupported());
        }

        // Validate against the original, never against the manual view. This
        // is the same site/epoch proof used for a live assignment.
        let initial = routing.dynamic_owners().ok_or_else(unsupported)?;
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
        if proposal.graph() != &routing.graph
            || checked.controls() != initial.controls()
            || initial.controls().len() != lanes.len()
        {
            return Err(unsupported());
        }
        let mut curves = Vec::with_capacity(automated);
        for target in initial.controls() {
            let (lane, amount) = lanes.remove(&target.parameter_id).ok_or_else(unsupported)?;
            if target.kind != DynamicMixerKind::Send
                || target.owner != lane.owner
                || target.amount != amount
                || !checked.retains_automation_site(&initial, target)
            {
                return Err(unsupported());
            }
            if !lane.enabled {
                continue;
            }
            let curve = state
                .enabled_dynamic_automation(target)
                .map_err(|_| unsupported())?;
            curves.push((target.clone(), curve));
        }
        if curves
            .iter()
            .map(|(target, _)| target)
            .ne(checked.required_automation())
        {
            return Err(unsupported());
        }
        Ok(PreparedAutomatedLauncher {
            targets: initial.controls().to_vec(),
            score,
            plan: Arc::new(plan),
            routing: Arc::new(routing),
            state: Arc::new(state),
            curves,
        })
    }
}
