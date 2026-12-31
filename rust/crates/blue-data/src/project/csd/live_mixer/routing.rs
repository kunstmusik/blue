//! Fixed strip identities with a variable native Mixer execution order.
//! See the live routing contract and @blue/data's csd-live-routing.ts (MIT).
use super::{
    COMPLETE, CompileError, Layout, LiveMixerCandidate, MAX_SITES, ProjectDocument, emit_bank,
    emit_post, error, shared_manual_layout, smooth_master, uses_reserved_names,
    validate_sample_rate, validate_send_profile,
};
use crate::project::{
    EngineLiveState, EnginePlan, LiveControlError, MixerTap,
    editing::identity::NodeId,
    mixer::{
        Channel, Entry, LEVEL_INDEX, Mixer, MixerChannelSlot, Send as MixerSend, bus_alias,
        gates::{ChannelRoutes, compute_for_channels, destination, resolve_routes, target_name},
    },
    xml::number,
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    sync::{Arc, Mutex, MutexGuard},
};

// Position is the first pan parameter after the level.
const BALANCE_INDEX: usize = 1;

mod bootstrap;
pub use bootstrap::{AutomatedLauncherBinding, PreparedAutomatedLauncher};
mod dynamic;
mod shared;
pub use dynamic::{DynamicMixerKind, DynamicMixerTarget, LiveMixerRoutingOwners};
use shared::{SharedSources, shared_source_owners};
mod fallback;
use fallback::{ReturnState, RouteEdit, Shape};

const STEREO: u16 = 2;
const NO_OUTPUT: u16 = u16::MAX;
const SLOT_EPOCH: u64 = 1;
pub(super) const SEND_OFFSET: u16 = 1024;

/// Companion to the ordinary pass. Native Ready must authenticate this graph
/// and the host must keep the same compilation's host controls and score.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingStartup {
    pub csd_text: String,
    shared: bool,
    required_sends: Option<Vec<String>>,
    saved_level: Option<Arc<crate::project::EngineControl>>,
    startup_source: super::StartupSource,
    dynamic: Option<Arc<dynamic::Startup>>,
    pub graph: LiveMixerRoutingGraph,
    mutes: Vec<bool>,
    pub post_site: usize,
    strips: Arc<Strips>,
    send_owners: Arc<HashSet<String>>,
    /// Whether each Send was on at startup, by its identity.
    startup_sends: Arc<HashMap<String, bool>>,
    send_tokens: Arc<HashMap<String, u16>>,
    initial: LiveMixerCandidate,
    owner: Arc<Mutex<Option<Arc<Strips>>>>,
    gates: Option<crate::project::csd::GateHistory>,
    binding_generation: Arc<()>,
    binding: LiveMixerRoutingBinding,
}

/// The graph's fixed strips.
#[derive(Debug)]
pub(in crate::project) struct Strips {
    output_channels: u32,
    document: String,
    /// The last projected strips, possibly not yet acknowledged. Their names
    /// stay as compiled, and every route names a compiled strip, so no rename
    /// can leave a stale name behind.
    shape: Mutex<Shape>,
    /// The last Master Post chain that the insert rack could take.
    rack: Mutex<LiveMixerCandidate>,
    // Projection can precede admission or never reach the engine. Only the
    // startup definitions are known here. Delivery checks later owners.
    startup_rack: LiveMixerCandidate,
    private_gain: Option<super::private_gain::Owner>,
    private_gain_ports_clear: bool,
    delay_layout: Option<(u32, u32)>,
    numeric_source: Option<super::delay::NumericSource>,
    // An assignment can be replaced under its old number. Keep the key
    // alongside the number without copying any instrument source.
    assignments: Vec<(NodeId, String, bool)>,
    // Numeric writer per compiled source slot, independent of strip labels.
    shared_sources: Option<SharedSources>,
    strip_keys: Vec<NodeId>,
    send_keys: Vec<NodeId>,
}

/// What a Send without a place in the graph says, by identity.
fn waits(mixer: &Mixer, key: &NodeId, tap: MixerTap, send: &MixerSend) -> String {
    let target = destination(mixer, &send.target);
    let (level, enabled) = (send.level, send.enabled);
    format!("send:{key:?}:{tap:?}:{target}:{level}:{enabled}")
}

/// Every strip's output and Send targets, in strip order.
fn routes(mixer: &mut Mixer) -> impl Iterator<Item = &mut String> {
    (mixer.sources.iter_mut())
        .chain(&mut mixer.subs)
        .chain([&mut mixer.master])
        .flat_map(|channel| {
            let sends = channel.chains.iter_mut().flatten();
            let targets = sends.filter_map(|entry| match entry {
                Entry::Send(send) => Some(&mut send.target),
                Entry::Effect(_) => None,
            });
            std::iter::once(&mut channel.output).chain(targets)
        })
}

impl CompileError {
    const LIVE_STATE: &'static str = "playback/live-mixer-state";

    pub fn is_live_state_unavailable(&self) -> bool {
        self.path == Self::LIVE_STATE
    }

    fn unavailable() -> Self {
        Self::new(
            Self::LIVE_STATE,
            LiveControlError::StateUnavailable.to_string(),
        )
    }
}

/// Hold the revision fence until all fallible projection work has finished.
pub(in crate::project) struct Staged<'a> {
    shape: MutexGuard<'a, Shape>,
    rack: MutexGuard<'a, LiveMixerCandidate>,
    revision: u32,
    next: Mixer,
    chain: Option<LiveMixerCandidate>,
    graph: LiveMixerRoutingGraph,
    waiting: Vec<String>,
    projected: ProjectedRoutes,
    return_state: ReturnState,
}

#[derive(Default)]
struct ProjectedRoutes {
    pinned_taps: Vec<usize>,
    previewable: HashSet<String>,
    deferred_destinations: HashSet<NodeId>,
    deferred_outputs: Vec<usize>,
    absent: Vec<usize>,
    missing_routes: Vec<String>,
}

impl Staged<'_> {
    pub(in crate::project) fn publish(mut self) -> LiveMixerRoutingGraph {
        if self.revision >= self.shape.0 {
            *self.shape = (self.revision, self.next, self.return_state);
            if let Some(chain) = self.chain {
                *self.rack = chain;
            }
        }
        self.graph
    }
}

impl Strips {
    fn assignment_layout_changed(&self, doc: &ProjectDocument) -> bool {
        self.document == doc.document_id()
            && doc.project().is_some_and(|project| {
                let current = project
                    .assignment
                    .iter()
                    .zip(doc.identities.assignments())
                    .map(|(voice, &key)| (key, voice.id.as_str(), voice.enabled));
                current.ne(self
                    .assignments
                    .iter()
                    .map(|(key, id, enabled)| (*key, id.as_str(), *enabled)))
            })
    }

    /// The authored Mixer in the graph's fixed strips, and what of it they
    /// can't express.
    ///
    /// Channels, effects and Sends added since startup have no place and wait.
    /// Keep missing owners pinned to their receipts. Only an independently
    /// qualified removal proposal may redirect their inputs to Master.
    /// The projection itself is never evidence of a successful transfer.
    fn mixer(
        &self,
        doc: &ProjectDocument,
        mixer: &Mixer,
        previous: &Shape,
    ) -> (Mixer, Vec<String>, ProjectedRoutes) {
        let slot_of: HashMap<_, _> = mixer
            .channels()
            .map(|(slot, _)| (doc.identities.mixer_channel_key(slot), slot))
            .collect();
        let channels: HashMap<_, _> = mixer.channels().collect();
        let mut next = previous.1.clone();
        let sources = next.sources.len();
        // Each present bus of the graph by its current name.
        let compiled: HashMap<_, _> = (self.strip_keys[sources..].iter())
            .zip(next.subs.iter().chain([&next.master]))
            .filter_map(|(key, strip)| {
                let current = channels.get(slot_of.get(key)?)?;
                Some((current.name.clone(), strip.name.clone()))
            })
            .collect();
        let gone: HashSet<_> = (self.strip_keys[sources..].iter())
            .zip(&next.subs)
            .filter(|(key, _)| !slot_of.contains_key(key))
            .map(|(_, strip)| strip.name.clone())
            .collect();
        // The compiled bus for a route that was last heard on `last`.
        let translate = |target: &str, last: &str| {
            // Even a speculative change to Master can have been refused.
            let removal = (gone.contains(last) || (!gone.is_empty() && previous.2.supported()))
                && destination(mixer, target) == mixer.master.ids[0];
            compiled
                .get(target_name(target))
                .filter(|_| !removal)
                .cloned()
        };
        let mut send_keys = self.send_keys.as_slice();
        let mut projected = ProjectedRoutes::default();
        let mut waiting = vec![];
        let strips = (next.sources.iter_mut())
            .chain(&mut next.subs)
            .chain([&mut next.master]);
        for (index, (key, strip)) in self.strip_keys.iter().zip(strips).enumerate() {
            let mut sends = [MixerTap::Pre, MixerTap::Post].map(|tap| {
                let count = strip.chains[tap.slot()]
                    .iter()
                    .filter(|e| matches!(e, Entry::Send(_)))
                    .count();
                let (keys, rest) = send_keys.split_at(count);
                send_keys = rest;
                keys
            });
            let movable = index < sources && sends[0].len() + sends[1].len() == 1;
            let Some(&slot) = slot_of.get(key) else {
                if movable {
                    projected.pinned_taps.push(index);
                }
                projected.absent.push(index);
                if index + 1 < self.strip_keys.len() {
                    projected.deferred_outputs.push(index);
                }
                // No button is left to release its Solo.
                strip.solo = false;
                continue;
            };
            // Both tap positions of a single source Send use the same native
            // token. Never transfer that token to a replacement or another strip.
            if movable {
                let (owner, other) = if sends[0].is_empty() {
                    (sends[1][0], MixerTap::Pre)
                } else {
                    (sends[0][0], MixerTap::Post)
                };
                if doc
                    .identities
                    .mixer_entry_keys(slot, other)
                    .contains(&owner)
                {
                    strip.chains.swap(0, 1);
                    sends.swap(0, 1);
                }
            }
            // All remaining sites are fixed for this pass.
            for (tap, chain) in [MixerTap::Pre, MixerTap::Post]
                .into_iter()
                .zip(&channels[&slot].chains)
            {
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                for (key, entry) in keys.iter().zip(chain) {
                    if let Entry::Send(send) = entry
                        && !sends[tap.slot()].contains(key)
                    {
                        waiting.push(waits(mixer, key, tap, send));
                    }
                }
            }
            let mut channel = channels[&slot].clone();
            let now = std::mem::replace(&mut channel.chains, std::mem::take(&mut strip.chains));
            for (tap, sends) in [MixerTap::Pre, MixerTap::Post].into_iter().zip(sends) {
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                let entries = channel.chains[tap.slot()].iter_mut();
                let strip_sends = entries.filter_map(|entry| match entry {
                    Entry::Send(send) => Some(send),
                    _ => None,
                });
                for (send, sent) in strip_sends.zip(sends) {
                    let found = keys.iter().position(|key| key == sent);
                    // Pin missing owners as well as owners with new siblings.
                    // Removal can preserve a refused speculative graph exactly.
                    // Releasing the pin on Undo retries the authored tap.
                    if movable && (found.is_none() || now[0].len() + now[1].len() != 1) {
                        projected.pinned_taps.push(index);
                    }
                    if let Some(Entry::Send(now)) = found.map(|at| &now[tap.slot()][at]) {
                        projected.previewable.insert(doc.mixer_entry_id(*sent));
                        let kept = std::mem::replace(send, now.clone());
                        send.target = translate(&now.target, &kept.target).unwrap_or_else(|| {
                            projected.deferred_destinations.insert(*sent);
                            let target = destination(mixer, &now.target);
                            if previous.2.supported()
                                && !gone.is_empty()
                                && target == mixer.master.ids[0]
                            {
                                if gone.contains(&kept.target) {
                                    projected
                                        .missing_routes
                                        .push(format!("route:{sent:?}:{target}"));
                                }
                            } else {
                                waiting.push(format!("route:{sent:?}:{target}"));
                            }
                            kept.target
                        });
                    }
                }
            }
            if slot != MixerChannelSlot::Master {
                channel.output = translate(&channel.output, &strip.output).unwrap_or_else(|| {
                    projected.deferred_outputs.push(index);
                    let target = destination(mixer, &channel.output);
                    if previous.2.supported() && !gone.is_empty() && target == mixer.master.ids[0] {
                        if gone.contains(&strip.output) {
                            projected
                                .missing_routes
                                .push(format!("route:{key:?}:{target}"));
                        }
                    } else {
                        waiting.push(format!("route:{key:?}:{target}"));
                    }
                    strip.output.clone()
                });
            }
            channel.name.clone_from(&strip.name);
            channel.association.clone_from(&strip.association);
            *strip = channel;
        }
        // A startup Send that moved to a channel without a strip sounds where
        // it was.
        for (slot, channel) in mixer.channels() {
            if self
                .strip_keys
                .contains(&doc.identities.mixer_channel_key(slot))
            {
                continue;
            }
            for (tap, chain) in [MixerTap::Pre, MixerTap::Post]
                .into_iter()
                .zip(&channel.chains)
            {
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                for (key, entry) in keys.iter().zip(chain) {
                    if let Entry::Send(send) = entry
                        && self.send_keys.contains(key)
                    {
                        waiting.push(waits(mixer, key, tap, send));
                    }
                }
            }
        }
        (next, waiting, projected)
    }

    pub(in crate::project) fn stage(
        &self,
        doc: &ProjectDocument,
    ) -> Result<Staged<'_>, LiveControlError> {
        let project = doc
            .compilable()
            .map_err(|_| LiveControlError::StaleDocument)?;
        if doc.document != self.document {
            return Err(LiveControlError::StaleDocument);
        }
        // Fixed stereo can retain a previous rack when the next edit is
        // unsupported. The four-channel pass instead requires a fully
        // qualified rack, including when only controls are requested.
        if self.output_channels != 2
            && (project.properties.channels.trim().parse() != Ok(self.output_channels)
                || super::four_channel_sites(&project.mixer, self.output_channels).is_none()
                || self.assignment_layout_changed(doc)
                || project
                    .mixer
                    .channels()
                    .map(|(slot, _)| doc.identities.mixer_channel_key(slot))
                    .ne(self.strip_keys.iter().copied()))
        {
            return Err(LiveControlError::BindingChanged);
        }
        let shape = self
            .shape
            .lock()
            .map_err(|_| LiveControlError::StateUnavailable)?;
        let rack = self
            .rack
            .lock()
            .map_err(|_| LiveControlError::StateUnavailable)?;
        let (mut next, mut waiting, mut projected) = self.mixer(doc, &project.mixer, &shape);
        let graph = authored_graph(&next, false)
            .or_else(|_| {
                let wanted: Vec<_> = routes(&mut next).map(|route| route.clone()).collect();
                waiting.push(format!("routes:{wanted:?}"));
                projected.deferred_outputs = (0..next.sources.len() + next.subs.len()).collect();
                projected
                    .deferred_destinations
                    .extend(self.send_keys.iter().copied());
                let mut last = shape.1.clone();
                for (route, last) in routes(&mut next).zip(routes(&mut last)) {
                    route.clone_from(last);
                }
                authored_graph(&next, false)
            })
            .map_err(|_| LiveControlError::BindingChanged)?;
        let chain = if self.output_channels == 4 {
            doc.post_chain_for_width(project, self.output_channels)
        } else {
            doc.qualified_post_chain(project, self.private_gain.as_ref())
        }
        .ok()
        .filter(|_| rack.check_post_placement(doc).is_ok())
        .filter(|candidate| {
            candidate.matches_processor_layout(self.output_channels, self.delay_layout)
        })
        .filter(|candidate| candidate.preserves_stateful_owners(&self.startup_rack))
        .filter(|candidate| candidate.retains_writers(&rack));
        if self.output_channels != 2 && chain.is_none() {
            return Err(LiveControlError::BindingChanged);
        }
        let return_state =
            self.return_state(doc, &project.mixer, &shape, &graph, &projected, &next);
        if !return_state.parked() {
            waiting.append(&mut projected.missing_routes);
        }
        Ok(Staged {
            return_state,
            shape,
            rack,
            revision: doc.revision,
            next,
            chain,
            graph,
            waiting,
            projected,
        })
    }
}

#[derive(Clone, Copy)]
enum ControlPolicy<'a> {
    Strict,
    Installed(Option<&'a LiveMixerRoutingOwners>),
    InsertedGain,
    RetainAutomation,
    RetainSharedAutomation,
}

fn meter_width_matches(plan: &EnginePlan, width: u32) -> bool {
    plan.playback
        .meter_binding_map
        .as_ref()
        .is_none_or(|meters| meters.nchnls == width)
}

impl LiveMixerRoutingStartup {
    /// Width of each strip in the authenticated playback compilation.
    pub fn output_channels(&self) -> u32 {
        self.strips.output_channels
    }

    /// A continuing Score still dispatches even its later notes using the
    /// assignment table compiled at startup. For a shared source, keep
    /// checking ownership independently of its linked display name.
    pub fn assignment_layout_changed(&self, doc: &ProjectDocument) -> bool {
        self.strips.assignment_layout_changed(doc) || self.shared_owners_changed(doc)
    }

    fn shared_owners_changed(&self, doc: &ProjectDocument) -> bool {
        self.shared
            && doc.project().is_some_and(|project| {
                shared_source_owners(project).and_then(|layout| layout.bind(doc))
                    != self.strips.shared_sources
            })
    }

    // Installed controls and independent gates can outlive a rejected route.
    // A sibling assignment toggle leaves the Track number reserved. Check the
    // binding and generation here without requiring the entire dispatch table.
    fn stale_track(&self, doc: &ProjectDocument) -> bool {
        self.strips
            .shared_sources
            .as_ref()
            .is_some_and(SharedSources::has_tracks)
            && self.shared_owners_changed(doc)
    }

    /// Sample rate and control block size for private delay admission.
    pub fn cold_delay_layout(&self) -> Option<(u32, u32)> {
        // The host checks the clock of every closed processor. Only
        // delay_layout itself grants the general delay profile.
        self.strips.delay_layout.or_else(|| {
            self.strips
                .numeric_source
                .as_ref()
                .map(|source| source.clock)
        })
    }

    /// The authored mute is independent of a closed gate caused by Solo.
    /// Keep it with the accepted graph without changing the native wire.
    pub fn strip_mutes(&self) -> &[bool] {
        &self.mutes
    }

    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        !self.shared && self.matches_pass(plan, false)
    }

    /// A shared companion belongs to this exact parked graph and writer.
    pub fn matches_shared_plan(
        &self,
        score: &crate::project::PreparedClipScore,
        plan: &EnginePlan,
    ) -> bool {
        self.shared
            && self.requires_send_automation() == plan.requires_send_automation()
            && self.matches_pass(plan, false)
            && score.matches_launcher(plan)
    }

    fn matches_pass(&self, plan: &EnginePlan, controls: bool) -> bool {
        if !meter_width_matches(plan, self.output_channels()) {
            return false;
        }
        Arc::ptr_eq(&self.binding_generation, &plan.binding_generation)
            && super::valid_sources(plan, &self.csd_text, self.startup_source, controls)
            && self
                .dynamic
                .as_ref()
                .is_none_or(|profile| profile.matches(self))
    }

    /// Only this companion can propose uncompiled Subchannels and Sends.
    pub fn is_dynamic(&self) -> bool {
        self.dynamic.is_some()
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
        self.controls(plan, doc, ControlPolicy::Strict)
            .map(|(state, _)| state)
    }

    /// Retain previously installed control owners after a rejected Master Post
    /// change. This does not authorize publishing an unqualified processor.
    pub fn installed_controls(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.controls(plan, doc, ControlPolicy::Installed(None))
            .map(|(state, _)| state)
    }

    /// Retain the authored amount of a released private writer only at
    /// its confirmed placement on this pass. The host must still
    /// confirm the exact receipt and value before preview or delivery.
    pub fn installed_gain_controls(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
        owners: &LiveMixerRoutingOwners,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.controls(plan, doc, ControlPolicy::Installed(Some(owners)))
            .map(|(state, _)| state)
    }

    /// Project controls alongside the exact inserted-gain route. The caller
    /// must still prove paste intent and await the matching worker receipt.
    pub fn state_with_inserted_gain(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.controls(plan, doc, ControlPolicy::InsertedGain)
            .map(|(state, _)| state)
    }

    /// Only use with route publication that verifies all required automation
    /// against the preceding receipt before installing the graph.
    pub fn state_with_automation(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.controls(plan, doc, ControlPolicy::RetainAutomation)
            .map(|(state, _)| state)
    }

    /// Use the bound launcher's project beats. The route owner must still
    /// verify each installed curve and site against the preceding receipt.
    pub fn shared_state_with_automation(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        self.controls(plan, doc, ControlPolicy::RetainSharedAutomation)
            .map(|(state, _)| state)
    }

    fn controls(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
        policy: ControlPolicy<'_>,
    ) -> Result<(EngineLiveState, Option<LiveMixerRoutingCandidate>), LiveControlError> {
        let strict = matches!(policy, ControlPolicy::Strict | ControlPolicy::InsertedGain);
        let retain = match policy {
            ControlPolicy::Strict | ControlPolicy::Installed(_) => false,
            ControlPolicy::InsertedGain => {
                if self.dynamic.is_none() || self.shared || !plan.is_score_writer() {
                    return Err(LiveControlError::Unsupported);
                }
                false
            }
            ControlPolicy::RetainAutomation | ControlPolicy::RetainSharedAutomation => {
                let shared = matches!(policy, ControlPolicy::RetainSharedAutomation);
                if self.dynamic.is_none()
                    || self.shared != shared
                    || plan.is_score_writer() == shared
                    || plan.shared_mixer.is_some() != shared
                {
                    return Err(LiveControlError::Unsupported);
                }
                true
            }
        };
        if !self.matches_pass(plan, true)
            || doc.load_failed
            || doc.document != self.strips.document
            || doc.revision < plan.revision
            || self.stale_track(doc)
        {
            return Err(LiveControlError::StaleDocument);
        }
        let project = doc
            .compilable()
            .map_err(|_| LiveControlError::StaleDocument)?;
        let _owner = self
            .owner
            .lock()
            .map_err(|_| LiveControlError::StateUnavailable)?;
        if let Some(profile) = &self.dynamic {
            // This pass owns a separate receipt-driven allocation. Staging
            // the fixed projection here could park freshly created edges or
            // reject every control on a project without initial Subchannels.
            let candidate = match policy {
                ControlPolicy::InsertedGain => {
                    doc.live_mixer_routing_with_inserted_gain(self, plan)
                }
                ControlPolicy::Installed(Some(owners))
                    if owners.inserted_gain_automation().is_some() =>
                {
                    // A released knob can also project as an ordinary manual
                    // insert. That projection cannot authenticate an existing
                    // private writer. Keep removal and non-gain edits separate.
                    match profile.candidate(self, doc, project) {
                        Ok(route) if route.cold_manual_processors().is_empty() => Ok(route),
                        _ => doc
                            .live_mixer_inserted_gain_amount(self, plan)
                            .and_then(|amount| {
                                if owners.matches_released_gain(&amount) {
                                    Ok(amount)
                                } else {
                                    Err(error("The released gain no longer matches its writer."))
                                }
                            }),
                    }
                }
                _ => profile.candidate(self, doc, project),
            };
            if strict && candidate.is_err() {
                return Err(LiveControlError::BindingChanged);
            }
            let mut state = plan.validate_controls(doc, Some(&self.startup_sends), true)?;
            if profile.panning {
                plan.bind_ordinary_panners(&mut state);
            }
            // validate_controls checked the private launcher catalog. Bind only
            // the shared routing companion to its project-beat clock.
            if self.shared && plan.shared_mixer.is_some() {
                state.bind_shared_route_clock(
                    self.binding.0.clone(),
                    self.strips.strip_keys.len(),
                    self.send_tokens.clone(),
                    self.saved_level.clone(),
                );
            }
            let publishable = candidate.is_ok() || retain;
            let candidate = match candidate {
                Ok(c) => Some(c),
                Err(_) if self.shared || plan.shared_mixer.is_none() => {
                    profile.automated_candidate(self, doc, project, &state)
                }
                Err(_) => None,
            };
            let Some(candidate) = candidate.filter(|candidate| {
                !self.shared || profile.bind_shared_sends(self, candidate, &mut state)
            }) else {
                if retain {
                    return Err(LiveControlError::BindingChanged);
                }
                // Unsupported topology cannot take ownership, but a rejected
                // candidate must not stop the installed control writers.
                return Ok((
                    state.with_native_routes(self.send_owners.clone(), HashSet::new()),
                    None,
                ));
            };
            let mixer = &project.mixer;
            let sends = fixed_send_keys(doc, mixer)
                .map(|key| doc.mixer_entry_id(key))
                .collect();
            let mut pans = HashMap::new();
            let levels = mixer
                .subs
                .iter()
                .enumerate()
                .filter_map(|(index, channel)| {
                    let key = doc
                        .identities
                        .mixer_channel_key(MixerChannelSlot::Submix(index));
                    (!self.strips.strip_keys.contains(&key)).then(|| {
                        let id = doc.mixer_channel_id(key);
                        if profile.panning {
                            let [_, position, width, left, right] = &channel.ids;
                            pans.insert(
                                id.clone(),
                                [position, width, left, right].map(String::clone),
                            );
                        }
                        (id, channel.ids[LEVEL_INDEX].clone())
                    })
                })
                .collect();
            let ordinary = plan
                .shared_mixer
                .is_none()
                .then_some((self.strips.strip_keys.len(), self.send_owners.len()));
            return Ok((
                state.with_dynamic_routes(sends, levels, pans, &candidate, publishable, ordinary),
                Some(candidate),
            ));
        }
        let mut staged = self.strips.stage(doc)?;
        if strict {
            authored_graph(&project.mixer, true).map_err(|_| LiveControlError::BindingChanged)?;
            if staged.chain.is_none() {
                return Err(LiveControlError::BindingChanged);
            }
        }
        let waiting_rack = staged.chain.is_none().then(|| {
            // A subsequent unsupported body also waits for Play, even if
            // the call sites have not changed. Keep large drafts, display
            // names and comments out of the diagnostic identity.
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut rack = DefaultHasher::new();
            for entry in &project.mixer.master.chains[MixerTap::Post.slot()] {
                if let Entry::Effect(fx) = entry {
                    (fx.enabled, &fx.code, fx.opcodes.len()).hash(&mut rack);
                    for op in fx.opcodes.definitions() {
                        op.code.hash(&mut rack);
                    }
                }
            }
            rack.finish()
        });
        let state = plan
            .validate_controls(doc, Some(&self.startup_sends), true)?
            .with_waiting(std::mem::take(&mut staged.waiting), waiting_rack)
            .with_native_routes(
                self.send_owners.clone(),
                std::mem::take(&mut staged.projected.previewable),
            );
        staged.publish();
        Ok((state, None))
    }

    pub fn owns_send(&self, owner: &str) -> bool {
        self.send_owners.contains(owner)
    }

    /// The routed `MIXER_ROUTING_CONTROL` token for a Send owned by
    /// this startup graph.
    pub fn send_token(&self, owner: &str) -> Option<u16> {
        self.send_tokens.get(owner).copied()
    }

    fn qualified(&self, doc: &ProjectDocument) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let project = doc.compilable()?;
        if let Some(profile) = &self.dynamic {
            return profile.candidate(self, doc, project);
        }
        let _owner = self.owner.lock().map_err(|_| CompileError::unavailable())?;
        let mut staged = self.strips.stage(doc).map_err(|reason| match reason {
            LiveControlError::StateUnavailable => CompileError::unavailable(),
            LiveControlError::StaleDocument => error("The Mixer belongs to another project."),
            // Recover a precise definition error on the exceptional path.
            // A valid rack can still lose its original clock or strip binding.
            _ if self.output_channels() == 4 => doc.post_chain_for_width(project, 4)
                .err()
                .unwrap_or_else(|| error("The running four-channel Mixer layout or processor bindings changed. Undo the change or replay the project.")),
            _ => error("The Mixer no longer matches the compiled graph."),
        })?;
        let _gates = self
            .gates
            .as_ref()
            .map(|history| history.lock())
            .transpose()
            .map_err(|_| CompileError::unavailable())?;
        let retain_effect = staged.chain.is_none();
        let effect = staged.chain.as_ref().unwrap_or(&staged.rack).clone();
        // Projection also runs for comparison and can outpace the engine.
        // Only an owner still at a supported tap on its strip can supply a new
        // value. Keep enough information to recompute solo paths on delivery.
        let retained = (staged.return_state.route_edit().is_some()
            || staged.projected.previewable.len() < self.send_tokens.len()
            || !staged.projected.deferred_destinations.is_empty()
            || !staged.projected.pinned_taps.is_empty()
            || !staged.projected.deferred_outputs.is_empty())
        .then(|| {
            let owners = self
                .strips
                .send_keys
                .iter()
                .map(|key| {
                    if !staged
                        .projected
                        .previewable
                        .contains(&doc.mixer_entry_id(*key))
                    {
                        RetainSend::Entire
                    } else if staged.projected.deferred_destinations.contains(key) {
                        RetainSend::Destination
                    } else {
                        RetainSend::Nothing
                    }
                })
                .collect();
            Box::new(RetainedRoutes {
                guarded: staged.return_state.route_edit(),
                mixer: staged.next.clone(),
                owners,
                outputs: std::mem::take(&mut staged.projected.deferred_outputs),
                absent: std::mem::take(&mut staged.projected.absent),
                resolved: None,
            })
        });
        let fallback = staged.return_state.removing().then(|| staged.graph.clone());
        if fallback.is_some() {
            fallback::redirect_to_master(&mut staged.graph);
        }
        Ok(LiveMixerRoutingCandidate {
            dynamic: None,
            fallback,
            parked: staged.return_state.parked(),
            pinned_taps: staged.projected.pinned_taps.clone(),
            outside_post: doc.effects_outside_post(project),
            retained,
            mutes: staged.next.channels().map(|(_, ch)| ch.muted).collect(),
            graph: staged.publish(),
            effect,
            retain_effect,
            revision: doc.revision,
            binding_generation: self.binding_generation.clone(),
            binding: self.binding.clone(),
        })
    }
}

/// Identity of one prepared routing startup. Its clones share that
/// startup even when another startup was built from the same compilation.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingBinding(Arc<()>);

impl PartialEq for LiveMixerRoutingBinding {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// One joint authored routing and Master Post revision derived from a
/// specific qualified engine compilation.
#[derive(Clone, Debug)]
pub struct LiveMixerRoutingCandidate {
    dynamic: Option<Box<dynamic::Projection>>,
    fallback: Option<LiveMixerRoutingGraph>,
    parked: bool,
    pinned_taps: Vec<usize>,
    outside_post: Box<[String]>,
    retained: Option<Box<RetainedRoutes>>,
    mutes: Vec<bool>,
    graph: LiveMixerRoutingGraph,
    effect: LiveMixerCandidate,
    retain_effect: bool,
    revision: u32,
    binding_generation: Arc<()>,
    binding: LiveMixerRoutingBinding,
}

#[derive(Clone, Debug)]
struct RetainedRoutes {
    guarded: Option<RouteEdit>,
    mixer: Mixer,
    owners: Vec<RetainSend>,
    outputs: Vec<usize>,
    absent: Vec<usize>,
    resolved: Option<bool>,
}

#[derive(Clone, Copy, Debug)]
enum RetainSend {
    Nothing,
    Destination,
    Entire,
}

impl LiveMixerRoutingCandidate {
    /// A one-revision request to park a stateless Subchannel. Compare this
    /// intent too, even when the projected routes themselves are equal.
    pub fn master_fallback(&self) -> bool {
        self.fallback.is_some()
    }

    /// A projected graph can equal a restored graph and still follow
    /// different audible routes until the Subchannel is restored explicitly.
    pub fn parked_return(&self) -> bool {
        self.parked
    }

    /// Recomputing from a later project can lose the distinction between
    /// preserving an existing path and deliberately changing one.
    pub fn preserve_return_projection(&self) -> bool {
        self.master_fallback() || self.retained.as_ref().is_some_and(|r| r.guarded.is_some())
    }

    /// This edit changes a protected gate or tap. Keep its ordering barrier.
    pub fn protected_route_edit(&self) -> bool {
        self.retained
            .as_ref()
            .and_then(|r| r.guarded)
            .is_some_and(|edit| edit != RouteEdit::Hold)
    }

    /// Source slots whose compiled Send must remain at its acknowledged tap.
    pub fn pinned_send_taps(&self) -> &[usize] {
        &self.pinned_taps
    }

    /// Only confirmed owners can prevent a new definition from entering.
    /// Keep unrelated routes and gates eligible. Return true if a definition
    /// is waiting so the desktop can distinguish that from a successful edit.
    pub fn retain_unavailable_effects<'a>(
        &mut self,
        confirmed: impl Iterator<Item = &'a super::LiveMixerProcessor> + Clone,
    ) -> bool {
        self.retain_effect |= confirmed
            .clone()
            .any(|owner| self.outside_post.iter().any(|away| away == &owner.key));
        let changed = !self.retain_effect && !self.effect.preserves_confirmed_owners(confirmed);
        self.retain_effect |= changed;
        changed
    }

    /// The authored mute is independent of a closed gate caused by Solo.
    /// Keep it with the accepted graph without changing the native wire.
    pub fn strip_mutes(&self) -> &[bool] {
        &self.mutes
    }

    pub fn graph(&self) -> &LiveMixerRoutingGraph {
        &self.graph
    }

    /// Resolve absent strips, Sends and deferred destinations after preceding
    /// receipts. Use the committed graph, never a transient preview. Changing
    /// destinations can change solo reachability, so rebuild the gate values.
    /// The host independently repeats this step against its own pass.
    pub fn resolve_retained_routes(
        &mut self,
        confirmed: &LiveMixerRoutingGraph,
        mutes: &[bool],
    ) -> Result<(), CompileError> {
        self.resolve_confirmed_routes(confirmed, mutes, false)
    }

    /// Whether the Subchannel is parked on this pass after a successful
    /// receipt. Projected destinations alone cannot prove a transfer.
    pub fn transferred_after_receipt(&self, previously: bool) -> bool {
        self.master_fallback() || (previously && self.parked)
    }

    /// The pass owner remembers the last accepted transfer independently
    /// of the project. A refusal or stale result never advances this bit.
    pub fn resolve_confirmed_routes(
        &mut self,
        confirmed: &LiveMixerRoutingGraph,
        mutes: &[bool],
        transferred: bool,
    ) -> Result<(), CompileError> {
        if self.is_dynamic() {
            return Err(error("Dynamic routing requires confirmed Mixer ownership."));
        }
        if let Some(base) = &self.fallback {
            // Each delivery owner checks independently, including after
            // a status refresh. Neither graph may be a preview.
            return fallback::check_base(base, confirmed, mutes);
        }
        let Some(retained) = self.retained.as_deref_mut() else {
            return Ok(());
        };
        let RetainedRoutes {
            guarded,
            mixer,
            owners,
            outputs,
            absent,
            resolved,
        } = retained;
        if mutes.len() != confirmed.strips.len()
            || !self.graph.compatible_send_sites(confirmed)
            || confirmed.sends.len() != owners.len()
            || confirmed.strips.len() != self.graph.strips.len()
            || !confirmed.valid_fixed_layout()
        {
            return Err(error(
                "The confirmed Mixer route does not match the compiled Sends.",
            ));
        }
        let names: Vec<_> = mixer
            .channels()
            .map(|(_, channel)| channel.name.clone())
            .collect();
        // A projected output or mute may have been refused just before
        // its strip disappeared. Restore the last receipt, not the last
        // projection. A vanished Solo still releases its other routes.
        for &index in outputs.iter() {
            let strip = &confirmed.strips[index];
            let channel = if index < mixer.sources.len() {
                &mut mixer.sources[index]
            } else {
                &mut mixer.subs[index - mixer.sources.len()]
            };
            channel.output.clone_from(&names[usize::from(strip.output)]);
            if absent.contains(&index) {
                channel.muted = mutes[index];
            }
        }
        // Removal or a new sibling can follow a superseded or refused tap move.
        // Recover its confirmed site before projecting the retained gates.
        for (slot, channel) in mixer.sources.iter_mut().enumerate() {
            if let Some(token) = confirmed.movable_send(slot)
                && (self.pinned_taps.contains(&slot)
                    || matches!(owners[usize::from(token - SEND_OFFSET)], RetainSend::Entire))
                && channel.chains[0].is_empty() != confirmed.chains[slot * 2].is_empty()
            {
                channel.chains.swap(0, 1);
            }
        }
        let slots = mixer
            .sources
            .iter_mut()
            .chain(&mut mixer.subs)
            .flat_map(|channel| channel.chains.iter_mut().flatten());
        for ((entry, send), &retain) in slots.zip(&confirmed.sends).zip(owners.iter()) {
            let Entry::Send(entry) = entry else {
                return Err(error("The compiled Send site changed."));
            };
            match retain {
                RetainSend::Nothing => continue,
                // The original tap still owns its amount and bypass even if
                // its desired Subchannel was created after Play.
                RetainSend::Destination => {}
                RetainSend::Entire => {
                    entry.level = send.amount;
                    entry.enabled = send.enabled;
                }
            }
            entry
                .target
                .clone_from(&names[usize::from(send.destination)]);
        }
        if let Some(edit) = *guarded {
            edit.retain_confirmed(mixer, confirmed, mutes, &names, transferred);
        }
        let graph = authored_graph(mixer, false)?;
        if let Some(edit) = *guarded {
            edit.check_openings(mixer, &graph, confirmed, mutes, &names)?;
        }
        // A native status refresh must not silently change what the caller
        // already checked against its declined-control gate barrier.
        if let Some(first_transfer) = *resolved
            && (first_transfer != transferred
                || graph != self.graph
                || mixer
                    .channels()
                    .map(|(_, ch)| ch.muted)
                    .ne(self.mutes.iter().copied()))
        {
            return Err(error("The confirmed Mixer routes changed during delivery."));
        }
        for (muted, (_, channel)) in self.mutes.iter_mut().zip(mixer.channels()) {
            *muted = channel.muted;
        }
        self.graph = graph;
        *resolved = Some(transferred);
        Ok(())
    }

    /// If true, the host must keep its last acknowledged rack. A projected
    /// chain can be superseded or rejected without ever becoming audible.
    pub fn retain_effect(&self) -> bool {
        self.retain_effect
    }

    /// The latest qualified projection, for comparison only when
    /// `retain_effect()` is true.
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
        self.binding == *binding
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
    fn movable_send(&self, slot: usize) -> Option<u16> {
        if self.strips.get(slot)?.role != 0 {
            return None;
        }
        let pre = self.chains.get(slot * 2)?;
        let post = self.chains.get(slot * 2 + 1)?;
        match (pre.as_slice(), post.as_slice()) {
            ([token], []) | ([], [token]) => Some(*token),
            _ => None,
        }
    }

    /// Compare two validated layouts. Only the tap of a source with
    /// exactly one compiled Send may differ, never its token or strip.
    pub fn compatible_send_sites(&self, next: &Self) -> bool {
        self.chains.len() == MAX_SITES
            && next.chains.len() == MAX_SITES
            && self
                .chains
                .chunks_exact(2)
                .zip(next.chains.chunks_exact(2))
                .enumerate()
                .all(|(slot, (a, b))| {
                    a == b
                        || self
                            .movable_send(slot)
                            .is_some_and(|token| next.movable_send(slot) == Some(token))
                })
    }

    /// Validate the fixed profile before the native host accepts a graph.
    /// Every non-Master output must reach the terminal Master.
    pub fn valid_fixed_layout(&self) -> bool {
        self.valid_dense_layout(false)
    }

    fn valid_dense_layout(&self, dynamic: bool) -> bool {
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
                || !(0.0..=1.0).contains(&strip.pan)
                || (strip.pan != 0.0 && (!dynamic || strip.role != 1))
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
            if !row.is_empty()
                && (owner >= master
                    || (!dynamic
                        && site % 2 == 0
                        && (self.strips[owner].role != 0
                            || row.len() > super::MAX_SOURCE_PRE_SENDS)))
            {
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
    /// Source (0), Subchannel (1), or Master (2).
    pub role: u8,
    pub output: u16,
    pub incarnation: u64,
    pub level_db: f64,
    pub pan: f64,
    pub gate: f64,
}

pub(in crate::project::csd) fn shared_writers(project: &crate::project::BlueData) -> bool {
    shared_manual_layout(&project.mixer) && shared_inputs(project)
}

pub(in crate::project::csd) fn shared_delay_writers(project: &crate::project::BlueData) -> bool {
    super::shared_delay_layout(&project.mixer)
        && !project
            .score
            .track_instruments()
            .any(|(_, voice)| voice.enabled())
        && shared_inputs(project)
}

fn shared_inputs(project: &crate::project::BlueData) -> bool {
    // Match the routing companion before advertising a shared launcher.
    // A builder or local opcode can change the destination at compilation.
    super::delay::independent_sources(project)
        && project
            .audio_post_code()
            .iter()
            .all(|code| code.trim().is_empty())
        && shared_source_owners(project).is_some()
        && project.assignment.iter().all(|assignment| {
            assignment.enabled
                && shared_source(&assignment.instrument.text)
                && assignment.instrument.always_on.trim().is_empty()
        })
        && project.score.track_instruments().all(|(_, voice)| {
            !voice.enabled() || (shared_source(&voice.text) && voice.always_on.trim().is_empty())
        })
}

enum SharedProfile {
    Manual,
    Cold,
    Delay,
}

// Only a direct stereo writer to its assignment strip is a dry ingress.
// Arbitrary channel writers and additional instruments are not candidates.
fn shared_source(text: &str) -> bool {
    use crate::project::csd::mixer_calls;
    let mut mask = mixer_calls::State::default();
    let mut found = false;
    for line in text.lines() {
        let active = mask.active(line);
        if let Some(call) = mixer_calls::output_text(line, &active) {
            if found
                || !mixer_calls::output_arguments(call).is_ok_and(|(args, _)| {
                    args.len() == 2 && !args[0].trim_start().starts_with('"')
                })
            {
                return false;
            }
            found = true;
        }
        if active
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| {
                word.starts_with("chn")
                    || word.starts_with("out")
                    || word.starts_with("ga_blue")
                    || word.starts_with("gk_blue")
                    || matches!(word, "instr" | "endin" | "blueMixerIn")
            })
        {
            return false;
        }
    }
    found
}

impl ProjectDocument {
    /// Qualify one unmodified ordinary Playback compilation. The score and
    /// fixed mixer control and meter channels stay in the same performance.
    pub fn prepare_live_mixer_routing(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.prepare_routing(plan, false, false, None)
    }

    /// Opt in to a native schedule with reserved compiled slots, movable
    /// Sends and a generic DSP path for Subchannels created during this run.
    pub fn prepare_dynamic_mixer_routing(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.prepare_routing(plan, true, false, None)
    }

    /// Share ordered placement between startup and new stereo processors.
    /// An empty ordinary rack also accepts independent manual gains at
    /// Source Pre and Master Post.
    /// Startup Sends keep their own identities and remain routing entries.
    pub fn prepare_cold_mixer_routing(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.prepare_routing(plan, true, true, None)
    }

    /// Qualify a shared launcher without recompiling or trusting a rebound
    /// catalog made from a caller-supplied startup.
    pub fn prepare_shared_mixer_routing(
        &self,
        score: &crate::project::PreparedClipScore,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.shared_routing(score, plan, SharedProfile::Manual)
    }

    /// Opt in to new processor tokens on the same processor-free launcher.
    /// Keep the Send-only companion available for engines that decline this one.
    pub fn prepare_shared_cold_mixer_routing(
        &self,
        score: &crate::project::PreparedClipScore,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.shared_routing(score, plan, SharedProfile::Cold)
    }

    /// Opt into the saved stereo delay at its original Subchannel Pre site.
    /// Stock playback remains available until the host admits this companion.
    pub fn prepare_shared_delay_mixer_routing(
        &self,
        score: &crate::project::PreparedClipScore,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        self.shared_routing(score, plan, SharedProfile::Delay)
    }

    fn shared_routing(
        &self,
        score: &crate::project::PreparedClipScore,
        plan: &EnginePlan,
        profile: SharedProfile,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        let data = self.compilable()?;
        let delay = matches!(profile, SharedProfile::Delay);
        let qualified = if delay {
            shared_delay_writers(data)
        } else {
            shared_writers(data)
        };
        if plan.requires_send_automation()
            || !score.matches_launcher(plan)
            || !qualified
            || plan
                .controls
                .iter()
                .any(|control| control.manual_locked || control.automation.is_some())
        {
            if delay {
                return Err(error(
                    "Shared delay routing needs the original manual launcher and one Post Send to a Subchannel with a Pre delay.",
                ));
            }
            return Err(error(
                "Shared routing requires the original stereo launcher with manual controls, Sends to downstream Subchannels and acyclic outputs to Master.",
            ));
        }
        let sources = shared_source_owners(data)
            .and_then(|layout| layout.bind(self))
            .filter(|sources| sources.matches_launcher(score))
            .ok_or_else(|| error("Shared routing lost its compiled source binding."))?;
        self.prepare_routing(
            plan,
            true,
            matches!(profile, SharedProfile::Cold),
            Some(sources),
        )
    }

    fn prepare_routing(
        &self,
        plan: &EnginePlan,
        dynamic: bool,
        cold: bool,
        shared_sources: Option<SharedSources>,
    ) -> Result<LiveMixerRoutingStartup, CompileError> {
        let shared = shared_sources.is_some();
        let project = self.compilable()?;
        if shared == plan.is_score_writer() || !plan.matches_document(self) {
            return Err(error("Stale Mixer playback compilation."));
        }
        validate_sample_rate(project)?;
        let mixer = &project.mixer;
        if mixer.panning && (!dynamic || !super::bare_panned_mixer(mixer)) {
            return Err(error(
                "Panned routing starts with an empty stereo Mixer rack.",
            ));
        }
        validate_send_profile(self, mixer)?;
        let playback = &plan.playback;
        let layout = playback.live_mixer.as_ref().filter(|layout| layout.routing.is_some()).ok_or_else(|| {
            error("Live routing requires a compatible stereo Mixer or a fixed four-channel Score with existing Subchannels and panning off.")
        })?;
        let width = layout.output_channels;
        if !meter_width_matches(plan, width) {
            return Err(error(
                "The meter width does not match the compiled Mixer output.",
            ));
        }
        if width != 2
            && (dynamic
                || shared
                || cold
                || super::four_channel_sites(mixer, width).is_none()
                || project.properties.channels.trim().parse() != Ok(width))
        {
            return Err(error(
                "Four-channel Score routing requires fixed strips with effects only on Master Post, no Sends and no panning.",
            ));
        }
        let delay_layout = super::delay::startup_layout(project, plan);
        // The startup image describes compiled positions. Authority to install
        // arbitrary new processors is separate from emitting those positions.
        let ordered = cold || shared && super::shared_delay_layout(mixer);
        let (initial, image, qualified) = if ordered {
            let (image, entries) = dynamic::cold::startup(self, project, delay_layout, shared)?;
            if shared && cold && !entries.is_empty() {
                return Err(error(
                    "The shared insertion profile requires an empty startup rack.",
                ));
            }
            let rack = image.rack();
            if shared
                && !cold
                && !matches!(rack.processors.as_slice(), [p]
                if p.enabled && p.stateful.as_ref().is_some_and(|delay| delay.independent_taps()))
            {
                return Err(error(
                    "Shared routing requires one enabled independent stereo delay on Subchannel Pre.",
                ));
            }
            (rack, Some(image), entries)
        } else {
            // Shared manual routing already qualified both taps against the
            // dynamic Send bank. Only ordinary Score needs the fixed Pre cap.
            if !shared && width == 2 && super::startup_site_count(mixer, width).is_none() {
                return Err(error(
                    "This Mixer layout needs ordered processor placement.",
                ));
            }
            let rack = self.startup_post_chain(project, width)?;
            if width == 4 && !rack.matches_processor_layout(width, delay_layout) {
                return Err(error(
                    "Four-channel gains require the original playback clock.",
                ));
            }
            (rack, None, Vec::new())
        };
        let graph = project_graph(
            mixer,
            true,
            dynamic,
            &qualified,
            &[],
            shared_sources.as_ref(),
        )?;
        let quantum = project.properties.ksmps.trim().parse::<usize>().ok();
        // Match the engine's 128 MiB PCM scratch bound before advertising
        // routing. The ordinary playback plan is still available.
        const ROUTE_SAMPLES: usize = 128 * 1024 * 1024 / size_of::<f64>();
        if !quantum
            .is_some_and(|n| n > 0 && n <= ROUTE_SAMPLES / width as usize / graph.strips.len())
        {
            return Err(error(
                "Live routing exceeds the engine PCM scratch capacity.",
            ));
        }
        // Editing a writer out of the document cannot remove its channel
        // from the running orchestra. Only the cold pass creates these ports.
        if uses_reserved_names(&playback.csd_text)
            || cold && super::delay::uses_private_gain_port(&playback.csd_text)
        {
            return Err(error("Playback already uses reserved Blue Mixer names."));
        }
        let post_site = layout.site_count - 1;
        super::validate_stock(plan)?;
        let strip_keys: Vec<_> = mixer
            .channels()
            .map(|(slot, _)| self.identities.mixer_channel_key(slot))
            .collect();
        let placements = image.as_ref().map(|rack| rack.authored_sites(&strip_keys));
        let csd_text = startup_csd(
            plan,
            layout,
            mixer,
            &graph,
            post_site,
            &initial,
            dynamic,
            placements.as_deref(),
        )
        .ok_or_else(|| error("Playback Mixer layout no longer matches its CSD."))?;
        let send_keys: Vec<_> = fixed_send_keys(self, mixer).collect();
        let send_owners = send_keys
            .iter()
            .map(|key| self.mixer_entry_id(*key))
            .collect();
        let send_tokens = send_keys
            .iter()
            .zip(&graph.sends)
            .map(|(key, send)| (self.mixer_entry_id(*key), send.token))
            .collect();
        let return_state = ReturnState::startup(project, width == 2 && delay_layout.is_some());
        let strips = Arc::new(Strips {
            output_channels: width,
            document: self.document.clone(),
            shape: Mutex::new((self.revision, mixer.clone(), return_state)),
            rack: Mutex::new(initial.clone()),
            startup_rack: initial.clone(),
            private_gain: super::private_gain::owner(self, project)?,
            private_gain_ports_clear: cold && super::delay::private_gain_ports_clear(project),
            delay_layout,
            numeric_source: if cold
                && !shared
                && initial.processors.is_empty()
                && delay_layout.is_none()
            {
                super::delay::NumericSource::capture(project, plan, &csd_text)
            } else {
                None
            },
            shared_sources,
            assignments: project
                .assignment
                .iter()
                .zip(self.identities.assignments())
                .map(|(voice, &key)| (key, voice.id.clone(), voice.enabled))
                .collect(),
            strip_keys,
            send_keys,
        });
        // A retained owner has one authority even though it shares the
        // ordered startup bank with the general insertion profile.
        let image = image.filter(|_| cold);
        let profile = dynamic
            .then(|| dynamic::Startup::new(self, project, &strips, &graph, image, plan))
            .transpose()?;
        let startup = LiveMixerRoutingStartup {
            shared,
            required_sends: None,
            saved_level: None,
            dynamic: profile.map(Arc::new),
            startup_source: super::startup_source(
                project,
                plan,
                &csd_text,
                dynamic || initial.has_delay() || strips.delay_layout.is_some(),
            )?,
            csd_text,
            mutes: mixer.channels().map(|(_, ch)| ch.muted).collect(),
            graph,
            post_site,
            strips,
            send_owners: Arc::new(send_owners),
            startup_sends: Arc::new(
                (mixer.channels())
                    .flat_map(|(_, channel)| fixed_sends(channel))
                    .map(|send| (send.id.clone(), send.enabled))
                    .collect(),
            ),
            send_tokens: Arc::new(send_tokens),
            owner: plan.routed.clone(),
            gates: playback
                .mixer_gate_bindings
                .as_ref()
                .map(|b| b.last_on.clone()),
            initial,
            binding_generation: plan.binding_generation.clone(),
            binding: LiveMixerRoutingBinding(Arc::new(())),
        };
        let mut owner = plan
            .routed
            .lock()
            .map_err(|_| CompileError::unavailable())?;
        // The owner serializes all access to these locks. A second startup
        // must not clear a failed pass by replacing its active binding.
        if owner
            .as_ref()
            .is_some_and(|s| s.shape.is_poisoned() || s.rack.is_poisoned())
            || startup.gates.as_ref().is_some_and(|g| g.is_poisoned())
        {
            return Err(CompileError::unavailable());
        }
        // Only the fixed stereo rack projects edits through the ordinary
        // plan. A four-channel proposal owns its own validation.
        // Preparing it must leave fallback control handling unchanged.
        if !dynamic && width == 2 {
            *owner = Some(startup.strips.clone());
        }
        Ok(startup)
    }

    /// Source and Subchannel outputs and fixed Send controls can change. Ordinary
    /// faders retain their compiled channels.
    pub fn live_mixer_routing_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingGraph, CompileError> {
        startup.qualified(self).map(|candidate| candidate.graph)
    }

    /// For a mute/solo operation only. The worker rebases these switches
    /// onto its confirmed routing and retains every processor and level.
    pub fn live_mixer_routing_gates(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        startup
            .dynamic
            .as_ref()
            .ok_or_else(|| error("Dynamic routing is required for independent gates."))?
            .gates(startup, self)
    }

    /// Qualify the authored route and effects together for one native revision.
    pub fn live_mixer_routing_update(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        startup.qualified(self)
    }

    /// Ordinary Score only. This projection requires independent confirmation
    /// of every automation owner and site after dynamic slot resolution.
    pub fn live_mixer_routing_with_automation(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.routing_with_automation(startup, plan, ControlPolicy::RetainAutomation)
    }

    /// Shared Score and Clips only. Resolve against the running launcher's
    /// owners and verify every required site and curve before publication.
    pub fn shared_live_mixer_routing_with_automation(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.routing_with_automation(startup, plan, ControlPolicy::RetainSharedAutomation)
    }

    fn routing_with_automation(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
        policy: ControlPolicy<'_>,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        startup
            .controls(plan, self, policy)
            .map_err(|reason| match reason {
                LiveControlError::StateUnavailable => CompileError::unavailable(),
                _ if matches!(policy, ControlPolicy::RetainSharedAutomation) => {
                    error("The Mixer automation no longer matches the running launcher.")
                }
                _ => error("The Mixer automation no longer matches the running Score."),
            })?
            .1
            .ok_or_else(|| error("Dynamic Score routing is required."))
    }

    /// The last qualified projection, which can differ from the audible
    /// rack. Use `live_mixer_routing_update` for native publication.
    pub fn live_mixer_routing_effect_candidate(
        &self,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<LiveMixerCandidate, CompileError> {
        startup.qualified(self).map(|candidate| candidate.effect)
    }
}

fn fixed_sends(channel: &Channel) -> impl Iterator<Item = &MixerSend> {
    channel
        .chains
        .iter()
        .flatten()
        .filter_map(|entry| match entry {
            Entry::Send(send) => Some(send.as_ref()),
            Entry::Effect(_) => None,
        })
}

fn fixed_send_keys<'a>(
    doc: &'a ProjectDocument,
    mixer: &'a Mixer,
) -> impl Iterator<Item = NodeId> + 'a {
    mixer
        .channels()
        .filter(|(slot, _)| *slot != MixerChannelSlot::Master)
        .flat_map(move |(slot, channel)| {
            [MixerTap::Pre, MixerTap::Post]
                .into_iter()
                .flat_map(move |tap| {
                    doc.identities
                        .mixer_entry_keys(slot, tap)
                        .iter()
                        .zip(&channel.chains[tap.slot()])
                        .filter_map(|(&key, entry)| matches!(entry, Entry::Send(_)).then_some(key))
                })
        })
}

/// Startup admits only what the engine graph can express in full. A later
/// revision may hold automation, panning or Mixer switches that wait for the
/// next Play, so it only has to keep the graph's structure.
pub(super) fn authored_graph(
    mixer: &Mixer,
    startup: bool,
) -> Result<LiveMixerRoutingGraph, CompileError> {
    project_graph(mixer, startup, false, &[], &[], None)
}

fn project_graph(
    mixer: &Mixer,
    startup: bool,
    dynamic: bool,
    qualified: &[&Entry],
    automated_strips: &[MixerChannelSlot],
    shared_sources: Option<&SharedSources>,
) -> Result<LiveMixerRoutingGraph, CompileError> {
    // Routed strips replace the stock gate bank. A stock Pre effect would
    // otherwise read a missing gate state and lose its bypass switch.
    if mixer.master.chains[MixerTap::Pre.slot()]
        .iter()
        .any(|entry| !qualified.iter().any(|item| std::ptr::eq(*item, entry)))
    {
        return Err(error("Live routing needs an empty Master Pre chain."));
    }
    let channels: Vec<_> = mixer.channels().collect();
    if (!dynamic && mixer.subs.is_empty()) || channels.len() > MAX_SITES / 2 {
        return Err(error(
            "Live routing needs existing Subchannels within the engine strip capacity.",
        ));
    }
    // Sources are never destinations, so their names may repeat.
    let mut names = HashSet::new();
    let mut aliases = HashSet::new();
    for (slot, channel) in &channels {
        // A proven Track source can inherit its display name from the Score.
        if (channel.name.trim().is_empty()
            && !shared_sources.is_some_and(|sources| sources.owns_track_slot(*slot)))
            || (!matches!(slot, MixerChannelSlot::Source(_))
                && (!names.insert(channel.name.as_str())
                    || !aliases.insert(bus_alias(&channel.name))))
        {
            return Err(error("Live routing has ambiguous Mixer destination names."));
        }
    }
    if dynamic {
        dynamic::qualify(mixer, qualified, automated_strips)?;
    } else if (startup && (!mixer.enabled || mixer.panning))
        || channels.iter().any(|(slot, channel)| {
            (startup && channel.automation[LEVEL_INDEX].enabled)
                || !super::fixed_taps(*slot, channel)
                || (startup && fixed_sends(channel).any(|send| send.automation.enabled))
        })
    {
        return Err(error(
            "Live routing needs an enabled Mixer with fixed Sends (at most two Pre per source, none on Subchannels) outside Master Post and no panning or mixer automation.",
        ));
    }
    if target_name(&mixer.master.output) != mixer.master.name {
        return Err(error("Live routing needs a terminal Master."));
    }
    let ordered: Vec<_> = channels.iter().map(|(_, channel)| *channel).collect();
    let routes = resolve_routes(&ordered);
    let gates = compute_for_channels(&ordered, &routes).gates;
    graph_from_gates(channels, routes, dynamic, mixer.panning, qualified, gates)
}

fn gate_mismatch() -> CompileError {
    error("Mixer gates do not match the enabled Sends and strip outputs.")
}

// The gate policy emits only enabled Sends (Pre then Post), followed
// by each strip's output. Even terminal Master consumes an output gate.
fn graph_from_gates(
    channels: Vec<(MixerChannelSlot, &Channel)>,
    routes: Vec<ChannelRoutes>,
    dynamic: bool,
    panning: bool,
    qualified: &[&Entry],
    gates: Vec<u8>,
) -> Result<LiveMixerRoutingGraph, CompileError> {
    if channels.len() != routes.len() {
        return Err(gate_mismatch());
    }
    let mut gates = gates.into_iter();
    let names: HashMap<_, _> = channels
        .iter()
        .enumerate()
        .filter(|(_, (slot, _))| !matches!(slot, MixerChannelSlot::Source(_)))
        .map(|(index, (_, channel))| (channel.name.as_str(), index as u16))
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
            for (tap, chain) in channel.chains.iter().enumerate() {
                for entry in chain {
                    let Entry::Send(send) = entry else {
                        if qualified.iter().any(|item| std::ptr::eq(*item, entry)) {
                            continue;
                        }
                        return Err(error("Unqualified processor on a Mixer route."));
                    };
                    if graph.sends.len() == usize::from(SEND_OFFSET) {
                        return Err(error("Live routing exceeds the engine Send capacity."));
                    }
                    let token = SEND_OFFSET + graph.sends.len() as u16;
                    graph.chains[index * 2 + tap].push(token);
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
                            f64::from(gates.next().ok_or_else(gate_mismatch)?)
                        } else {
                            0.0
                        },
                    });
                }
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
            // A panned pass starts without Subchannels. Compiled source and
            // Master panners keep their existing Csound channel owners.
            pan: if dynamic && panning && role == 1 {
                channel.values[BALANCE_INDEX]
            } else {
                0.
            },
            gate: f64::from(gates.next().ok_or_else(gate_mismatch)?),
        });
    }
    if gates.next().is_some() {
        return Err(gate_mismatch());
    }
    if !graph.valid_dense_layout(dynamic) {
        return Err(error(
            "Live routing has invalid faders, unmatched destinations or feedback.",
        ));
    }
    Ok(graph)
}

fn emit_sends(
    output: &mut String,
    graph: &LiveMixerRoutingGraph,
    slot: usize,
    tap: MixerTap,
    bus: &str,
) -> Option<()> {
    let movable = graph.movable_send(slot);
    if movable.is_some() && tap == MixerTap::Pre {
        // Save the signal before the stock fader. Select the audible tap
        // after it so both positions share one gate ramp and a single add.
        for lane in 0..STEREO {
            writeln!(output, "aBlueTap_{lane} = {bus}_{lane}").unwrap();
        }
        return Some(());
    }
    let (tokens, bus) = if let Some(token) = &movable {
        writeln!(
            output,
            "kBluePreCount blueMixerRouteChainCount {}",
            slot * 2
        )
        .unwrap();
        output.push_str("if kBluePreCount == 0 then\n");
        for lane in 0..STEREO {
            writeln!(output, "aBlueTap_{lane} = {bus}_{lane}").unwrap();
        }
        output.push_str("endif\n");
        (std::slice::from_ref(token), "aBlueTap")
    } else {
        (graph.chains[slot * 2 + tap.slot()].as_slice(), bus)
    };
    for &token in tokens {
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
    Some(())
}

// RouteBegin ramps fresh tokens in the native engine. Compiled tokens have
// dense indices from SEND_OFFSET and keep their own ramp across tap moves.
// RouteSend reports no destination for absent or disabled writers. Clear
// their state so a restored writer never inherits the previous lifetime.
fn emit_startup_send_gates(output: &mut String, graph: &LiveMixerRoutingGraph) {
    if graph.sends.is_empty() {
        return;
    }
    writeln!(output, "kBlueSendGates[] init {}", graph.sends.len()).unwrap();
    for (index, send) in graph.sends.iter().enumerate() {
        let token = send.token;
        writeln!(
            output,
            "kBlueSendGate{token} init {}\n\
            kBlueSendTarget, kBlueSendAmount, kBlueSendGate blueMixerRouteSend {token}\n\
            if kBlueSendTarget < 0 then\n\
            kBlueSendGate{token} = 0\n\
            else\n\
            kBlueSendGate{token} += limit(kBlueSendGate - kBlueSendGate{token}, -kMixGateStep, kMixGateStep)\n\
            endif\n\
            kBlueSendGates[{index}] = kBlueSendGate{token}",
            send.gate
        ).unwrap();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TapProcessors {
    SendsOnly,
    Warm,
    // A retired startup delay can still be fading when Undo installs a
    // fresh cold processor on the same site. Both run in native row order.
    IndexedAndCold,
    Cold,
}

// Every tap reads the same indexed startup bank, including taps
// which start empty. Only the current local bus is updated.
fn emit_route_tap(
    output: &mut String,
    graph: &LiveMixerRoutingGraph,
    tap: MixerTap,
    bus: &str,
    processors: TapProcessors,
) {
    writeln!(
        output,
        "kBlueSite = kBlueRouteSlot * 2 + {}\n\
        kBlueCount blueMixerRouteChainCount kBlueSite\n\
        kBlueIndex = 0\n\
        while kBlueIndex < kBlueCount do\n\
        kBlueToken, kBlueMode, kBlueElapsed, kBlueHeldGain blueMixerRouteChainEntry kBlueSite, kBlueIndex",
        tap.slot()
    ).unwrap();
    if matches!(
        processors,
        TapProcessors::Warm | TapProcessors::IndexedAndCold
    ) {
        super::startup::dispatch(output, "kBlueToken", "kBlueMode", bus, 2);
        output.push_str("if kMixColdStatus != 0 then\nkMixColdOk = 0\nelse\n");
        writeln!(
            output,
            "if kBlueMode == 0 then\n\
            {bus}_0 = aMixWet1\n\
            {bus}_1 = aMixWet2\n\
            else\n\
            aMixGain blueMixerGain kBlueMode, kBlueElapsed, kBlueHeldGain\n\
            {bus}_0 += (aMixWet1 - {bus}_0) * aMixGain\n\
            {bus}_1 += (aMixWet2 - {bus}_1) * aMixGain\n\
            endif\n\
            endif\n\
            elseif kBlueToken >= {SEND_OFFSET} then"
        )
        .unwrap();
    } else if processors == TapProcessors::Cold {
        writeln!(output, "if kBlueToken >= {SEND_OFFSET} then").unwrap();
    }
    output.push_str("kBlueSendTarget, kBlueSendAmount, kBlueSendGate blueMixerRouteSend kBlueToken\nif kBlueSendTarget >= 0 then\n");
    if !graph.sends.is_empty() {
        writeln!(
            output,
            "if kBlueToken >= {SEND_OFFSET} && kBlueToken < {} then\n\
            kBlueSendGate = kBlueSendGates[kBlueToken - {SEND_OFFSET}]\n\
            endif",
            usize::from(SEND_OFFSET) + graph.sends.len()
        )
        .unwrap();
    }
    for lane in 0..STEREO {
        writeln!(output, "blueMixerRouteAdd kBlueSendTarget, {lane}, ({bus}_{lane} * kBlueSendAmount * kBlueSendGate)").unwrap();
    }
    output.push_str("endif\n");
    if matches!(
        processors,
        TapProcessors::Cold | TapProcessors::IndexedAndCold
    ) {
        // Native validates token uniqueness. Preserve the row order while
        // skipping drained tails and latching failures across every tap.
        writeln!(
            output,
            "elseif kBlueToken != -1 then\n\
            aBlueColdL, aBlueColdR, kBlueColdOk blueMixerColdApply {bus}_0, {bus}_1, kBlueToken, kBlueMode, kBlueElapsed, kBlueHeldGain\n\
            if kBlueColdOk == 0 then\n\
            kMixColdOk = 0\n\
            else\n\
            {bus}_0 = aBlueColdL\n\
            {bus}_1 = aBlueColdR\n\
            endif\n\
            endif"
        ).unwrap();
    } else if matches!(processors, TapProcessors::Warm) {
        // Native returns -1 for an expired fade still in the render row.
        // Leave the dry bus untouched and pause the private Opcode.
        output.push_str("elseif kBlueToken != -1 then\nkMixColdOk = 0\nendif\n");
    }
    output.push_str("kBlueIndex += 1\nod\n");
}

// Only newly allocated Subchannels can reach this branch. Scratch buses, gate
// ramps and meter accumulation belong to the native slot and incarnation.
fn emit_fresh_return(
    output: &mut String,
    graph: &LiveMixerRoutingGraph,
    meters: bool,
    panning: bool,
    processors: TapProcessors,
) {
    output.push_str(
        "else\n\
        kBlueRouteRole, kBlueRouteLevel, kBlueRoutePan, kBlueRouteGate blueMixerRouteControls kBlueRouteSlot\n\
        kBlueLevelGain = ampdb(kBlueRouteLevel)\n",
    );
    for lane in 0..STEREO {
        writeln!(
            output,
            "aBlueReturn_{lane} blueMixerRouteRead kBlueRouteSlot, {lane}"
        )
        .unwrap();
    }
    emit_route_tap(output, graph, MixerTap::Pre, "aBlueReturn", processors);
    for lane in 0..STEREO {
        writeln!(output, "aBlueReturn_{lane} *= kBlueLevelGain").unwrap();
    }
    emit_route_tap(output, graph, MixerTap::Post, "aBlueReturn", processors);
    if panning {
        // Like compiled Balance, neither tap hears the output panner.
        output.push_str(
            "aBlueReturn_0 *= min(1, 2 * (1 - kBlueRoutePan))\n\
            aBlueReturn_1 *= min(1, 2 * kBlueRoutePan)\n",
        );
    }
    output.push_str("kBlueRouteDestination blueMixerRouteOutput kBlueRouteSlot\n");
    for lane in 0..STEREO {
        writeln!(output, "aBlueReturn_{lane} *= kBlueRouteGate").unwrap();
        if meters {
            // PUB returns raw values. Match ordinary MeterTaps normalization
            // using Csound's effective full scale without altering the bus.
            writeln!(
                output,
                "blueMixerRouteMeter kBlueRouteSlot, {lane}, (aBlueReturn_{lane} / 0dbfs), kMeterTrig"
            )
            .unwrap();
        }
        writeln!(
            output,
            "blueMixerRouteAdd kBlueRouteDestination, {lane}, aBlueReturn_{lane}"
        )
        .unwrap();
    }
}

#[allow(clippy::too_many_arguments)]
fn startup_csd(
    plan: &EnginePlan,
    layout: &Layout,
    mixer: &Mixer,
    graph: &LiveMixerRoutingGraph,
    post_site: usize,
    initial: &LiveMixerCandidate,
    dynamic: bool,
    placements: Option<&[(String, usize, usize)]>,
) -> Option<String> {
    let stock = &plan.playback.csd_text;
    let positions = layout.routing.as_ref()?;
    let processors = if placements.is_some() {
        if !dynamic {
            return None;
        }
        if super::initial_owners(initial).next().is_some() {
            TapProcessors::IndexedAndCold
        } else {
            TapProcessors::Cold
        }
    } else if dynamic && dynamic::warm::eligible(mixer, initial) {
        TapProcessors::Warm
    } else {
        TapProcessors::SendsOnly
    };
    let [insert, bind, output_bus, complete] = layout.insertions;
    let [post, master_end] = layout.master_post;
    let header = stock.get(insert..bind)?;
    if header.is_empty() || header != layout.header {
        return None;
    }
    let mut output = String::with_capacity(stock.len() + 20_000);
    output.push_str(stock.get(..insert)?);
    let mut rows = graph.chains.get(..layout.site_count)?.to_vec();
    if let Some(sites) = placements {
        if sites.len() != initial.processors.len() {
            return None;
        }
        // Reverse insertion preserves authored order at tied Send offsets.
        // The public routing graph stays Send-only, including disabled Sends.
        for (slot, processor) in initial.processors.iter().enumerate().rev() {
            let (key, site, before) = &sites[slot];
            if processor.key != *key || *before > graph.chains.get(*site)?.len() {
                return None;
            }
            if processor.enabled {
                rows.get_mut(*site)?
                    .insert(*before, u16::try_from(slot).ok()?);
            }
        }
    } else {
        rows.get_mut(post_site)?
            .extend(super::initial_owners(initial).map(|(slot, _)| slot as u16));
    }
    let width = layout.output_channels;
    emit_bank(&mut output, &rows, width);
    writeln!(output, ";@blue-live-mixer-routing-v1 {width}").unwrap();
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

    if placements.is_some() {
        super::emit_cold_opcode(&mut output);
    }
    super::startup::definitions(&mut output, initial, plan)?;
    output.push_str(header);
    let buses: Vec<_> = mixer
        .channels()
        .map(|(slot, channel)| match slot {
            MixerChannelSlot::Source(index) => format!("ga_bluemix_{index}"),
            MixerChannelSlot::Submix(_) | MixerChannelSlot::Master => {
                format!("ga_bluesub_{}", bus_alias(&channel.name))
            }
        })
        .collect();
    if let Some(sites) = placements {
        super::startup::ordered_bind(&mut output, initial, plan, sites, &buses)?;
    } else {
        initial.emit_bind(&mut output, plan, false)?;
    }
    output.push_str(stock.get(bind..positions.gate_start)?);
    output.push_str(
        "kBlueRouteChanged blueMixerRouteBegin\n\
        kBlueSmoothTopology blueMixerTopologyChanged\n\
        kMixGateStep init ksmps / (0.005 * sr)\n",
    );
    if dynamic {
        emit_startup_send_gates(&mut output, graph);
    }
    for (slot, bus) in buses.iter().enumerate() {
        for lane in 0..width {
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
    let mut meter_id = 0;
    for (ordinal, position) in positions.strips.iter().enumerate() {
        let slot = position.slot;
        let [start, pre_end, post_start, post_end, meter_start, end] = position.dsp;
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
        for lane in 0..width {
            writeln!(
                output,
                "{bus}_{lane} blueMixerRouteRead kBlueRouteSlot, {lane}"
            )
            .unwrap();
        }
        // Shared PUB sends the Csound channel values directly. Ordinary
        // Score normalizes in native MeterTaps, so retain those taps as-is.
        // Only replace the bounded generated meter span, never authored DSP.
        let mut emit_output = |output: &mut String, from| -> Option<()> {
            output.push_str(stock.get(from..meter_start)?);
            if !plan.is_score_writer()
                && let Some(map) = &plan.playback.meter_binding_map
            {
                let signals = std::array::from_fn::<_, { STEREO as usize }, _>(|lane| {
                    format!("({bus}_{lane} / 0dbfs)")
                });
                super::super::meters::emit_taps(
                    output,
                    &map.entries.get(slot)?.csd_key,
                    &signals,
                    &mut meter_id,
                );
            } else {
                output.push_str(stock.get(meter_start..end)?);
            }
            Some(())
        };
        if strip.role == 2 {
            // Keep the full Master rack and its cold runners. The same
            // initialized token can move back here without a second bind.
            if processors != TapProcessors::SendsOnly {
                emit_route_tap(&mut output, graph, MixerTap::Pre, bus, processors);
            }
            // In the ordered profile the native Pre row already performed
            // these inserts. Retain just the stock fader between the taps.
            let fader = if placements.is_some() { pre_end } else { start };
            output.push_str(stock.get(fader..post)?);
            emit_post(&mut output, post_site, initial, width);
            emit_output(&mut output, master_end)?;
        } else {
            // Replace both static Send spans. Preserve the stock fader
            // between them and the output gate and meters after Post.
            if dynamic {
                emit_route_tap(&mut output, graph, MixerTap::Pre, bus, processors);
            } else {
                emit_sends(&mut output, graph, slot, MixerTap::Pre, bus)?;
            }
            output.push_str(stock.get(pre_end..post_start)?);
            if dynamic {
                emit_route_tap(&mut output, graph, MixerTap::Post, bus, processors);
            } else {
                emit_sends(&mut output, graph, slot, MixerTap::Post, bus)?;
            }
            let mut gate_start = post_end;
            if placements.is_some()
                && let Some((length, stereo)) = &position.mono_pan
            {
                // Like Electron's observePanLayout, follow the performed rows,
                // including a retiring processor through its last fade block.
                // Keep the original gate and meters outside both pan branches.
                let pre = slot * 2;
                let post = pre + 1;
                gate_start += length;
                let mono = stock.get(post_end..gate_start)?;
                writeln!(
                    output,
                    "kBlueStereo{pre} blueMixerStereo {pre}, {post}\n\
                    kBlueLastStereo{pre} init -1\n\
                    if kBlueLastStereo{pre} >= 0 && kBlueLastStereo{pre} != kBlueStereo{pre} then\n\
                    kBlueSmoothTopology = 1\n\
                    endif\n\
                    kBlueLastStereo{pre} = kBlueStereo{pre}\n\
                    if kBlueStereo{pre} == 0 then\n\
                    {mono}else\n\
                    {stereo}endif"
                )
                .unwrap();
            }
            emit_output(&mut output, gate_start)?;
            // The stock meter accumulator belongs to the startup lifetime.
            // A removed branch stops running, retaining partial sums. Keep an
            // incarnation-aware tap for Undo, just like a new Subchannel.
            if dynamic && strip.role == 1 && plan.playback.meter_binding_map.is_some() {
                for lane in 0..width {
                    writeln!(output, "blueMixerRouteMeter kBlueRouteSlot, {lane}, ({bus}_{lane} / 0dbfs), kMeterTrig").unwrap();
                }
            }
            output.push_str("kBlueRouteDestination blueMixerRouteOutput kBlueRouteSlot\n");
            for lane in 0..width {
                writeln!(
                    output,
                    "blueMixerRouteAdd kBlueRouteDestination, {lane}, {bus}_{lane}"
                )
                .unwrap();
            }
        }
    }
    if dynamic {
        emit_fresh_return(
            &mut output,
            graph,
            plan.playback.meter_binding_map.is_some(),
            mixer.panning,
            processors,
        );
    }
    output.push_str("endif\nkBlueRouteOrdinal += 1\nod\n");
    smooth_master(&mut output, buses.last()?, width);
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

#[cfg(test)]
mod projection_tests;

#[cfg(test)]
mod gate_order;
