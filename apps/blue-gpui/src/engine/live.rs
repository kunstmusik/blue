//! UI edits change one bounded set of desired controls. Only the owned
//! worker talks to the engine. Its confirmed state advances after a receipt,
//! never from equality with an unsolicited or potentially stale reading.
use super::{MeterLayout, Player};
use blue_data::project::{EngineAutomationValue, EngineLiveUpdate};
use blue_data::project::{
    EngineLiveState, EngineManualValue, EnginePlan, LiveControlError, LiveEdit, ProjectDocument,
};
use blue_host::engine::{AutomationUpdate, DeliveryError, DynamicMixerControl, EngineSession};

mod dynamic_automation;
mod dynamic_preview;
use dynamic_preview::Drag;

mod automation;
mod mixer;
mod observation;
use super::machine_apply;
pub(crate) use mixer::MixerStartup;
pub(crate) use observation::AutomatedSubscription;

enum Pending {
    DynamicAutomation(Vec<dynamic_automation::Change>),
    Controls(EngineLiveUpdate),
    Routing(mixer::RoutingUpdate),
    Automation(
        u32,
        automation::Group,
        Result<Vec<EngineAutomationValue>, String>,
    ),
}
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

type Target = (String, String, f64);
type Values = BTreeMap<String, EngineManualValue>;
type RoutedValues = BTreeMap<u16, f64>;

/// Drains without a successful restore before a refused one is abandoned.
const RESTORE_LIMIT: u8 = 8;

const SHARED_DEFERRED: &str = "The edit remains in the project. To retry, stop playback, turn Project Audio off and restart playback. Some automation may require ordinary Score playback.";
const DEFERRED: &str = "Some edits cannot be applied live. They will be heard on the next Play.";
pub(super) const ORCHESTRA_PENDING: &str = "The instrument was edited in the project. The running pass keeps its current source until Apply to Audio or the next Play.";
const UNCONFIRMED: &str = "The change was sent to the running pass. If the engine cannot take it, it is heard on the next Play.";
const SILENT_CURVE: &str = "The curve isn't playing, so this knob change isn't heard.";

fn assignment_notice() -> String {
    format!("{DEFERRED}\nHeld notes and later Score notes keep their original assignments.")
}

#[cfg(all(feature = "visual-audit", target_os = "macos"))]
impl Player {
    // Inject at the worker-to-Player boundary. The normal Output observer
    // and log presentation run without starting a performance.
    pub(crate) fn audit_assignment_notice(&mut self) {
        assert!(!self.active());
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice(assignment_notice());
        self.new_notice = true;
        self.refresh_messages();
        assert!(self.messages().starts_with(&assignment_notice()));
    }
}

/// Whether part of an edit can only be heard on the next Play.
/// Whether controls that start behind an edit of this kind still deliver it.
fn handed_over(kind: LiveEdit) -> bool {
    matches!(
        kind,
        LiveEdit::Preference
            | LiveEdit::Manual
            | LiveEdit::Gates
            | LiveEdit::MixerSendAmount
            | LiveEdit::MixerSendEnabled
            | LiveEdit::Automation
            | LiveEdit::Mixed {
                structural: false,
                routes: false,
                effects: false,
            }
    )
}

fn needs_replay(kind: LiveEdit) -> bool {
    matches!(
        kind,
        LiveEdit::Compiled
            | LiveEdit::MixerStructure
            | LiveEdit::Mixed {
                structural: true,
                ..
            }
    )
}

/// Engine-sized write batches. One owner's values share a batch when they
/// fit, so a BlueX7 voice is never half written.
fn batches(mut changed: Vec<(String, f64)>, values: &Values) -> Vec<Vec<(String, f64)>> {
    // Every channel of one Machine counts as one owner.
    let owner = |channel: &str| {
        let value = &values[channel];
        value.machine.as_ref().unwrap_or(&value.owner)
    };
    changed.sort_by(|a, b| owner(&a.0).cmp(owner(&b.0)));
    let mut batches: Vec<Vec<(String, f64)>> = Vec::new();
    for owned in changed.chunk_by(|a, b| owner(&a.0) == owner(&b.0)) {
        for part in owned.chunks(256) {
            match batches.last_mut() {
                Some(batch) if batch.len() + part.len() <= 256 => batch.extend_from_slice(part),
                _ => batches.push(part.to_vec()),
            }
        }
    }
    batches
}

struct Overlay {
    dynamic: Option<Drag<DynamicMixerControl>>,
    identity: Arc<()>,
    values: Values,
    routed: RoutedValues,
}

#[derive(Default)]
struct Desired {
    dynamic_lanes: dynamic_automation::Lanes,
    parallel_origin: Option<Arc<mixer::ParallelOrigin>>,
    dynamic_controls: Option<Arc<[DynamicMixerControl]>>,
    dynamic_pending: bool,
    // The last ordered barrier that may replace the confirmed inserts.
    pending_inserts: std::sync::Weak<std::sync::atomic::AtomicU32>,
    /// Only a successful native adoption supersedes an active override.
    dynamic_adoption: Option<u64>,
    /// A deferred edit may refer to another tap even when the parameter
    /// identity is unchanged. Previous receipts cannot reauthorize it.
    dynamic_floor: u32,
    readback: Option<observation::Readback>,
    mixer: mixer::Mailbox,
    routing: Option<Arc<blue_data::project::LiveMixerRoutingStartup>>,
    /// The graph and rack last queued for the route owner.
    routed_queued: Option<mixer::Routes>,
    shared_routes: Option<mixer::SharedRouteFeedback>,
    /// Last authored Master Post state, including bypass intent on both paths.
    rack_queued: Option<mixer::Rack>,
    /// Only startup and a native receipt can advance this rack.
    audible_rack: Option<blue_data::project::LiveMixerCandidate>,
    /// The fixed startup's sole qualified Master Pre effect, if any.
    master_pre_owner: Option<String>,
    /// Routing gates at startup or the last confirmed publication.
    audible_graph: Option<blue_data::project::LiveMixerRoutingGraph>,
    confirmed_mutes: Vec<bool>,
    /// An unconfirmed switch leaves the old mix audible. The host consumes
    /// rejected revisions, so only a newer confirmed graph can release it.
    pending_switch: Option<u32>,
    /// A declined attenuation held a bypass back before host delivery.
    blocked_warm_switch: bool,
    /// A bypass declined before queueing, by owner, revision and authored state.
    declined_bypasses: mixer::DeclinedBypasses,
    /// A full receipt retires earlier refusals even for already queued edits.
    bypasses_confirmed_at: u32,
    /// Each queued barrier snapshots the latest prequeue refusal. A
    /// delivery refusal can arrive after the next barrier is already queued.
    blocked_cold_inserts: Option<u32>,
    cold_delivery_refusal: Option<u32>,
    /// Resolve gate direction against the last acknowledged routes, never
    /// against a gate-only candidate's placeholder graph.
    gate_owners: Option<Arc<blue_data::project::LiveMixerRoutingOwners>>,
    return_transferred: bool,
    applied_routed: Option<RoutedValues>,
    mixer_revision: Arc<std::sync::atomic::AtomicU32>,
    routing_fence: Option<Arc<std::sync::atomic::AtomicU32>>,
    /// The project as edited while a live mixer was not yet admitted.
    unadmitted: Option<Box<ProjectDocument>>,
    /// Earlier switches separated from the final pre-admission image by
    /// controls. Their positions refer to the undrained startup queue.
    admission_switches: Vec<(usize, Box<ProjectDocument>)>,
    /// A live mixer is being prepared for this pass and not yet admitted.
    awaiting_mixer: bool,
    /// A startup snapshot may fold a mute and later boosts into one batch.
    shared_gate_batch: bool,
    /// A valid transfer has no ordinary write. Wait for the negotiated
    /// owner before deciding whether to report that it needs another Play.
    awaiting_transfer: bool,
    #[cfg(test)]
    snapshots: usize,
    /// The sounding plan when it left out the code of effects that are off.
    left_out: Option<Arc<EnginePlan>>,
    epoch: u64,
    pending: std::collections::VecDeque<Pending>,
    notice: Option<String>,
    held_layout_notice: bool,
    /// The newest revision that raised a notice.
    waits: u32,
    preview: Option<Overlay>,
    changed: bool,
    machine: machine_apply::Mail,
}

#[derive(Clone, Default)]
pub(super) struct Queue(Arc<Mutex<Desired>>, Arc<AtomicBool>);

const UNAVAILABLE: &str = "Live playback state is unavailable. Start playback again.";

impl Queue {
    // One latch per pass. Never consult the poisoned payload, even to
    // recover a notice, a readback sample or a seemingly harmless default.
    pub(super) fn fail(&self) -> String {
        self.1.store(true, Ordering::Release);
        UNAVAILABLE.into()
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.1.load(Ordering::Acquire) || self.0.is_poisoned() {
            Err(self.fail())
        } else {
            Ok(())
        }
    }

    fn desired(&self) -> Result<std::sync::MutexGuard<'_, Desired>, String> {
        let guard = self.0.lock().map_err(|_| self.fail())?;
        self.check()?;
        Ok(guard)
    }

    fn projection<T>(&self, result: Result<T, LiveControlError>) -> Result<T, LiveControlError> {
        result.inspect_err(|error| {
            if matches!(error, LiveControlError::StateUnavailable) {
                self.fail();
            }
        })
    }

    pub(super) fn machine_mail<R>(
        &self,
        use_mail: impl FnOnce(&mut machine_apply::Mail) -> R,
    ) -> Result<R, String> {
        Ok(use_mail(&mut self.desired()?.machine))
    }

    #[cfg(test)]
    pub(super) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    // Revoke this pass before teardown can block. Edits still queued are
    // committed project values, which the next pass starts from.
    pub(super) fn finish_pass(&self) -> Result<(), String> {
        let mut desired = self.desired()?;
        desired.readback = None;
        desired.shared_routes = None;
        desired.dynamic_controls = None;
        desired.dynamic_lanes = Default::default();
        desired.parallel_origin = None;
        desired.epoch = desired.epoch.checked_add(1).ok_or("Loop epoch exhausted")?;
        desired.preview = None;
        desired.changed = true;
        if desired.mixer.retire() {
            desired.notice = Some(DEFERRED.into());
        }
        Ok(())
    }

    pub(super) fn left_out(&self, plan: Arc<EnginePlan>) {
        if let Ok(mut desired) = self.desired() {
            desired.left_out = Some(plan);
        }
    }

    pub(super) fn notify(&self, notice: &str) {
        if let Ok(mut desired) = self.desired() {
            desired.notice = Some(notice.into());
        }
    }

    pub(super) fn take_notice(&self) -> Option<String> {
        let mut state = self.desired().ok()?;
        state
            .notice
            .take()
            .or_else(|| state.shared_routes.as_mut()?.notice.take())
            .or_else(|| std::mem::take(&mut state.held_layout_notice).then(|| DEFERRED.to_owned()))
    }

    pub(super) fn has_pending(&self) -> bool {
        !self
            .desired()
            .is_ok_and(|desired| desired.pending.is_empty())
    }

    pub(super) fn take_applied_routed(&self) -> Option<RoutedValues> {
        self.desired().ok()?.applied_routed.take()
    }

    #[cfg(test)]
    pub(super) fn record_applied_routed(&self, graph: &blue_data::project::LiveMixerRoutingGraph) {
        self.lock().applied_routed = Some(
            graph
                .sends
                .iter()
                .map(|send| (send.token, send.amount))
                .collect(),
        );
    }

    #[cfg(test)]
    fn lock(&self) -> std::sync::MutexGuard<'_, Desired> {
        self.desired().unwrap()
    }
}

/// Fold pending startup edits without losing an independent deferral
/// when Undo restores only the Mixer layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum StartupEdit {
    Current,
    Controls,
    Automation,
    Layout,
    Other,
}

pub(super) struct Live {
    pub(super) epoch: u64,
    pub(super) live_input: bool,
    catching_up: bool,
    /// The launcher accepts gates and controls during compilation, but
    /// never publishes an authored topology as part of that handover.
    held_layout: bool,
    /// The last handover or restoration successfully projected the
    /// original layout. Never set for an ordinary fallback pass.
    layout_ready: bool,
    /// Last queued handover projection, never a receipt. The worker may
    /// publish the first snapshot before the UI adopts a second one.
    handover_graph: Option<blue_data::project::LiveMixerRoutingGraph>,
    pub(super) ordinary_panners: bool,
    pub(super) plan: Arc<EnginePlan>,
    pub(super) applies: machine_apply::Applies,
    /// The Machine code last seen waiting for Apply to Audio.
    pub(super) offered: Vec<(String, u64)>,
    /// The projection of the last committed revision.
    state: Arc<EngineLiveState>,
    /// What the worker has been handed. A value the pass can't take yet
    /// stays behind here, so every later commit offers it again.
    conveyed: Arc<EngineLiveState>,
    /// The state with routed Sends for the current revision. It replaces
    /// `state` once the worker reports admitted routing, until a commit there.
    pub(super) routed: Option<mixer::RoutedState>,
    revision: u32,
    bindings_current: bool,
    queue: Queue,
}

impl Live {
    pub(super) fn new(plan: Arc<EnginePlan>, state: EngineLiveState) -> Self {
        Self {
            epoch: 0,
            live_input: false,
            catching_up: false,
            held_layout: false,
            layout_ready: false,
            handover_graph: None,
            revision: plan.revision,
            bindings_current: true,
            ordinary_panners: false,
            plan,
            applies: Default::default(),
            offered: Vec::new(),
            conveyed: Arc::new(state.clone()),
            state: Arc::new(state),
            routed: None,
            queue: Queue::default(),
        }
    }

    pub(super) fn new_live_input(
        plan: Arc<EnginePlan>,
        state: EngineLiveState,
        queue: Queue,
    ) -> Self {
        Self {
            epoch: 0,
            live_input: true,
            catching_up: false,
            held_layout: false,
            layout_ready: false,
            handover_graph: None,
            revision: plan.revision,
            bindings_current: true,
            ordinary_panners: false,
            plan,
            applies: Default::default(),
            offered: Vec::new(),
            conveyed: Arc::new(state.clone()),
            state: Arc::new(state),
            routed: None,
            queue,
        }
    }

    #[cfg(test)]
    pub(super) fn follows(&self, doc: &ProjectDocument) -> bool {
        self.revision == doc.revision()
    }

    /// Follow a revision that changes no control of this pass, sending
    /// whatever an earlier one could not.
    pub(super) fn advance(&mut self, doc: &ProjectDocument) {
        let _ = self.commit(doc, LiveEdit::ManagedInput);
    }

    /// Take the edits made while this pass was starting.
    pub(super) fn catch_up(&mut self, (document, deferred): (Box<ProjectDocument>, StartupEdit)) {
        // A sealed pass rejects changed documents before publication.
        // After publication the installed curve owns the amount. Release
        // it through the same writer as an edit after UI adoption.
        if deferred == StartupEdit::Automation && self.plan.requires_send_automation() {
            self.commit(&document, LiveEdit::Automation);
            return;
        }
        self.catching_up = true;
        self.advance(&document);
        self.catching_up = false;
        if let Ok(mut desired) = self.queue.desired() {
            desired.held_layout_notice = self.held_layout;
            if deferred == StartupEdit::Other
                || deferred == StartupEdit::Layout
                    && !desired.routing.as_ref().is_some_and(|r| r.is_dynamic())
            {
                desired.notice.get_or_insert_with(|| DEFERRED.to_owned());
            }
        }
    }

    /// Routing can be admitted after an edit. Until then its state follows
    /// the document. Afterwards every commit already uses the routed layout.
    /// `waiting` is the admission the caller's own state was built for.
    fn refresh_routed(&mut self, doc: &ProjectDocument, waiting: bool) {
        self.routed = self
            .routed
            .take()
            .filter(|_| waiting)
            .and_then(|(layout, _)| {
                let state = self
                    .queue
                    .projection(layout.live_state(&self.plan, doc))
                    .ok()?;
                Some((layout, Arc::new(state)))
            });
    }

    pub(super) fn queue(&self) -> Queue {
        self.queue.clone()
    }

    /// Whatever the pass cannot take stays in the project with a notice.
    /// Returns whether this edit raised one.
    fn commit(&mut self, doc: &ProjectDocument, kind: LiveEdit) -> bool {
        let mut earlier = {
            let Ok(mut desired) = self.queue.desired() else {
                return false;
            };
            desired.readback = None;
            desired.notice.take()
        };
        let checking_layout = self.catching_up || self.held_layout;
        self.layout_ready = false;
        let result = self.try_commit(doc, kind);
        if let Err(reason) = &result
            && self.queue.check().is_ok()
        {
            if kind == LiveEdit::Bypass
                && doc.document_id() == self.plan.document
                && doc.revision() > self.revision
            {
                self.remember_declined_bypass(doc);
            }
            // A copy made while bypassed has a confirmed placement but no
            // audible processor against which to check a declined enable.
            if matches!(
                kind,
                LiveEdit::Bypass
                    | LiveEdit::MixerStructure
                    | LiveEdit::MixerEffects
                    | LiveEdit::MixerRouting
                    | LiveEdit::Compiled
                    | LiveEdit::Mixed { .. }
            ) && doc.document_id() == self.plan.document
                && doc.revision() > self.revision
                && let Ok(mut desired) = self.queue.desired()
                && desired.epoch == self.epoch
                && matches!(desired.mixer, mixer::Mailbox::Active(_))
                && desired.tracks_insert_refusals()
            {
                // An invalid sibling can prevent building the whole image.
                // Removing it must not silently install the refused edit.
                desired.fence_unresolved_inserts(doc);
            }
            self.defer(doc, kind, reason);
        }
        let Ok(mut desired) = self.queue.desired() else {
            return false;
        };
        if !self.held_layout {
            desired.held_layout_notice = false;
        }
        // Only Post-only racks require an inserted owner to return to
        // Master. A source insert may have been installed there originally.
        if matches!(kind, LiveEdit::Bypass | LiveEdit::MixerEffects)
            && !desired.gate_owners.as_ref().is_some_and(|owners| {
                owners.supports_cold_placements()
                    || owners.warm_placement().is_some_and(|(site, _)| {
                        desired
                            .routing
                            .as_ref()
                            .is_some_and(|r| site != r.post_site)
                    })
            })
            && !(result.is_ok()
                && desired
                    .routed_queued
                    .as_ref()
                    .is_some_and(mixer::Routes::placed_inserts))
            && desired
                .audible_rack
                .as_ref()
                .is_some_and(|rack| rack.check_post_placement(doc).is_err())
        {
            desired.notice = Some(format!(
                "{DEFERRED} Master Post stays unchanged until the moved effect returns or playback restarts."
            ));
        }
        if desired.awaiting_transfer && self.plan.compiled_from(doc) {
            desired.awaiting_transfer = false;
        }
        // Undone back to what was compiled, nothing waits any more.
        // Some deferred notices go on to give their reason.
        let deferred =
            |notice: &str| notice.starts_with(DEFERRED) || notice.starts_with(SHARED_DEFERRED);
        if desired.notice.as_deref().is_some_and(deferred) && self.plan.compiled_from(doc) {
            desired.notice = None;
        }
        if earlier.as_deref().is_some_and(deferred) && self.plan.compiled_from(doc) {
            earlier = None;
        }
        let waits = desired.notice.is_some();
        self.layout_ready = checking_layout
            && self.live_input
            && !self.held_layout
            && result.is_ok()
            && !waits
            && desired
                .routing
                .as_ref()
                .is_some_and(|layout| layout.is_dynamic());
        if !waits {
            desired.notice = earlier;
        }
        if desired.notice.is_some() {
            desired.waits = doc.revision();
        }
        waits
    }

    fn project(
        &self,
        doc: &ProjectDocument,
        routing: Option<&blue_data::project::LiveMixerRoutingStartup>,
    ) -> Result<EngineLiveState, blue_data::project::LiveControlError> {
        self.queue.projection(match routing {
            Some(layout) => layout.installed_controls(&self.plan, doc),
            None if self.ordinary_panners => self.plan.ordinary_running_state(doc),
            None => self.plan.running_state(doc),
        })
    }

    /// Advance the document fence past an edit that has no write. Nothing is
    /// marked as handed over, so the next commit offers it again.
    fn defer(&mut self, doc: &ProjectDocument, kind: LiveEdit, reason: &str) {
        if doc.document_id() != self.plan.document {
            return;
        }
        let routing = self.queue.routing();
        let next = self.project(doc, routing.as_deref());
        if self.queue.check().is_err() {
            return;
        }
        self.bindings_current = next.is_ok();
        self.refresh_routed(doc, routing.is_none());
        if self.queue.check().is_err() {
            return;
        }
        let deferred_manual = routing.as_ref().is_some_and(|layout| layout.is_dynamic())
            && matches!(
                kind,
                LiveEdit::Manual | LiveEdit::MixerSendAmount | LiveEdit::Mixed { .. }
            )
            && match &next {
                Ok(next) => self.state.deferred_dynamic_manual_to(next),
                Err(_) => self.state.unprojected_dynamic_manual_to(doc),
            };
        let route_edit = matches!(
            kind,
            LiveEdit::MixerStructure | LiveEdit::MixerRouting | LiveEdit::MixerSendEnabled
        );
        // An assignment can have been refused before this edit, or finish
        // while it is projected. Its authored lane still blocks strict routing.
        let authored_lane = route_edit
            && routing.as_ref().is_some_and(|r| r.is_dynamic())
            && doc.mixer_snapshot().channels.iter().any(|c| {
                c.kind == blue_data::project::MixerChannelKind::Submix
                    && (c.level_automated || c.pan_automated[0])
                    || c.pre
                        .iter()
                        .chain(&c.post)
                        .any(|entry| entry.send.as_ref().is_some_and(|s| s.amount_automated))
            });
        let state = self.state.at_revision(doc.revision());
        // The notice below covers this edit, so a later one needn't repeat it.
        self.state = Arc::new(match &next {
            Ok(next) => state.told(next),
            Err(_) => state,
        });
        self.revision = doc.revision();
        let Ok(mut desired) = self.queue.desired() else {
            return;
        };
        desired.changed |= desired.preview.take().is_some();
        if routing.is_some_and(|r| r.is_dynamic()) {
            desired.dynamic_floor = doc.revision();
            // An unadmitted attachment can outlive its last curve. Do not
            // allow the next strict graph to publish it with a fader edit.
            if route_edit && (authored_lane || desired.dynamic_lanes.has_writers()) {
                desired
                    .dynamic_lanes
                    .deferred_topology
                    .get_or_insert(doc.revision());
            }
            if deferred_manual {
                desired.dynamic_lanes.defer_manual(doc.revision());
            } else {
                desired.dynamic_lanes.restrict();
            }
            desired.dynamic_controls = None;
            desired.routed_queued = None;
        }
        let message = if desired.shared_routes.is_some() {
            SHARED_DEFERRED
        } else {
            DEFERRED
        };
        desired.notice = Some(format!("{message} {reason}"));
    }

    fn try_commit(&mut self, doc: &ProjectDocument, kind: LiveEdit) -> Result<(), String> {
        // A pending cold Master edit follows the same negotiation as a
        // source insertion. Keep the ordinary fallback notice on refusal.
        let pending_insert = kind == LiveEdit::MixerEffects
            && self.routed.as_ref().is_some_and(|(layout, _)| {
                doc.live_mixer_routing_update(layout)
                    .is_ok_and(|c| !c.cold_placements().is_empty())
            });
        let routing = {
            let mut desired = self.queue.desired()?;
            // These two commands have no ordinary write. Admission will
            // consume the snapshot or retain the existing fallback notice.
            if desired.awaiting_mixer && pending_insert {
                drop(desired);
                return self.try_commit_with_routing(doc, LiveEdit::MixerStructure, None);
            }
            if desired.awaiting_mixer
                && matches!(kind, LiveEdit::MixerEffects | LiveEdit::MixerRouting)
            {
                let previous_switch = desired.has_new_switch();
                desired.remember_mixer(doc, kind, previous_switch);
                return Err("The live mixer has not been admitted yet.".into());
            }
            desired.routing.clone()
        };
        self.try_commit_with_routing(doc, kind, routing)
    }

    fn try_commit_with_routing(
        &mut self,
        doc: &ProjectDocument,
        original: LiveEdit,
        routing: Option<Arc<blue_data::project::LiveMixerRoutingStartup>>,
    ) -> Result<(), String> {
        let waiting = routing.is_none();
        let dynamic = routing.as_ref().is_some_and(|r| r.is_dynamic());
        let was_held = self.held_layout;
        if dynamic
            && self.live_input
            && (self.catching_up || self.held_layout)
            && doc.document_id() == self.plan.document
            && doc.revision() >= self.revision
        {
            // Match the actual admitted owners and tap, including a saved
            // Send. Ordinary faders cannot release an unconfirmed layout.
            self.held_layout = !routing
                .as_ref()
                .is_some_and(|layout| layout.matches_shared_startup_layout(doc));
        }
        // A restored compiled strip may bring its own pending attenuation
        // and mute. Order them together just as during initial adoption.
        let restoring = was_held
            && !self.held_layout
            && !self.catching_up
            && matches!(
                original,
                LiveEdit::MixerStructure
                    | LiveEdit::MixerRouting
                    | LiveEdit::MixerSendEnabled
                    | LiveEdit::Mixed { routes: true, .. }
            );
        let kind = match original {
            _ if restoring => LiveEdit::ManagedInput,
            LiveEdit::MixerStructure if dynamic => LiveEdit::MixerRouting,
            LiveEdit::MixerStructure => LiveEdit::Compiled,
            kind => kind,
        };
        let mixer_only = match kind {
            LiveEdit::MixerEffects | LiveEdit::MixerRouting => true,
            LiveEdit::Gates | LiveEdit::MixerSendAmount | LiveEdit::MixerSendEnabled => {
                routing.is_some()
            }
            LiveEdit::Bypass => routing.is_some(),
            _ => false,
        };
        let parallel = routing
            .as_ref()
            .filter(|_| {
                dynamic
                    && matches!(
                        original,
                        LiveEdit::MixerStructure
                            | LiveEdit::MixerRouting
                            | LiveEdit::MixerSendAmount
                            | LiveEdit::MixerSendEnabled
                            | LiveEdit::Manual
                    )
            })
            .and_then(|layout| self.parallel_route(doc, layout));
        if mixer_only {
            return self.commit_mixer(doc, kind, parallel);
        }
        // Unsupported routing engines use the ordinary compiled amount channel.
        let kind = if kind == LiveEdit::MixerSendAmount {
            LiveEdit::Manual
        } else {
            kind
        };
        let (next, parallel_routes) = match parallel {
            Some((next, candidate)) => (next, Some(candidate)),
            None => (
                self.project(doc, routing.as_deref())
                    .map_err(|e| e.to_string())?,
                None,
            ),
        };
        // What this edit changed decides the notice and the automation group.
        // What is written follows from all that the pass still lacks.
        let change = self
            .queue
            .projection(self.state.update_for_edit(&next, kind))
            .map_err(|e| e.to_string())?;
        let owners = self
            .queue
            .projection(self.state.changed_automation_ids(&next))
            .map_err(|e| e.to_string())?;
        // installed_controls binds the admitted shared layout to project beats.
        // Only the separate proposal above can retain already confirmed lanes.
        let lane = if dynamic && kind == LiveEdit::Automation {
            self.dynamic_automation(&next, &owners, doc)?
        } else {
            None
        };
        let automation = (!owners.is_empty() && lane.is_none()).then(|| {
            let proposal = self
                .queue
                .projection(self.state.automation_updates_to(&next))
                .map_err(|e| e.to_string());
            (owners, proposal)
        });
        let serves = self.queue.desired()?.machine.serves;
        let waiting_code: Vec<_> = if serves {
            (self.plan.pending_machines(doc).into_iter())
                .filter_map(|target| {
                    let mark = self.plan.machine_mark(doc, &target)?;
                    Some((target, mark))
                })
                .collect()
        } else {
            Vec::new()
        };
        // Whether this edit left a Machine with code it didn't have waiting.
        let offers = waiting_code.iter().any(|code| !self.offered.contains(code));
        let sounding = self.queue.desired()?.left_out.clone();
        let left_out = sounding
            .as_deref()
            .unwrap_or(&self.plan)
            .switches_on_left_out(&self.state, &next);
        // A saved Subchannel keeps its compiled fader even when removed
        // during playback. An unrelated Master edit must not discard the
        // comparison value that Undo will need when the owner returns.
        let saved_layout = self.live_input
            && dynamic
            && routing.as_ref().is_some_and(|r| !r.graph.sends.is_empty());
        let (mut delta, conveyed) = self
            .queue
            .projection(if self.held_layout || saved_layout {
                self.conveyed.advance_held_mixer_to(&next, &self.plan)
            } else {
                self.conveyed.advance_to(&next)
            })
            .map_err(|e| e.to_string())?;
        // Only this edit's knobs are worth a word, not all that stay unsaid.
        delta.curved = change.curved;
        // Only the dedicated structure edit may defer its status. A
        // Compiled or mixed revision can have unrelated inaudible edits.
        let transfer = waiting
            && original == LiveEdit::MixerStructure
            && self.routed.as_ref().is_some_and(|(layout, _)| {
                layout.is_dynamic()
                    && doc
                        .live_mixer_routing_update(layout)
                        .is_ok_and(|candidate| {
                            candidate.warm_transfer().is_some()
                                || !candidate.cold_placements().is_empty()
                        })
            });
        self.refresh_routed(doc, waiting);
        // A step that may also switch gates or Sends needs the route owner.
        let structural = matches!(kind, LiveEdit::Compiled | LiveEdit::Mixed { .. });
        // New Subchannel levels have no channel in the compiled orchestra.
        // Keep ordinary writes when the current graph cannot be admitted.
        let dynamic_level = dynamic && kind == LiveEdit::Manual
            // Compiled faders on a reopened mix have their own writer.
            // Never resend a saved amount just because a fader moved.
            && (!saved_layout || self.state.unprojected_dynamic_manual_to(doc));
        let routes = parallel_routes.or_else(|| {
            routing
                .as_deref()
                .filter(|_| !self.held_layout && (structural || dynamic_level))
                .and_then(|layout| self.strict_routes(layout, doc))
        });
        let deferred_manual = dynamic
            && (dynamic_level || matches!(kind, LiveEdit::Mixed { .. }))
            && routes.is_none()
            // A strict projection can be valid on its own but still barred
            // by a refused attachment. Check the actual amount delta, so
            // compiled strip writes continue without publishing that graph.
            && (self.state.deferred_dynamic_manual_to(&next)
                || {
                    let topology_refused = self.queue.desired()?.dynamic_lanes.deferred_topology.is_some();
                    topology_refused && self.state.unprojected_dynamic_manual_to(doc)
                });
        let republish = structural || dynamic_level && routes.is_some();
        let switches_changed =
            dynamic && structural && routes.is_none() && self.state.mixer_switches_changed(&next);
        let rack = mixer::queued_rack(&self.queue, doc, routes.as_ref());
        let assignment_change = kind == LiveEdit::Compiled
            && !self.live_input
            && routing
                .as_ref()
                .is_some_and(|layout| layout.assignment_layout_changed(doc));
        let switches = self.live_input
            && kind == LiveEdit::ManagedInput
            && dynamic
            && if self.catching_up || restoring {
                self.conveyed.mixer_switches_changed(&next)
            } else {
                self.state.mixer_switches_changed(&next)
            };
        let startup_route = routing
            .as_deref()
            .filter(|_| dynamic && self.live_input && (switches || self.catching_up || restoring))
            .map(|layout| self.handover_candidate(layout, doc, switches, restoring))
            .transpose()?
            .flatten();
        let mut desired = self.queue.desired()?;
        // Admission may have filtered the old control queue while we were
        // projecting. Nothing from this edit has been published yet. Redo
        // the projection once with the admitted owner, outside the lock.
        if waiting && let Some(admitted) = desired.routing.clone() {
            drop(desired);
            return self.try_commit_with_routing(doc, original, Some(admitted));
        }
        // The next loop pass takes the same queue.
        self.epoch = desired.epoch;
        let mut edits = Vec::new();
        // Presentation-only edits advance the document fence, but can
        // never leave a pass waiting for an audio receipt.
        if let Some(lane) = lane {
            if lane.iter().all(|c| c.epoch == desired.epoch) {
                edits.push(Pending::DynamicAutomation(lane));
            } else {
                // The preceding pass ended while the model projected this lane.
                desired.notice = Some(DEFERRED.into());
            }
        }
        if let Some((owners, proposal)) = automation
            && !matches!(&proposal, Ok(values) if values.is_empty())
        {
            edits.push(Pending::Automation(doc.revision(), owners, proposal));
        }
        let startup_gates = self.live_input && self.catching_up && waiting && delta.gates.is_some();
        if !delta.values.is_empty() || delta.gates.is_some() || !delta.curved.is_empty() {
            edits.push(Pending::Controls(delta));
        }
        // Reserve one slot for each deferred gate image and one for the
        // final mixer image. A control must never pass a startup mute.
        // A merge below may add the *new* gate to the last value batch.
        // Capture its predecessor while it still identifies the old edit.
        let previous_switch = desired.has_new_switch();
        let reserve = if desired.awaiting_mixer {
            1 + desired.admission_switches.len() + usize::from(previous_switch)
        } else {
            0
        };
        if desired.pending.len() + edits.len() + reserve + usize::from(startup_route.is_some())
            > 128
            && (startup_route.is_some() || !merge_values(&mut desired, &mut edits))
        {
            if republish {
                desired.fence_unresolved_inserts(doc);
            }
            return Err("Too many pending live controls.".into());
        }
        if let (Some(layout), Some(candidate)) = (&routing, startup_route) {
            if !(self.catching_up || restoring && desired.dynamic_pending) {
                self.handover_graph = None;
            }
            let projected =
                desired.handover_routes(layout, doc, &mut edits, switches, candidate, self)?;
            if self.catching_up {
                self.handover_graph = Some(projected);
            }
        }
        desired.shared_gate_batch |= startup_gates;
        let negotiating = desired.awaiting_mixer && transfer && edits.is_empty();
        if desired.awaiting_mixer && original == LiveEdit::MixerStructure {
            desired.awaiting_transfer = negotiating;
        }
        desired.remember_mixer(doc, original, previous_switch);
        self.revision = doc.revision();
        self.bindings_current = true;
        self.state = Arc::new(next);
        self.conveyed = Arc::new(conveyed);
        self.offered = waiting_code;
        desired.changed |= desired.preview.take().is_some();
        let transfers_return = kind == LiveEdit::Compiled
            && routes
                .as_ref()
                .is_some_and(|r| r.transfers_return(desired.routed_queued.as_ref()));
        if kind == LiveEdit::Compiled && offers {
            desired.notice = Some(format!(
                "{DEFERRED}\nApply to Audio in the Machine editor sends instrument changes now."
            ));
        } else if assignment_change {
            desired.notice = Some(assignment_notice());
        } else if (!negotiating
            && ((needs_replay(kind) && !transfers_return)
                // A grouped restore may include unrelated compiled edits.
                || restoring && matches!(original, LiveEdit::Mixed { structural: true, .. })
                || change.deferred.is_some()))
            || kind == LiveEdit::Clips && self.live_input
            || left_out
        {
            desired.notice = Some(DEFERRED.into());
        }
        // A manual fader may have been projected for preview while its
        // curve or graph was awaiting a receipt. Do not let a later whole
        // route publication silently install that deferred amount.
        if deferred_manual {
            desired.notice = Some(
                if self.live_input {
                    SHARED_DEFERRED
                } else {
                    DEFERRED
                }
                .into(),
            );
            desired.dynamic_lanes.defer_manual(doc.revision());
            desired.dynamic_floor = doc.revision();
            desired.dynamic_controls = None;
            desired.routed_queued = None;
        }
        // Without an admitted route owner its parts wait.
        let inserts = matches!(desired.mixer, mixer::Mailbox::Active(_));
        if routing.is_none()
            && let LiveEdit::Mixed {
                routes, effects, ..
            } = kind
            && (routes || effects && !inserts)
        {
            desired.notice = Some(DEFERRED.into());
        }
        // A Master Post bypass also belongs to the fixed mixer's effects.
        if routing.is_some() && republish {
            desired.rack_queued = Some(rack);
        } else if (kind == LiveEdit::Bypass || republish && routing.is_none())
            && matches!(desired.mixer, mixer::Mailbox::Active(_))
            && desired.rack_queued.as_ref() != Some(&rack)
        {
            desired.rack_queued = Some(rack);
            desired
                .mixer_revision
                .store(doc.revision(), Ordering::Release);
            desired.mixer = mixer::Mailbox::Active(Some(Box::new(doc.clone())));
            desired.changed = true;
        }
        if edits.is_empty() {
            if republish && let Some(layout) = routing {
                desired.publish_routes(layout, doc, routes, switches_changed)?;
            }
            return Ok(());
        }
        // Controls and route/gate changes share their audible order. Future
        // route edits must not supersede a route on the other side of this write.
        desired.routing_fence = None;
        for edit in &edits {
            if let Pending::DynamicAutomation(request) = edit
                && let [change] = request.as_slice()
            {
                desired.dynamic_lanes.reserve(change);
            }
        }
        desired.pending.extend(edits);
        desired.changed = true;
        if republish && let Some(layout) = routing {
            desired.publish_routes(layout, doc, routes, switches_changed)?;
        }
        Ok(())
    }
}

/// A full queue folds a lone value batch into the one before it. Adjacent
/// batches without gates keep their order.
fn merge_values(desired: &mut Desired, edits: &mut Vec<Pending>) -> bool {
    let [Pending::Controls(next)] = edits.as_mut_slice() else {
        return false;
    };
    let Some(Pending::Controls(last)) = desired.pending.back_mut() else {
        return false;
    };
    if last.gates.is_some() {
        return false;
    }
    last.values
        .retain(|old| !next.values.iter().any(|new| new.channel == old.channel));
    last.values.append(&mut next.values);
    last.curved.append(&mut next.curved);
    last.gates = next.gates.take();
    edits.clear();
    true
}

/// A gesture can never follow a control into a new project, revision or run.
/// Dropping a superseded lease cannot restore over a newer committed value.
pub(crate) struct Preview {
    identity: Arc<()>,
    dynamic: bool,
    queue: Weak<Mutex<Desired>>,
    failed: Arc<AtomicBool>,
    state: Arc<EngineLiveState>,
    routing: Option<Arc<blue_data::project::LiveMixerRoutingStartup>>,
}

fn resolve(
    queue: &Queue,
    state: &EngineLiveState,
    routing: Option<&blue_data::project::LiveMixerRoutingStartup>,
    targets: Vec<Target>,
) -> Option<(Values, RoutedValues)> {
    if targets.is_empty() || targets.len() > 256 {
        return None;
    }
    let mut values = Values::new();
    let mut routed = RoutedValues::new();
    for (owner, id, value) in targets {
        if let Some(token) = routing.and_then(|startup| startup.send_token(&owner)) {
            let value = queue
                .projection(state.send_preview(&owner, &id, value))
                .ok()?;
            if routed.insert(token, value).is_some() {
                return None;
            }
        } else {
            for value in queue
                .projection(state.preview_values(&owner, &id, value))
                .ok()?
            {
                if values.insert(value.channel.clone(), value).is_some() {
                    return None;
                }
            }
        }
    }
    Some((values, routed))
}

impl Preview {
    pub(crate) fn update(&self, targets: Vec<Target>) -> bool {
        let Some(queue) = self.queue.upgrade() else {
            return false;
        };
        let queue = Queue(queue, self.failed.clone());
        if self.dynamic {
            let [(owner, id, value)] = targets.as_slice() else {
                return false;
            };
            let Ok(mut desired) = queue.desired() else {
                return false;
            };
            let Some(current) = desired.preview.as_mut() else {
                return false;
            };
            let Some(drag) = &mut current.dynamic else {
                return false;
            };
            let target = drag.control.target();
            if !Arc::ptr_eq(&current.identity, &self.identity)
                || &target.owner != owner
                || &target.parameter_id != id
                || !target.accepts(*value)
            {
                return false;
            }
            drag.value = *value;
            desired.changed = true;
            return true;
        }
        let Some((values, routed)) = resolve(&queue, &self.state, self.routing.as_deref(), targets)
        else {
            return false;
        };
        let Ok(mut desired) = queue.desired() else {
            return false;
        };
        let Some(current) = desired.preview.as_mut() else {
            return false;
        };
        if !Arc::ptr_eq(&current.identity, &self.identity)
            || !current.values.keys().eq(values.keys())
            || !current.routed.keys().eq(routed.keys())
        {
            return false;
        }
        current.values = values;
        current.routed = routed;
        desired.changed = true;
        true
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let Some(queue) = self.queue.upgrade() else {
            return;
        };
        let queue = Queue(queue, self.failed.clone());
        let Ok(mut desired) = queue.desired() else {
            return;
        };
        if desired
            .preview
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(&p.identity, &self.identity))
        {
            desired.preview = None;
            desired.changed = true;
        }
    }
}

impl Player {
    pub(crate) fn preview(
        &self,
        document: &str,
        revision: u32,
        targets: Vec<Target>,
    ) -> Option<Preview> {
        let live = self.live.as_ref()?;
        let ready = if live.live_input {
            self.clips_status().is_some_and(|s| s.input.ready())
        } else {
            !self.clips_active() && self.position.is_some()
        };
        if !live.bindings_current
            || !ready
            || live.plan.document != document
            || live.revision != revision
        {
            return None;
        }
        let routing = live.queue.routing();
        let state = match &live.routed {
            Some((_, routed)) if routing.is_some() => routed,
            _ => &live.state,
        };
        let identity = Arc::new(());
        // A Mixer drag addresses exactly one parameter. Resolve it against
        // the immutable control list issued by this running engine.
        let dynamic = match targets.as_slice() {
            [(owner, id, value)]
                if routing.as_ref().is_some_and(|r| r.is_dynamic())
                    && state.dynamic_preview(owner, id, *value) =>
            {
                Some((owner.clone(), id.clone(), *value))
            }
            _ => None,
        };
        let (values, routed) = if dynamic.is_some() {
            (Values::new(), RoutedValues::new())
        } else {
            resolve(&live.queue, state, routing.as_deref(), targets)?
        };
        let mut desired = live.queue.desired().ok()?;
        if desired.epoch != live.epoch {
            return None;
        }
        let dynamic = if let Some((owner, id, value)) = dynamic {
            if live.held_layout
                || desired.dynamic_pending
                || desired.dynamic_lanes.locked(&id)
                || !matches!(desired.mixer, mixer::Mailbox::Active(_))
            {
                return None;
            }
            let control = desired
                .dynamic_controls
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|c| {
                    let target = c.target();
                    target.owner == owner && target.parameter_id == id
                })
                .or_else(|| desired.dynamic_lanes.released(&owner, &id))?;
            Some(Drag {
                identity: identity.clone(),
                control: control.clone(),
                value,
                committed: control.target().amount,
            })
        } else {
            None
        };
        let is_dynamic = dynamic.is_some();
        desired.preview = Some(Overlay {
            dynamic,
            identity: identity.clone(),
            values,
            routed,
        });
        desired.changed = true;
        Some(Preview {
            identity,
            dynamic: is_dynamic,
            queue: Arc::downgrade(&live.queue.0),
            failed: live.queue.1.clone(),
            state: state.clone(),
            routing,
        })
    }

    fn retire_unavailable_live(&mut self) -> bool {
        if let Some(live) = &self.live
            && let Err(reason) = live.queue.check()
        {
            self.fail_live(reason);
            return true;
        }
        false
    }

    /// Unsupported edits wait for the next Play. An untrusted run stops
    /// without reverting the edit, undo or redo that exposed the fault.
    pub(crate) fn reconcile(
        &mut self,
        edit: Option<(&ProjectDocument, LiveEdit)>,
    ) -> Option<&'static str> {
        if let Some(startup) = self.startup_recovery() {
            startup.close();
        }
        let Some((document, kind)) = edit else {
            self.stop();
            return None;
        };
        if self.retire_unavailable_live() {
            return None;
        }
        // A Score being prepared takes it once it has started.
        if self.keeps_edits() {
            self.keep_edit(kind);
            let audible = !matches!(
                kind,
                LiveEdit::Stored | LiveEdit::Preference | LiveEdit::ManagedInput | LiveEdit::Clips
            );
            return audible.then_some(DEFERRED);
        }
        if self.live.is_none() {
            self.adopt_live_input();
        }
        if matches!(kind, LiveEdit::ManagedInput | LiveEdit::Preference)
            && self.accept_input_revision(document, kind)
        {
            if let Some(live) = self.live.as_mut()
                && live.live_input
            {
                live.advance(document);
                self.retire_unavailable_live();
            }
            return None;
        }
        // Without a powered input a saved preference is an edit no pass hears.
        let mut kind = match kind {
            LiveEdit::Preference => LiveEdit::Stored,
            kind => kind,
        };
        if kind == LiveEdit::Compiled && self.queue_owner_change(document) {
            // Undo can also remove the last deferred edit. Only the exact
            // startup state clears that notice. The owner still needs its
            // separate acknowledgement before it is reported as restored.
            if self.settle_compiled(document) {
                self.retract_deferred();
            }
            if let Some(live) = &mut self.live {
                live.advance(document);
                self.retire_unavailable_live();
            }
            return Some(UNCONFIRMED);
        }
        // Orchestra text is a project edit, even on an eligible pass. Only
        // Apply to Audio can publish a body, after this revision is observed.
        if kind == LiveEdit::Orchestra {
            if self.observe_orchestra_edit(document) {
                // Keep other replay obligations intact. An eligible body has
                // its own Modified indication and needs no Output notice.
                if let Some(live) = &mut self.live {
                    live.advance(document);
                    self.retire_unavailable_live();
                }
                // Return a receipt for the editing client without taking focus
                // from the composer to open Output.
                return Some(ORCHESTRA_PENDING);
            }
            kind = LiveEdit::Compiled;
        }
        if kind == LiveEdit::ScheduledNoteMove {
            if !self.clips_active()
                && matches!(self.submit_scheduled_edit(document, kind), Some(Ok(())))
            {
                return Some(UNCONFIRMED);
            }
            if self.failed {
                return None;
            }
            kind = LiveEdit::Compiled;
        }
        self.apply_edit(document, kind)
    }

    /// Project Audio compiles while edits continue. Its pass starts behind
    /// them, so hand it the newest revision as it arrives.
    pub(super) fn adopt_live_input(&mut self) {
        let Some((mut live, unheard)) = self.take_live_input_ready() else {
            if self.drop_held_live_edits() {
                self.note_deferred();
            }
            return;
        };
        if let Some(unheard) = unheard {
            live.catch_up(unheard);
        }
        // A switch can normally cross startup as a control. Only admission
        // can tell whether it changed a saved attachment and needs replay.
        if live.held_layout {
            self.mark_layout_waiting();
        } else if live.layout_ready {
            self.settle_layout();
        }
        self.live = Some(live);
        self.retire_unavailable_live();
    }

    fn apply_edit(&mut self, document: &ProjectDocument, kind: LiveEdit) -> Option<&'static str> {
        #[cfg(test)]
        if let Some(watch) = &self.test_watch {
            watch.store(true, Ordering::Release);
        }
        if self.live.is_none() && self.server.is_none() && self.run.is_none() {
            return None;
        }
        let clips = self.clips_status().map(|status| {
            (
                status.document == document.document_id(),
                status.input.ready() && status.revision < document.revision(),
            )
        });
        // Dormant clips are no part of a Score pass.
        let kind = match kind {
            LiveEdit::Clips if clips.is_none() => LiveEdit::Stored,
            kind => kind,
        };
        // A pass still compiling takes the edit when it is ready.
        let held = self.live.is_none() && self.holds_live_edits();
        let live_clips = !held && self.has_clip_refresher();
        let current = self.settle_compiled(document);
        if current {
            self.retract_deferred();
        }
        let inaudible = matches!(kind, LiveEdit::Stored | LiveEdit::ManagedInput);
        // Clip edits on a live launcher graph refresh on the background worker
        // and only show the next-Play notice if a clip fails, needs a script,
        // mismatches the graph, exceeds a limit, or is rejected by the engine.
        if kind == LiveEdit::Clips && live_clips {
            self.queue_clip_refresh(document);
            if let Some(live) = self.live.as_mut() {
                live.advance(document);
            }
            if self.retire_unavailable_live() {
                return None;
            }
            if let Some((true, _)) = clips {
                self.advance_live_input_revision(
                    document,
                    if current {
                        StartupEdit::Current
                    } else {
                        StartupEdit::Controls
                    },
                );
            }
            if let Some(run) = &self.server {
                run.catch_up(document, kind);
            }
            return None;
        }
        // Removed clips (ClearCell, SetStop, RemoveScene, Undo of CreateClip)
        // classify as Stored; refresh the clip graph without marking waiting.
        if kind == LiveEdit::Stored && live_clips {
            self.queue_clip_refresh(document);
        }
        // The session compiling now may already be past what it can't be told.
        let missed = held && !current && !inaudible && !handed_over(kind);
        let mut waits = (needs_replay(kind) || missed) && !current;
        let written = match self.live.as_mut() {
            Some(live) => {
                if live.plan.document != document.document_id() {
                    return None;
                }
                waits = live.commit(document, kind);
                clips.is_none_or(|(_, ready)| live.live_input && ready)
            }
            None => false,
        };
        if self.retire_unavailable_live() {
            return None;
        }
        if self.live.as_ref().is_some_and(|live| live.layout_ready) {
            self.settle_layout();
        }
        match clips {
            Some((true, _)) => {
                let deferred = needs_replay(kind) || missed;
                self.advance_live_input_revision(
                    document,
                    if current {
                        StartupEdit::Current
                    } else if kind == LiveEdit::Automation {
                        StartupEdit::Automation
                    } else if !deferred {
                        StartupEdit::Controls
                    } else if matches!(kind, LiveEdit::MixerStructure | LiveEdit::MixerRouting) {
                        StartupEdit::Layout
                    } else {
                        StartupEdit::Other
                    },
                );
            }
            Some((false, _)) => return None,
            None => {}
        }
        // Edits that may touch a shared library object, Track note processor,
        // instrument identity, or tempo still trigger a background clip refresh.
        // A mixed run qualifies the entire graph. Even a ManagedInput edit
        // can add or remove a Blue Live cell. Supersede pending preparation
        // for every mixed revision (Clips and Stored were queued above).
        if live_clips
            && kind != LiveEdit::Stored
            && (self.audio_bin_active()
                || matches!(
                    kind,
                    LiveEdit::Compiled | LiveEdit::Orchestra | LiveEdit::ScheduledNoteMove
                ))
        {
            self.queue_clip_refresh(document);
        }
        // A shared schedule shares this history's revisions.
        if let Some(run) = &self.server {
            run.catch_up(document, kind);
        }
        let unheard = !written && !held && !inaudible && !current;
        if unheard {
            self.note_deferred();
        } else if waits && !current {
            if held && matches!(kind, LiveEdit::MixerStructure | LiveEdit::MixerRouting) {
                self.mark_layout_waiting();
            } else {
                self.mark_waiting();
            }
        }
        (waits || unheard).then_some(DEFERRED)
    }

    /// Nothing waits any more, so a notice that still says so goes.
    pub(super) fn retract_deferred(&mut self) {
        let retracted = self
            .log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retract(DEFERRED);
        if retracted {
            self.new_notice = false;
            self.refresh_messages();
        }
    }

    pub(super) fn notify_clip_deferred(&mut self) {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice(DEFERRED.into());
        self.new_notice = true;
        self.refresh_messages();
    }

    pub(crate) fn note_deferred(&mut self) {
        self.mark_waiting();
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice(DEFERRED.into());
        self.new_notice = true;
        self.refresh_messages();
    }

    pub(crate) fn meter_matches(
        &self,
        layout: &MeterLayout,
        document: &str,
        revision: u32,
    ) -> bool {
        layout.document() == document
            && (layout.revision() == revision
                || self.live.as_ref().is_some_and(|live| {
                    live.plan.document == document
                        && live.plan.revision == layout.revision()
                        && live.revision == revision
                })
                || self.launcher_keeps_meters(layout.revision(), document, revision))
    }

    #[cfg(test)]
    pub(crate) fn enable_preview_test(&mut self, doc: &ProjectDocument) {
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(doc).unwrap();
        self.live = Some(Live::new(plan, state));
        self.position = Some(0.5);
    }

    /// Drain what waits for the worker: the channels and values written, and
    /// how many gate or route changes and curve changes.
    #[cfg(test)]
    pub(crate) fn take_written(&self) -> (Vec<(String, f64)>, usize, usize) {
        let live = self.live.as_ref().expect("a writer");
        let pending = std::mem::take(&mut live.queue.lock().pending);
        let (mut values, mut gates, mut curves) = (Vec::new(), 0, 0);
        for edit in pending {
            match edit {
                Pending::Controls(update) => {
                    gates += usize::from(update.gates.is_some());
                    values.extend(update.values.into_iter().map(|v| (v.channel, v.value)));
                }
                Pending::Routing(_) => gates += 1,
                Pending::Automation(..) | Pending::DynamicAutomation(_) => curves += 1,
            }
        }
        (values, gates, curves)
    }

    #[cfg(test)]
    pub(crate) fn take_single_route(&self) -> bool {
        let pending =
            std::mem::take(&mut self.live.as_ref().expect("a writer").queue.lock().pending);
        pending.len() == 1 && matches!(pending.front(), Some(Pending::Routing(_)))
    }

    /// Drain the gate vectors waiting for the worker.
    #[cfg(test)]
    pub(crate) fn take_gate_writes(&self) -> Vec<Vec<u8>> {
        let Some(live) = self.live.as_ref() else {
            return vec![];
        };
        let pending = std::mem::take(&mut live.queue.lock().pending);
        pending
            .into_iter()
            .filter_map(|edit| match edit {
                Pending::Controls(update) => update.gates,
                _ => None,
            })
            .collect()
    }

    /// Committed control batches waiting for the worker, by parameter.
    /// `None` once no performance can take them.
    #[cfg(test)]
    pub(crate) fn take_committed_values(&self) -> Option<Vec<Vec<(String, f64)>>> {
        let live = self.live.as_ref()?;
        let pending = std::mem::take(&mut live.queue.lock().pending);
        Some(
            pending
                .into_iter()
                .map(|edit| match edit {
                    Pending::Controls(update) => update
                        .values
                        .into_iter()
                        .map(|v| (v.parameter_id, v.value))
                        .collect(),
                    _ => panic!("expected control batches only"),
                })
                .collect(),
        )
    }

    #[cfg(test)]
    pub(crate) fn preview_values(&self) -> Vec<Target> {
        self.live
            .as_ref()
            .map(|live| {
                live.queue
                    .lock()
                    .preview
                    .as_ref()
                    .map(|v| {
                        v.values
                            .values()
                            .map(|v| (v.owner.clone(), v.parameter_id.clone(), v.value))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub(super) struct Delivery {
    dynamic: Option<Drag<DynamicMixerControl>>,
    confirmed_dynamic: BTreeMap<String, dynamic_automation::Change>,
    failed_dynamic_releases: automation::Group,
    sounding: Values,
    committed: Values,
    /// Last accepted non-preview gains while the authored bypass awaits
    /// confirmation. A cancelled quiet preview must be able to return here.
    bypass_limits: Values,
    sounding_routed: RoutedValues,
    committed_routed: RoutedValues,
    /// Drains since a refusal in which no Send could be restored.
    refused: Option<u8>,
    /// Consecutive declined value restores.
    stalled: u8,
    gates: Option<Vec<u8>>,
    /// The confirmed owner of each lane the pass has taken over or released.
    confirmed: BTreeMap<String, EngineAutomationValue>,
    // A curve was removed, but its held value did not land. The current
    // pass keeps playing with that channel reserved and no repeat seed.
    unconfirmed_holds: std::collections::BTreeSet<String>,
    deferred: Vec<automation::Group>,
    /// Released channels, whose sounding value is wherever the curve left it.
    unknown: std::collections::BTreeSet<String>,
    /// An automation handoff landed while another preview restoration
    /// was declined. A transient preview cannot release this fence.
    pending_restore: bool,
    /// A committed level was declined, so no gate may open.
    held_back: bool,
    /// The newest gate vector not yet sounding: declined, or waiting behind
    /// that level.
    wanted_gates: Option<Vec<u8>>,
    /// Declined values, offered again with the next batch of any control.
    declined: Values,
}

enum Write {
    DynamicAutomation(
        blue_data::project::DynamicMixerTarget,
        Option<blue_host::engine::Curve>,
    ),
    Delete(String),
    Automation(Vec<AutomationUpdate>),
    Create(Vec<AutomationUpdate>),
    Controls(Vec<(String, f64)>),
    Gates(Vec<u8>),
    Routing(mixer::RoutingUpdate),
    RoutingControl(u16, f64),
    Dynamic(DynamicMixerControl, f64),
}

impl Delivery {
    fn blocks_opening(&self) -> bool {
        self.held_back
            || self.pending_restore
            || self.awaiting_automation_value()
            || !self.failed_dynamic_releases.is_empty()
    }

    fn awaiting_automation_value(&self) -> bool {
        !self.unconfirmed_holds.is_empty() || !self.unknown.is_empty()
    }

    pub(super) fn flush(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        session: &mut EngineSession,
        log: &super::Log,
    ) -> Result<(), String> {
        self.drain(plan, queue, |request| match request {
            Write::Delete(channel) => session.delete_automation(channel),
            Write::DynamicAutomation(target, curve) => {
                // Only a successful gate-only barrier may renew an endpoint
                // between enqueue and delivery. Require the current host Arc.
                let handles = session
                    .confirmed_dynamic_routes()
                    .ok_or(DeliveryError::Fenced)?;
                let control = handles
                    .iter()
                    .find(|c| c.target() == &target)
                    .ok_or(DeliveryError::Fenced)?;
                session.set_dynamic_mixer_automation(control, curve)
            }
            Write::Automation(entries) => session.update_automations(entries),
            Write::Create(entries) => session.create_automations(entries),
            Write::Controls(values) => session.write_controls(values),
            Write::Routing(update) => queue.deliver_routing(update, session, log),
            Write::Dynamic(control, value) => session.write_dynamic_mixer_control(&control, value),
            Write::RoutingControl(token, value) => session.write_mixer_routing_control(
                token,
                blue_host::engine::MixerRouteControlKind::Send,
                value,
            ),
            Write::Gates(vector) => {
                let bindings = plan
                    .playback
                    .mixer_gate_bindings
                    .as_ref()
                    .ok_or(DeliveryError::Unsupported)?;
                session.publish_gates(bindings.signature.clone(), vector)
            }
        })
    }

    /// Drain into `parameter=value` and `gates=vector` entries.
    #[cfg(test)]
    pub(super) fn record(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        writes: &mut Vec<String>,
    ) -> Result<(), String> {
        self.drain(plan, queue, |request| {
            match request {
                Write::Controls(values) => writes.extend(values.iter().map(|(channel, value)| {
                    let mut controls = plan.controls.iter();
                    let name = controls
                        .find(|c| c.channel == *channel)
                        .map_or(channel, |control| &control.parameter_id);
                    format!("{name}={value}")
                })),
                Write::Gates(vector) => writes.push(format!("gates={vector:?}")),
                Write::Routing(update) if update.switch_barrier() => {
                    writes.push("switch barrier".into())
                }
                _ => panic!("unexpected write on a shared Score"),
            }
            Ok(())
        })
    }

    #[cfg(test)]
    fn deliver(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        mut write: impl FnMut(Vec<(String, f64)>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.drain(plan, queue, |request| match request {
            // An error from this helper is an unconfirmed write.
            Write::Controls(values) => write(values).map_err(|_| {
                DeliveryError::Unresolved(blue_host::engine::EngineError::Timeout("test"))
            }),
            Write::Delete(_)
            | Write::Automation(_)
            | Write::Create(_)
            | Write::DynamicAutomation(..) => {
                panic!("unexpected automation")
            }
            Write::Gates(_)
            | Write::Routing(_)
            | Write::Dynamic(..)
            | Write::RoutingControl(..) => {
                panic!("unexpected gate change")
            }
        })
    }

    fn drain(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        mut send: impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        // A fault during a write invalidates its receipt. Do not restore,
        // retry or dispatch another batch on the same pass.
        let mut send = |write| {
            queue.delivery_check()?;
            let result = send(write);
            if !matches!(result, Err(DeliveryError::Unresolved(_))) {
                queue.delivery_check()?;
            }
            result
        };
        // A gate opening must never overtake attenuation and a gain increase
        // must never overtake a mute. Only transient pointer motion coalesces.
        // Limit each poll to the work already queued at its beginning.
        let (count, shared_gate_batch) = {
            let mut desired = queue.desired()?;
            (
                desired.pending.len(),
                std::mem::take(&mut desired.shared_gate_batch),
            )
        };
        for _ in 0..count {
            let Some(edit) = queue.desired()?.pending.pop_front() else {
                break;
            };
            if !matches!(&edit, Pending::Routing(_)) {
                dynamic_preview::restore(&mut self.dynamic, &mut |c, v| {
                    send(Write::Dynamic(c, v))
                })?;
            }
            let mut edit = match edit {
                Pending::Controls(edit) => edit,
                Pending::Routing(mut update) => {
                    // Restore cancelled fader previews before the new graph
                    // makes any of their strips audible.
                    let declined = self.apply(plan, queue, self.committed.clone(), &mut send)?;
                    self.pending_restore &= !declined.is_empty();
                    update.block_open = !declined.is_empty()
                        || self.blocks_opening()
                        || !self.declined.is_empty()
                        || update.changes_topology() && self.unresolved_group();
                    // The native block uses overrides only at their original
                    // audible revision. Restoring before adoption would
                    // momentarily play the starting volume on fader release.
                    dynamic_preview::publish(&mut self.dynamic, queue, || {
                        send(Write::Routing(update)).map_err(|e| e.to_string())
                    })?;
                    dynamic_preview::restore(&mut self.dynamic, &mut |c, v| {
                        send(Write::Dynamic(c, v))
                    })?;
                    self.refresh_retained(queue)?;
                    if let Some(sends) = queue.take_applied_routed() {
                        self.committed_routed = sends.clone();
                        self.sounding_routed = sends;
                        self.refused = None;
                    }
                    continue;
                }
                Pending::DynamicAutomation(mut changes) => {
                    if changes.len() > 1 {
                        self.compare_dynamic_group(queue, &changes)?;
                        continue;
                    }
                    let change = changes.pop().expect("one projected Mixer lane");
                    // Restore every preceding preview before handing a control
                    // over. Its curve may immediately raise the audible level.
                    self.pending_restore = !self
                        .apply(plan, queue, self.committed.clone(), &mut send)?
                        .is_empty();
                    if self.pending_restore {
                        queue.desired()?.changed = true;
                    }
                    self.deliver_dynamic_automation(queue, change, &mut send)?;
                    continue;
                }
                Pending::Automation(revision, owners, proposal) => {
                    // A preview from the preceding revision no longer has an owner.
                    let waiting = self.awaiting_automation_value() || self.pending_restore;
                    self.apply(plan, queue, self.committed.clone(), &mut send)?;
                    // Defer the whole transaction before any delete, hold,
                    // curve write or release can change a Mixer level.
                    let proposal = if (!self.failed_dynamic_releases.is_empty()
                        || queue.desired()?.pending_switch.is_some())
                        && proposal
                            .as_ref()
                            .is_ok_and(|lanes| lanes.iter().any(|lane| lane.manual_value().level))
                    {
                        Err("Mixer levels or switches are not confirmed.".into())
                    } else {
                        proposal
                    };
                    self.automation(plan, queue, revision, owners, proposal, &mut send)?;
                    // Released channels take their values only after deletion.
                    // This also retries an earlier preview restoration. Only
                    // the latest complete receipt can authorize an opening.
                    self.pending_restore = !self
                        .apply(plan, queue, self.committed.clone(), &mut send)?
                        .is_empty();
                    if self.pending_restore {
                        queue.desired()?.changed = true;
                    }
                    if waiting {
                        self.resume_confirmed_gate(plan, queue, &mut send)?;
                    }
                    continue;
                }
            };
            let count = edit.values.len();
            // A route curve might be gone without restoring its fixed
            // value. A compiled fader or panner can amplify that unknown
            // mix too. Defer these edits before the retry queue: parking
            // them as declined would also prevent the handback repair.
            edit.values.retain(|value| {
                (!value.level || self.failed_dynamic_releases.is_empty())
                    && !self.lane(plan, &value.channel).0
            });
            // A knob is silent beneath a curve the engine never took.
            let unheard = |channel: &String| !self.lane(plan, channel).0;
            // The next Play may refuse that curve too, so promise nothing.
            if edit.curved.iter().any(unheard) {
                queue.desired()?.notice = Some(SILENT_CURVE.into());
            }
            if edit.values.len() != count {
                queue.desired()?.notice = Some(DEFERRED.into());
            }
            // A failed mute is still audible. Before sending a possible
            // increase, retry only the closing part of a gate transition.
            // An opening must still wait for the control receipt below.
            if (!self.declined.is_empty() || !edit.values.is_empty())
                && (plan.ordinary_pan_channels().next().is_some() || shared_gate_batch)
                && let Some(vector) = edit.gates.as_ref().or(self.wanted_gates.as_ref())
                && let Some(closed) = self.closures(plan, vector)
            {
                let vector = vector.clone();
                self.publish(plan, queue, closed, &mut send)?;
                if self.wanted_gates.is_some() {
                    self.wanted_gates = Some(vector);
                    for value in edit.values {
                        self.declined.insert(value.channel.clone(), value);
                    }
                    self.held_back |= self.declined.values().any(|v| v.level);
                    continue;
                }
                edit.gates = (self.gates.as_ref() != Some(&vector)).then_some(vector);
            }
            let mut again = std::mem::take(&mut self.declined);
            again.retain(|channel, _| !self.lane(plan, channel).0);
            // A dynamic mute travels separately from the ordinary fader
            // and pan writers. Hold only their values, even if both edits
            // were queued before this drain. Other controls can proceed.
            let mut held = Values::new();
            if queue.desired()?.pending_switch.is_some() {
                let mut keep = |value: &EngineManualValue| {
                    if value.level {
                        held.insert(value.channel.clone(), value.clone());
                    }
                    !value.level
                };
                again.retain(|_, v| keep(v));
                edit.values.retain(keep);
                if !held.is_empty() {
                    queue
                        .desired()?
                        .notice
                        .get_or_insert_with(|| DEFERRED.into());
                }
            }
            let has_level = again.values().chain(&edit.values).any(|value| value.level);
            let mut committed = self.committed.clone();
            committed.extend(again);
            for value in edit.values {
                committed.insert(value.channel.clone(), value);
            }
            let declined = self.apply(plan, queue, committed.clone(), &mut send)?;
            for channel in declined.keys() {
                match self.committed.get(channel) {
                    Some(old) => committed.insert(channel.clone(), old.clone()),
                    None => committed.remove(channel),
                };
            }
            self.committed = committed;
            self.pending_restore &= !declined.is_empty();
            // A cancelled preview may have written a level before any
            // commit. Its seed restore must also precede a gate opening.
            let refused_level = !held.is_empty() || declined.values().any(|value| value.level);
            if has_level || refused_level {
                self.held_back = refused_level;
            }
            self.declined = declined;
            self.declined.extend(held);
            if let Some(vector) = edit.gates.or_else(|| self.wanted_gates.clone()) {
                self.publish(plan, queue, vector, &mut send)?;
            }
        }
        // Only an unconfirmed startup mute needs the ordering barrier on
        // the next drain. Do not change unrelated shared input edits.
        if shared_gate_batch
            && self
                .wanted_gates
                .as_ref()
                .is_some_and(|g| self.closures(plan, g).is_some())
        {
            queue.desired()?.shared_gate_batch = true;
        }
        let preview = {
            let mut desired = queue.desired()?;
            if !desired.pending.is_empty() {
                return Ok(());
            }
            let retrying = self.refused.is_some_and(|stalled| stalled < RESTORE_LIMIT);
            if !std::mem::take(&mut desired.changed) && !retrying {
                return Ok(());
            }
            // Revoke the gesture rather than reviving a stale preview
            // when a later automation receipt repairs the Mixer.
            if !self.failed_dynamic_releases.is_empty()
                && desired
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.values.values().any(|v| v.level))
            {
                desired.preview = None;
                desired.notice = Some(
                    "Live Mixer preview is unavailable because a level is not confirmed.".into(),
                );
            }
            desired
                .preview
                .as_ref()
                .map(|p| (p.identity.clone(), p.values.clone(), p.routed.clone()))
        };
        if self.dynamic.as_ref().is_some_and(|drag| {
            !preview
                .as_ref()
                .is_some_and(|(id, _, _)| Arc::ptr_eq(id, &drag.identity))
        }) {
            dynamic_preview::restore(&mut self.dynamic, &mut |c, v| send(Write::Dynamic(c, v)))?;
        }
        let mut sounding = self.committed.clone();
        let (identity, routed) = if let Some((identity, mut values, routed)) = preview {
            // A position, width or side preview would be read under the
            // wrong gain law or mode until a rejected setting lands.
            let pending = queue.desired()?.pending_switch.is_some()
                || plan
                    .ordinary_pan_channels()
                    .any(|(channel, _)| self.declined.contains_key(channel))
                || self
                    .wanted_gates
                    .as_ref()
                    .is_some_and(|vector| self.closures(plan, vector).is_some());
            // A transient preview cannot confirm a released writer's
            // committed level or qualify it for a loop restart.
            values.retain(|channel, value| {
                !(self.lane(plan, channel).0
                    || self.unknown.contains(channel)
                    || pending && value.level)
            });
            sounding.extend(values);
            (Some(identity), routed)
        } else {
            (None, RoutedValues::new())
        };
        if self.apply(plan, queue, sounding, &mut send)?.is_empty() {
            self.stalled = 0;
            if identity.is_none() && std::mem::take(&mut self.pending_restore) {
                self.resume_confirmed_gate(plan, queue, &mut send)?;
            }
        } else {
            let mut desired = queue.desired()?;
            let current = desired.preview.as_ref().map(|p| p.identity.clone());
            match (identity.as_ref(), current) {
                // Drop the refused gesture and restore on the next drain.
                (Some(refused), Some(current)) if Arc::ptr_eq(refused, &current) => {
                    desired.preview = None;
                    desired.changed = true;
                }
                (Some(_), _) => desired.changed = true,
                (None, _) => {
                    self.stalled = self.stalled.saturating_add(1);
                    desired.changed |= self.stalled < RESTORE_LIMIT;
                }
            }
        }
        self.apply_routed(queue, identity.clone(), &routed, &mut send)?;
        let target = {
            let mut desired = queue.desired()?;
            // Ordinary writes above may have blocked. A replacement drag
            // must wait for a fresh drain that restores the previous one.
            if !desired.pending.is_empty() || desired.changed {
                return Ok(());
            }
            let target = desired
                .preview
                .as_ref()
                .filter(|p| {
                    identity
                        .as_ref()
                        .is_some_and(|id| Arc::ptr_eq(id, &p.identity))
                })
                .and_then(|p| p.dynamic.clone());
            if target.is_some()
                && (desired.pending_switch.is_some()
                    || self.blocks_opening()
                    || !self.declined.is_empty()
                    || self.stalled != 0
                    || self.pending_restore)
            {
                desired.preview = None;
                desired.notice = Some(
                    "Live Mixer preview is unavailable because a control write was declined."
                        .into(),
                );
                None
            } else {
                target
            }
        };
        dynamic_preview::apply(queue, &mut self.dynamic, target, &mut |c, v| {
            send(Write::Dynamic(c, v))
        })
    }

    /// A fixed gate may have waited for a corrected automation value
    /// and for other previews to return to their committed levels.
    fn resume_confirmed_gate(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        if !self.blocks_opening()
            && self.declined.is_empty()
            && let Some(vector) = self.wanted_gates.take()
        {
            self.publish(plan, queue, vector, send)?;
        }
        Ok(())
    }

    fn pending_pre_bypass(
        &self,
        plan: &EnginePlan,
        queue: &Queue,
    ) -> Result<Option<String>, String> {
        let Some(wanted) = &self.wanted_gates else {
            return Ok(None);
        };
        let Some(owner) = queue.desired()?.master_pre_owner.clone() else {
            return Ok(None);
        };
        // Admission requires precisely this gate in the original bank.
        let gate = plan
            .playback
            .mixer_gate_bindings
            .as_ref()
            .and_then(|bank| {
                bank.gates.iter().find(|gate| {
                    let at = &gate.locator;
                    at.channel_kind == "master"
                        && at.route == "effect"
                        && at.chain_kind == Some("pre")
                })
            })
            .ok_or("The Master Pre gate is missing.")?;
        let read = |bank: &[u8]| {
            bank.get(gate.ordinal)
                .copied()
                .ok_or("The Master Pre gate bank is incomplete.")
        };
        let current = match &self.gates {
            Some(gates) => read(gates)?,
            None => gate.initial,
        };
        Ok((current == 1 && read(wanted)? == 0).then_some(owner))
    }

    fn current_gates(&self, plan: &EnginePlan) -> Option<Vec<u8>> {
        self.gates.clone().or_else(|| {
            let bindings = plan.playback.mixer_gate_bindings.as_ref()?;
            Some(bindings.gates.iter().map(|gate| gate.initial).collect())
        })
    }

    fn closures(&self, plan: &EnginePlan, target: &[u8]) -> Option<Vec<u8>> {
        let mut current = self.current_gates(plan)?;
        let mut closes = false;
        // Bypassing a gain-reducing effect can increase the level. Leave
        // every effect switch in its confirmed state until after the faders.
        let bank = plan.playback.mixer_gate_bindings.as_ref()?;
        for ((gate, &next), binding) in current.iter_mut().zip(target).zip(&bank.gates) {
            if next < *gate && matches!(binding.locator.route, "output" | "send") {
                *gate = next;
                closes = true;
            }
        }
        closes.then_some(current)
    }

    fn publish(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        vector: Vec<u8>,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        let current = self.current_gates(plan);
        // Neither enabling nor bypassing an effect is a guaranteed
        // attenuation. Wait for a declined fader before retrying either.
        let bank = plan.playback.mixer_gate_bindings.as_ref();
        let opens = current.is_none_or(|old| {
            vector.iter().zip(old).enumerate().any(|(i, (new, old))| {
                *new > old
                    || (*new != old
                        && bank
                            .and_then(|b| b.gates.get(i))
                            .is_some_and(|gate| gate.locator.route == "effect"))
            })
        });
        // A confirmed retry (or a superseding gate edit) releases the
        // ceiling. Reconcile the held target after this receipt.
        if self.pending_pre_bypass(plan, queue)?.is_some() {
            queue.desired()?.changed = true;
        }
        self.wanted_gates = None;
        if self.blocks_opening() && opens {
            queue.desired()?.notice = Some(
                "The engine declined a level change. The pending mute or solo change or effect switch will apply once the engine accepts the level.".into(),
            );
            self.wanted_gates = Some(vector);
            return Ok(());
        }
        match send(Write::Gates(vector.clone())) {
            Ok(()) => self.gates = Some(vector),
            Err(error @ DeliveryError::Unresolved(_)) => return Err(error.to_string()),
            Err(error) => {
                queue.desired()?.notice = Some(declined_notice(&error));
                self.wanted_gates = Some(vector);
            }
        }
        Ok(())
    }

    fn ensure_routed(&mut self, queue: &Queue) {
        if self.committed_routed.is_empty()
            && let Some(routing) = queue.routing()
        {
            let sends: RoutedValues = routing
                .graph
                .sends
                .iter()
                .map(|send| (send.token, send.amount))
                .collect();
            self.sounding_routed = sends.clone();
            self.committed_routed = sends;
        }
    }

    fn apply_routed(
        &mut self,
        queue: &Queue,
        identity: Option<Arc<()>>,
        preview: &RoutedValues,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        self.ensure_routed(queue);
        let mut target = self.committed_routed.clone();
        for (&token, &value) in preview {
            target.insert(token, value);
        }
        let changes: Vec<(u16, f64)> = target
            .iter()
            .filter_map(|(&token, &value)| {
                (self.sounding_routed.get(&token).copied() != Some(value)).then_some((token, value))
            })
            .collect();
        let mut refused_preview = None;
        let mut refused_restore = None;
        let mut restored = false;
        for (token, value) in changes {
            let previewed = preview.contains_key(&token);
            // Once the gesture is refused, only restores continue.
            if previewed && refused_preview.is_some() {
                continue;
            }
            match send(Write::RoutingControl(token, value)) {
                Ok(()) => {
                    self.sounding_routed.insert(token, value);
                    restored |= !previewed;
                }
                Err(DeliveryError::Unresolved(error)) => return Err(error.to_string()),
                Err(error) if previewed => refused_preview = Some(error),
                Err(error) => refused_restore = Some(error),
            }
        }
        if let Some(error) = refused_preview {
            self.refused = Some(0);
            let mut desired = queue.desired()?;
            // A cancel or newer gesture may have replaced the refused one mid-write.
            if let Some(identity) = identity
                && desired
                    .preview
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(&p.identity, &identity))
            {
                desired.preview = None;
            }
            desired.notice = Some(format!(
                "Live Send preview was refused. {error} The committed mix continues."
            ));
        } else if let Some(error) = refused_restore {
            let stalled = if restored {
                0
            } else {
                self.refused.unwrap_or(0).saturating_add(1)
            };
            self.refused = Some(stalled);
            if stalled == RESTORE_LIMIT {
                queue.desired()?.notice = Some(format!(
                    "Blue could not restore a Send level. {error} The sounding Send level can differ from the project until the next Play."
                ));
            }
        } else {
            self.refused = None;
        }
        Ok(())
    }

    /// Write what differs from the sounding values, in engine-sized batches.
    /// Returns the channels the engine declined, which keep their old value.
    fn apply(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        mut sounding: Values,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<Values, String> {
        // A canceled preview may be the only write ever made to a channel.
        // Restore its exact compiled seed in that case.
        for (key, old) in &self.sounding {
            if !sounding.contains_key(key) {
                let mut restore = old.clone();
                restore.value = seed(plan, key)?;
                sounding.insert(key.clone(), restore);
            }
        }
        let mut changed = Vec::new();
        let mut awaiting_bypass = queue.awaiting_bypasses()?;
        // Pre uses the ordinary gate bank. A declined close leaves that
        // effect audible, so cap its own gain just like a pending Post
        // bypass. Other strips and their attenuations can still proceed.
        if let Some(owner) = self.pending_pre_bypass(plan, queue)? {
            awaiting_bypass.push(owner);
        }
        self.bypass_limits
            .retain(|_, value| awaiting_bypass.contains(&value.owner));
        for (channel, value) in &mut sounding {
            let previous = match self.sounding.get(channel) {
                _ if self.unknown.contains(channel) => None,
                Some(old) => Some(old.value),
                None => Some(seed(plan, channel)?),
            };
            // A committed increase can wait through several polls, even
            // after refusal or a deferred edit to a sibling. Keep the ceiling
            // independent of previews and of the still-pending target.
            if awaiting_bypass.contains(&value.owner) {
                let mut baseline = value.clone();
                baseline.value = match self.committed.get(channel) {
                    Some(committed) => committed.value,
                    None => seed(plan, channel)?,
                };
                let limit = self
                    .bypass_limits
                    .entry(channel.clone())
                    .or_insert_with(|| baseline.clone());
                if baseline.value.abs() < limit.value.abs() {
                    limit.value = baseline.value;
                }
                if value.value.abs() > limit.value.abs() {
                    value.value = limit.value;
                }
            }
            if previous != Some(value.value) {
                changed.push((channel.clone(), value.value));
            }
        }
        let mut declined = Values::new();
        for batch in &batches(changed, &sounding) {
            if declined.is_empty() {
                match send(Write::Controls(batch.clone())) {
                    Ok(()) => {
                        for (channel, _) in batch {
                            self.sounding
                                .insert(channel.clone(), sounding[channel].clone());
                            self.unknown.remove(channel);
                        }
                        continue;
                    }
                    Err(error @ DeliveryError::Unresolved(_)) => return Err(error.to_string()),
                    Err(error) => queue.desired()?.notice = Some(declined_notice(&error)),
                }
            }
            // The target can be a synthesized restore absent from the
            // caller's committed values. Return the actual attempted value.
            for (channel, _) in batch {
                declined.insert(channel.clone(), sounding[channel].clone());
            }
        }
        if declined.is_empty() {
            self.sounding = sounding;
        }
        Ok(declined)
    }

    /// Adopt edits still queued at the end of a pass without writing them.
    pub(super) fn settle(&mut self, plan: &EnginePlan, queue: &Queue) -> Result<(), String> {
        // Nothing can acknowledge a retry after this worker stopped.
        // Preserve the confirmed seeds and let the next real drain offer
        // the pending edits in order, including any waiting unmute.
        if !self.declined.is_empty()
            || self.wanted_gates.is_some()
            || self.blocks_opening()
            || queue.desired()?.pending_switch.is_some()
        {
            return queue.check();
        }
        self.drain(plan, queue, |write| {
            // A route revision cannot be seeded into the next pass.
            if matches!(write, Write::Routing(_) | Write::DynamicAutomation(..)) {
                queue.notify(DEFERRED);
            }
            Ok(())
        })
    }

    pub(super) fn repeat(&mut self, plan: &EnginePlan) -> Result<EnginePlan, String> {
        if self.pending_restore || self.awaiting_automation_value() {
            return Err(
                "Cannot repeat with an unconfirmed automation value. Start playback again.".into(),
            );
        }
        self.confirmed_dynamic.clear();
        self.failed_dynamic_releases.clear();
        let mut lanes = self.confirmed.clone();
        let mut values = Vec::new();
        for (channel, value) in &self.committed {
            match lanes.get_mut(channel) {
                Some(lane) if !lane.owned => lane.value = value.value,
                Some(_) => {}
                None => values.push(value.clone()),
            }
        }
        let result = plan
            .restage_with_automation(
                &values,
                self.gates.as_deref(),
                &lanes.into_values().collect::<Vec<_>>(),
            )
            .map_err(|e| e.to_string())?;
        self.sounding = self.committed.clone();
        self.unknown.clear();
        // A rejected gate alone is not a rejected level. Carry the actual
        // level barrier through repeat so a gate-only retry can still open.
        self.stalled = 0;
        Ok(result)
    }
}

fn declined_notice(error: &DeliveryError) -> String {
    format!(
        "The engine declined a live change. The previous value keeps sounding and the change stays in the project. {error}"
    )
}

fn seed(plan: &EnginePlan, key: &str) -> Result<f64, String> {
    plan.controls
        .iter()
        .find(|v| v.channel == key)
        .map(|v| v.value)
        .or_else(|| {
            plan.ordinary_pan_channels()
                .find(|(name, _)| *name == key)
                .map(|(_, v)| v)
        })
        .ok_or_else(|| "Unknown live channel".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{MixerEdit, ProjectOperation};

    fn project() -> (ProjectDocument, Player) {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "live"
            )
            .ok
        );
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        (doc, player)
    }

    fn targets(plan: &EnginePlan, value: f64) -> Vec<Target> {
        let binding = plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        vec![(binding.owner.clone(), binding.parameter_id.clone(), value)]
    }

    #[test]
    fn delayed_preview_must_drain_before_restoration_and_obsolete_leases_are_inert() {
        let (_, mut player) = project();
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        let plan = live.plan.clone();
        let press = |v| {
            player
                .preview(&plan.document, plan.revision, targets(&plan, v))
                .unwrap()
        };
        let drag = press(-6.);
        let mut delivery = Delivery::default();
        delivery
            .deliver(&plan, &queue, |_| panic!("unchanged press"))
            .unwrap();
        for v in -30..-10 {
            assert!(drag.update(targets(&plan, v as f64)));
        }
        let mut drag = Some(drag);
        delivery
            .deliver(&plan, &queue, |changes| {
                assert_eq!(changes[0].1, -11.);
                // The old seed could still be visible at this point. Only this
                // receipt drains B, even if the UI has already canceled it.
                drop(drag.take());
                assert!(queue.lock().preview.is_none());
                Ok(())
            })
            .unwrap();
        assert!(
            delivery
                .deliver(&plan, &queue, |changes| {
                    assert_eq!(changes[0].1, -6.);
                    Err("unconfirmed restoration".into())
                })
                .is_err()
        );
        assert_eq!(delivery.sounding.values().next().unwrap().value, -11.);
        let a = press(-19.);
        let b = press(-3.);
        assert!(!a.update(targets(&plan, -1.)));
        drop(a);
        assert_eq!(player.preview_values(), targets(&plan, -3.));
        player.stop();
        drop(queue);
        assert!(!b.update(targets(&plan, -9.)));
    }

    /// Two routed Sends sounding their committed amounts.
    fn routed() -> (Arc<EnginePlan>, Queue, Delivery) {
        let plan = project().1.live.as_ref().unwrap().plan.clone();
        let committed = RoutedValues::from([(1, 0.2), (2, 0.3)]);
        let delivery = Delivery {
            sounding_routed: committed.clone(),
            committed_routed: committed,
            ..Default::default()
        };
        (plan, Queue::default(), delivery)
    }

    fn overlay(sends: &[(u16, f64)]) -> Overlay {
        Overlay {
            dynamic: None,
            identity: Arc::new(()),
            values: Values::new(),
            routed: sends.iter().copied().collect(),
        }
    }

    fn poison(queue: &Queue) {
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = queue.0.lock().unwrap();
                panic!("interrupted desired update");
            }))
            .is_err()
        );
    }

    #[test]
    fn observation_failure_revokes_a_held_preview_without_undoing_the_edit() {
        let (mut doc, mut player) = project();
        let saved = doc.project().unwrap().save_xml();
        let live = player.live.as_ref().unwrap();
        let plan = live.plan.clone();
        let worker = live.queue();
        player.install_test_ordinary_run(true).unwrap();
        let target = targets(&plan, 0.).remove(0).0;
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target,
            level: -12.,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        let edited = doc.project().unwrap().save_xml();
        assert_ne!(edited, saved);
        let preview = player
            .preview(&plan.document, doc.revision(), targets(&plan, -20.))
            .unwrap();
        let old = player.server.as_ref().unwrap().current.clone();
        assert!(
            std::panic::catch_unwind(|| {
                let _guard = old.lock().unwrap();
                panic!("injected worker observation failure");
            })
            .is_err()
        );
        player.poll_test_server();
        assert!(player.failed && worker.check().is_err());
        assert!(!preview.update(targets(&plan, -14.)));
        assert_eq!(doc.project().unwrap().save_xml(), edited);
        let undo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), edited);
        player.enable_preview_test(&doc);
        assert!(player.live.as_ref().unwrap().queue().check().is_ok());
        assert!(!preview.update(targets(&plan, -11.)));
    }

    #[test]
    fn interrupted_queue_revokes_preview_machine_mail_and_loop_reuse() {
        let (_, player) = project();
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        let plan = &live.plan;
        let preview = player
            .preview(&plan.document, plan.revision, targets(plan, -8.))
            .unwrap();
        poison(&queue);
        assert!(!preview.update(targets(plan, -15.)));
        drop(preview);
        assert!(
            queue
                .machine_mail::<()>(|_| panic!("untrusted machine input"))
                .is_err()
        );
        assert!(queue.finish_pass().is_err());
        assert!(queue.take_notice().is_none());
        assert!(Queue::default().check().is_ok());
    }

    #[test]
    fn unavailable_projection_does_not_become_a_deferred_edit() {
        let (doc, mut player) = project();
        let live = player.live.as_mut().unwrap();
        let queue = live.queue();
        assert!(
            queue
                .projection::<()>(Err(LiveControlError::StateUnavailable))
                .is_err()
        );
        assert!(!live.commit(&doc, LiveEdit::Compiled));
        assert!(queue.check().is_err());
        assert!(queue.take_notice().is_none());
        assert!(player.retire_unavailable_live());
        assert!(player.live.is_none());
    }

    #[test]
    fn interrupted_receipt_stops_before_the_second_send_and_never_replays_the_first() {
        let (plan, queue, mut delivery) = routed();
        gesture(&queue, &[(1, 0.4), (2, 0.7)]);
        let mut writes = 0;
        assert!(
            delivery
                .drain(&plan, &queue, |write| {
                    assert!(matches!(write, Write::RoutingControl(..)));
                    writes += 1;
                    poison(&queue);
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(writes, 1);
        assert!(
            delivery
                .drain(&plan, &queue, |_| panic!("duplicate delivery"))
                .is_err()
        );
        assert!(delivery.settle(&plan, &queue).is_err());
    }

    fn gesture(queue: &Queue, sends: &[(u16, f64)]) {
        let mut desired = queue.lock();
        desired.preview = Some(overlay(sends));
        desired.changed = true;
    }

    #[test]
    fn a_declined_blue_x7_write_keeps_the_pass_and_the_sounding_value() {
        use blue_data::project::{ArrangementEdit, BlueX7Edit};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(crate::test_support::SINE, "voice.blue", "live")
                .ok
        );
        let patch = doc.arrangement_patch(ArrangementEdit::AddBlueX7 {});
        doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let target = doc.instrument_targets().pop().unwrap().id;
        let edit = BlueX7Edit::SetControl {
            key: "common.feedback".into(),
            value: 3,
        };
        let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
        let change = doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));

        let mut delivery = Delivery::default();
        delivery
            .drain(&plan, &live.queue(), |write| {
                let Write::Controls(values) = write else {
                    panic!("unexpected write");
                };
                assert_eq!(values.len(), 1);
                Err(DeliveryError::Rejected("refused".into()))
            })
            .unwrap();
        assert!(live.queue().take_notice().unwrap().contains("refused"));
        assert!(delivery.committed.is_empty() && delivery.sounding.is_empty());
        assert_eq!(delivery.repeat(&plan).unwrap().controls, plan.controls);
    }

    fn move_to(queue: &Queue, sends: &[(u16, f64)]) {
        let mut desired = queue.lock();
        desired.preview.as_mut().unwrap().routed = sends.iter().copied().collect();
        desired.changed = true;
    }

    fn cancel(queue: &Queue) {
        let mut desired = queue.lock();
        desired.preview = None;
        desired.changed = true;
    }

    /// One drain against an engine that refuses what `refuse` selects.
    /// Returns every attempted Send write.
    fn attempts(
        (plan, queue, delivery): &mut (Arc<EnginePlan>, Queue, Delivery),
        mut refuse: impl FnMut(u16, f64) -> bool,
    ) -> Vec<(u16, f64)> {
        let mut writes = Vec::new();
        delivery
            .drain(plan, queue, |write| {
                let Write::RoutingControl(token, value) = write else {
                    panic!("unexpected write");
                };
                writes.push((token, value));
                if refuse(token, value) {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        writes
    }

    #[test]
    fn a_refused_later_write_restores_the_committed_send() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5)]);
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.5)]);
        move_to(&run.1, &[(1, 0.6)]);
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.6)]);
        assert!(run.1.lock().preview.is_none());
        assert!(run.1.take_notice().unwrap().contains("refused"));
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
        assert_eq!(attempts(&mut run, |_, _| false), []);
        assert!(run.1.take_notice().is_none());
    }

    #[test]
    fn one_refused_target_returns_the_accepted_ones_to_committed() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5), (2, 0.6)]);
        assert_eq!(
            attempts(&mut run, |token, _| token == 2),
            [(1, 0.5), (2, 0.6)]
        );
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
        assert_eq!(attempts(&mut run, |_, _| false), []);
    }

    #[test]
    fn a_refused_first_write_needs_no_restore() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5)]);
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.5)]);
        for _ in 0..3 {
            assert_eq!(attempts(&mut run, |_, _| true), []);
        }
        assert!(run.1.take_notice().unwrap().contains("refused"));
    }

    #[test]
    fn a_refused_restore_stops_at_the_limit_until_a_new_gesture() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5)]);
        attempts(&mut run, |_, _| false);
        cancel(&run.1);
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
        assert!(run.1.take_notice().is_none());
        for drain in 2..=8 {
            assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
            assert_eq!(run.1.take_notice().is_some(), drain == 8, "drain {drain}");
        }
        for _ in 0..3 {
            assert_eq!(attempts(&mut run, |_, _| true), []);
        }
        assert!(run.1.take_notice().is_none());
        gesture(&run.1, &[(1, 0.7)]);
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.7)]);
        cancel(&run.1);
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
    }

    #[test]
    fn the_limit_notice_names_the_difference_and_progress_resets_the_count() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5), (2, 0.6)]);
        attempts(&mut run, |_, _| false);
        cancel(&run.1);
        // Send 1 never restores. Send 2 still does, which counts as progress.
        assert_eq!(
            attempts(&mut run, |token, _| token == 1),
            [(1, 0.2), (2, 0.3)]
        );
        for _ in 0..8 {
            assert_eq!(attempts(&mut run, |token, _| token == 1), [(1, 0.2)]);
        }
        assert!(run.1.take_notice().unwrap().contains("until the next Play"));
        assert_eq!(attempts(&mut run, |_, _| false), []);
    }

    #[test]
    fn a_refusal_cannot_erase_a_cancel_or_a_newer_gesture() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5)]);
        attempts(&mut run, |_, _| false);
        move_to(&run.1, &[(1, 0.6)]);
        let queue = run.1.clone();
        attempts(&mut run, |_, _| {
            cancel(&queue);
            true
        });
        assert!(run.1.lock().changed);
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);

        gesture(&run.1, &[(1, 0.5)]);
        attempts(&mut run, |_, _| {
            gesture(&queue, &[(1, 0.9)]);
            true
        });
        assert!(run.1.lock().preview.is_some());
        assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.9)]);
    }

    #[test]
    fn a_stuck_restore_never_ends_a_gesture_on_another_send() {
        let mut run = routed();
        gesture(&run.1, &[(1, 0.5)]);
        attempts(&mut run, |_, _| false);
        cancel(&run.1);
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
        gesture(&run.1, &[(2, 0.7)]);
        assert_eq!(
            attempts(&mut run, |token, _| token == 1),
            [(1, 0.2), (2, 0.7)]
        );
        assert!(run.1.lock().preview.is_some());
        assert!(run.1.take_notice().is_none());
        // The stuck Send keeps its own bounded retry while the gesture sounds.
        for _ in 0..6 {
            assert!(run.1.take_notice().is_none());
            assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
        }
        assert!(run.1.take_notice().unwrap().contains("could not restore"));
        assert_eq!(attempts(&mut run, |_, _| true), []);
        assert!(run.1.lock().preview.is_some());
    }

    #[test]
    fn saving_the_live_repeat_setting_never_ends_an_ordinary_pass() {
        let (mut doc, mut player) = project();
        let queue = player.live.as_ref().unwrap().queue();
        for enabled in [true, false] {
            // The pass ended and the next repetition is not observed yet.
            queue.finish_pass().unwrap();
            let edit = blue_data::project::BlueLiveEdit::SetRepeatEnabled { enabled };
            let edit = ProjectOperation::BlueLive(doc.blue_live_patch(edit));
            let change = doc.submit(edit).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            assert!(player.live.is_some(), "the pass goes on");
            assert!(!player.failed);
        }
    }

    #[test]
    fn newer_preview_cannot_mask_a_commit_or_enter_the_repeat_seed() {
        let (mut doc, mut player) = project();
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        let plan = live.plan.clone();
        let old = player
            .preview(&plan.document, doc.revision(), targets(&plan, -22.))
            .unwrap();
        let target = targets(&plan, 0.).remove(0).0;
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target,
            level: -12.,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert!(!old.update(targets(&plan, -3.)));
        let current = player
            .preview(&plan.document, doc.revision(), targets(&plan, -21.))
            .unwrap();
        let mut delivery = Delivery::default();
        let mut writes = vec![];
        delivery
            .deliver(&plan, &queue, |values| {
                writes.push(values[0].1);
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [-12., -21.]);
        queue.finish_pass().unwrap();
        let next = delivery.repeat(&plan).unwrap();
        assert!(!current.update(targets(&plan, -24.)));
        assert!(
            player
                .preview(&plan.document, doc.revision(), targets(&plan, -3.))
                .is_none()
        );
        delivery
            .deliver(&plan, &queue, |_| panic!("old preview escaped into repeat"))
            .unwrap();
        assert_eq!(
            next.controls
                .iter()
                .find(|v| v.parameter_id == "study-gain")
                .unwrap()
                .value,
            -12.
        );
        assert!(
            player
                .preview("other", doc.revision(), targets(&plan, 0.))
                .is_none()
        );
        assert!(
            player
                .preview(&plan.document, plan.revision, targets(&plan, 0.))
                .is_none()
        );
    }
    #[test]
    fn opening_a_gate_cannot_overtake_a_committed_attenuation() {
        let (mut doc, mut player) = project();
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        let plan = live.plan.clone();
        let target = targets(&plan, 0.).remove(0).0;
        let mut commit = |edit| {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        };
        let gate = |muted| MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(muted),
            solo: None,
        };
        commit(gate(true));
        commit(MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -40.,
        });
        let mut order = Vec::new();
        let mut delivery = Delivery::default();
        delivery
            .drain(&plan, &queue, |request| {
                match request {
                    Write::Delete(_)
                    | Write::DynamicAutomation(..)
                    | Write::Automation(_)
                    | Write::Create(_)
                    | Write::Routing(_)
                    | Write::Dynamic(..)
                    | Write::RoutingControl(..) => panic!("unexpected write"),
                    Write::Gates(_) => order.push("mute"),
                    Write::Controls(values) => {
                        assert_eq!(values[0].1, -40.);
                        commit(gate(false));
                        order.push("level");
                    }
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(order, ["mute", "level"]);
        delivery
            .drain(&plan, &queue, |request| {
                assert!(matches!(request, Write::Gates(_)));
                order.push("open");
                Ok(())
            })
            .unwrap();
        assert_eq!(order, ["mute", "level", "open"]);
        commit(gate(true));
        // A mute still queued at the end of a pass seeds the next one.
        queue.finish_pass().unwrap();
        delivery.settle(&plan, &queue).unwrap();
        assert!(delivery.gates.as_ref().unwrap().contains(&0));
        delivery.repeat(&plan).unwrap();
    }

    /// Drain once, declining the `decline`th write, and name what was sent.
    fn declining(
        delivery: &mut Delivery,
        plan: &EnginePlan,
        queue: &Queue,
        decline: Option<usize>,
    ) -> Vec<String> {
        let mut writes = Vec::new();
        delivery
            .drain(plan, queue, |write| {
                writes.push(match write {
                    Write::Controls(values) => format!("write {}", values[0].1),
                    Write::Gates(vector) => format!("gates {vector:?}"),
                    _ => panic!("unexpected write"),
                });
                if decline == Some(writes.len()) {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        writes
    }

    fn commit_mixer_edit(doc: &mut ProjectDocument, player: &mut Player, edit: MixerEdit) {
        let patch = doc.mixer_patch(edit);
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
        assert!(player.live.is_some());
    }

    /// A playing pass of three instruments, or of two Tracks, with the Mixer on.
    fn mixing(tracks: bool) -> (ProjectDocument, Player) {
        let channel = |link: &str| {
            format!(
                r#"<channel association="{link}"><name>{link}</name><outChannel>Master</outChannel></channel>"#
            )
        };
        let (instruments, lists, score) = if tracks {
            (
                String::new(),
                format!(
                    r#"<channelListGroups><channelList listName="Tracks" association="group">{}{}</channelList></channelListGroups>"#,
                    channel("one"),
                    channel("two"),
                ),
                r#"<trackLayerGroup name="Tracks" uniqueId="group"><tracks>
                <track name="one" uniqueId="one"/><track name="two" uniqueId="two"/>
                </tracks></trackLayerGroup>"#,
            )
        } else {
            (
                (1..=3)
                    .map(|id| {
                        format!(
                            r#"<instrumentAssignment arrangementId="{id}"><instrument type="blue.orchestra.GenericInstrument"><name>{id}</name><instrumentText>blueMixerOut a(0), a(0)</instrumentText></instrument></instrumentAssignment>"#
                        )
                    })
                    .collect(),
                format!(
                    r#"<channelList list="channels">{}{}{}</channelList>"#,
                    channel("1"),
                    channel("2"),
                    channel("3"),
                ),
                "",
            )
        };
        let xml = format!(
            r#"<blueData version="2.10.1"><projectProperties><sampleRate>44100</sampleRate><ksmps>64</ksmps><channels>2</channels></projectProperties>
            <arrangement>{instruments}</arrangement><mixer><enabled>true</enabled>{lists}
            <channel><name>Master</name><outChannel>Master</outChannel></channel></mixer>
            <score trackLayerMuteSoloMode="audio">{score}</score></blueData>"#
        );
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "mixing.blue", "mixing");
        assert!(report.ok, "{report:?}");
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        (doc, player)
    }

    fn play_through(doc: &mut ProjectDocument, player: &mut Player, op: ProjectOperation) {
        let change = doc.submit(op).unwrap().unwrap();
        player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
        assert!(player.live.is_some() && player.position.is_some());
    }

    /// Level writes as (parameter, compiled channel), and gate vectors.
    fn handed_over(player: &Player) -> (Vec<(String, String)>, Vec<Vec<u8>>) {
        let queue = player.live.as_ref().unwrap().queue();
        let pending = std::mem::take(&mut queue.lock().pending);
        let mut levels = vec![];
        let mut gates = vec![];
        for edit in pending {
            if let Pending::Controls(update) = edit {
                levels.extend(
                    update
                        .values
                        .into_iter()
                        .map(|value| (value.parameter_id, value.channel)),
                );
                gates.extend(update.gates);
            }
        }
        (levels, gates)
    }

    fn strip(doc: &ProjectDocument, link: &str) -> String {
        let channels = doc.mixer_snapshot().channels;
        let channel = channels.into_iter().find(|c| c.association == link);
        channel.unwrap().id
    }

    fn mute(doc: &ProjectDocument, target: String) -> ProjectOperation {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        }))
    }

    fn output_gate(plan: &EnginePlan, link: &str) -> usize {
        let bindings = plan.playback.mixer_gate_bindings.as_ref().unwrap();
        let identity = format!("association:{link}");
        let gate = bindings.gates.iter().find(|gate| {
            gate.locator.route == "output" && gate.locator.channel_identity == identity
        });
        gate.unwrap().ordinal
    }

    #[test]
    fn a_removed_instrument_leaves_the_other_channels_under_control() {
        use blue_data::project::ArrangementEdit;

        let (mut doc, mut player) = mixing(false);
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let third = strip(&doc, "3");
        let fader = doc
            .mixer_control_parameter_id(&third, None)
            .unwrap()
            .to_owned();
        let compiled = plan
            .controls
            .iter()
            .find(|c| c.parameter_id == fader)
            .unwrap()
            .channel
            .clone();
        let second = strip(&doc, "2");
        let op = mute(&doc, second);
        play_through(&mut doc, &mut player, op);
        assert_eq!(handed_over(&player).1.len(), 1);

        for id in ["2", "1"] {
            let target = doc
                .instrument_targets()
                .into_iter()
                .find(|row| row.arrangement_id == id)
                .unwrap()
                .id;
            let edit = ArrangementEdit::Remove { target };
            let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
            play_through(&mut doc, &mut player, op);
            assert!(queue.take_notice().unwrap().contains("next Play"));
            assert_eq!(handed_over(&player), Default::default());
        }
        let level = MixerEdit::SetChannelLevel {
            target: third.clone(),
            level: -12.,
        };
        let op = ProjectOperation::Mixer(doc.mixer_patch(level));
        play_through(&mut doc, &mut player, op);
        assert_eq!(handed_over(&player).0, [(fader, compiled)]);
        assert!(queue.take_notice().is_none());
        let op = mute(&doc, third);
        play_through(&mut doc, &mut player, op);
        let gates = handed_over(&player).1;
        // The muted channel that left stays muted.
        assert_eq!(gates[0][output_gate(&plan, "2")], 0);
        assert_eq!(gates[0][output_gate(&plan, "3")], 0);
        assert_eq!(gates[0][output_gate(&plan, "1")], 1);

        // A new instrument takes a freed ID, but none of the old writes.
        let op = ProjectOperation::Arrangement(
            doc.arrangement_patch(ArrangementEdit::AddAt { id: "1".into() }),
        );
        play_through(&mut doc, &mut player, op);
        queue.take_notice();
        assert_eq!(handed_over(&player), Default::default());
        let added = strip(&doc, "1");
        let level = MixerEdit::SetChannelLevel {
            target: added.clone(),
            level: -20.,
        };
        let op = ProjectOperation::Mixer(doc.mixer_patch(level));
        play_through(&mut doc, &mut player, op);
        assert_eq!(handed_over(&player), Default::default());
        assert!(queue.take_notice().unwrap().contains("next Play"));
        let op = mute(&doc, added);
        play_through(&mut doc, &mut player, op);
        assert_eq!(handed_over(&player), Default::default());
        assert!(queue.take_notice().unwrap().contains("next Play"));
    }

    #[test]
    fn renumber_rename_and_track_removal_keep_the_pass_and_its_mutes() {
        use blue_data::project::{ArrangementEdit, StructureEdit};

        let (mut doc, mut player) = mixing(false);
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let target = doc.instrument_targets()[0].id.clone();
        let rename = ArrangementEdit::Rename {
            target: target.clone(),
            name: "Lead".into(),
        };
        let renumber = ArrangementEdit::Renumber {
            target,
            id: "7".into(),
        };
        for (edit, noticed) in [(rename, false), (renumber, true)] {
            let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
            play_through(&mut doc, &mut player, op);
            assert_eq!(queue.take_notice().is_some(), noticed);
            assert_eq!(handed_over(&player), Default::default());
        }
        let moved = strip(&doc, "7");
        let op = mute(&doc, moved);
        play_through(&mut doc, &mut player, op);
        assert_eq!(handed_over(&player).1[0][output_gate(&plan, "1")], 0);

        let (mut doc, mut player) = mixing(true);
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
        let op =
            ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer { layer }));
        play_through(&mut doc, &mut player, op);
        assert!(queue.take_notice().unwrap().contains("next Play"));
        let other = strip(&doc, "two");
        let op = mute(&doc, other);
        play_through(&mut doc, &mut player, op);
        let gates = handed_over(&player).1;
        assert_eq!(gates[0][output_gate(&plan, "two")], 0);
        assert_eq!(gates[0][output_gate(&plan, "one")], 1);
    }

    #[test]
    fn ordinary_pan_decline_keeps_the_previous_seed_and_blocks_unmute_until_recovery() {
        use blue_data::project::MixerPanMode;
        for (key, value) in [
            ("gk_blue_pan_mode_0", 2.),
            ("gk_blue_score_pan_law", -6.),
            ("gk_blue_score_pan_boost", 1.),
        ] {
            let mut doc = ProjectDocument::default();
            let xml = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");
            assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
            let target = doc.mixer_snapshot().channels[0].id.clone();
            let mut player = Player::default();
            player.enable_preview_test(&doc);
            let live = player.live.as_mut().unwrap();
            live.ordinary_panners = true;
            let (queue, plan) = (live.queue(), live.plan.clone());
            let gate = |muted| MixerEdit::SetChannelGates {
                target: target.clone(),
                muted: Some(muted),
                solo: None,
            };
            let mut delivery = Delivery::default();
            commit_mixer_edit(&mut doc, &mut player, gate(true));
            let setting = match key {
                "gk_blue_pan_mode_0" => MixerEdit::SetPanMode {
                    target: target.clone(),
                    mode: MixerPanMode::DualPan,
                },
                "gk_blue_score_pan_law" => MixerEdit::SetPanLaw { db: value },
                _ => MixerEdit::SetPanBoost { enabled: true },
            };
            commit_mixer_edit(&mut doc, &mut player, setting);
            assert_eq!(declining(&mut delivery, &plan, &queue, Some(2)).len(), 2);
            assert!(delivery.declined.contains_key(key));
            // A new gesture must not raise the level or repan a signal
            // through the previous setting before recovery.
            let preview = player
                .preview(
                    doc.document_id(),
                    doc.revision(),
                    vec![(target.clone(), "source-pan".into(), 0.9)],
                )
                .unwrap();
            assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
            drop(preview);
            assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
            assert!(delivery.declined.contains_key(key));
            commit_mixer_edit(&mut doc, &mut player, gate(false));
            let muted = delivery.gates.clone().unwrap();
            assert!(muted.contains(&0));
            queue.finish_pass().unwrap();
            delivery.settle(&plan, &queue).unwrap();
            let repeated = delivery.repeat(&plan).unwrap();
            assert_eq!(seed(&repeated, key), seed(&plan, key));
            assert_eq!(Delivery::default().current_gates(&repeated), Some(muted));
            assert!(delivery.declined.contains_key(key));
            assert_eq!(
                declining(&mut delivery, &plan, &queue, Some(1)),
                [format!("write {value}")]
            );
            assert!(delivery.wanted_gates.is_some());
            commit_mixer_edit(
                &mut doc,
                &mut player,
                MixerEdit::SetChannelLevel { target, level: -9. },
            );
            let writes = declining(&mut delivery, &plan, &queue, None);
            assert_eq!(writes.len(), 2);
            assert!(writes[1].starts_with("gates"));
            let next = delivery.repeat(&plan).unwrap();
            assert_eq!(seed(&next, key).unwrap(), value);
            assert!(
                next.playback
                    .csd_text
                    .contains(&format!("{key} init {value}\n"))
            );
        }
    }

    #[test]
    fn ordinary_pan_retries_a_gate_only_refusal_on_repeat_without_another_level() {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");
        assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_mut().unwrap();
        live.ordinary_panners = true;
        let (queue, plan) = (live.queue(), live.plan.clone());
        let gate = |muted| MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(muted),
            solo: None,
        };
        let mut delivery = Delivery::default();
        let open = delivery.current_gates(&plan).unwrap();
        commit_mixer_edit(&mut doc, &mut player, gate(true));
        let mute = declining(&mut delivery, &plan, &queue, None);
        assert_eq!(mute.len(), 1);
        let closed = delivery.gates.clone().unwrap();
        assert_ne!(closed, open);
        commit_mixer_edit(&mut doc, &mut player, gate(false));
        let refused = declining(&mut delivery, &plan, &queue, Some(1));
        assert_eq!(refused, [format!("gates {open:?}")]);
        assert!(delivery.declined.is_empty());
        commit_mixer_edit(&mut doc, &mut player, gate(true));
        commit_mixer_edit(&mut doc, &mut player, gate(false));
        queue.finish_pass().unwrap();
        delivery.settle(&plan, &queue).unwrap();
        let repeated = delivery.repeat(&plan).unwrap();
        assert_eq!(Delivery::default().current_gates(&repeated), Some(closed));
        let writes = declining(&mut delivery, &repeated, &queue, None);
        assert_eq!(writes.last(), refused.first());
        assert_eq!(delivery.gates, Some(open));
        assert!(delivery.wanted_gates.is_none() && !delivery.held_back);
    }

    #[test]
    fn shared_bypass_retry_waits_for_attenuation_even_after_an_input_advance() {
        for reject_level in [false, true] {
            let mut doc = ProjectDocument::default();
            let xml = include_str!("../../../../rust/fixtures/mixer-insert-study.blue")
                .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
            assert!(doc.load_xml(&xml, "gain.blue", "shared").ok);
            let master = doc.mixer_snapshot().channels.pop().unwrap();
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let queue = Queue::default();
            let mut live =
                Live::new_live_input(plan.clone(), plan.live_state(&doc).unwrap(), queue.clone());
            let mut delivery = Delivery::default();

            // A routine input revision does not start a second handover.
            let rename = blue_data::project::ArrangementEdit::Rename {
                target: doc.instrument_targets()[0].id.clone(),
                name: "Renamed".into(),
            };
            doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(rename)))
                .unwrap()
                .unwrap();
            live.advance(&doc);
            assert!(!queue.lock().shared_gate_batch);

            let mut commit = |edit| {
                let change = doc
                    .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                    .unwrap()
                    .unwrap();
                live.try_commit(&doc, change.inverse.live_edit().unwrap())
                    .unwrap();
            };
            commit(MixerEdit::SetEntryEnabled {
                target: master.pre[0].id.clone(),
                enabled: false,
            });
            let refused = declining(&mut delivery, &plan, &queue, Some(1));
            assert_eq!(refused.len(), 1);
            assert!(refused[0].starts_with("gates"));
            let bypass = delivery.wanted_gates.as_ref().unwrap();
            assert!(delivery.closures(&plan, bypass).is_none());
            // A combined mute and bypass must close the output alone.
            let mut mixed = bypass.clone();
            let output = plan
                .playback
                .mixer_gate_bindings
                .as_ref()
                .unwrap()
                .gates
                .iter()
                .find(|gate| gate.locator.route == "output" && gate.initial == 1)
                .unwrap()
                .ordinal;
            mixed[output] = 0;
            let mut expected = delivery.current_gates(&plan).unwrap();
            expected[output] = 0;
            assert_eq!(delivery.closures(&plan, &mixed), Some(expected));

            let level = |level| MixerEdit::SetChannelLevel {
                target: master.id.clone(),
                level,
            };
            commit(level(-12.));
            let writes = declining(&mut delivery, &plan, &queue, reject_level.then_some(1));
            if reject_level {
                assert_eq!(writes, ["write -12"]);
                commit(level(-18.));
                let retry = declining(&mut delivery, &plan, &queue, None);
                assert_eq!(retry, ["write -18", refused[0].as_str()]);
            } else {
                assert_eq!(writes, ["write -12", refused[0].as_str()]);
            }
        }
    }

    #[test]
    fn ordinary_pan_retries_muting_before_boost_even_after_another_refusal() {
        use blue_data::project::MixerPanMode;
        for reject_again in [false, true] {
            let mut doc = ProjectDocument::default();
            let xml = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");
            assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
            let target = doc.mixer_snapshot().channels[0].id.clone();
            let mode = doc.mixer_patch(MixerEdit::SetPanMode {
                target: target.clone(),
                mode: MixerPanMode::DualPan,
            });
            doc.submit(ProjectOperation::Mixer(mode)).unwrap().unwrap();
            let mut player = Player::default();
            player.enable_preview_test(&doc);
            let live = player.live.as_mut().unwrap();
            live.ordinary_panners = true;
            let (queue, plan) = (live.queue(), live.plan.clone());
            let mut delivery = Delivery::default();
            commit_mixer_edit(
                &mut doc,
                &mut player,
                MixerEdit::SetChannelGates {
                    target: target.clone(),
                    muted: Some(true),
                    solo: None,
                },
            );
            let mute = declining(&mut delivery, &plan, &queue, Some(1));
            assert_eq!(mute.len(), 1);
            assert!(mute[0].starts_with("gates"));
            commit_mixer_edit(
                &mut doc,
                &mut player,
                MixerEdit::SetPanBoost { enabled: true },
            );
            let writes = declining(&mut delivery, &plan, &queue, reject_again.then_some(1));
            assert_eq!(writes[0], mute[0]);
            if reject_again {
                assert_eq!(writes, mute);
                assert!(delivery.committed.is_empty());
                commit_mixer_edit(
                    &mut doc,
                    &mut player,
                    MixerEdit::SetChannelLevel { target, level: -9. },
                );
                let retry = declining(&mut delivery, &plan, &queue, None);
                assert_eq!(retry[0], mute[0]);
                assert_eq!(retry.len(), 2);
            } else {
                assert_eq!(writes[1], "write 1");
            }
            assert_eq!(delivery.committed["gk_blue_score_pan_boost"].value, 1.);
        }
    }

    #[test]
    fn a_declined_level_holds_back_a_gate_opening_until_a_level_lands() {
        let (mut doc, mut player) = project();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let target = targets(&plan, 0.).remove(0).0;
        let level = |level| MixerEdit::SetChannelLevel {
            target: target.clone(),
            level,
        };
        let gate = |muted| MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(muted),
            solo: None,
        };
        let mut delivery = Delivery::default();
        commit_mixer_edit(&mut doc, &mut player, gate(true));
        // The level is declined, and again when the unmute offers it again.
        commit_mixer_edit(&mut doc, &mut player, level(-40.));
        let writes = declining(&mut delivery, &plan, &queue, Some(2));
        assert_eq!(writes.len(), 2, "{writes:?}");
        commit_mixer_edit(&mut doc, &mut player, gate(false));
        let writes = declining(&mut delivery, &plan, &queue, Some(1));
        assert_eq!(writes, ["write -40"], "no opening");
        assert!(queue.take_notice().unwrap().contains("mute or solo"));
        assert!(delivery.committed.is_empty());

        // The waiting unmute follows the next level without another press.
        commit_mixer_edit(&mut doc, &mut player, level(-30.));
        let writes = declining(&mut delivery, &plan, &queue, None);
        assert_eq!(writes.len(), 2, "{writes:?}");
        assert_eq!(writes[0], "write -30");
        assert!(writes[1].starts_with("gates"), "{writes:?}");
    }

    #[test]
    fn a_declined_knob_does_not_hold_back_an_unmute() {
        use blue_data::project::{ArrangementEdit, BsbEdit};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../rust/fixtures/bsb-controls.blue").replacen(
            "<score",
            "<mixer><enabled>true</enabled><channel><name>Master</name>\
             <outChannel>Master</outChannel><level>-6</level>\
             <effectsChain bin=\"pre\"/><effectsChain bin=\"post\"/></channel></mixer><score",
            1,
        );
        assert!(doc.load_xml(&xml, "controls.blue", "declined-knob").ok);
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let gate = |muted| MixerEdit::SetChannelGates {
            target: master.clone(),
            muted: Some(muted),
            solo: None,
        };
        commit_mixer_edit(&mut doc, &mut player, gate(true));
        let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
            target: doc.instrument_targets()[0].id.clone(),
            edit: BsbEdit::SetValue {
                widget: "gain-control".into(),
                value: 0.5,
            },
        });
        let change = doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        commit_mixer_edit(&mut doc, &mut player, gate(false));
        // The knob is offered again with the next batch of any control.
        let writes = declining(&mut Delivery::default(), &plan, &queue, Some(2));
        assert_eq!(writes.len(), 4, "{writes:?}");
        assert_eq!(writes[1], writes[2], "{writes:?}");
        assert!(writes[3].starts_with("gates"), "{writes:?}");
    }

    #[test]
    fn a_declined_preview_is_dropped_and_the_pass_continues() {
        let (doc, player) = project();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        let drag = player
            .preview(&plan.document, doc.revision(), targets(&plan, -22.))
            .unwrap();
        assert_eq!(
            declining(&mut delivery, &plan, &queue, Some(1)),
            ["write -22"]
        );
        assert!(player.preview_values().is_empty());
        assert!(!drag.update(targets(&plan, -23.)));
        assert!(queue.take_notice().unwrap().contains("refused"));
        assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
    }

    #[test]
    fn a_large_edit_is_written_in_batches_and_a_declined_batch_is_retried() {
        let (doc, player) = project();
        let plan = player.live.as_ref().unwrap().plan.clone();
        let (owner, id, value) = targets(&plan, -12.).remove(0);
        let sample = plan.manual_preview(&doc, &owner, &id, value).unwrap();
        let queue = Queue::default();
        let mut delivery = Delivery::default();
        let mut values = Values::new();
        for index in 0..300 {
            let mut value = sample.clone();
            value.channel = format!("c{index:03}");
            delivery.unknown.insert(value.channel.clone());
            values.insert(value.channel.clone(), value);
        }
        let mut sizes = Vec::new();
        let mut apply = |delivery: &mut Delivery, decline: usize| {
            delivery
                .apply(&plan, &queue, values.clone(), &mut |write| {
                    let Write::Controls(batch) = write else {
                        panic!("unexpected write");
                    };
                    sizes.push(batch.len());
                    if sizes.len() == decline {
                        Err(DeliveryError::Rejected("refused".into()))
                    } else {
                        Ok(())
                    }
                })
                .unwrap()
                .len()
        };
        assert_eq!(apply(&mut delivery, 2), 44);
        assert_eq!(delivery.sounding.len(), 256);
        assert_eq!(apply(&mut delivery, 0), 0);
        assert_eq!(sizes, [256, 44, 44]);
    }

    /// Note moves and input settings require that nothing else changed since
    /// the pass state, so a deferred edit must leave that state current.
    #[test]
    fn a_deferred_edit_leaves_the_pass_state_able_to_advance() {
        let (mut doc, mut player) = project();
        let live = player.live.as_mut().unwrap();
        let target = targets(&live.plan, 0.).remove(0).0;
        let level = MixerEdit::SetChannelLevel {
            target,
            level: -30.,
        };
        let patch = doc.mixer_patch(level);
        doc.submit(ProjectOperation::Mixer(patch)).unwrap();
        live.defer(&doc, LiveEdit::Manual, "No write.");
        let patch = doc.clips_patch(blue_data::project::ClipsEdit::CreateScene {});
        doc.submit(ProjectOperation::Clips(patch)).unwrap();
        live.advance(&doc);
        assert!(live.follows(&doc));
    }

    #[test]
    fn one_owner_is_never_split_across_batches() {
        let (doc, player) = project();
        let plan = player.live.as_ref().unwrap().plan.clone();
        let (owner, id, value) = targets(&plan, -12.).remove(0);
        let sample = plan.manual_preview(&doc, &owner, &id, value).unwrap();
        let mut delivery = Delivery::default();
        let mut values = Values::new();
        // Two voices whose channel names interleave.
        for index in 0..310 {
            let mut value = sample.clone();
            value.owner = format!("voice{}", index % 2);
            value.channel = format!("c{index:03}");
            delivery.unknown.insert(value.channel.clone());
            values.insert(value.channel.clone(), value);
        }
        let mut batches = Vec::new();
        delivery
            .apply(&plan, &Queue::default(), values.clone(), &mut |write| {
                let Write::Controls(batch) = write else {
                    panic!("unexpected write");
                };
                let mut owners: Vec<_> = batch
                    .iter()
                    .map(|(channel, _)| values[channel].owner.clone())
                    .collect();
                owners.dedup();
                batches.push((batch.len(), owners));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            batches,
            [(155, vec!["voice0".into()]), (155, vec!["voice1".into()])]
        );

        // The channels of one Machine stay together although each is private.
        for (index, value) in values.values_mut().enumerate() {
            value.owner = value.channel.clone();
            value.machine = Some(format!("voice{}", index % 2));
        }
        delivery.unknown.extend(values.keys().cloned());
        let mut machines = Vec::new();
        delivery
            .apply(&plan, &Queue::default(), values.clone(), &mut |write| {
                let Write::Controls(batch) = write else {
                    panic!("unexpected write");
                };
                let mut owners: Vec<_> = batch
                    .iter()
                    .map(|(channel, _)| values[channel].machine.clone().unwrap())
                    .collect();
                owners.dedup();
                machines.push((batch.len(), owners));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            machines,
            [(155, vec!["voice0".into()]), (155, vec!["voice1".into()])]
        );
    }

    #[test]
    fn a_full_queue_merges_adjacent_values_instead_of_failing() {
        let (mut doc, mut player) = project();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let target = targets(&plan, 0.).remove(0).0;
        for step in 0..140 {
            let edit = MixerEdit::SetChannelLevel {
                target: target.clone(),
                level: -20. - f64::from(step % 2),
            };
            commit_mixer_edit(&mut doc, &mut player, edit);
        }
        assert_eq!(queue.lock().pending.len(), 128);
        let writes = declining(&mut Delivery::default(), &plan, &queue, None);
        assert_eq!(writes.last().unwrap(), "write -21");
        assert!(queue.take_notice().is_none());
    }

    /// A Machine channel reader and its independent copy.
    fn machines() -> (ProjectDocument, Player, Vec<String>) {
        let voice = |start: u32| {
            format!(
                r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode>
                <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
                <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
                  <instrumentText>kGain = &lt;level&gt;</instrumentText>
                  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
                    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
                      <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.2</value>
                    </bsbObject></bsbObject></graphicInterface>
                  <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.2" automationEnabled="false">
                    <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
                  </parameter></parameterList>
                </instrument>
                <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
                <comment/></soundObject>"#
            )
        };
        let xml = crate::test_support::SINE.replace(
            "</soundLayer>",
            &format!("{}{}</soundLayer>", voice(0), voice(3)),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "machines.blue", "live").ok);
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let targets = doc
            .object_properties_targets()
            .into_iter()
            .filter(|t| t.kind == blue_data::project::ObjectPropertiesKind::Machine)
            .map(|t| t.id)
            .collect();
        (doc, player, targets)
    }

    fn machine_edit(
        doc: &mut ProjectDocument,
        player: &mut Player,
        target: &str,
        edit: blue_data::project::MachineEdit,
    ) -> blue_data::project::ProjectChange {
        let edit = blue_data::project::SoundObjectEdit::Machine { edit };
        let patch = doc.sound_object_patch(target.into(), edit);
        let change = doc
            .submit(ProjectOperation::SoundObject(patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
        change
    }

    /// Drain once, returning every write. `refuse` declines that one.
    fn drained(
        delivery: &mut Delivery,
        plan: &EnginePlan,
        queue: &Queue,
        refuse: bool,
    ) -> Vec<String> {
        let mut writes = Vec::new();
        delivery
            .drain(plan, queue, |write| {
                writes.push(match write {
                    Write::Controls(values) => format!("{values:?}"),
                    Write::Create(_) => "create".into(),
                    Write::Automation(_) => "automation".into(),
                    Write::Delete(_) => "delete".into(),
                    _ => panic!("unexpected write"),
                });
                if refuse {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        writes
    }

    #[test]
    fn repeated_machine_preview_and_late_refusal_stay_with_their_pass() {
        let xml = include_str!("../../../../rust/fixtures/repeated-machine.blue");
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "repeated.blue", "live").ok);
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let owner = plan
            .machine_channels()
            .into_iter()
            .next()
            .unwrap()
            .placement;
        let gain = |value| vec![(owner.clone(), "gain".into(), value)];
        let preview = player
            .preview(&plan.document, doc.revision(), gain(0.5))
            .unwrap();
        assert_eq!(player.preview_values().len(), 4);
        let mut old = Delivery::default();
        let mut writes = 0;
        old.drain(&plan, &queue, |write| {
            let Write::Controls(values) = write else {
                panic!("expected gain controls")
            };
            writes += values.len();
            // Simulate a negative reply returning after Stop and replay.
            player.stop();
            player.enable_preview_test(&doc);
            Err(DeliveryError::Rejected("retired pass".into()))
        })
        .unwrap();
        assert_eq!(writes, 4);
        assert!(player.preview_values().is_empty());
        let new = player.live.as_ref().unwrap().queue();
        assert!(new.take_notice().is_none());
        let current = player
            .preview(&plan.document, doc.revision(), gain(0.3))
            .unwrap();
        drop(preview);
        assert_eq!(player.preview_values().len(), 4);
        assert!(player.preview_values().iter().all(|target| target.2 == 0.3));
        drop(current);
        assert!(player.preview_values().is_empty());
    }

    #[test]
    fn machine_values_preview_commit_replay_decline_and_repeat_on_their_channel() {
        use blue_data::project::{
            BsbEdit, BsbPresetEdit, MachineEdit, ScoreLinePoint, SelectionEdit,
        };

        let (mut doc, mut player, targets) = machines();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        let mut drain = |refuse| drained(&mut delivery, &plan, &queue, refuse);
        let write = |value: f64| format!("[(\"gk_blue_auto1\", {value:?})]");
        let bsb = |edit| MachineEdit::Bsb {
            edit: Box::new(edit),
            phase: None,
        };
        let turn = |value| MachineEdit::SetParameterValue {
            parameter: "level".into(),
            value,
        };

        let drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(targets[1].clone(), "level".into(), 0.5)],
            )
            .unwrap();
        assert_eq!(drain(false), [write(0.5)]);
        drop(drag);
        assert_eq!(drain(false), [write(0.2)]);

        let preset = BsbPresetEdit::AddPreset {
            parent: vec![],
            name: "held".into(),
            id: "held".into(),
        };
        let stored = BsbEdit::Presets { edit: preset };
        machine_edit(&mut doc, &mut player, &targets[1], bsb(stored));
        assert!(drain(false).is_empty());

        let change = machine_edit(&mut doc, &mut player, &targets[1], turn(0.4));
        assert_eq!(drain(false), [write(0.4)]);
        let undone = doc.replay(&change.inverse).unwrap();
        player.reconcile(Some((&doc, undone.inverse.live_edit().unwrap())));
        assert_eq!(drain(false), [write(0.2)]);
        doc.replay(&undone.inverse).unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert_eq!(drain(false), [write(0.4)]);
        let preset = "held".into();
        machine_edit(
            &mut doc,
            &mut player,
            &targets[1],
            bsb(BsbEdit::Recall { preset }),
        );
        assert_eq!(drain(false), [write(0.2)]);

        // A declined value is reported and offered again with the next edit.
        machine_edit(&mut doc, &mut player, &targets[1], turn(0.6));
        assert_eq!(drain(true), [write(0.6)]);
        assert!(queue.take_notice().unwrap().contains("refused"));
        machine_edit(&mut doc, &mut player, &targets[1], turn(0.7));
        assert_eq!(drain(false), [write(0.7)]);

        let curve = |enabled| MachineEdit::SetAutomation {
            parameter: "level".into(),
            enabled,
            curve: "LINEAR".into(),
            resolution: "-1".into(),
            points: [0., 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
        };
        machine_edit(&mut doc, &mut player, &targets[1], curve(true));
        assert!(drain(false).contains(&"create".into()));
        machine_edit(&mut doc, &mut player, &targets[1], curve(false));
        let removed = drain(false);
        assert_eq!(removed, ["delete".into(), write(0.7)]);

        let repeated = delivery.repeat(&plan).unwrap();
        let values: Vec<_> = repeated.controls.iter().map(|c| c.value).collect();
        assert_eq!(values, [0.2, 0.7]);

        // Removing a placement is a structural edit and ends the pass.
        let patch = doc.selection_patch(SelectionEdit::Remove {
            targets: vec![targets[0].clone()],
        });
        let change = doc
            .submit(ProjectOperation::Selection(patch))
            .unwrap()
            .unwrap();
        assert_eq!(change.inverse.live_edit(), None);
    }

    #[test]
    fn machine_edits_keep_playing_and_only_waiting_ones_say_so() {
        use blue_data::project::{BsbEdit, MachineEdit, MachineTextField, ScoreLinePoint};

        let (mut doc, mut player, targets) = machines();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        let mut drain = || drained(&mut delivery, &plan, &queue, false);
        // Flat on every grid, so only the definition tells resolutions apart.
        let curve = |resolution: &str| MachineEdit::SetAutomation {
            parameter: "level".into(),
            enabled: true,
            curve: "LINEAR".into(),
            resolution: resolution.into(),
            points: [0., 1.].map(|x| ScoreLinePoint { x, y: 0.5 }).into(),
        };
        machine_edit(&mut doc, &mut player, &targets[0], curve("0.5"));
        assert!(!drain().is_empty());
        machine_edit(&mut doc, &mut player, &targets[0], curve("0.25"));
        assert!(!drain().is_empty(), "a resolution change was not sent");

        // Performing the automated knob is heard through its curve.
        let performed = MachineEdit::Bsb {
            edit: Box::new(BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.75,
            }),
            phase: Some(0.25),
        };
        machine_edit(&mut doc, &mut player, &targets[0], performed);
        assert!(!drain().is_empty());
        assert_eq!(queue.take_notice(), None);

        let text = |field, value: &str| MachineEdit::SetText {
            field,
            value: value.into(),
        };
        let quiet = [
            MachineEdit::SetInterfaceEditEnabled { enabled: false },
            text(MachineTextField::Comment, "later"),
        ];
        for edit in quiet {
            machine_edit(&mut doc, &mut player, &targets[0], edit);
            assert!(player.live.is_some());
            assert!(drain().is_empty());
            assert_eq!(queue.take_notice(), None);
        }
        let code = text(MachineTextField::InstrumentText, "kGain = 2 * <level>");
        machine_edit(&mut doc, &mut player, &targets[0], code);
        assert!(player.live.is_some(), "a code edit stopped playback");
        assert!(drain().is_empty());
        assert_eq!(queue.take_notice().as_deref(), Some(DEFERRED));
        // A loop repeats the code its pass was given.
        let repeated = delivery.repeat(&plan).unwrap();
        assert!(!repeated.playback.csd_text.contains("kGain = 2 *"));
    }

    #[test]
    fn a_refused_curve_leaves_the_knob_to_be_written_when_it_goes() {
        use blue_data::project::{BsbEdit, MachineEdit, ScoreLinePoint};

        let (mut doc, mut player, targets) = machines();
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        let mut drain = |refuse| drained(&mut delivery, &plan, &queue, refuse);
        let curve = |enabled| MachineEdit::SetAutomation {
            parameter: "level".into(),
            enabled,
            curve: "LINEAR".into(),
            resolution: "-1".into(),
            points: [0., 0.5, 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
        };
        machine_edit(&mut doc, &mut player, &targets[0], curve(true));
        assert_eq!(drain(true), ["create"]);
        assert!(queue.take_notice().is_some());

        // Performed where the curve already has that value: no curve to send.
        let performed = MachineEdit::Bsb {
            edit: Box::new(BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.5,
            }),
            phase: Some(0.5),
        };
        machine_edit(&mut doc, &mut player, &targets[0], performed);
        assert!(drain(false).is_empty());
        assert_eq!(queue.take_notice().as_deref(), Some(SILENT_CURVE));

        machine_edit(&mut doc, &mut player, &targets[0], curve(false));
        assert_eq!(drain(false), ["[(\"gk_blue_auto0\", 0.5)]"]);
    }

    #[test]
    fn a_curve_no_play_could_take_is_not_promised_to_the_next_one() {
        use blue_data::project::{LiveControlError, MachineEdit, ScoreLinePoint};

        // Curves can't be placed beneath a layer's note processor.
        let voice = r#"<soundObject type="Machine"><outputMode>BOTH</outputMode>
          <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
          <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
            <instrumentText>kGain = &lt;level&gt;</instrumentText><graphicInterface/>
            <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.2"/>
            </parameterList></instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/>
          <noteText>i&lt;MACHINE_ID&gt; 0 2</noteText><commandLine/></scoreGeneration>
          <comment/></soundObject>"#;
        let chain = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor">
          <pfield>2</pfield><value>0</value></noteProcessor></noteProcessorChain>"#;
        let xml = crate::test_support::SINE
            .replace("</soundLayer>", &format!("{voice}{chain}</soundLayer>"));
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "machines.blue", "live").ok);
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let target = (doc.object_properties_targets().into_iter())
            .find(|t| t.kind == blue_data::project::ObjectPropertiesKind::Machine)
            .unwrap()
            .id;
        let live = player.live.as_ref().unwrap();
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        let edit = MachineEdit::SetAutomation {
            parameter: "level".into(),
            enabled: true,
            curve: "LINEAR".into(),
            resolution: "-1".into(),
            points: [0., 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
        };
        machine_edit(&mut doc, &mut player, &target, edit);
        assert!(drained(&mut delivery, &plan, &queue, false).is_empty());
        let notice = queue.take_notice().unwrap();
        assert!(notice.contains(LiveControlError::UNPLAYABLE), "{notice}");
        assert!(!notice.contains("next Play"), "{notice}");
    }
}
