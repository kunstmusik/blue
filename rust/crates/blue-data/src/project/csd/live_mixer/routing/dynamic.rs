//! Dynamic routing keeps authored order separate from physical ownership.
//! As in Electron's live-routing-reconciliation.ts, startup slots are reserved
//! for the entire performance and current slots through the next receipt.
use super::*;
use crate::project::{BlueData, mixer::compiled_writer_targets};

mod closure;
pub(super) mod cold;
mod removal;
pub(super) mod warm;

pub(super) fn qualify(
    mixer: &Mixer,
    qualified: &[&Entry],
    automated_strips: &[MixerChannelSlot],
) -> Result<(), CompileError> {
    if !mixer.enabled
        || mixer.channels().any(|(slot, ch)| {
            ch.automation.iter().any(|lane| lane.enabled) && !automated_strips.contains(&slot)
                || ch.chains.iter().flatten().any(|entry| match entry {
                    Entry::Send(send) => {
                        slot == MixerChannelSlot::Master
                            || send.automation.enabled
                                && !qualified.iter().any(|item| std::ptr::eq(*item, entry))
                    }
                    Entry::Effect(effect) => {
                        // Automated effects need an exact retained or
                        // explicitly qualified inserted writer.
                        (slot != MixerChannelSlot::Master
                            || effect.parameters.iter().any(|p| p.automation.enabled))
                            && !qualified.iter().any(|item| std::ptr::eq(*item, entry))
                    }
                })
        })
    {
        return Err(error(
            "Dynamic routing requires an enabled Mixer without automation. Sends require sources or Subchannels. Only qualified live processors can run outside Master Post.",
        ));
    }
    Ok(())
}

fn subchannels(doc: &ProjectDocument, mixer: &Mixer) -> Arc<[(NodeId, String)]> {
    (0..mixer.subs.len())
        .map(|index| {
            doc.identities
                .mixer_channel_key(MixerChannelSlot::Submix(index))
        })
        .map(|key| (key, doc.mixer_channel_id(key)))
        .collect()
}

#[derive(Debug)]
pub(super) struct Startup {
    subchannels: Arc<[(NodeId, String)]>,
    cold: Option<cold::Image>,
    gain_channel: Option<String>,
    delay_code: Option<String>,
    pub(super) panning: bool,
    // Only the panned cold profile has switchable, verified mono sources.
    mono_tracks: HashMap<NodeId, String>,
    warm: Option<warm::Placement>,
    graph: LiveMixerRoutingGraph,
    switches: Vec<(bool, bool)>,
    revision: u32,
    pinned: Vec<(NodeId, String)>,
    route_keys: Vec<String>,
    bindings: Vec<Binding>,
}

impl Startup {
    pub(super) fn new(
        doc: &ProjectDocument,
        project: &BlueData,
        strips: &Strips,
        graph: &LiveMixerRoutingGraph,
        cold: Option<cold::Image>,
        plan: &EnginePlan,
    ) -> Result<Self, CompileError> {
        let mixer = &project.mixer;
        // The compiled ingress outlives subsequent code edits. A dormant
        // unresolved destination cannot become a new Subchannel by coincidence.
        if (strips.delay_layout.is_none() && strips.numeric_source.is_none())
            || project
                .audio_post_code()
                .iter()
                .any(|code| !code.trim().is_empty())
        {
            return Err(error(
                "Dynamic routing requires independently verified Mixer input writers.",
            ));
        }
        let mut mono_tracks = HashMap::new();
        if cold.is_some() && mixer.panning {
            // A layout hint can classify an out-of-window file for stock
            // panning. Only actual reader observations qualify an insert.
            let observed = plan
                .track_recordings
                .iter()
                .filter_map(|(file, reply)| match reply {
                    crate::project::HostReply::Audio { channels, .. } => {
                        Some((file.clone(), *channels))
                    }
                    _ => None,
                })
                .collect();
            let verified = project.mono_track_associations(&observed);
            if plan.is_score_writer()
                && let Some(positions) = plan
                    .playback
                    .live_mixer
                    .as_ref()
                    .and_then(|layout| layout.routing.as_ref())
            {
                for position in &positions.strips {
                    if position.mono_pan.is_some() {
                        let id = &mixer.sources[position.slot].association;
                        if verified.contains(id) {
                            mono_tracks.insert(strips.strip_keys[position.slot], id.clone());
                        }
                    }
                }
            }
            if mono_tracks.is_empty() {
                return Err(error(
                    "Panned cold insertion needs a verified mono Track on an ordinary Score.",
                ));
            }
        }
        let targets = compiled_writer_targets(project)
            .map_err(|_| error("The compiled Mixer input destination is ambiguous."))?;
        let pinned = mixer
            .subs
            .iter()
            .enumerate()
            .filter(|(_, ch)| targets.contains(&ch.name))
            .map(|(i, ch)| (strips.strip_keys[mixer.sources.len() + i], ch.name.clone()))
            .collect();
        let bindings = bindings(doc, mixer, strips, graph)?;
        let delay = cold.is_none() && super::super::shared_delay_layout(mixer);
        if delay
            && !matches!(bindings.as_slice(), [b] if b.kind == DynamicMixerKind::Send && !b.automated)
        {
            return Err(error(
                "Shared delay routing needs one unambiguous manual Send.",
            ));
        }
        Ok(Self {
            subchannels: subchannels(doc, mixer),
            delay_code: if delay {
                let [Entry::Effect(fx)] = mixer.subs[0].chains[MixerTap::Pre.slot()].as_slice()
                else {
                    return Err(error("Missing saved delay."));
                };
                Some(fx.code.clone())
            } else {
                None
            },
            gain_channel: plan.guarded_gain.as_ref().map(|gain| gain.channel.clone()),
            panning: mixer.panning,
            mono_tracks,
            warm: if cold.is_some() {
                None
            } else if delay {
                Some(warm::Placement::subchannel(strips, mixer.sources.len()))
            } else {
                warm::eligible(mixer, &strips.startup_rack)
                    .then(|| warm::Placement::startup(strips))
            },
            cold,
            graph: graph.clone(),
            switches: switches(mixer),
            revision: doc.revision,
            pinned,
            route_keys: doc.dynamic_route_keys(),
            bindings,
        })
    }

    // The still-running instruments retain their compiled destinations even
    // after the user edits or removes the corresponding authored writes.
    fn check_inputs(
        &self,
        strips: &Strips,
        mixer: &Mixer,
        keys: &Keys,
    ) -> Result<(), CompileError> {
        let sources = mixer.sources.len();
        if self.graph.strips.iter().take_while(|s| s.role == 0).count() != sources
            || keys.strips[..sources] != strips.strip_keys[..sources]
            || keys.strips.last() != strips.strip_keys.last()
            || self.pinned.iter().any(|(key, name)| {
                !keys.strips[sources..]
                    .iter()
                    .zip(&mixer.subs)
                    .any(|(id, ch)| id == key && ch.name == *name)
            })
        {
            return Err(error(
                "A compiled Mixer input changed. Replay to update its destination.",
            ));
        }
        Ok(())
    }

    pub(super) fn matches(&self, startup: &LiveMixerRoutingStartup) -> bool {
        self.graph == startup.graph && startup.post_site == self.graph.strips.len() * 2 - 1
    }

    pub(super) fn gates(
        &self,
        startup: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        if doc.document != startup.strips.document
            || doc.revision < self.revision
            || startup.stale_track(doc)
            || !self.matches(startup)
        {
            return Err(error(
                "Dynamic gates belong to a different Mixer compilation.",
            ));
        }
        let project = doc.compilable()?;
        let mixer = &project.mixer;
        // A warm pass always has a confirmed site. An unqualified rack
        // leaves the proposed site unknown, so with_gates can only tighten
        // existing paths. Never publish the speculative graph or rack here.
        let mut delay_absent = false;
        let warm = self.warm.and_then(|home| {
            // A valid ordinary Master rack may include cold insertions or
            // retirements. Preserve that path when the graph qualifies.
            if let Ok(candidate) = self.candidate(startup, doc, project) {
                let proposal = candidate.dynamic?;
                delay_absent = proposal.delay_absent;
                return proposal.warm;
            }
            // Unrelated edits (e.g. an assignment toggle) can invalidate
            // the graph. Prove just the retained owner and its logical site,
            // still compared with the receipt before any gate can open.
            if let Some((placement, _)) = self.processor(startup, doc, project).ok()? {
                return Some(placement);
            }
            if self.saved_delay() {
                delay_absent = true;
                return (!mixer.subs.is_empty()).then_some(home);
            }
            let strips = &startup.strips;
            let rack = doc.qualified_post_chain(project, strips.private_gain.as_ref()).ok()?;
            matches!(rack.processors.as_slice(), [p] if p.matches_owner(&strips.startup_rack.processors[0]))
                .then_some(home)
        });
        // Only switches and their stable owners are proposals. The startup
        // graph is a placeholder until the worker obtains its last receipt.
        let strips = mixer
            .channels()
            .map(|(slot, _)| doc.identities.mixer_channel_key(slot))
            .collect();
        Ok(LiveMixerRoutingCandidate {
            dynamic: Some(Box::new(Projection {
                held_bypass: None,
                warm,
                delay_absent,
                // Unknown or pending processors may close, never open,
                // gates on the acknowledged graph.
                cold: if self.cold.is_none() {
                    None
                } else if self.mono_tracks.is_empty() {
                    cold::project(doc, project, startup)
                        .ok()
                        .map(|(image, _)| image)
                } else if let Ok((image, _)) = cold::project(doc, project, startup)
                    && image.downstream_only(doc, project)
                {
                    // Gate edits retain the confirmed routes and their automation
                    // writers. Master Post cannot switch the Track pan law.
                    Some(image)
                } else {
                    // An unchanged gain alone cannot prove the layout. A
                    // deferred Send or panning edit must not open a gate.
                    self.candidate(startup, doc, project)
                        .ok()
                        .and_then(|candidate| candidate.dynamic?.cold)
                },
                keys: Keys {
                    strips,
                    sends: Vec::new(),
                },
                switches: switches(mixer),
                gates: GatePolicy::Only,
                manual_score: false,
                bindings: Vec::new(),
                subchannels: Arc::default(),
                confirmed_levels: Vec::new(),
                resolved: false,
            })),
            fallback: None,
            parked: false,
            pinned_taps: Vec::new(),
            outside_post: Box::default(),
            retained: None,
            mutes: startup.mutes.clone(),
            graph: self.graph.clone(),
            effect: startup.initial.clone(),
            retain_effect: true,
            revision: doc.revision,
            binding_generation: startup.binding_generation.clone(),
            binding: startup.binding.clone(),
        })
    }

    pub(super) fn candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        project: &BlueData,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.project(startup, doc, project, &[], &[], None)
    }

    /// Installed controls may preview on this graph. Only a separately
    /// verified automation receipt permits a routing owner to publish it.
    pub(super) fn automated_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        project: &BlueData,
        state: &EngineLiveState,
    ) -> Option<LiveMixerRoutingCandidate> {
        let mut strips = Vec::new();
        let mut sends = Vec::new();
        for (slot, channel) in project.mixer.channels() {
            if channel.automation.iter().any(|lane| lane.enabled) {
                let key = doc.identities.mixer_channel_key(slot);
                let compiled = startup.strips.strip_keys.contains(&key);
                if !compiled && !matches!(slot, MixerChannelSlot::Submix(_)) {
                    return None;
                }
                let owner = doc.mixer_channel_id(key);
                for (index, lane) in channel.automation.iter().enumerate() {
                    if !lane.enabled {
                        continue;
                    }
                    // Ordinary strip automation keeps its compiled writer. It must
                    // not block release of an unrelated route or gain a new slot.
                    if compiled {
                        if !state.has_compiled_strip_lane(&owner, &channel.ids[index]) {
                            return None;
                        }
                        continue;
                    }
                    let kind = match index {
                        LEVEL_INDEX => DynamicMixerKind::Level,
                        BALANCE_INDEX if self.panning => DynamicMixerKind::Pan,
                        _ => return None,
                    };
                    if !kind.range().contains(&channel.values[index])
                        || !state.can_automate_route(
                            kind,
                            &owner,
                            &channel.ids[index],
                            channel.values[index],
                        )
                    {
                        return None;
                    }
                }
                strips.push(slot);
            }
            for tap in [MixerTap::Pre, MixerTap::Post] {
                for (index, entry) in channel.chains[tap.slot()].iter().enumerate() {
                    let Entry::Send(send) = entry else { continue };
                    if !send.automation.enabled {
                        continue;
                    }
                    let key = *doc.identities.mixer_entry_keys(slot, tap).get(index)?;
                    let owner = doc.mixer_entry_id(key);
                    if (!startup.shared && startup.owns_send(&owner))
                        || !state.can_automate_route(
                            DynamicMixerKind::Send,
                            &owner,
                            &send.id,
                            send.level,
                        )
                    {
                        return None;
                    }
                    sends.push(entry);
                }
            }
        }
        if strips.is_empty() && sends.is_empty() {
            return None;
        }
        self.project(startup, doc, project, &sends, &strips, None)
            .ok()
    }

    // A manual amount may change without changing the writer. A moved,
    // disabled or substituted entry cannot borrow its former attachment.
    pub(super) fn bind_shared_sends(
        &self,
        startup: &LiveMixerRoutingStartup,
        candidate: &LiveMixerRoutingCandidate,
        state: &mut EngineLiveState,
    ) -> bool {
        let Some(projection) = &candidate.dynamic else {
            return false;
        };
        for binding in &projection.bindings {
            let Some(token) = startup.send_token(&binding.owner) else {
                continue;
            };
            if binding.kind != DynamicMixerKind::Send
                || !matches!(binding.site.send, Some((_, _, _, true)))
                || !self.bindings.iter().any(|original| {
                    original.owner == binding.owner
                        && original.parameter_id == binding.parameter_id
                        && original.kind == binding.kind
                        && original.site == binding.site
                })
            {
                if binding.automated {
                    return false;
                }
                continue;
            }
            state.bind_shared_send(DynamicMixerTarget {
                owner: binding.owner.clone(),
                parameter_id: binding.parameter_id.clone(),
                amount: binding.amount,
                kind: binding.kind,
                token,
                incarnation: SLOT_EPOCH,
            });
        }
        true
    }

    fn project<'a>(
        &self,
        startup: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        project: &'a BlueData,
        automated_sends: &[&'a Entry],
        automated_strips: &[MixerChannelSlot],
        inserted_gain: Option<(&EnginePlan, GatePolicy)>,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let strips = &startup.strips;
        let mixer = &project.mixer;
        if doc.document != strips.document
            || doc.revision < self.revision
            || !self.matches(startup)
            || startup.assignment_layout_changed(doc)
        {
            return Err(error(
                "Dynamic routing belongs to a different Mixer compilation.",
            ));
        }
        if mixer.panning != self.panning {
            return Err(error("Replay to change Mixer panning enablement."));
        }
        // Like Electron's live-routing-reconciliation.ts, check the active
        // mode only. Width and dual positions survive a return to Balance
        // but do not participate in the native strip's single pan lane.
        if self.panning && mixer.subs.iter().any(|ch| ch.mode != "balance") {
            return Err(error(
                "A new Subchannel needs Balance. Replay to use Stereo Pan or Dual Pan.",
            ));
        }
        let processor = self.processor(startup, doc, project)?;
        let (cold, mut qualified) = if let Some((plan, policy)) = inserted_gain {
            let (image, entry) = startup
                .inserted_gain(plan, doc, project, policy)
                .ok_or_else(|| error("The inserted gain does not match the running Score."))?;
            (Some(image), vec![entry])
        } else if self.cold.is_some() {
            let (image, entries) = cold::project(doc, project, startup)?;
            (Some(image), entries)
        } else {
            (
                None,
                processor.into_iter().map(|(_, entry)| entry).collect(),
            )
        };
        if !self.mono_tracks.is_empty()
            && (!cold.as_ref().is_some_and(|image| {
                image.mono_track_layout(&self.mono_tracks, mixer, doc, project)
            }) || mixer.sources.iter().enumerate().any(|(i, ch)| {
                strips
                    .strip_keys
                    .get(i)
                    .and_then(|key| self.mono_tracks.get(key))
                    .is_some_and(|id| id != &ch.association)
            }))
        {
            return Err(error(
                "Live mono Track panning supports one independent stereo gain on the original Track and no Sends or Subchannels.",
            ));
        }
        qualified.extend_from_slice(automated_sends);
        let graph = project_graph(
            mixer,
            true,
            true,
            &qualified,
            automated_strips,
            strips.shared_sources.as_ref(),
        )?;
        let gates = inserted_gain.map_or(GatePolicy::Routes, |(_, policy)| policy);
        if inserted_gain.is_some()
            && graph != self.graph
            && (!gates.control_only() || !self.same_gain_routing(graph.clone()))
        {
            return Err(error(
                "An inserted automated gain requires the unchanged Score routing.",
            ));
        }
        let keys = Keys::new(doc, mixer);
        let bindings = bindings(doc, mixer, strips, &graph)?;
        // Even an inaudible switch or disabled Send must retain its owner.
        if startup.shared
            && inserted_gain.is_some()
            && (switches(mixer) != self.switches || bindings != self.bindings)
        {
            return Err(error("The shared Mixer controls changed since startup."));
        }
        if self.saved_delay()
            && (!automated_strips.is_empty() || !self.delay_paths(mixer, &keys, &bindings))
        {
            return Err(error("Replay to change the saved delay routing layout."));
        }
        self.check_inputs(strips, mixer, &keys)?;
        let (effect, outside_post) = if let Some(image) = &cold {
            (image.rack(), Box::default())
        } else if let Some((_, Entry::Effect(fx))) = processor {
            // Only the bypass switch belongs to the current projection.
            // The private definition and ordinal still come from startup.
            let mut rack = strips.startup_rack.clone();
            rack.processors[0].enabled = fx.enabled;
            (rack, Box::default())
        } else {
            let effect = doc.qualified_post_chain(project, strips.private_gain.as_ref())?;
            strips.startup_rack.check_post_placement(doc)?;
            (effect, doc.effects_outside_post(project))
        };
        if !effect.matches_delay_layout(startup.cold_delay_layout())
            || !effect.preserves_stateful_owners(&strips.startup_rack)
            // Only a qualified empty-start bank may add its own
            // bindings without claiming an existing startup writer.
            || !effect.retains_writers(&strips.startup_rack)
                && inserted_gain.is_none()
                && !cold.as_ref().is_some_and(cold::Image::manual_bank)
        {
            return Err(error(
                "The Master Post dependencies changed. Replay to update the rack.",
            ));
        }
        // A vacant tap remains reserved while its strip exists. Never
        // project a physical site for a strip absent from this proposal.
        let warm = processor
            .map(|(placement, _)| placement)
            .or(self.warm)
            .filter(|placement| keys.strips.contains(&placement.strip));
        Ok(LiveMixerRoutingCandidate {
            dynamic: Some(Box::new(Projection {
                held_bypass: None,
                keys,
                cold,
                delay_absent: self.saved_delay() && processor.is_none(),
                warm,
                switches: switches(mixer),
                gates,
                manual_score: !startup.shared
                    && inserted_gain.is_none()
                    && automated_strips.is_empty()
                    && automated_sends.is_empty(),
                bindings,
                subchannels: subchannels(doc, mixer),
                confirmed_levels: Vec::new(),
                resolved: false,
            })),
            fallback: None,
            parked: false,
            pinned_taps: Vec::new(),
            outside_post,
            retained: None,
            mutes: mixer.channels().map(|(_, ch)| ch.muted).collect(),
            graph,
            effect,
            retain_effect: false,
            revision: doc.revision,
            binding_generation: startup.binding_generation.clone(),
            binding: startup.binding.clone(),
        })
    }
}

fn switches(mixer: &Mixer) -> Vec<(bool, bool)> {
    mixer
        .channels()
        .map(|(_, ch)| (ch.muted, ch.solo))
        .collect()
}

#[derive(Clone, Debug)]
struct Keys {
    strips: Vec<NodeId>,
    sends: Vec<NodeId>,
}

impl Keys {
    fn new(doc: &ProjectDocument, mixer: &Mixer) -> Self {
        Self {
            strips: mixer
                .channels()
                .map(|(slot, _)| doc.identities.mixer_channel_key(slot))
                .collect(),
            sends: fixed_send_keys(doc, mixer).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum GatePolicy {
    Routes,
    Curve,
    Mode,
    Amount,
    Only,
    NoOpenings,
    CloseSend {
        base: u32,
        index: usize,
        key: NodeId,
    },
}

impl GatePolicy {
    fn control_only(self) -> bool {
        matches!(self, Self::Curve | Self::Mode | Self::Amount)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Projection {
    // A held proposal is meaningful only against its projected cold receipt.
    held_bypass: Option<cold::Image>,
    delay_absent: bool,
    cold: Option<cold::Image>,
    warm: Option<warm::Placement>,
    keys: Keys,
    switches: Vec<(bool, bool)>,
    gates: GatePolicy,
    manual_score: bool,
    bindings: Vec<Binding>,
    subchannels: Arc<[(NodeId, String)]>,
    confirmed_levels: Vec<(NodeId, f64)>,
    resolved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    slot: u16,
    incarnation: u64,
}

type Bank = HashMap<NodeId, Owner>;

/// Level and Balance share a strip slot but have independent write lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DynamicMixerKind {
    Send,
    Level,
    Pan,
}

/// An immutable manual control in one resolved graph. The host still
/// validates the same owner, parameter, kind and lifetime before writing.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicMixerTarget {
    pub owner: String,
    pub parameter_id: String,
    /// Send token or physical Subchannel slot.
    pub token: u16,
    pub incarnation: u64,
    /// Confirmed Send amount, Subchannel level (dB) or Balance (0 to 1).
    pub amount: f64,
    pub kind: DynamicMixerKind,
}

impl DynamicMixerTarget {
    /// The startup banks reserve dense prefixes even after a removal.
    /// Only the host can verify the exact slot and incarnation in its receipt.
    pub(in crate::project) fn is_new_control(&self, strips: usize, sends: usize) -> bool {
        self.incarnation > SLOT_EPOCH
            && match self.kind {
                DynamicMixerKind::Send => {
                    self.token.checked_sub(SEND_OFFSET).is_some_and(|index| {
                        (sends..usize::from(SEND_OFFSET)).contains(&usize::from(index))
                    })
                }
                DynamicMixerKind::Level | DynamicMixerKind::Pan => {
                    (strips..MAX_SITES / 2).contains(&usize::from(self.token))
                }
            }
    }

    /// Motion stays in the domain authorized on acquisition. The captured
    /// target is immutable until the gesture is cancelled or superseded.
    pub fn accepts(&self, value: f64) -> bool {
        self.kind.range().contains(&value)
    }
}

impl DynamicMixerKind {
    pub(in crate::project) fn range(self) -> std::ops::RangeInclusive<f64> {
        match self {
            DynamicMixerKind::Send | DynamicMixerKind::Pan => 0.0..=1.0,
            DynamicMixerKind::Level => -96.0..=12.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Binding {
    site: Site,
    automated: bool,
    owner: String,
    parameter_id: String,
    amount: f64,
    kind: DynamicMixerKind,
}

// Preserve the authored chain index as well as the native attachment.
// Processor positions do not appear in the graph's Send-only rows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Site {
    key: NodeId,
    send: Option<(NodeId, MixerTap, usize, bool)>,
    destination: NodeId,
    // Ordered processor identities at the input of this control. Pre inserts
    // also feed the fader and every Post Send.
    preceding: Vec<(MixerTap, NodeId)>,
    mode: String,
}

fn bindings(
    doc: &ProjectDocument,
    mixer: &Mixer,
    startup: &Strips,
    graph: &LiveMixerRoutingGraph,
) -> Result<Vec<Binding>, CompileError> {
    // Inventory also excludes ambiguous parameter identities, even if their
    // physical slots are distinct. Disabled Sends retain their amount.
    let eligible = std::cell::LazyCell::new(|| {
        doc.automation_parameters()
            .into_iter()
            .filter(|p| p.kind == "mixer" && p.eligible && !p.id.is_empty())
            .map(|p| (p.id, (p.owner, p.enabled)))
            .collect::<HashMap<_, _>>()
    });
    let mut bindings = Vec::new();
    let mut add = |site, owner: String, id: &str, amount, kind: DynamicMixerKind| {
        // Old XML can carry a wider level range than the live fader.
        // Never start a preview whose original value cannot be restored.
        let restorable = kind.range().contains(&amount);
        if restorable
            && let Some((authored, automated)) = eligible.get(id)
            && authored == &owner
        {
            bindings.push(Binding {
                site,
                automated: *automated,
                owner,
                parameter_id: id.to_owned(),
                amount,
                kind,
            });
        }
    };
    let keys: Vec<_> = mixer
        .channels()
        .map(|(slot, _)| doc.identities.mixer_channel_key(slot))
        .collect();
    let mut sends = graph.sends.iter();
    for (index, (slot, ch)) in mixer.channels().enumerate() {
        let key = keys[index];
        if matches!(slot, MixerChannelSlot::Submix(_)) && !startup.strip_keys.contains(&key) {
            let site = Site {
                key,
                send: None,
                destination: keys[usize::from(graph.strips[index].output)],
                preceding: doc
                    .identities
                    .mixer_entry_keys(slot, MixerTap::Pre)
                    .iter()
                    .zip(&ch.chains[MixerTap::Pre.slot()])
                    .filter_map(|(&key, entry)| {
                        matches!(entry, Entry::Effect(_)).then_some((MixerTap::Pre, key))
                    })
                    .collect(),
                mode: ch.mode.clone(),
            };
            add(
                site.clone(),
                doc.mixer_channel_id(key),
                &ch.ids[LEVEL_INDEX],
                ch.values[LEVEL_INDEX],
                DynamicMixerKind::Level,
            );
            if mixer.panning {
                add(
                    site,
                    doc.mixer_channel_id(key),
                    &ch.ids[BALANCE_INDEX],
                    ch.values[BALANCE_INDEX],
                    DynamicMixerKind::Pan,
                );
            }
        }
        let mut preceding = Vec::new();
        for tap in [MixerTap::Pre, MixerTap::Post] {
            let entries = doc.identities.mixer_entry_keys(slot, tap);
            for (position, (&entry_key, entry)) in
                entries.iter().zip(&ch.chains[tap.slot()]).enumerate()
            {
                if let Entry::Send(send) = entry {
                    let routed = sends
                        .next()
                        .ok_or_else(|| error("Missing Mixer Send in the routing graph."))?;
                    add(
                        Site {
                            key: entry_key,
                            send: Some((key, tap, position, send.enabled)),
                            destination: keys[usize::from(routed.destination)],
                            preceding: preceding.clone(),
                            mode: ch.mode.clone(),
                        },
                        doc.mixer_entry_id(entry_key),
                        &send.id,
                        send.level,
                        DynamicMixerKind::Send,
                    );
                } else {
                    preceding.push((tap, entry_key));
                }
            }
        }
    }
    Ok(bindings)
}

fn controls(bindings: &[Binding], strips: &Bank, sends: &Bank) -> Arc<[DynamicMixerTarget]> {
    bindings
        .iter()
        .map(|b| {
            let owner = if b.kind == DynamicMixerKind::Send {
                sends[&b.site.key]
            } else {
                strips[&b.site.key]
            };
            DynamicMixerTarget {
                owner: b.owner.clone(),
                parameter_id: b.parameter_id.clone(),
                token: owner.slot,
                incarnation: owner.incarnation,
                amount: b.amount,
                kind: b.kind,
            }
        })
        .collect()
}

/// Receipt state for one dynamic routing binding. Only the delivery owner
/// replaces this value, after native status confirms the exact candidate.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingOwners {
    cold_sites: Arc<[(String, usize, usize)]>,
    binding: LiveMixerRoutingBinding,
    startup: Arc<(Bank, Bank)>,
    strips: Bank,
    sends: Bank,
    confirmed: Arc<Confirmed>,
    retired: Option<removal::RetiredStrip>,
    controls: Arc<[DynamicMixerTarget]>,
    required: Arc<[DynamicMixerTarget]>,
    sites: Arc<HashMap<String, Site>>,
    startup_sites: Arc<HashMap<String, Site>>,
    subchannels: Arc<[(NodeId, String)]>,
    revision: u32,
    last_incarnation: u64,
}

impl ProjectDocument {
    /// Ordered identities for comparing authored route revisions. Each
    /// Subchannel precedes its own Sends, with Pre before Post on every strip.
    pub fn dynamic_route_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        let Some(project) = self.project() else {
            return keys;
        };
        for (slot, channel) in project.mixer.channels() {
            if matches!(slot, MixerChannelSlot::Submix(_)) {
                keys.push(self.mixer_channel_id(self.identities.mixer_channel_key(slot)));
            }
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let entries = self.identities.mixer_entry_keys(slot, tap);
                for (&key, entry) in entries.iter().zip(&channel.chains[tap.slot()]) {
                    if matches!(entry, Entry::Send(_)) {
                        keys.push(self.mixer_entry_id(key));
                    }
                }
            }
        }
        keys
    }
}

impl LiveMixerRoutingStartup {
    /// The authored identities at compilation, before any pending edits.
    /// Fixed routing has no dynamic identity comparison.
    pub fn dynamic_route_keys(&self) -> Option<Vec<String>> {
        self.dynamic
            .as_ref()
            .map(|profile| profile.route_keys.clone())
    }

    /// Check restoration after a pending shared startup edit. Manual levels,
    /// Send amounts and mute/solo gates have independent delivery paths.
    pub fn matches_shared_startup_layout(&self, doc: &ProjectDocument) -> bool {
        let Some(profile) = &self.dynamic else {
            return false;
        };
        let Ok(project) = doc.compilable() else {
            return false;
        };
        let mixer = &project.mixer;
        if !self.shared
            || !profile.matches(self)
            || doc.document != self.strips.document
            || doc.revision < profile.revision
            || mixer.panning != profile.panning
            || self.assignment_layout_changed(doc)
            || if profile.saved_delay() {
                !super::super::shared_delay_layout(mixer)
                    || !matches!(
                        profile.processor(self, doc, project),
                        Ok(Some((_, Entry::Effect(fx))))
                            if fx.enabled == self.strips.startup_rack.processors[0].enabled
                    )
            } else {
                !super::super::shared_layout(
                    mixer,
                    self.required_sends.as_deref(),
                    self.saved_level.as_ref().map(|c| c.parameter_id.as_str()),
                )
            }
        {
            return false;
        }
        let keys = Keys::new(doc, mixer);
        if keys.strips != self.strips.strip_keys || keys.sends != self.strips.send_keys {
            return false;
        }
        // With the ordered strip keys unchanged, a compiled slot still
        // identifies the same bus through renames. Compare every output,
        // including silent or disconnected strips, against that exact owner.
        let channels: Vec<_> = mixer.channels().map(|(_, channel)| channel).collect();
        for (channel, strip) in channels.iter().zip(&self.graph.strips) {
            if strip.role != 2
                && channels
                    .get(usize::from(strip.output))
                    .is_none_or(|target| target.name != channel.output)
            {
                return false;
            }
        }
        // The ordered keys fix Send owners but not their attachments.
        // Compare every tap even when its gate is closed.
        let mut compiled = self.graph.sends.iter();
        for (tap, chain) in mixer
            .channels()
            .filter(|(slot, _)| match slot {
                MixerChannelSlot::Source(_) => true,
                // The saved delay profile already validated its only
                // Subchannel processor above. Its Sends are source-only.
                MixerChannelSlot::Submix(_) => !profile.saved_delay(),
                MixerChannelSlot::Master => false,
            })
            .flat_map(|(_, channel)| &channel.chains)
            .enumerate()
        {
            let tokens = &self.graph.chains[tap];
            if tokens.len() != chain.len() {
                return false;
            }
            for (entry, &token) in chain.iter().zip(tokens) {
                let (Entry::Send(send), Some(route)) = (entry, compiled.next()) else {
                    return false;
                };
                if token != route.token
                    || self.startup_sends.get(&send.id) != Some(&send.enabled)
                    || channels
                        .get(usize::from(route.destination))
                        .is_none_or(|channel| channel.name != send.target)
                {
                    return false;
                }
            }
        }
        compiled.next().is_none()
    }

    pub fn dynamic_owners(&self) -> Option<LiveMixerRoutingOwners> {
        let profile = self.dynamic.as_ref()?;
        if !profile.matches(self) {
            return None;
        }
        let strips: Bank = self
            .strips
            .strip_keys
            .iter()
            .copied()
            .zip(&self.graph.strips)
            .map(|(id, strip)| {
                (
                    id,
                    Owner {
                        slot: strip.slot,
                        incarnation: strip.incarnation,
                    },
                )
            })
            .collect();
        let sends: Bank = self
            .strips
            .send_keys
            .iter()
            .copied()
            .zip(&self.graph.sends)
            .map(|(id, send)| {
                (
                    id,
                    Owner {
                        slot: send.token,
                        incarnation: send.incarnation,
                    },
                )
            })
            .collect();
        let sites: Arc<HashMap<_, _>> = if self.shared || profile.cold.is_some() {
            Arc::new(
                profile
                    .bindings
                    .iter()
                    .filter(|b| b.kind == DynamicMixerKind::Send)
                    .map(|b| (b.parameter_id.clone(), b.site.clone()))
                    .collect(),
            )
        } else {
            Arc::default()
        };
        Some(LiveMixerRoutingOwners {
            cold_sites: profile
                .cold
                .as_ref()
                .map(|image| image.authored_sites(&self.strips.strip_keys))
                .unwrap_or_default()
                .into(),
            binding: self.binding.clone(),
            startup: Arc::new((strips.clone(), sends.clone())),
            controls: controls(&profile.bindings, &strips, &sends),
            required: Arc::default(),
            startup_sites: if self.shared {
                sites.clone()
            } else {
                Arc::default()
            },
            sites,
            subchannels: profile.subchannels.clone(),
            retired: None,
            strips,
            sends,
            confirmed: Arc::new(Confirmed {
                cold: profile.cold.clone(),
                warm: profile.warm,
                manual_score: !self.shared,
                warm_enabled: profile.warm.is_some(),
                delay: profile.saved_delay().then_some(warm::SavedDelay::Original),
                graph: self.graph.clone(),
                switches: profile.switches.clone(),
            }),
            revision: profile.revision,
            last_incarnation: SLOT_EPOCH,
        })
    }
}

/// A removal is a specific transformation of the last acknowledged graph.
/// Keep the authored switches too: different mute/solo combinations can
/// produce identical gates. Neither a preview nor a proposal changes this.
#[derive(Clone, Debug)]
struct Confirmed {
    manual_score: bool,
    warm_enabled: bool,
    delay: Option<warm::SavedDelay>,
    cold: Option<cold::Image>,
    warm: Option<warm::Placement>,
    graph: LiveMixerRoutingGraph,
    switches: Vec<(bool, bool)>,
}

impl LiveMixerRoutingOwners {
    /// Physical site and preceding Send count for the transfer profile.
    /// Master Post denotes ordinary rack delivery, not ownership of token
    /// zero. The host checks the actual installed owner before any transfer.
    pub fn warm_placement(&self) -> Option<(usize, usize)> {
        self.confirmed
            .warm
            .and_then(|placement| placement.physical(&self.strips))
    }

    /// Every confirmed Subchannel in authored order, including startup
    /// owners. Undo preserves the authored ID but starts a new incarnation.
    pub fn active_subchannels(&self) -> impl Iterator<Item = (&str, u16, u64)> {
        self.subchannels.iter().map(|(key, id)| {
            let owner = self.strips[key];
            (id.as_str(), owner.slot, owner.incarnation)
        })
    }

    /// Meters whose startup accumulators cannot be used. A restored
    /// Subchannel has a reserved slot but a new native meter incarnation.
    pub fn fresh_returns(&self) -> impl Iterator<Item = (&str, u16, u64)> {
        self.active_subchannels()
            .filter(|(_, _, incarnation)| *incarnation != SLOT_EPOCH)
    }

    /// A wire-identical gate update can still change a Solo or masked mute.
    /// Compare only after matching the installed route image.
    pub fn same_switches(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.binding.0, &other.binding.0)
            && self.confirmed.switches == other.confirmed.switches
            && self.confirmed.warm == other.confirmed.warm
            && self.confirmed.delay == other.confirmed.delay
    }

    /// Controls backed by this receipt, including automated lanes. A gate-only
    /// update keeps the same targets and committed amounts.
    pub fn controls(&self) -> &[DynamicMixerTarget] {
        &self.controls
    }

    /// Required at graph publication, never proof of current automation.
    /// Gate-only revisions preserve the prior image and do not install lanes.
    pub fn required_automation(&self) -> &[DynamicMixerTarget] {
        &self.required
    }

    /// Compare the whole physical target, including its committed fallback,
    /// then prove that its authored attachment retained the same lifetimes.
    pub fn retains_automation_site(&self, previous: &Self, target: &DynamicMixerTarget) -> bool {
        if !Arc::ptr_eq(&self.binding.0, &previous.binding.0)
            || self.revision < previous.revision
            || !self.controls.contains(target)
            || !previous.controls.contains(target)
        {
            return false;
        }
        let Some(site) = self.sites.get(&target.parameter_id) else {
            return false;
        };
        let attached = target.kind == DynamicMixerKind::Send
            && target.incarnation == SLOT_EPOCH
            && self.startup_sites.get(&target.parameter_id) == Some(site)
            && self
                .startup
                .1
                .get(&site.key)
                .is_some_and(|owner| owner.slot == target.token);
        if !attached && !target.is_new_control(self.startup.0.len(), self.startup.1.len()) {
            return false;
        }
        let same_strip = |key: NodeId| {
            self.strips
                .get(&key)
                .is_some_and(|owner| previous.strips.get(&key) == Some(owner))
        };
        previous.sites.get(&target.parameter_id) == Some(site)
            && same_strip(site.destination)
            && site
                .send
                .is_none_or(|(source, _, _, enabled)| enabled && same_strip(source))
    }

    fn matches_routed_graph(
        &self,
        mut expected: LiveMixerRoutingGraph,
        next: &LiveMixerRoutingGraph,
    ) -> bool {
        for (strip, candidate) in expected.strips.iter_mut().zip(&next.strips) {
            // Startup slots form a permanently reserved dense prefix.
            // Compiled levels have their own writer. New Subchannel levels
            // and every Send amount are part of the routed revision.
            if usize::from(strip.slot) < self.startup.0.len() {
                strip.level_db = candidate.level_db;
            }
        }
        expected == *next
    }
}

fn allocate(
    keys: &[NodeId],
    startup: &Bank,
    current: &Bank,
    range: std::ops::Range<u16>,
    last: &mut u64,
) -> Result<Bank, CompileError> {
    let used: HashSet<_> = startup
        .values()
        .chain(current.values())
        .map(|owner| owner.slot)
        .collect();
    if used.iter().any(|slot| !range.contains(slot)) {
        return Err(error(
            "Mixer capacity no longer covers its installed owners.",
        ));
    }
    let mut free = range.filter(|n| !used.contains(n));
    let mut next = Bank::new();
    for &key in keys {
        let owner = if let Some(owner) = current.get(&key) {
            *owner
        } else {
            let slot = startup
                .get(&key)
                .map(|owner| owner.slot)
                .or_else(|| free.next())
                .ok_or_else(|| error("Dynamic Mixer routing capacity is full."))?;
            *last = last
                .checked_add(1)
                .ok_or_else(|| error("Mixer incarnation limit reached."))?;
            Owner {
                slot,
                incarnation: *last,
            }
        };
        if next.insert(key, owner).is_some() {
            return Err(error("Duplicate Mixer routing identity."));
        }
    }
    Ok(next)
}

impl Confirmed {
    /// Rebuild just the mute/solo inputs of the native graph. Missing sources
    /// keep their last mute. An uninstalled sibling cannot take a slot,
    /// even if it has the same name or occupies the same authored ordinal.
    fn with_gates(&self, projection: &Projection, owners: &Bank) -> Result<Self, CompileError> {
        let mut next = self.clone();
        let graph = &mut next.graph;
        let ordinals: HashMap<_, _> = graph
            .strips
            .iter()
            .enumerate()
            .map(|(i, s)| (s.slot, i))
            .collect();
        // An orphaned source has no Solo button left. Restore Solo only
        // from the same authored owner below, leaving confirmed mutes and
        // the switches of temporarily absent Subchannels intact.
        for (strip, (_, solo)) in graph.strips.iter().zip(&mut next.switches) {
            if strip.role == 0 {
                *solo = false;
            }
        }
        for (key, &value) in projection.keys.strips.iter().zip(&projection.switches) {
            if let Some(owner) = owners.get(key) {
                next.switches[ordinals[&owner.slot]] = value;
            }
        }
        let mut channels = vec![Channel::default(); next.switches.len()];
        for (channel, &(muted, solo)) in channels.iter_mut().zip(&next.switches) {
            channel.muted = muted;
            channel.solo = solo;
        }
        let refs: Vec<_> = channels.iter().collect();
        let tokens: HashMap<_, _> = graph
            .sends
            .iter()
            .enumerate()
            .map(|(i, s)| (s.token, i))
            .collect();
        let mut enabled = Vec::new();
        let routes: Vec<_> = graph
            .strips
            .iter()
            .map(|strip| {
                let pre = usize::from(strip.slot) * 2;
                let sends = graph.chains[pre..pre + 2]
                    .iter()
                    .flatten()
                    .filter_map(|token| {
                        let index = tokens[token];
                        let send = &graph.sends[index];
                        if !send.enabled {
                            return None;
                        }
                        enabled.push(index);
                        Some(Some(ordinals[&send.destination]))
                    })
                    .collect();
                ChannelRoutes {
                    sends,
                    output: Some(if strip.role == 2 {
                        ordinals[&strip.slot]
                    } else {
                        ordinals[&strip.output]
                    }),
                }
            })
            .collect();
        let values = compute_for_channels(&refs, &routes).gates;
        // A rejected transfer must never be acknowledged via a gate-only
        // edit. Still allow a safety mute on the original signal path.
        let pending_insert = self.cold != projection.cold
            && !projection
                .cold
                .as_ref()
                .zip(self.cold.as_ref())
                .is_some_and(|(next, old)| next.can_hold_bypass(old));
        let pending_move = !self.matches_warm(projection) || pending_insert;
        next.apply_gates(routes, enabled, values, pending_move, projection.gates)
    }

    // Consume only the detached proposal. A failure, even at Master,
    // leaves the previously confirmed graph and switches intact.
    fn apply_gates(
        mut self,
        routes: Vec<ChannelRoutes>,
        enabled: Vec<usize>,
        values: Vec<u8>,
        pending_move: bool,
        policy: GatePolicy,
    ) -> Result<Self, CompileError> {
        let graph = &mut self.graph;
        if routes.len() != graph.strips.len() {
            return Err(gate_mismatch());
        }
        let mut enabled = enabled.into_iter();
        let mut values = values.into_iter();
        let mut tightened = false;
        let mut update = |gate: &mut f64| -> Result<(), CompileError> {
            let value = f64::from(values.next().ok_or_else(gate_mismatch)?);
            if (pending_move || policy == GatePolicy::NoOpenings) && value > *gate {
                return Err(error("A pending Mixer change prevents opening this gate."));
            }
            tightened |= value < *gate;
            *gate = value;
            Ok(())
        };
        for (strip, route) in graph.strips.iter_mut().zip(routes) {
            for _ in route.sends {
                let i = enabled
                    .next()
                    .ok_or_else(|| error("Missing confirmed Mixer Send."))?;
                update(&mut graph.sends[i].gate)?;
            }
            update(&mut strip.gate)?;
        }
        if values.next().is_some() || enabled.next().is_some() {
            return Err(gate_mismatch());
        }
        if pending_move && !tightened {
            return Err(error(
                "A pending Mixer delay change only permits closing existing gates.",
            ));
        }
        Ok(self)
    }
}

impl LiveMixerRoutingCandidate {
    /// Before resolution this candidate has no proposed topology. Never
    /// deduplicate it using its placeholder graph or send it as a rack edit.
    pub fn gates_only(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| p.gates != GatePolicy::Routes && !p.gates.control_only())
    }

    /// A failed level or routing barrier cannot be bypassed by an unmute.
    pub fn restrict_gate_openings(&mut self) {
        if let Some(p) = self.dynamic.as_mut()
            && p.gates == GatePolicy::Only
        {
            p.gates = GatePolicy::NoOpenings;
        }
    }

    pub fn is_dynamic(&self) -> bool {
        self.dynamic.is_some()
    }

    /// A resolved delivery copy cannot be submitted again. The host checks
    /// this before attributing a refusal to a new project edit.
    pub fn dynamic_routes_resolved(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|projection| projection.resolved)
    }

    /// Address ceiling for Pre/Post site pairs, including Master.
    pub const MAX_STRIPS: usize = MAX_SITES / 2;
    /// Address ceiling for Send tokens. A session may grant fewer of either.
    pub const MAX_SENDS: usize = SEND_OFFSET as usize;

    /// Resolve exactly once, on a delivery copy. Keep both the candidate and
    /// its predecessor intact on failure. Refusal discards the returned value.
    pub fn resolve_dynamic(
        &mut self,
        owners: &LiveMixerRoutingOwners,
        max_strips: usize,
        max_sends: usize,
    ) -> Result<LiveMixerRoutingOwners, CompileError> {
        let Some(projection) = &self.dynamic else {
            return Err(error("Expected a dynamic Mixer candidate."));
        };
        if projection.resolved
            || projection.gates.control_only()
            || projection
                .held_bypass
                .as_ref()
                .is_some_and(|base| Some(base) != owners.confirmed.cold.as_ref())
            || !self.matches_binding(&owners.binding)
            || self.revision < owners.revision
            || max_strips > Self::MAX_STRIPS
            || max_sends > Self::MAX_SENDS
        {
            return Err(error("Stale Mixer routing candidate or invalid capacity."));
        }
        if self.gates_only() {
            if owners
                .strips
                .values()
                .any(|o| usize::from(o.slot) >= max_strips)
                || owners
                    .sends
                    .values()
                    .any(|o| usize::from(o.slot - SEND_OFFSET) >= max_sends)
            {
                return Err(error(
                    "Mixer capacity no longer covers its installed gates.",
                ));
            }
            if let GatePolicy::CloseSend { base, index, key } = projection.gates {
                let next = self.resolve_send_closure(owners, base, index, key)?;
                self.dynamic.as_mut().unwrap().resolved = true;
                return Ok(next);
            }
            let confirmed = owners.confirmed.with_gates(projection, &owners.strips)?;
            self.graph = confirmed.graph.clone();
            self.mutes = confirmed.switches.iter().map(|&(mute, _)| mute).collect();
            self.dynamic.as_mut().unwrap().resolved = true;
            return Ok(LiveMixerRoutingOwners {
                revision: self.revision,
                confirmed: Arc::new(confirmed),
                ..owners.clone()
            });
        }
        if projection.cold.is_some() && self.retain_effect {
            return Err(error(
                "Cold Mixer routes require the complete processor image.",
            ));
        }
        let keys = &projection.keys;
        let mut last = owners.last_incarnation;
        let strips = allocate(
            &keys.strips,
            &owners.startup.0,
            &owners.strips,
            0..max_strips as u16,
            &mut last,
        )?;
        let sends = allocate(
            &keys.sends,
            &owners.startup.1,
            &owners.sends,
            SEND_OFFSET..SEND_OFFSET + max_sends as u16,
            &mut last,
        )?;
        let mut graph = self.graph.clone();
        let slot = |index: u16| strips[&keys.strips[usize::from(index)]].slot;
        graph.chains = vec![Vec::new(); MAX_SITES];
        for (index, strip) in graph.strips.iter_mut().enumerate() {
            let owner = strips[&keys.strips[index]];
            strip.slot = owner.slot;
            strip.incarnation = owner.incarnation;
            if strip.role != 2 {
                strip.output = slot(strip.output);
            }
            for tap in 0..2 {
                graph.chains[usize::from(owner.slot) * 2 + tap] = self.graph.chains
                    [index * 2 + tap]
                    .iter()
                    .map(|token| sends[&keys.sends[usize::from(*token - SEND_OFFSET)]].slot)
                    .collect();
            }
        }
        for (index, send) in graph.sends.iter_mut().enumerate() {
            let owner = sends[&keys.sends[index]];
            send.token = owner.slot;
            send.incarnation = owner.incarnation;
            send.destination = slot(send.destination);
        }
        if !graph.valid_dynamic_layout() {
            return Err(error("Invalid physical Mixer routing layout."));
        }
        let delay = owners.resolve_saved_delay(self, projection, &graph)?;
        let cold_sites = if let Some(image) = &projection.cold {
            image.resolve(&strips, owners, self.revision)?
        } else {
            Arc::default()
        };
        let controls = controls(&projection.bindings, &strips, &sends);
        let required: Arc<[DynamicMixerTarget]> = projection
            .bindings
            .iter()
            .zip(controls.iter())
            .filter(|(binding, _)| binding.automated)
            .map(|(_, target)| target.clone())
            .collect();
        // A removed startup Send can return on the same physical token
        // with a new incarnation. It must not inherit the earlier curve.
        if required.iter().any(|target| {
            owners.startup_sites.contains_key(&target.parameter_id)
                && target.incarnation != SLOT_EPOCH
        }) {
            return Err(error(
                "The saved Send requires its original playback owner.",
            ));
        }
        let sites = projection
            .bindings
            .iter()
            .map(|b| (b.parameter_id.clone(), b.site.clone()))
            .collect();
        let confirmed = Arc::new(Confirmed {
            manual_score: projection.manual_score,
            warm_enabled: projection.warm.is_some()
                && !self.retain_effect
                && matches!(self.effect.processors.as_slice(), [processor] if processor.enabled),
            cold: projection.cold.clone(),
            warm: projection.warm,
            delay,
            graph: graph.clone(),
            switches: projection.switches.clone(),
        });
        let retired =
            owners.check_removal(&strips, &confirmed, &sites, &projection.confirmed_levels)?;
        let subchannels = projection.subchannels.clone();
        self.graph = graph;
        self.dynamic.as_mut().unwrap().resolved = true;
        Ok(LiveMixerRoutingOwners {
            cold_sites,
            binding: owners.binding.clone(),
            startup: owners.startup.clone(),
            startup_sites: owners.startup_sites.clone(),
            controls,
            required,
            sites: Arc::new(sites),
            subchannels,
            retired,
            strips,
            sends,
            confirmed,
            revision: self.revision,
            last_incarnation: last,
        })
    }
}

impl LiveMixerRoutingGraph {
    /// Validate the physical graph independently of allocation. Remap sparse
    /// owners to authored ordinals so fixed and dynamic graphs share the same
    /// numeric, uniqueness, destination and disabled-edge feedback checks.
    pub fn valid_dynamic_layout(&self) -> bool {
        self.dense()
            .is_some_and(|graph| graph.valid_dense_layout(true))
    }

    fn dense(&self) -> Option<Self> {
        if self.chains.len() != MAX_SITES
            || self.strips.len() > MAX_SITES / 2
            || self.sends.len() > usize::from(SEND_OFFSET)
        {
            return None;
        }
        let mut ordinals = HashMap::new();
        for (i, strip) in self.strips.iter().enumerate() {
            if usize::from(strip.slot) >= MAX_SITES / 2
                || ordinals.insert(strip.slot, i as u16).is_some()
            {
                return None;
            }
        }
        let mut tokens = HashMap::new();
        for &send in &self.sends {
            if !(SEND_OFFSET..SEND_OFFSET * 2).contains(&send.token)
                || tokens.insert(send.token, send).is_some()
            {
                return None;
            }
        }
        let mut result = Self {
            ingress_epoch: self.ingress_epoch,
            strips: self.strips.clone(),
            sends: Vec::with_capacity(self.sends.len()),
            chains: vec![Vec::new(); MAX_SITES],
        };
        for strip in &mut result.strips {
            strip.slot = ordinals[&strip.slot];
            if strip.output != NO_OUTPUT {
                strip.output = *ordinals.get(&strip.output)?;
            }
        }
        for (site, chain) in self.chains.iter().enumerate() {
            if !chain.is_empty() && !ordinals.contains_key(&((site / 2) as u16)) {
                return None;
            }
        }
        for (index, strip) in self.strips.iter().enumerate() {
            for tap in 0..2 {
                for token in &self.chains[usize::from(strip.slot) * 2 + tap] {
                    let mut send = tokens.remove(token)?;
                    send.destination = *ordinals.get(&send.destination)?;
                    send.token = SEND_OFFSET + result.sends.len() as u16;
                    result.chains[index * 2 + tap].push(send.token);
                    result.sends.push(send);
                }
            }
        }
        if !tokens.is_empty() {
            return None;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gates;
