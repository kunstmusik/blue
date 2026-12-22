//! Fixed strip identities with a variable native Mixer execution order.
//! See the live routing contract and @blue/data's csd-live-routing.ts (MIT).
use super::{
    BIND, COMPLETE, CompileError, Layout, LiveMixerCandidate, MAX_SITES, ProjectDocument,
    emit_bank, emit_post, error, smooth_master, uses_reserved_names, validate_sample_rate,
    validate_send_profile,
};
use crate::project::{
    BlueData, EngineLiveState, EnginePlan, LiveControlError, MixerTap,
    editing::identity::NodeId,
    mixer::{
        Entry, LEVEL_INDEX, Mixer, MixerChannelSlot, bus_alias,
        gates::{compute_for_channels, resolve_routes, target_name},
    },
    xml::number,
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    sync::Arc,
};

const STEREO: u16 = 2;
const NO_OUTPUT: u16 = u16::MAX;
const SLOT_EPOCH: u64 = 1;
const SEND_OFFSET: u16 = 1024;

/// Companion to the ordinary pass. Native Ready must authenticate this graph
/// and the host must keep the same compilation's host controls and score.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingStartup {
    pub csd_text: String,
    pub graph: LiveMixerRoutingGraph,
    pub post_site: usize,
    document: String,
    startup_outputs: Vec<String>,
    strip_keys: Vec<NodeId>,
    send_keys: Vec<NodeId>,
    send_owners: Arc<HashSet<String>>,
    send_tokens: Arc<HashMap<String, u16>>,
    startup_sends: Vec<(String, bool)>,
    initial: LiveMixerCandidate,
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

    pub fn initial(&self) -> &LiveMixerCandidate {
        &self.initial
    }

    /// Keep the ordinary compiled control owners. Restore the original gate
    /// signature for validation; route publication owns the sounding gates.
    pub fn live_state(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        let state = self.installed_controls(plan, doc)?;
        let project = doc
            .compilable()
            .map_err(|_| LiveControlError::StaleDocument)?;
        doc.master_post_chain(&project.mixer)
            .map_err(|_| LiveControlError::BindingChanged)?;
        Ok(state)
    }

    /// Retain previously installed control owners after a rejected Master Post
    /// change. This does not authorize publishing an unqualified processor.
    pub fn installed_controls(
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
        if !self.same_layout(doc, &project.mixer) {
            return Err(LiveControlError::BindingChanged);
        }
        authored_graph(&project.mixer).map_err(|_| LiveControlError::BindingChanged)?;
        let mut startup_mixer = project.mixer.clone();
        let mut original_sends = self.startup_sends.iter();
        for (channel, output) in startup_mixer
            .sources
            .iter_mut()
            .chain(&mut startup_mixer.subs)
            .zip(&self.startup_outputs)
        {
            channel.output.clone_from(output);
            for entry in &mut channel.chains[MixerTap::Post.slot()] {
                if let Entry::Send(send) = entry {
                    let (target, enabled) = original_sends
                        .next()
                        .ok_or(LiveControlError::BindingChanged)?;
                    send.target.clone_from(target);
                    send.enabled = *enabled;
                }
            }
        }
        plan.project_controls(doc, Some(&startup_mixer), true)
            .map(|state| state.with_native_routes(self.send_owners.clone()))
    }

    pub fn owns_send(&self, owner: &str) -> bool {
        self.send_owners.contains(owner)
    }

    /// The routed `MIXER_ROUTING_CONTROL` token for a post-fader Send owned by
    /// this startup graph.
    pub fn send_token(&self, owner: &str) -> Option<u16> {
        self.send_tokens.get(owner).copied()
    }

    fn same_layout(&self, doc: &ProjectDocument, mixer: &Mixer) -> bool {
        mixer
            .channels()
            .map(|(slot, _)| doc.identities.mixer_channel_key(slot))
            .eq(self.strip_keys.iter().copied())
            && post_send_keys(doc, mixer).eq(self.send_keys.iter().copied())
    }

    fn qualified(
        &self,
        doc: &ProjectDocument,
    ) -> Result<(LiveMixerRoutingGraph, LiveMixerCandidate), CompileError> {
        let project = doc.compilable()?;
        let graph = authored_graph(&project.mixer)?;
        let effect = doc.master_post_chain(&project.mixer)?;
        if doc.document != self.document
            || !self.same_layout(doc, &project.mixer)
            || routing_dependency(project) != self.dependency.as_ref()
        {
            return Err(error(
                "Project dependencies changed since live Mixer startup. Replay to apply this route.",
            ));
        }
        Ok((graph, effect))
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

/// Fixed routing graph with authored Send tokens. The host fills the Master
/// Post row from the performance's confirmed effect owners and reservation.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerRoutingGraph {
    pub ingress_epoch: u64,
    pub strips: Vec<LiveMixerRouteStrip>,
    pub sends: Vec<LiveMixerRouteSend>,
    pub chains: Vec<Vec<u16>>,
}

impl LiveMixerRoutingGraph {
    /// Validate the fixed profile before the native host accepts a graph.
    /// Every non-Master output must reach the terminal Master.
    pub fn valid_fixed_layout(&self) -> bool {
        let Some(master) = self.strips.len().checked_sub(1) else {
            return false;
        };
        if master == 0
            || self.strips.len() > MAX_SITES / 2
            || self.ingress_epoch == 0
            || self.chains.len() != MAX_SITES
            || self.sends.len() > usize::from(SEND_OFFSET)
        {
            return false;
        }
        let mut prior_role = 0;
        for (slot, strip) in self.strips.iter().enumerate() {
            let output = usize::from(strip.output);
            if usize::from(strip.slot) != slot
                || strip.incarnation == 0
                || strip.pan != 0.0
                || !matches!(strip.gate, 0.0 | 1.0)
                || (strip.level_db != f64::NEG_INFINITY
                    && (!strip.level_db.is_finite() || strip.level_db >= 20.0 * f64::MAX.log10()))
                || (slot == master && (strip.role != 2 || strip.output != NO_OUTPUT))
                || (slot < master
                    && (strip.role < prior_role
                        || strip.role > 1
                        || output > master
                        || self.strips[output].role == 0
                        || output == slot))
            {
                return false;
            }
            prior_role = strip.role;
        }
        let mut edges = vec![Vec::new(); self.strips.len()];
        for (slot, strip) in self.strips[..master].iter().enumerate() {
            edges[slot].push(usize::from(strip.output));
        }
        let mut sends = self.sends.iter().enumerate();
        for (site, row) in self.chains.iter().enumerate() {
            let owner = site / 2;
            if !row.is_empty() && (owner >= master || site % 2 == 0) {
                return false;
            }
            for &token in row {
                let Some((i, send)) = sends.next() else {
                    return false;
                };
                let destination = usize::from(send.destination);
                if token != SEND_OFFSET + i as u16
                    || token != send.token
                    || send.incarnation == 0
                    || !(0.0..=1.0).contains(&send.amount)
                    || !matches!(send.gate, 0.0 | 1.0)
                    || (!send.enabled && send.gate != 0.0)
                    || destination > master
                    || destination == owner
                    || self.strips[destination].role == 0
                {
                    return false;
                }
                edges[owner].push(destination);
            }
        }
        sends.next().is_none() && acyclic(&edges)
    }
}

fn acyclic(edges: &[Vec<usize>]) -> bool {
    let mut incoming = vec![0; edges.len()];
    for &target in edges.iter().flatten() {
        incoming[target] += 1;
    }
    let mut ready: Vec<_> = (0..edges.len()).filter(|&i| incoming[i] == 0).collect();
    let mut completed = 0;
    while let Some(node) = ready.pop() {
        completed += 1;
        for &target in &edges[node] {
            incoming[target] -= 1;
            if incoming[target] == 0 {
                ready.push(target);
            }
        }
    }
    completed == edges.len()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveMixerRouteSend {
    pub token: u16,
    pub destination: u16,
    pub incarnation: u64,
    pub enabled: bool,
    pub amount: f64,
    pub gate: f64,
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
        let mixer = &project.mixer;
        validate_send_profile(self, mixer)?;
        let graph = authored_graph(mixer)?;
        let initial = self.master_post_chain(mixer)?;
        let playback = &plan.playback;
        let layout = playback.live_mixer.as_ref().filter(|layout| layout.routing.is_some()).ok_or_else(|| {
            error("Live routing needs stereo output, panning off and only fixed post-fader Sends outside Master Post.")
        })?;
        let quantum = project.properties.ksmps.trim().parse::<usize>().ok();
        // Match the engine's 128 MiB PCM scratch bound before advertising
        // routing. The ordinary playback plan is still available.
        const ROUTE_SAMPLES: usize = 128 * 1024 * 1024 / size_of::<f64>();
        if !quantum
            .is_some_and(|n| n > 0 && n <= ROUTE_SAMPLES / usize::from(STEREO) / graph.strips.len())
        {
            return Err(error(
                "Live routing exceeds the engine PCM scratch capacity.",
            ));
        }
        if uses_reserved_names(&playback.csd_text) {
            return Err(error("Playback already uses reserved Blue Mixer names."));
        }
        let post_site = layout.site_count - 1;
        let csd_text = startup_csd(
            &playback.csd_text,
            layout,
            mixer,
            &graph,
            post_site,
            &initial,
        )
        .ok_or_else(|| error("Playback Mixer layout no longer matches its CSD."))?;
        let send_keys: Vec<_> = post_send_keys(self, mixer).collect();
        let send_owners = send_keys
            .iter()
            .map(|key| self.mixer_entry_id(*key))
            .collect();
        let send_tokens = send_keys
            .iter()
            .zip(&graph.sends)
            .map(|(key, send)| (self.mixer_entry_id(*key), send.token))
            .collect();
        let startup_sends = mixer
            .sources
            .iter()
            .chain(&mixer.subs)
            .flat_map(|channel| &channel.chains[MixerTap::Post.slot()])
            .filter_map(|entry| match entry {
                Entry::Send(send) => Some((send.target.clone(), send.enabled)),
                Entry::Effect(_) => None,
            })
            .collect();
        Ok(LiveMixerRoutingStartup {
            csd_text,
            graph,
            post_site,
            document: self.document.clone(),
            startup_outputs: mixer
                .sources
                .iter()
                .chain(&mixer.subs)
                .map(|channel| channel.output.clone())
                .collect(),
            strip_keys: mixer
                .channels()
                .map(|(slot, _)| self.identities.mixer_channel_key(slot))
                .collect(),
            send_keys,
            send_owners: Arc::new(send_owners),
            send_tokens: Arc::new(send_tokens),
            startup_sends,
            initial,
            dependency: routing_dependency(project).into(),
            binding_generation: plan.binding_generation.clone(),
            binding: LiveMixerRoutingBinding(Arc::new(())),
        })
    }

    /// Source and return outputs and fixed Send controls can change. Ordinary
    /// faders retain their compiled channels.
    pub fn live_mixer_routing_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingGraph, CompileError> {
        startup.qualified(self).map(|(graph, _)| graph)
    }

    /// Qualify the authored route and effects together for one native revision.
    pub fn live_mixer_routing_update(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let (graph, effect) = startup.qualified(self)?;
        Ok(LiveMixerRoutingCandidate {
            graph,
            effect,
            revision: self.revision,
            binding_generation: startup.binding_generation.clone(),
            binding: startup.binding.clone(),
        })
    }

    /// Master Post uses the ordinary playback processor contract.
    pub fn live_mixer_routing_effect_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let (_, effect) = startup.qualified(self)?;
        Ok(effect)
    }
}

fn post_send_keys<'a>(
    doc: &'a ProjectDocument,
    mixer: &'a Mixer,
) -> impl Iterator<Item = NodeId> + 'a {
    mixer
        .channels()
        .filter(|(slot, _)| *slot != MixerChannelSlot::Master)
        .flat_map(|(slot, _)| {
            doc.identities
                .mixer_entry_keys(slot, MixerTap::Post)
                .iter()
                .copied()
        })
}

fn authored_graph(mixer: &Mixer) -> Result<LiveMixerRoutingGraph, CompileError> {
    let channels: Vec<_> = mixer.channels().collect();
    if mixer.subs.is_empty() || channels.len() > MAX_SITES / 2 {
        return Err(error(
            "Live routing needs existing returns within the engine strip capacity.",
        ));
    }
    let mut names = HashSet::new();
    let mut aliases = HashSet::new();
    for (slot, channel) in &channels {
        if channel.name.trim().is_empty()
            || !names.insert(channel.name.as_str())
            || (!matches!(slot, MixerChannelSlot::Source(_))
                && !aliases.insert(bus_alias(&channel.name)))
        {
            return Err(error("Live routing has ambiguous Mixer destination names."));
        }
    }
    if !mixer.enabled
        || mixer.panning
        || channels.iter().any(|(slot, channel)| {
            channel.automation[LEVEL_INDEX].enabled
                || !channel.chains[MixerTap::Pre.slot()].is_empty()
                || (*slot != MixerChannelSlot::Master
                    && channel.chains[MixerTap::Post.slot()].iter().any(
                        |entry| !matches!(entry, Entry::Send(send) if !send.automation.enabled),
                    ))
        })
    {
        return Err(error(
            "Live routing needs an enabled Mixer with fixed post-fader Sends outside Master Post and no panning or mixer automation.",
        ));
    }
    if target_name(&mixer.master.output) != mixer.master.name {
        return Err(error("Live routing needs a terminal Master."));
    }
    let ordered: Vec<_> = channels.iter().map(|(_, channel)| *channel).collect();
    let routes = resolve_routes(&ordered);
    let mut gates = compute_for_channels(&ordered, &routes).gates.into_iter();
    let names: HashMap<_, _> = ordered
        .iter()
        .enumerate()
        .map(|(index, channel)| (channel.name.as_str(), index as u16))
        .collect();
    let mut graph = LiveMixerRoutingGraph {
        ingress_epoch: SLOT_EPOCH,
        strips: Vec::with_capacity(channels.len()),
        sends: Vec::new(),
        chains: vec![Vec::new(); MAX_SITES],
    };
    for (index, ((slot, channel), route)) in channels.into_iter().zip(routes).enumerate() {
        let role = match slot {
            MixerChannelSlot::Source(_) => 0,
            MixerChannelSlot::Submix(_) => 1,
            MixerChannelSlot::Master => 2,
        };
        if role != 2 {
            for entry in &channel.chains[MixerTap::Post.slot()] {
                let Entry::Send(send) = entry else {
                    unreachable!("qualified fixed Send")
                };
                if graph.sends.len() == usize::from(SEND_OFFSET) {
                    return Err(error("Live routing exceeds the engine Send capacity."));
                }
                let token = SEND_OFFSET + graph.sends.len() as u16;
                graph.chains[index * 2 + MixerTap::Post.slot()].push(token);
                graph.sends.push(LiveMixerRouteSend {
                    token,
                    destination: names
                        .get(target_name(&send.target))
                        .copied()
                        .unwrap_or(NO_OUTPUT),
                    incarnation: SLOT_EPOCH,
                    enabled: send.enabled,
                    amount: send.level,
                    gate: if send.enabled {
                        f64::from(gates.next().unwrap())
                    } else {
                        0.0
                    },
                });
            }
        } else if !route.sends.is_empty() {
            return Err(error(
                "Live routing requires a terminal Master without Sends.",
            ));
        }
        graph.strips.push(LiveMixerRouteStrip {
            slot: index as u16,
            role,
            output: if role == 2 {
                NO_OUTPUT
            } else {
                route.output.map_or(NO_OUTPUT, |output| output as u16)
            },
            incarnation: SLOT_EPOCH,
            level_db: channel.values[LEVEL_INDEX],
            pan: 0.0,
            gate: f64::from(gates.next().unwrap()),
        });
    }
    if !graph.valid_fixed_layout() {
        return Err(error(
            "Live routing has invalid faders, unmatched destinations or feedback.",
        ));
    }
    Ok(graph)
}

fn routing_dependency(project: &BlueData) -> String {
    // The caller qualifies the detached chain before masking this one site.
    // Graph validation owns exact destinations and effective gate states.
    let mut mixer = project.mixer.clone();
    mixer.master.chains[MixerTap::Post.slot()].clear();
    for channel in mixer.sources.iter_mut().chain(&mut mixer.subs) {
        channel.output.clone_from(&mixer.master.name);
        for entry in &mut channel.chains[MixerTap::Post.slot()] {
            if let Entry::Send(send) = entry {
                send.target.clone_from(&mixer.master.name);
                send.enabled = true;
                send.level = 1.0;
                send.automation.fixed = 1.0;
                send.automation.set_color(None);
            }
        }
    }
    for channel in mixer
        .sources
        .iter_mut()
        .chain(&mut mixer.subs)
        .chain([&mut mixer.master])
    {
        // Line colors are presentation only. Keep every automation
        // point, domain and binding in the startup comparison.
        for control in &mut channel.automation {
            control.set_color(None);
        }
        channel.clear_live_level();
        channel.muted = false;
        channel.solo = false;
    }
    project.save_xml_with_mixer(&mixer)
}

fn startup_csd(
    stock: &str,
    layout: &Layout,
    mixer: &Mixer,
    graph: &LiveMixerRoutingGraph,
    post_site: usize,
    initial: &LiveMixerCandidate,
) -> Option<String> {
    let positions = layout.routing.as_ref()?;
    let [insert, bind, output_bus, complete] = layout.insertions;
    let [post, post_end] = layout.master_post;
    let header = stock.get(insert..bind)?;
    if !header.starts_with("\tinstr BlueMixer\t") || !header.ends_with('\n') {
        return None;
    }
    let mut output = String::with_capacity(stock.len() + 20_000);
    output.push_str(stock.get(..insert)?);
    emit_bank(
        &mut output,
        layout.site_count,
        post_site,
        initial,
        Some(graph),
    );
    writeln!(output, ";@blue-live-mixer-routing-v1 {STEREO}").unwrap();
    for strip in &graph.strips {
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

    for send in &graph.sends {
        writeln!(
            output,
            ";@blue-live-mixer-route-send {} {} {} {} {} {}",
            send.token,
            send.destination,
            send.incarnation,
            u8::from(send.enabled),
            number(send.amount),
            number(send.gate),
        )
        .unwrap();
    }

    output.push_str(header);
    output.push_str(BIND);
    output.push_str(stock.get(bind..positions.gate_start)?);
    output.push_str(
        "kBlueRouteChanged blueMixerRouteBegin\n\
        kBlueSmoothTopology blueMixerTopologyChanged\n\
        kMixGateStep init ksmps / (0.005 * sr)\n",
    );
    let buses: Vec<_> = mixer
        .channels()
        .map(|(slot, channel)| match slot {
            MixerChannelSlot::Source(index) => format!("ga_bluemix_{index}"),
            MixerChannelSlot::Submix(_) | MixerChannelSlot::Master => {
                format!("ga_bluesub_{}", bus_alias(&channel.name))
            }
        })
        .collect();
    for (slot, bus) in buses.iter().enumerate() {
        for lane in 0..STEREO {
            writeln!(output, "blueMixerRouteSeed {slot}, {lane}, {bus}_{lane}").unwrap();
        }
    }

    // Keep the original gain, gate and meter symbols in each strip's DSP.
    // The current native topological schedule determines when it runs.
    output.push_str(
        "kBlueRouteCount blueMixerRouteCount\n\
        kBlueRouteOrdinal = 0\n\
        while kBlueRouteOrdinal < kBlueRouteCount do\n\
        kBlueRouteSlot blueMixerRouteSlot kBlueRouteOrdinal\n",
    );
    for (ordinal, position) in positions.strips.iter().enumerate() {
        let slot = position.slot;
        let [start, send_start, send_end, end] = position.dsp;
        let gate = position.gate;
        let branch = if ordinal == 0 { "if" } else { "elseif" };
        let bus = buses.get(slot)?;
        let strip = graph.strips.get(slot)?;
        writeln!(output, "{branch} kBlueRouteSlot == {slot} then").unwrap();
        writeln!(output, "kMixGateState_{gate} init {}", strip.gate).unwrap();
        output.push_str(
            "kBlueRouteRole, kBlueRouteLevel, kBlueRoutePan, kBlueRouteGate blueMixerRouteControls kBlueRouteSlot\n",
        );
        writeln!(output, "kMixGateState_{gate} += limit(kBlueRouteGate - kMixGateState_{gate}, -kMixGateStep, kMixGateStep)").unwrap();
        for lane in 0..STEREO {
            writeln!(
                output,
                "{bus}_{lane} blueMixerRouteRead kBlueRouteSlot, {lane}"
            )
            .unwrap();
        }
        if strip.role == 2 {
            output.push_str(stock.get(start..post)?);
            emit_post(&mut output, post_site, initial);
            output.push_str(stock.get(post_end..end)?);
        } else {
            output.push_str(stock.get(start..send_start)?);
            for &token in &graph.chains[slot * 2 + MixerTap::Post.slot()] {
                let send = graph.sends.get(usize::from(token - SEND_OFFSET))?;
                writeln!(
                    output,
                    "kBlueSendGate{token} init {}\n\
                    kBlueSendTarget, kBlueSendAmount, kBlueSendGate blueMixerRouteSend {token}\n\
                    kBlueSendGate{token} += limit(kBlueSendGate - kBlueSendGate{token}, -kMixGateStep, kMixGateStep)\n\
                    if kBlueSendTarget >= 0 then",
                    send.gate,
                ).unwrap();
                for lane in 0..STEREO {
                    writeln!(
                        output,
                        "blueMixerRouteAdd kBlueSendTarget, {lane}, ({bus}_{lane} * kBlueSendAmount * kBlueSendGate{token})"
                    ).unwrap();
                }
                output.push_str("endif\n");
            }
            output.push_str(stock.get(send_end..end)?);
            output.push_str("kBlueRouteDestination blueMixerRouteOutput kBlueRouteSlot\n");
            for lane in 0..STEREO {
                writeln!(
                    output,
                    "blueMixerRouteAdd kBlueRouteDestination, {lane}, {bus}_{lane}"
                )
                .unwrap();
            }
        }
    }
    output.push_str("endif\nkBlueRouteOrdinal += 1\nod\n");
    smooth_master(&mut output, buses.last()?);
    // The dynamic graph owns gates; only the stock outc and clear are needed.
    let stock_tail = stock.get(output_bus..complete)?;
    let (out, tail) = stock_tail.split_once('\n')?;
    let (_, clear) = tail.split_once('\n')?;
    writeln!(output, "{out}").unwrap();
    output.push_str(clear);
    output.push_str(COMPLETE);
    output.push_str(stock.get(complete..)?);
    Some(output)
}
