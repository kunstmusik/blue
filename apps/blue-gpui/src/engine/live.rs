//! UI edits change one bounded set of desired controls. Only the owned
//! worker talks to the engine. Its confirmed state advances after a receipt,
//! never from equality with an unsolicited or potentially stale reading.
use super::{MeterLayout, Player};
use blue_data::project::{EngineAutomationValue, EngineLiveUpdate};
use blue_data::project::{
    EngineLiveState, EngineManualValue, EnginePlan, LiveEdit, ProjectDocument,
};
use blue_host::engine::{AutomationUpdate, DeliveryError, EngineSession};

mod automation;
mod mixer;
pub(crate) use mixer::MixerStartup;

enum Pending {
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
    sync::{Arc, Mutex, PoisonError, Weak},
};

type Target = (String, String, f64);
type Values = BTreeMap<String, EngineManualValue>;
type RoutedValues = BTreeMap<u16, f64>;

/// Drains without a successful restore before a refused one is abandoned.
const RESTORE_LIMIT: u8 = 8;

struct Overlay {
    identity: Arc<()>,
    values: Values,
    routed: RoutedValues,
}

#[derive(Default)]
struct Desired {
    mixer: mixer::Mailbox,
    routing: Option<Arc<blue_data::project::LiveMixerRoutingStartup>>,
    applied_routed: Option<RoutedValues>,
    mixer_revision: Arc<std::sync::atomic::AtomicU32>,
    routing_fence: Option<Arc<std::sync::atomic::AtomicU32>>,
    epoch: u64,
    pending: std::collections::VecDeque<Pending>,
    notice: Option<String>,
    preview: Option<Overlay>,
    changed: bool,
}

#[derive(Clone, Default)]
pub(super) struct Queue(Arc<Mutex<Desired>>);

impl Queue {
    #[cfg(test)]
    pub(super) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    // Revoke this pass before teardown can block. An edit that never
    // reached the performer cannot be silently carried across a loop.
    pub(super) fn finish_pass(&self) -> Result<(), String> {
        let mut desired = self.lock();
        desired.epoch = desired.epoch.checked_add(1).ok_or("Loop epoch exhausted")?;
        desired.preview = None;
        desired.changed = true;
        if desired.mixer.retire() || !desired.pending.is_empty() {
            return Err("Playback ended before the live edit was applied. Play again to hear committed values.".into());
        }
        Ok(())
    }

    pub(super) fn take_notice(&self) -> Option<String> {
        self.lock().notice.take()
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.lock().pending.is_empty()
    }

    pub(super) fn take_applied_routed(&self) -> Option<RoutedValues> {
        self.lock().applied_routed.take()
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

    fn lock(&self) -> std::sync::MutexGuard<'_, Desired> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct Live {
    pub(super) epoch: u64,
    pub(super) live_input: bool,
    plan: Arc<EnginePlan>,
    state: Arc<EngineLiveState>,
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
            revision: plan.revision,
            bindings_current: true,
            plan,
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
            revision: plan.revision,
            bindings_current: true,
            plan,
            state: Arc::new(state),
            routed: None,
            queue,
        }
    }

    pub(super) fn advance_unchanged(&mut self, doc: &ProjectDocument) -> bool {
        let Ok(next) = self.plan.live_state(doc) else {
            return false;
        };
        let Ok(delta) = self.state.update_to(&next) else {
            return false;
        };
        if !delta.values.is_empty() || delta.gates.is_some() {
            return false;
        }
        self.state = Arc::new(next);
        self.refresh_routed(doc, self.queue.routing().is_none());
        self.revision = doc.revision();
        true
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
                let state = layout.live_state(&self.plan, doc).ok()?;
                Some((layout, Arc::new(state)))
            });
    }

    pub(super) fn queue(&self) -> Queue {
        self.queue.clone()
    }

    fn commit(&mut self, doc: &ProjectDocument, kind: LiveEdit) -> Result<(), String> {
        let routing = self.queue.routing();
        let waiting = routing.is_none();
        if matches!(
            kind,
            LiveEdit::MixerEffects | LiveEdit::MixerRouting | LiveEdit::MixerSendEnabled
        ) || matches!(kind, LiveEdit::Gates | LiveEdit::MixerSendAmount) && routing.is_some()
        {
            return self.commit_mixer(doc, kind);
        }
        // Unsupported routing engines use the ordinary compiled amount channel.
        let kind = if kind == LiveEdit::MixerSendAmount {
            LiveEdit::Manual
        } else {
            kind
        };
        let next = if let Some(layout) = routing {
            layout.installed_controls(&self.plan, doc)
        } else {
            self.plan.live_state(doc).or_else(|error| {
                if matches!(kind, LiveEdit::Manual | LiveEdit::Gates)
                    && self.queue.fixed_mixer_active()
                {
                    return self.plan.live_master_controls(doc);
                }
                Err(error)
            })
        }
        .map_err(|e| e.to_string())?;
        let edit = if kind == LiveEdit::Automation {
            Pending::Automation(
                doc.revision(),
                self.state
                    .changed_automation_ids(&next)
                    .map_err(|e| e.to_string())?,
                self.state
                    .automation_updates_to(&next)
                    .map_err(|e| e.to_string()),
            )
        } else {
            let edit = self.state.update_to(&next).map_err(|e| e.to_string())?;
            if matches!(kind, LiveEdit::Manual) && edit.gates.is_some()
                || matches!(kind, LiveEdit::Gates) && !edit.values.is_empty()
                || kind == LiveEdit::Clips && (!edit.values.is_empty() || edit.gates.is_some())
                || edit.values.len() > 256
            {
                return Err("The edit exceeds the live control scope.".into());
            }
            Pending::Controls(edit)
        };
        self.refresh_routed(doc, waiting);
        let mut desired = self.queue.lock();
        if desired.epoch != self.epoch && kind != LiveEdit::Clips {
            return Err("The previous loop pass ended.".into());
        }
        self.revision = doc.revision();
        self.state = Arc::new(next);
        desired.changed |= desired.preview.take().is_some();
        // Presentation-only edits advance the document fence, but can
        // never leave a pass waiting for an audio receipt.
        if matches!(&edit, Pending::Automation(_,_,Ok(values)) if values.is_empty())
            || matches!(&edit, Pending::Controls(delta) if delta.values.is_empty() && delta.gates.is_none())
        {
            return Ok(());
        }
        if desired.pending.len() >= 128 {
            return Err("Too many pending live controls.".into());
        }
        // Controls and route/gate changes share their audible order. Future
        // route edits must not supersede a route on the other side of this write.
        desired.routing_fence = None;
        desired.pending.push_back(edit);
        desired.changed = true;
        Ok(())
    }
}

/// A gesture can never follow a control into a new project, revision or run.
/// Dropping a superseded lease cannot restore over a newer committed value.
pub(crate) struct Preview {
    identity: Arc<()>,
    queue: Weak<Mutex<Desired>>,
    state: Arc<EngineLiveState>,
    routing: Option<Arc<blue_data::project::LiveMixerRoutingStartup>>,
}

fn resolve(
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
            let value = state.send_preview(&owner, &id, value).ok()?;
            if routed.insert(token, value).is_some() {
                return None;
            }
        } else {
            let value = state.manual_preview(&owner, &id, value).ok()?;
            if values.insert(value.channel.clone(), value).is_some() {
                return None;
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
        let Some((values, routed)) = resolve(&self.state, self.routing.as_deref(), targets) else {
            return false;
        };
        let mut desired = queue.lock().unwrap_or_else(PoisonError::into_inner);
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
        let mut desired = queue.lock().unwrap_or_else(PoisonError::into_inner);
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
        let (values, routed) = resolve(state, routing.as_deref(), targets)?;
        let identity = Arc::new(());
        let mut desired = live.queue.lock();
        if desired.epoch != live.epoch {
            return None;
        }
        desired.preview = Some(Overlay {
            identity: identity.clone(),
            values,
            routed,
        });
        desired.changed = true;
        Some(Preview {
            identity,
            queue: Arc::downgrade(&live.queue.0),
            state: state.clone(),
            routing,
        })
    }

    pub(crate) fn reconcile(&mut self, edit: Option<(&ProjectDocument, LiveEdit)>) {
        if self.live.is_none()
            && let Some((plan, state, queue)) = self.take_live_input_ready()
        {
            self.live = Some(Live::new_live_input(plan, state, queue));
        }
        if let Some((doc, LiveEdit::ManagedInput)) = edit
            && self.accept_input_revision(doc)
        {
            if let Some(live) = self.live.as_mut()
                && live.live_input
                && !live.advance_unchanged(doc)
            {
                self.stop();
            }
            return;
        }
        if self.clips_active() {
            if let Some((
                document,
                kind @ (LiveEdit::Manual | LiveEdit::Gates | LiveEdit::MixerSendAmount),
            )) = edit
                && self.live.as_ref().is_some_and(|live| live.live_input)
                && self.clips_status().is_some_and(|s| {
                    s.input.ready()
                        && s.document == document.document_id()
                        && s.revision.checked_add(1) == Some(document.revision())
                })
            {
                match self.live.as_mut().unwrap().commit(document, kind) {
                    Ok(()) => {
                        self.advance_live_input_revision(document);
                        return;
                    }
                    Err(reason) => {
                        self.stop();
                        self.fail(format!(
                            "{reason} Turn on Project Audio again to hear the committed project."
                        ));
                        return;
                    }
                }
            }
            // The launcher owns one compiled graph at the captured revision.
            // A project edit invalidates queued commands and native replies.
            self.stop();
            return;
        }
        if let Some((document, LiveEdit::Clips)) = edit
            && self.live.is_none()
            && self
                .server
                .as_ref()
                .is_some_and(|run| run.observe_grid(document))
        {
            return;
        }
        if let Some((document, kind @ (LiveEdit::ScheduledNoteMove | LiveEdit::Orchestra))) = edit {
            self.request_scheduled_edit(document, kind);
            return;
        }
        if let Some((document, kind)) = edit
            && let Some(live) = self.live.as_mut()
            && (self.position.is_some() || kind == LiveEdit::Clips)
        {
            match live.commit(document, kind) {
                Ok(()) => {
                    // A shared schedule shares this history's revisions.
                    if let Some(run) = &self.server {
                        run.observe_grid(document);
                    }
                    return;
                }
                Err(reason) => {
                    self.stop();
                    self.fail(format!(
                        "{reason} Play again to hear the committed project."
                    ));
                    return;
                }
            }
        }
        self.stop();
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
    sounding: Values,
    committed: Values,
    sounding_routed: RoutedValues,
    committed_routed: RoutedValues,
    /// Drains since a refusal in which no Send could be restored.
    refused: Option<u8>,
    gates: Option<Vec<u8>>,
    confirmed: BTreeMap<String, EngineAutomationValue>,
    deferred: Vec<automation::Group>,
}

enum Write {
    Automation(Vec<AutomationUpdate>),
    Controls(Vec<(String, f64)>),
    Gates(Vec<u8>),
    Routing(mixer::RoutingUpdate),
    RoutingControl(u16, f64),
}

impl Delivery {
    pub(super) fn flush(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        session: &mut EngineSession,
        log: &super::Log,
    ) -> Result<(), String> {
        self.drain(plan, queue, |request| match request {
            Write::Automation(entries) => session.update_automations(entries),
            Write::Controls(values) => session.write_controls(values),
            Write::Routing(update) => queue.deliver_routing(update, session, log),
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
                    let control = controls.find(|c| c.channel == *channel).unwrap();
                    format!("{}={value}", control.parameter_id)
                })),
                Write::Gates(vector) => writes.push(format!("gates={vector:?}")),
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
            Write::Controls(values) => write(values).map_err(DeliveryError::Rejected),
            Write::Automation(_) => panic!("unexpected automation"),
            Write::Gates(_) | Write::Routing(_) | Write::RoutingControl(..) => {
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
        // A gate opening must never overtake attenuation and a gain increase
        // must never overtake a mute. Only transient pointer motion coalesces.
        // Limit each poll to the work already queued at its beginning.
        let count = queue.lock().pending.len();
        for _ in 0..count {
            let Some(edit) = queue.lock().pending.pop_front() else {
                break;
            };
            let edit = match edit {
                Pending::Controls(edit) => edit,
                Pending::Routing(update) => {
                    // Restore cancelled fader previews before the new graph
                    // makes any of their strips audible.
                    self.apply(plan, self.committed.clone(), |v| {
                        send(Write::Controls(v)).map_err(|e| e.to_string())
                    })?;
                    send(Write::Routing(update)).map_err(|e| e.to_string())?;
                    if let Some(sends) = queue.take_applied_routed() {
                        self.committed_routed = sends.clone();
                        self.sounding_routed = sends;
                        self.refused = None;
                    }
                    continue;
                }
                Pending::Automation(revision, owners, proposal) => {
                    // A preview from the preceding revision no longer has an owner.
                    self.apply(plan, self.committed.clone(), |v| {
                        send(Write::Controls(v)).map_err(|e| e.to_string())
                    })?;
                    self.automation(plan, queue, revision, owners, proposal, &mut send)?;
                    continue;
                }
            };
            let mut committed = self.committed.clone();
            for value in edit.values {
                committed.insert(value.channel.clone(), value);
            }
            self.apply(plan, committed.clone(), |v| {
                send(Write::Controls(v)).map_err(|e| e.to_string())
            })?;
            self.committed = committed;
            if let Some(vector) = edit.gates {
                send(Write::Gates(vector.clone())).map_err(|e| e.to_string())?;
                self.gates = Some(vector);
            }
        }
        let preview = {
            let mut desired = queue.lock();
            if !desired.pending.is_empty() {
                return Ok(());
            }
            let retrying = self.refused.is_some_and(|stalled| stalled < RESTORE_LIMIT);
            if !std::mem::take(&mut desired.changed) && !retrying {
                return Ok(());
            }
            desired
                .preview
                .as_ref()
                .map(|p| (p.identity.clone(), p.values.clone(), p.routed.clone()))
        };
        let mut sounding = self.committed.clone();
        let (identity, routed) = if let Some((identity, values, routed)) = preview {
            sounding.extend(values);
            (Some(identity), routed)
        } else {
            (None, RoutedValues::new())
        };
        self.apply(plan, sounding, |v| {
            send(Write::Controls(v)).map_err(|e| e.to_string())
        })?;
        self.apply_routed(queue, identity, &routed, &mut send)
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
            let mut desired = queue.lock();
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
                queue.lock().notice = Some(format!(
                    "Blue could not restore a Send level. {error} The sounding Send level can differ from the project until the next Play."
                ));
            }
        } else {
            self.refused = None;
        }
        Ok(())
    }

    fn apply(
        &mut self,
        plan: &EnginePlan,
        mut sounding: Values,
        write: impl FnOnce(Vec<(String, f64)>) -> Result<(), String>,
    ) -> Result<(), String> {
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
        for (channel, value) in &sounding {
            let previous = match self.sounding.get(channel) {
                Some(old) => old.value,
                None => seed(plan, channel)?,
            };
            if previous != value.value {
                changed.push((channel.clone(), value.value));
            }
        }
        if !changed.is_empty() {
            write(changed)?;
        }
        self.sounding = sounding;
        Ok(())
    }

    pub(super) fn repeat(&mut self, plan: &EnginePlan) -> Result<EnginePlan, String> {
        let values: Vec<_> = self.committed.values().cloned().collect();
        let result = plan
            .restage_with_automation(
                &values,
                self.gates.as_deref(),
                &self.confirmed.values().cloned().collect::<Vec<_>>(),
            )
            .map_err(|e| e.to_string())?;
        self.sounding = self.committed.clone();
        Ok(result)
    }
}

fn seed(plan: &EnginePlan, key: &str) -> Result<f64, String> {
    plan.controls
        .iter()
        .find(|v| v.channel == key)
        .map(|v| v.value)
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
            identity: Arc::new(()),
            values: Values::new(),
            routed: sends.iter().copied().collect(),
        }
    }

    fn gesture(queue: &Queue, sends: &[(u16, f64)]) {
        let mut desired = queue.lock();
        desired.preview = Some(overlay(sends));
        desired.changed = true;
    }

    #[test]
    fn a_refused_blue_x7_write_ends_delivery_without_adopting_the_value() {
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
        live.commit(&doc, change.inverse.live_edit().unwrap())
            .unwrap();

        // The worker turns this error into the same stop notice as for any
        // other manual control.
        let mut delivery = Delivery::default();
        let error = delivery
            .deliver(&plan, &live.queue(), |values| {
                assert_eq!(values.len(), 1);
                Err("refused".into())
            })
            .unwrap_err();
        assert!(error.contains("refused"), "{error}");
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
                    Write::Automation(_) | Write::Routing(_) | Write::RoutingControl(..) => {
                        panic!("unexpected write")
                    }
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
        assert!(queue.finish_pass().unwrap_err().contains("Play again"));
    }
}
