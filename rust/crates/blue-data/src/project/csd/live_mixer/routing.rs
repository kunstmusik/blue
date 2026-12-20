//! Fixed source, return and Master routing using native Mixer publication.
//! See the live routing contract and @blue/data's csd-live-routing.ts (MIT).
use super::{
    BIND, COMPLETE, CompileError, Layout, LiveMixerCandidate, MAX_SITES, ProjectDocument,
    emit_bank, emit_post, error, uses_reserved_names, validate_sample_rate,
};
use crate::project::{
    BlueData, EngineLiveState, EnginePlan, LiveControlError, MixerTap,
    mixer::{LEVEL_INDEX, Mixer, bus_alias, gates::target_name},
    xml::number,
};
use std::{fmt::Write, sync::Arc};

const STEREO: u16 = 2;
const MASTER: u16 = 2;
const RETURN: u16 = 1;
const NO_OUTPUT: u16 = u16::MAX;
const SLOT_EPOCH: u64 = 1;

/// Companion to the ordinary pass. Native Ready must authenticate this graph
/// and the host must keep the same compilation's host controls and score.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingStartup {
    pub csd_text: String,
    pub graph: LiveMixerRoutingGraph,
    pub post_site: usize,
    document: String,
    startup_output: String,
    dependency: Arc<str>,
    binding_generation: Arc<()>,
    binding: LiveMixerRoutingBinding,
}

impl LiveMixerRoutingStartup {
    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        Arc::ptr_eq(&self.binding_generation, &plan.binding_generation)
    }

    pub fn binding(&self) -> LiveMixerRoutingBinding {
        self.binding.clone()
    }

    /// Project ordinary control writes after qualification of the current
    /// fixed routing graph. Gates remain in their compiled bank order.
    pub fn live_state(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        if !self.matches_plan(plan)
            || doc.load_failed
            || doc.document != self.document
            || doc.revision < plan.revision
        {
            return Err(LiveControlError::StaleDocument);
        }
        let project = doc
            .compilable()
            .map_err(|_| LiveControlError::StaleDocument)?;
        // The ordinary writer handles typed fader edits and checks every
        // compiled gate and control binding. The publication worker adds
        // the full non-routing dependency comparison for graph changes.
        authored_strips(&project.mixer, Some(&self.startup_output))
            .map_err(|_| LiveControlError::BindingChanged)?;
        doc.master_post_gain(&project.mixer)
            .map_err(|_| LiveControlError::BindingChanged)?;
        if project.mixer.sources[0].output == self.startup_output {
            return plan.live_state(doc);
        }
        let mut gates = project.mixer.clone();
        gates.sources[0].output.clone_from(&self.startup_output);
        plan.live_state_with_gate_mixer(doc, Some(&gates))
    }

    fn qualified(
        &self,
        doc: &ProjectDocument,
    ) -> Result<([LiveMixerRouteStrip; 3], LiveMixerCandidate), CompileError> {
        let project = doc.compilable()?;
        let strips = authored_strips(&project.mixer, Some(&self.startup_output))?;
        let effect = doc.master_post_gain(&project.mixer)?;
        if doc.document != self.document || routing_dependency(project) != self.dependency.as_ref()
        {
            return Err(error(
                "Project dependencies changed since live Mixer startup. Replay to apply this route.",
            ));
        }
        Ok((strips, effect))
    }
}

/// Identity of one prepared routing startup. Its clones share that
/// startup even when another startup was built from the same compilation.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingBinding(Arc<()>);

/// One joint authored routing and Master Post revision derived from a
/// specific qualified engine compilation.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingCandidate {
    graph: LiveMixerRoutingGraph,
    effect: LiveMixerCandidate,
    revision: u32,
    binding_generation: Arc<()>,
    binding: LiveMixerRoutingBinding,
}

impl LiveMixerRoutingCandidate {
    pub fn graph(&self) -> &LiveMixerRoutingGraph {
        &self.graph
    }

    pub fn effect(&self) -> &LiveMixerCandidate {
        &self.effect
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        Arc::ptr_eq(&self.binding_generation, &plan.binding_generation)
    }

    pub fn matches_binding(&self, binding: &LiveMixerRoutingBinding) -> bool {
        Arc::ptr_eq(&self.binding.0, &binding.0)
    }
}

/// Fixed routing graph with empty chain rows ready for the host to populate
/// from the performance's confirmed effect owner and pending reservation.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerRoutingGraph {
    pub ingress_epoch: u64,
    pub strips: [LiveMixerRouteStrip; 3],
    pub chains: Vec<Vec<u16>>,
}

impl LiveMixerRoutingGraph {
    fn from_strips(strips: [LiveMixerRouteStrip; 3]) -> Self {
        Self {
            ingress_epoch: SLOT_EPOCH,
            strips,
            chains: vec![Vec::new(); MAX_SITES],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveMixerRouteStrip {
    pub slot: u16,
    /// Source (0), return (1), or Master (2).
    pub role: u8,
    pub output: u16,
    pub incarnation: u64,
    pub level_db: f64,
    pub pan: f64,
    pub gate: f64,
}

impl ProjectDocument {
    /// Qualify one unmodified ordinary Playback compilation. The score and
    /// fixed mixer control and meter channels stay in the same performance.
    pub fn prepare_live_mixer_routing(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        let project = self.compilable()?;
        if !plan.matches_document(self) {
            return Err(error("Stale Mixer playback compilation."));
        }
        validate_sample_rate(project)?;
        let graph = LiveMixerRoutingGraph::from_strips(authored_strips(&project.mixer, None)?);
        let playback = &plan.playback;
        let layout = playback.live_mixer.filter(|layout| layout.routing.is_some()).ok_or_else(|| {
            error("Live routing needs stereo output and one source, one return and Master with empty chains and panning off.")
        })?;
        if uses_reserved_names(&playback.csd_text) {
            return Err(error("Playback already uses reserved Blue Mixer names."));
        }
        let post_site = layout.site_count - 1;
        let csd_text = startup_csd(
            &playback.csd_text,
            layout,
            &project.mixer,
            &graph,
            post_site,
        )
        .ok_or_else(|| error("Playback Mixer layout no longer matches its CSD."))?;
        Ok(LiveMixerRoutingStartup {
            csd_text,
            graph,
            post_site,
            document: self.document.clone(),
            startup_output: project.mixer.sources[0].output.clone(),
            dependency: routing_dependency(project).into(),
            binding_generation: plan.binding_generation.clone(),
            binding: LiveMixerRoutingBinding(Arc::new(())),
        })
    }

    /// The fixed source's output can change. Ordinary faders retain their
    /// compiled channels, independently of the route publication.
    pub fn live_mixer_routing_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingGraph, CompileError> {
        let (strips, _) = startup.qualified(self)?;
        Ok(LiveMixerRoutingGraph::from_strips(strips))
    }

    /// Qualify the authored route and gain together for one native revision.
    pub fn live_mixer_routing_update(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let (strips, effect) = startup.qualified(self)?;
        Ok(LiveMixerRoutingCandidate {
            graph: LiveMixerRoutingGraph::from_strips(strips),
            effect,
            revision: self.revision,
            binding_generation: startup.binding_generation.clone(),
            binding: startup.binding.clone(),
        })
    }

    /// The single effect site still uses the fixed playback gain contract.
    pub fn live_mixer_routing_effect_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let (_, effect) = startup.qualified(self)?;
        Ok(effect)
    }
}

fn authored_strips(
    mixer: &Mixer,
    startup_output: Option<&str>,
) -> Result<[LiveMixerRouteStrip; 3], CompileError> {
    let [source] = mixer.sources.as_slice() else {
        return Err(error("Live routing needs exactly one mixer source."));
    };
    let [return_bus] = mixer.subs.as_slice() else {
        return Err(error("Live routing needs exactly one existing return."));
    };
    let master = &mixer.master;
    if return_bus.name.trim().is_empty()
        || source.name == return_bus.name
        || source.name == master.name
        || bus_alias(&return_bus.name) == bus_alias(&master.name)
    {
        return Err(error("Live routing has ambiguous Mixer destination names."));
    }
    // Gate writes stay under the ordinary writer on the startup topology.
    // They must not block removal of an effect while a strip is muted.
    let independent_gates = startup_output == Some(source.output.as_str());
    let nodes = [source, return_bus, master];
    if !mixer.enabled
        || mixer.panning
        || nodes.iter().any(|channel| {
            (!independent_gates && (channel.muted || channel.solo))
                || channel.automation[LEVEL_INDEX].enabled
        })
        || !source.chains.iter().all(Vec::is_empty)
        || !return_bus.chains.iter().all(Vec::is_empty)
        || !master.chains[MixerTap::Pre.slot()].is_empty()
    {
        return Err(error(
            "Live routing needs an enabled Mixer with empty chains outside Master Post and no panning, gates or fader automation.",
        ));
    }
    if target_name(&return_bus.output) != master.name {
        return Err(error("The existing return must route to Master."));
    }
    let source_output = match target_name(&source.output) {
        name if name == return_bus.name => RETURN,
        name if name == master.name => MASTER,
        _ => return Err(error("The source output must be the return or Master.")),
    };
    let levels = nodes.map(|channel| channel.values[LEVEL_INDEX]);
    if levels
        .into_iter()
        .any(|level| !10.0_f64.powf(level / 20.0).is_finite())
    {
        return Err(error("A mixer fader has an invalid native gain."));
    }
    let outputs = [source_output, MASTER, NO_OUTPUT];
    Ok(std::array::from_fn(|index| LiveMixerRouteStrip {
        slot: index as u16,
        role: index as u8,
        output: outputs[index],
        incarnation: SLOT_EPOCH,
        level_db: levels[index],
        pan: 0.0,
        gate: 1.0,
    }))
}

fn routing_dependency(project: &BlueData) -> String {
    // The caller qualifies the detached gain before masking this one site.
    // Typed strip validation guards independent gates before comparison.
    let mut mixer = project.mixer.clone();
    mixer.master.chains[MixerTap::Post.slot()].clear();
    mixer.sources[0].output.clone_from(&mixer.master.name);
    for channel in mixer
        .sources
        .iter_mut()
        .chain(&mut mixer.subs)
        .chain([&mut mixer.master])
    {
        channel.clear_live_level();
        channel.muted = false;
        channel.solo = false;
    }
    project.save_xml_with_mixer(&mixer)
}

fn startup_csd(
    stock: &str,
    layout: Layout,
    mixer: &Mixer,
    graph: &LiveMixerRoutingGraph,
    post_site: usize,
) -> Option<String> {
    let positions = layout.routing?;
    let [insert, bind, post, complete] = layout.insertions;
    let header = stock.get(insert..bind)?;
    if !header.starts_with("\tinstr BlueMixer\t") || !header.ends_with('\n') {
        return None;
    }
    let mut output = String::with_capacity(stock.len() + 20_000);
    output.push_str(stock.get(..insert)?);
    emit_bank(&mut output, layout.site_count);
    writeln!(output, ";@blue-live-mixer-routing-v1 {STEREO}").unwrap();
    for strip in graph.strips {
        let level = if strip.level_db == f64::NEG_INFINITY {
            "-inf".into()
        } else {
            number(strip.level_db)
        };
        writeln!(
            output,
            ";@blue-live-mixer-route-strip {} {} {} {} {} {} {}",
            strip.slot, strip.role, strip.output, strip.incarnation, level, strip.pan, strip.gate
        )
        .unwrap();
    }

    output.push_str(header);
    output.push_str(BIND);
    output.push_str(stock.get(bind..positions.strips[0])?);
    output.push_str(
        "kBlueRouteChanged blueMixerRouteBegin\nkBlueSmoothTopology blueMixerTopologyChanged\n",
    );
    let buses = [
        "ga_bluemix_0".to_owned(),
        format!("ga_bluesub_{}", bus_alias(&mixer.subs[0].name)),
        format!("ga_bluesub_{}", bus_alias(&mixer.master.name)),
    ];
    for (slot, bus) in buses.iter().enumerate() {
        for lane in 0..STEREO {
            writeln!(output, "blueMixerRouteSeed {slot}, {lane}, {bus}_{lane}").unwrap();
        }
    }
    // With one source and one return the execution order remains fixed.
    // Reuse the compiled fader, gate and meter DSP verbatim for each strip.
    for (slot, bus) in buses.iter().enumerate() {
        writeln!(output, "kBlueRouteSlot = {slot}").unwrap();
        for lane in 0..STEREO {
            writeln!(
                output,
                "{bus}_{lane} blueMixerRouteRead kBlueRouteSlot, {lane}"
            )
            .unwrap();
        }
        if let Some(&[before, after]) = positions.routes.get(slot) {
            output.push_str(stock.get(positions.strips[slot]..before)?);
            output.push_str("kBlueRouteDestination blueMixerRouteOutput kBlueRouteSlot\n");
            for lane in 0..STEREO {
                writeln!(
                    output,
                    "blueMixerRouteAdd kBlueRouteDestination, {lane}, {bus}_{lane}"
                )
                .unwrap();
            }
            output.push_str(stock.get(after..positions.strips[slot + 1])?);
        } else {
            output.push_str(stock.get(positions.strips[slot]..post)?);
            emit_post(&mut output, post_site);
            output.push_str(stock.get(post..positions.output)?);
            smooth_master(&mut output, bus);
        }
    }
    output.push_str(stock.get(positions.output..complete)?);
    output.push_str(COMPLETE);
    output.push_str(stock.get(complete..)?);
    Some(output)
}

fn smooth_master(out: &mut String, bus: &str) {
    // The engine marks an adopted topology change once. Cross the output to
    // the newly processed signal over ten milliseconds using the last sample.
    out.push_str(
        "iBlueRouteRampLast = max(1, round(sr * 0.010) - 1)\n\
        kBlueRouteRampAge init iBlueRouteRampLast\n\
        aBlueRouteRampPhase phasor sr / ksmps\n",
    );
    for lane in 0..STEREO {
        writeln!(
            out,
            "kBlueRouteLast{lane} init 0\nkBlueRouteOffset{lane} init 0"
        )
        .unwrap();
    }
    out.push_str("if kBlueSmoothTopology == 1 then\nkBlueRouteRampAge = 0\n");
    for lane in 0..STEREO {
        writeln!(
            out,
            "kBlueRouteOffset{lane} = kBlueRouteLast{lane} - {bus}_{lane}[0]"
        )
        .unwrap();
    }
    out.push_str(
        "endif\n\
        if kBlueRouteRampAge < iBlueRouteRampLast then\n\
        aBlueRouteRampIndex = int(aBlueRouteRampPhase * ksmps + 0.5) % ksmps\n\
        aBlueRouteRamp = limit((iBlueRouteRampLast - kBlueRouteRampAge - aBlueRouteRampIndex) / iBlueRouteRampLast, 0, 1)\n",
    );
    for lane in 0..STEREO {
        writeln!(
            out,
            "{bus}_{lane} += kBlueRouteOffset{lane} * aBlueRouteRamp"
        )
        .unwrap();
    }
    out.push_str("kBlueRouteRampAge += ksmps\nendif\n");
    for lane in 0..STEREO {
        writeln!(out, "kBlueRouteLast{lane} = {bus}_{lane}[ksmps - 1]").unwrap();
    }
}
