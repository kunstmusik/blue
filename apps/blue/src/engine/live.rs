//! UI edits change one bounded set of desired controls. Only the owned
//! worker talks to the engine. Its confirmed state advances after a receipt,
//! never from equality with an unsolicited or potentially stale reading.
use super::{MeterLayout, Player};
use blue_data::project::{EngineAutomationValue, EngineLiveUpdate};
use blue_data::project::{
    EngineLiveState, EngineManualValue, EnginePlan, LiveControlError, LiveEdit, ProjectDocument,
};
use blue_host::engine::{
    AutomationUpdate, DeliveryError, DynamicMixerControl, EngineSession, ManualGainControl,
};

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
    InsertedCurve(Arc<mixer::curve::Curve>),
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
pub(super) const DEFERRED: &str =
    "Some edits cannot be applied live. They will be heard on the next Play.";
pub(super) const ORCHESTRA_PENDING: &str = "The instrument was edited in the project. The running pass keeps its current source until Apply to Audio or the next Play.";
const UNCONFIRMED: &str = "The change was sent to the running pass. If the engine cannot take it, it is heard on the next Play.";
const SILENT_CURVE: &str = "The curve isn't playing, so this knob change isn't heard.";

fn assignment_notice() -> String {
    format!("{DEFERRED}\nHeld notes and later Score notes keep their original assignments.")
}

#[cfg(test)]
impl Player {
    pub(crate) fn confirmed_mixer_graph(&self) -> blue_data::project::LiveMixerRoutingGraph {
        self.live
            .as_ref()
            .expect("active performance")
            .queue()
            .desired()
            .expect("live queue")
            .audible_graph
            .clone()
            .expect("confirmed Mixer graph")
    }

    pub(crate) fn confirmed_mixer_placements(&self) -> Vec<(String, usize, usize)> {
        self.live
            .as_ref()
            .expect("active Score")
            .queue()
            .desired()
            .expect("live queue")
            .gate_owners
            .as_ref()
            .expect("confirmed Mixer")
            .cold_placements()
            .to_vec()
    }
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

#[derive(Clone)]
enum PreviewControl {
    Route(DynamicMixerControl),
    Gain(ManualGainControl),
    Inserted(mixer::curve::Released),
}

impl PreviewControl {
    fn write(self, session: &mut EngineSession, value: f64) -> Result<(), DeliveryError> {
        match self {
            Self::Route(control) => session.write_dynamic_mixer_control(&control, value),
            Self::Gain(control) => session.write_manual_gain(&control, value),
            Self::Inserted(control) => control.write(session, value),
        }
    }

    fn accepts(&self, state: &EngineLiveState, owner: &str, id: &str, value: f64) -> bool {
        match self {
            Self::Route(control) => {
                let target = control.target();
                target.owner == owner && target.parameter_id == id && target.accepts(value)
            }
            Self::Inserted(control) => control.accepts(state, owner, id, value),
            Self::Gain(control) => {
                control.owner() == owner
                    && state.manual_gain_preview(owner, id, value)
                        == Some((control.binding(), control.amount()))
            }
        }
    }
}

struct Overlay {
    dynamic: Option<Drag<PreviewControl>>,
    identity: Arc<()>,
    values: Values,
    routed: RoutedValues,
}

fn mixer_delivery(kind: LiveEdit) -> bool {
    matches!(
        kind,
        LiveEdit::Bypass
            | LiveEdit::MixerStructure
            | LiveEdit::MixerEffects
            | LiveEdit::MixerRouting
            | LiveEdit::MixerSendEnabled
            | LiveEdit::MixerSendAmount
            | LiveEdit::Mixed { routes: true, .. }
            | LiveEdit::Mixed { effects: true, .. }
    )
}

/// A placement that still waits belongs above the Mixer strips. Keep the
/// disposition with its text through coalescing, including worker replies.
pub(super) enum DeliveryNotice {
    Output(String),
    MixerWaiting(String),
}

impl std::ops::Deref for DeliveryNotice {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Output(text) | Self::MixerWaiting(text) => text,
        }
    }
}

impl From<&str> for DeliveryNotice {
    fn from(text: &str) -> Self {
        Self::Output(text.into())
    }
}

#[derive(Default)]
struct Desired {
    dynamic_lanes: dynamic_automation::Lanes,
    parallel_origin: Option<Arc<mixer::ParallelOrigin>>,
    dynamic_controls: Option<Arc<[DynamicMixerControl]>>,
    manual_gains: Vec<ManualGainControl>,
    dynamic_pending: bool,
    // Compiled fader channels outlive their strips. Each startup Subchannel
    // keeps its own last unconfirmed membership change, including Undo.
    compiled_subchannels: BTreeMap<String, Weak<std::sync::atomic::AtomicU32>>,
    // The last ordered barrier that may replace the confirmed inserts.
    // Sample file preparation is cancellable even across ordered rack
    // barriers. Other publications keep their own audible order.
    sample_revision: u32,
    preparing_sample: std::sync::Weak<std::sync::atomic::AtomicU32>,
    pending_inserts: std::sync::Weak<std::sync::atomic::AtomicU32>,
    // Retain no proposal after delivery. A deferred edit may discard
    // routed_queued while this exact paste is still in flight.
    pending_gain: std::sync::Weak<blue_data::project::LiveMixerRoutingCandidate>,
    // The preceding gain change can be between dequeue and acknowledgement.
    // Its proposal can justify waiting, never authority to write.
    delivering_gain: Weak<mixer::curve::Curve>,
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
    notice: Option<DeliveryNotice>,
    // An asynchronous engine event must survive a simultaneous edit notice.
    event: Option<String>,
    held_layout_notice: bool,
    /// The newest revision that raised a notice.
    waits: u32,
    // A worker can finish a repair between commit taking the previous
    // warning and restoring it. Never re-post a warning it has retired.
    mixer_confirmed: Option<u32>,
    // Only folded startup admission can settle a deferral at the same
    // revision. A grouped restore may still have other work waiting.
    admitting: Option<u32>,
    preview: Option<Overlay>,
    changed: bool,
    machine: machine_apply::Mail,
}

impl Desired {
    fn mixer_warning_resolved(&self) -> bool {
        self.mixer_confirmed
            .is_some_and(|at| at > self.waits || at == self.waits && self.admitting == Some(at))
    }

    fn wait_for_mixer(&mut self, revision: u32, text: String) {
        self.waits = revision;
        self.notice = Some(DeliveryNotice::MixerWaiting(text));
    }

    fn next_delivery(&mut self) -> Option<DeliveryNotice> {
        self.notice
            .take()
            .or_else(|| {
                self.shared_routes
                    .as_mut()?
                    .notice
                    .take()
                    .map(DeliveryNotice::Output)
            })
            .or_else(|| std::mem::take(&mut self.held_layout_notice).then(|| DEFERRED.into()))
    }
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
        desired.manual_gains.clear();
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
            desired.event = Some(notice.into());
        }
    }

    #[cfg(test)]
    pub(super) fn take_notice(&self) -> Option<String> {
        self.take_delivery().map(|notice| match notice {
            DeliveryNotice::Output(text) | DeliveryNotice::MixerWaiting(text) => text,
        })
    }

    #[cfg(test)]
    pub(super) fn take_delivery(&self) -> Option<DeliveryNotice> {
        let mut state = self.desired().ok()?;
        state
            .event
            .take()
            .map(DeliveryNotice::Output)
            .or_else(|| state.next_delivery())
    }

    // Take and publish under the same queue guard. Otherwise a completed
    // receipt could clear the log just before the UI posts the old warning.
    pub(super) fn publish_notices(&self, player: &mut super::Player) {
        let Ok(mut state) = self.desired() else {
            return;
        };
        if let Some(message) = state.next_delivery() {
            player.publish_delivery(message);
        }
        if let Some(event) = state.event.take() {
            player.publish_delivery(DeliveryNotice::Output(event));
        }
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
    dependencies: mixer::Dependencies,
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
            dependencies: mixer::Dependencies::new(&plan),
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
            dependencies: mixer::Dependencies::new(&plan),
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
                desired.notice.get_or_insert_with(|| DEFERRED.into());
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
        let replaced_reader = matches!(kind, LiveEdit::Compiled | LiveEdit::Mixed { .. })
            && self.queue.reader_replaced(doc);
        let (mut earlier, cancelled, delivery_kind) = {
            let Ok(mut desired) = self.queue.desired() else {
                return false;
            };
            if doc.document_id() == self.plan.document
                && doc.revision() > self.revision
                && (replaced_reader
                    || matches!(
                        kind,
                        LiveEdit::MixerStructure
                            | LiveEdit::MixerEffects
                            | LiveEdit::MixerRouting
                            | LiveEdit::Bypass
                    ))
            {
                desired.sample_revision = doc.revision();
                if let Some(active) = desired.preparing_sample.upgrade() {
                    active.store(doc.revision(), Ordering::Release);
                }
            }
            // Capture the warning category before a failed handoff consumes
            // the proof. Editing code outside Master Post normally uses Compiled.
            let delivery_kind = if kind == LiveEdit::Compiled
                && desired
                    .routing
                    .as_ref()
                    .is_some_and(|layout| layout.is_dynamic())
                && self.dependencies.is_waiting_correction(doc)
            {
                LiveEdit::MixerEffects
            } else {
                kind
            };
            desired.readback = None;
            // Serialize cancellation with the worker's exact owner handoff.
            (
                desired.notice.take(),
                self.dependencies.begin_commit(desired.dynamic_pending),
                delivery_kind,
            )
        };
        let checking_layout = self.catching_up || self.held_layout;
        self.layout_ready = false;
        let previous = self.revision;
        let result = self.try_commit(doc, kind);
        if result.is_ok() {
            self.dependencies.accepted(doc, kind, previous);
        }
        let mut independent = None;
        if let Err(reason) = &result
            && self.queue.check().is_ok()
        {
            if kind == LiveEdit::Bypass
                && doc.document_id() == self.plan.document
                && doc.revision() > self.revision
            {
                self.remember_declined_bypass(doc);
            }
            independent = self.observe_blocked_placement(doc);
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
            self.defer(doc, delivery_kind, reason);
        }
        let Ok(mut desired) = self.queue.desired() else {
            return false;
        };
        if let Some(image) = independent {
            self.dependencies
                .queue_independent(&mut desired, self.epoch, doc.revision(), image);
        }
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
            desired.wait_for_mixer(doc.revision(), format!(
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
        if cancelled && desired.blocked_cold_inserts.is_some() && desired.notice.is_none() {
            desired.wait_for_mixer(
                doc.revision(),
                format!("{DEFERRED} The pending Mixer placement was interrupted."),
            );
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
        if !waits
            && !(matches!(earlier, Some(DeliveryNotice::MixerWaiting(_)))
                && desired.mixer_warning_resolved())
        {
            // A protective gate invalidates the unpolled stage announcement,
            // but it cannot confirm the remaining placements.
            desired.notice = match earlier {
                Some(DeliveryNotice::MixerWaiting(text))
                    if matches!(
                        text.as_str(),
                        mixer::INSERTION_APPLIED
                            | mixer::REMOVAL_APPLIED
                            | mixer::RESTORATION_APPLIED
                    ) =>
                {
                    desired
                        .blocked_cold_inserts
                        .map(|_| DeliveryNotice::MixerWaiting(DEFERRED.into()))
                }
                other => other,
            };
        }
        if waits {
            desired.waits = doc.revision();
        }
        waits
    }

    fn installed_controls(
        &self,
        doc: &ProjectDocument,
        layout: &blue_data::project::LiveMixerRoutingStartup,
    ) -> Result<EngineLiveState, blue_data::project::LiveControlError> {
        // Drop the queue lock before projecting the document.
        let owners = self.queue.desired().ok().and_then(|desired| {
            desired
                .gate_owners
                .as_ref()
                .filter(|owners| {
                    desired.epoch == self.epoch && owners.inserted_gain_automation().is_some()
                })
                .cloned()
        });
        match owners {
            Some(owners) => layout.installed_gain_controls(&self.plan, doc, &owners),
            None => layout.installed_controls(&self.plan, doc),
        }
    }

    fn project(
        &self,
        doc: &ProjectDocument,
        routing: Option<&blue_data::project::LiveMixerRoutingStartup>,
    ) -> Result<EngineLiveState, blue_data::project::LiveControlError> {
        self.queue.projection(match routing {
            Some(layout) => self.installed_controls(doc, layout),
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
            desired.manual_gains.clear();
            desired.routed_queued = None;
        }
        let message = if desired.shared_routes.is_some() {
            SHARED_DEFERRED
        } else {
            DEFERRED
        };
        let text = format!("{message} {reason}");
        if mixer_delivery(kind) {
            desired.wait_for_mixer(doc.revision(), text);
        } else {
            desired.notice = Some(DeliveryNotice::Output(text));
        }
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
        // A Definition outside Master Post normally needs recompilation.
        // Only the exact never-installed successor can supply a correction.
        let correction = dynamic
            && matches!(kind, LiveEdit::Compiled | LiveEdit::MixerEffects)
            && self.dependencies.is_waiting_correction(doc);
        if mixer_only || correction {
            return self.commit_mixer(doc, original, parallel, correction);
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
        // Compare successive authored values, not the last receipt. A fader
        // edit must never retry a refused knob or an automation release.
        let private_knob = kind == LiveEdit::Manual
            && self
                .queue
                .desired()?
                .gate_owners
                .as_ref()
                .and_then(|o| o.inserted_gain_automation())
                .is_some_and(|lane| {
                    let id = lane.binding.parameter_id();
                    self.state.manual_gain_preview(&lane.owner, id, 0.)
                        != next.manual_gain_preview(&lane.owner, id, 0.)
                });
        let inserted = routing
            .as_ref()
            .filter(|_| dynamic && lane.is_none())
            .and_then(|layout| {
                let intent = match kind {
                    LiveEdit::Automation if owners.len() == 1 => {
                        mixer::curve::Intent::Automation(owners.first()?)
                    }
                    LiveEdit::Manual if private_knob && owners.is_empty() => {
                        mixer::curve::Intent::Amount(&next)
                    }
                    _ => return None,
                };
                self.inserted_curve(doc, layout, intent)
            });
        let automation = (!owners.is_empty() && lane.is_none() && inserted.is_none()).then(|| {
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
        // Compiled edits can also restore an exact Mixer image (for
        // example Undo of a panning change). Compare it in queue order
        // without implying that other compiled edits reached the engine.
        let gain_proof = routing
            .as_ref()
            .filter(|_| {
                kind == LiveEdit::Compiled
                    && routes.is_none()
                    && !self.state.mixer_switches_changed(&next)
            })
            .and_then(|layout| self.gain_witness(layout, doc));
        let unchanged_gain = gain_proof.as_ref().is_some_and(|proof| {
            self.queue.desired().is_ok_and(|state| {
                state.gain_image_unchanged(proof)
                    || state.shared_routes.is_none()
                        && state
                            .gate_owners
                            .as_ref()
                            .is_some_and(|owners| owners.same_inserted_gain_except_control(proof))
            })
        });
        let republish = structural && !unchanged_gain || dynamic_level && routes.is_some();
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
        // A compiled address can already exist while the restored strip is
        // still awaiting publication. Never replay a withheld gesture on a
        // successor through the next unrelated control delta. Keep grouped
        // edits atomic and leave other manual controls independently live.
        if delta
            .values
            .iter()
            .any(|value| desired.waiting_for_strip(&value.owner))
        {
            if kind != LiveEdit::Manual {
                return Err("A Subchannel is waiting for its audio owner.".into());
            }
            delta
                .values
                .retain(|value| !desired.waiting_for_strip(&value.owner));
            desired.notice = Some(
                if self.live_input {
                    SHARED_DEFERRED
                } else {
                    DEFERRED
                }
                .into(),
            );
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
        // The installed-control projection can classify a restored line
        // as an uncompiled insert, or a released knob as a normal manual
        // target. Neither describes this pass's paired private control.
        let private_update = inserted.is_some();
        if let Some(curve) = inserted {
            edits.push(curve.enqueue(&mut desired)?);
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
        let recheck = routing
            .as_ref()
            .zip(gain_proof)
            .filter(|(_, proof)| unchanged_gain && desired.needs_gain_recheck(proof));
        if desired.pending.len()
            + edits.len()
            + reserve
            + usize::from(startup_route.is_some())
            + usize::from(recheck.is_some())
            > 128
            && (startup_route.is_some()
                || recheck.is_some()
                || !merge_values(&mut desired, &mut edits))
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
            desired.notice = Some(DeliveryNotice::Output(format!(
                "{DEFERRED}\nApply to Audio in the Machine editor sends instrument changes now."
            )));
        } else if assignment_change {
            desired.notice = Some(DeliveryNotice::Output(assignment_notice()));
        } else if (!negotiating
            && ((needs_replay(kind) && !transfers_return)
                // A grouped restore may include unrelated compiled edits.
                || restoring && matches!(original, LiveEdit::Mixed { structural: true, .. })
                || (private_knob || change.deferred.is_some()) && !private_update))
            || kind == LiveEdit::Clips && self.live_input
            || left_out
        {
            if mixer_delivery(original) {
                desired.wait_for_mixer(doc.revision(), DEFERRED.into());
            } else {
                desired.notice = Some(DEFERRED.into());
            }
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
            desired.manual_gains.clear();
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
            desired.wait_for_mixer(doc.revision(), DEFERRED.into());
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
            if let Some((layout, proof)) = recheck {
                desired.recheck_gain(layout, doc, proof)?;
            } else if republish && let Some(layout) = routing {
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
        if let Some((layout, proof)) = recheck {
            desired.recheck_gain(layout, doc, proof)?;
        } else if republish && let Some(layout) = routing {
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
            if let Some(Drag {
                control: PreviewControl::Inserted(receipt),
                ..
            }) = desired.preview.as_ref().and_then(|p| p.dynamic.as_ref())
                && !receipt.current(&desired)
            {
                return false;
            }
            let Some(current) = desired.preview.as_mut() else {
                return false;
            };
            let Some(drag) = &mut current.dynamic else {
                return false;
            };
            if !Arc::ptr_eq(&current.identity, &self.identity)
                || !drag.control.accepts(&self.state, owner, id, *value)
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
            [(owner, id, value)] if routing.as_ref().is_some_and(|r| r.is_dynamic()) => {
                let gain = state.manual_gain_preview(owner, id, *value);
                (gain.is_some() || state.dynamic_preview(owner, id, *value))
                    .then(|| (owner.clone(), id.clone(), *value, gain))
            }
            _ => None,
        };
        let (values, routed) = if dynamic.is_some() {
            (Values::new(), RoutedValues::new())
        } else {
            resolve(&live.queue, state, routing.as_deref(), targets)?
        };
        let mut desired = live.queue.desired().ok()?;
        if desired.epoch != live.epoch
            || values
                .values()
                .any(|value| desired.waiting_for_strip(&value.owner))
        {
            return None;
        }
        let dynamic = if let Some((owner, id, value, gain)) = dynamic {
            if live.held_layout
                || desired.dynamic_pending
                || desired.dynamic_lanes.locked(&id)
                || !matches!(desired.mixer, mixer::Mailbox::Active(_))
            {
                return None;
            }
            let (control, committed) = if let Some((binding, committed)) = gain {
                if live.live_input
                    || !Arc::ptr_eq(routing.as_ref()?, desired.routing.as_ref()?)
                    || !desired.pending.is_empty()
                    || desired.pending_switch.is_some()
                    || desired.blocked_cold_inserts.is_some()
                    || desired.cold_delivery_refusal.is_some()
                    || desired.blocked_warm_switch
                    || !desired.declined_bypasses.is_empty()
                    || !matches!(desired.mixer, mixer::Mailbox::Active(None))
                {
                    return None;
                }
                let owners = desired.gate_owners.as_ref()?;
                let control = if owners
                    .inserted_gain_automation()
                    .is_some_and(|lane| lane.owner == owner)
                {
                    let receipt = live.released_gain(&desired)?;
                    if !receipt.accepts(state, &owner, &id, value) {
                        return None;
                    }
                    PreviewControl::Inserted(receipt)
                } else {
                    let handle = desired
                        .manual_gains
                        .iter()
                        .find(|control| control.owner() == owner && control.binding() == binding)?;
                    if handle.amount() != committed
                        || !owners.cold_manual_gains().contains(&(
                            owner.as_str(),
                            binding,
                            committed,
                        ))
                    {
                        return None;
                    }
                    PreviewControl::Gain(handle.clone())
                };
                (control, committed)
            } else {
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
                (
                    PreviewControl::Route(control.clone()),
                    control.target().amount,
                )
            };
            Some(Drag {
                identity: identity.clone(),
                control,
                value,
                committed,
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
            if let Some(run) = &self.server {
                run.catch_up(document, kind);
            }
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
        if kind == LiveEdit::Compiled && self.queue_shared_owner(document) {
            // The original Mixer strip still carries held releases. Do not
            // project the shortened Arrangement as a new writer or Clip graph.
            if let Some(live) = &mut self.live {
                live.revision = document.revision();
                live.state = Arc::new(live.state.at_revision(live.revision));
                live.conveyed = Arc::new(live.conveyed.at_revision(live.revision));
                if let Ok(mut desired) = live.queue.desired() {
                    desired.readback = None;
                    desired.changed |= desired.preview.take().is_some();
                }
            }
            self.advance_live_input_revision(document, StartupEdit::Controls);
            self.settle_project_wait(document);
            return Some(UNCONFIRMED);
        }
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
                if self.clips_active() {
                    self.advance_live_input_revision(document, StartupEdit::Controls);
                    self.settle_project_wait(document);
                    // A Score join while this body was waiting may have
                    // announced Next Play. Undo can now match the sounding
                    // voice without returning to the startup savepoint.
                    if !self.shared_body_waiting()
                        && !self.compiled_waits()
                        && !self.clips_waiting()
                    {
                        self.retract_deferred();
                    }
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
            self.log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear_mixer_warning();
            self.retract_deferred();
            self.refresh_messages();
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
            self.mark_project_waiting();
            self.notify_clip_deferred();
        } else if waits && !current {
            if held && matches!(kind, LiveEdit::MixerStructure | LiveEdit::MixerRouting) {
                self.mark_layout_waiting();
            } else {
                self.mark_project_waiting();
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

    /// The launcher already tracks what is waiting (a Clip refresh, source,
    /// routing, or compilation). Joining it cannot create a second obligation.
    pub(crate) fn notify_clip_deferred(&mut self) {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice(DEFERRED.into());
        self.new_notice = true;
        self.refresh_messages();
    }

    pub(crate) fn note_deferred(&mut self) {
        self.mark_waiting();
        self.notify_clip_deferred();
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
                Pending::Automation(..)
                | Pending::DynamicAutomation(_)
                | Pending::InsertedCurve(_) => curves += 1,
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
    pub(super) sample_audio: Option<Arc<blue_host::Options>>,
    dynamic: Option<Drag<PreviewControl>>,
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
    InsertedCurve(Arc<mixer::curve::Curve>),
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
    Dynamic(PreviewControl, f64),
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
        let audio = self.sample_audio.clone();
        self.drain(plan, queue, |request| match request {
            Write::InsertedCurve(change) => change.replace(session),
            Write::Delete(channel) => session.delete_automation(channel),
            Write::DynamicAutomation(target, curve) => {
                // A gate or a confirmed route retaining this exact target can
                // renew its endpoint. Use the current host handle.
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
            Write::Routing(update) => queue.deliver_routing(update, session, log, audio.as_deref()),
            Write::Dynamic(control, value) => control.write(session, value),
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
            | Write::InsertedCurve(_)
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
            let receipt = match &write {
                Write::Dynamic(PreviewControl::Inserted(receipt), _) => {
                    receipt.check(queue)?;
                    Some(receipt.clone())
                }
                _ => None,
            };
            let result = send(write);
            if !matches!(result, Err(DeliveryError::Unresolved(_))) {
                queue.delivery_check()?;
                if let Some(receipt) = receipt {
                    receipt.check(queue)?;
                }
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
            let edit = {
                let mut desired = queue.desired()?;
                let Some(edit) = desired.pending.pop_front() else {
                    break;
                };
                if let Pending::InsertedCurve(change) = &edit {
                    desired.delivering_gain = Arc::downgrade(change);
                }
                edit
            };
            // Only the final amount from this exact gesture can consume the
            // private override. Restore before a route can renew its receipt.
            let carry = match (&self.dynamic, &edit) {
                (Some(drag), Pending::InsertedCurve(change)) => change.consumes(drag),
                (Some(drag), Pending::Routing(_)) => {
                    !matches!(drag.control, PreviewControl::Inserted(_))
                }
                _ => false,
            };
            if !carry {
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
                    update.capture_faders(&self.committed);
                    // A private gain override survives unrelated adoptions. Carry
                    // its lease to the final resolved candidate before publishing.
                    update.capture_gain(&mut self.dynamic);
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
                Pending::InsertedCurve(change) => {
                    self.pending_restore = !self
                        .apply(plan, queue, self.committed.clone(), &mut send)?
                        .is_empty();
                    if self.pending_restore {
                        queue.desired()?.changed = true;
                    }
                    self.deliver_inserted_curve(queue, change, &mut send)?;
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
            // A routed mute travels separately from the ordinary fader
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
                desired.event = Some(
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
                desired.event = Some(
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
            queue.desired()?.event = Some(
                "The engine declined a level change. The pending mute or solo change or effect switch will apply once the engine accepts the level.".into(),
            );
            self.wanted_gates = Some(vector);
            return Ok(());
        }
        match send(Write::Gates(vector.clone())) {
            Ok(()) => self.gates = Some(vector),
            Err(error @ DeliveryError::Unresolved(_)) => return Err(error.to_string()),
            Err(error) => {
                queue.desired()?.event = Some(declined_notice(&error));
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
            desired.event = Some(format!(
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
                queue.desired()?.event = Some(format!(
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
                    Err(error) => queue.desired()?.event = Some(declined_notice(&error)),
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
            if matches!(write, Write::InsertedCurve(_)) {
                return Err(DeliveryError::Fenced);
            }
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
mod tests;
