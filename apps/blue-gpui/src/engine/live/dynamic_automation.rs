//! Only a worker receipt can lend a control to one Score automation edit.
//! A shared launcher can supply controls for saved Sends before the first edit.
use super::{
    Arc, BTreeMap, Delivery, DeliveryError, DynamicMixerControl, EngineLiveState, Live, Queue,
    Write, automation::Group, mixer::Mailbox,
};
use blue_data::project::{DynamicMixerKind, DynamicMixerTarget, EngineAutomation};
use blue_host::engine::Curve;

use blue_data::project::{MixerChannelKind, MixerPanMode, MixerTap, ProjectDocument};

#[derive(Clone, Debug, PartialEq)]
enum Site {
    Send {
        channel: String,
        tap: MixerTap,
        index: usize,
        destination: String,
    },
    // The target already binds the strip identity, parameter and slot.
    Subchannel {
        destination: String,
    },
}

impl Site {
    fn resolve(doc: &ProjectDocument, target: &DynamicMixerTarget) -> Option<Self> {
        let mixer = doc.mixer_snapshot();
        if target.kind != DynamicMixerKind::Send {
            let channel = mixer.channels.into_iter().find(|c| c.id == target.owner)?;
            if channel.kind != MixerChannelKind::Submix
                || target.kind == DynamicMixerKind::Pan
                    && (!mixer.panning_enabled || channel.pan_mode != MixerPanMode::Balance)
            {
                return None;
            }
            return Some(Self::Subchannel {
                destination: channel.output_target?,
            });
        }
        for channel in mixer.channels {
            for (tap, entries) in [(MixerTap::Pre, channel.pre), (MixerTap::Post, channel.post)] {
                for (index, entry) in entries.into_iter().enumerate() {
                    if entry.id == target.owner {
                        let send = entry.send?;
                        return Some(Self::Send {
                            channel: channel.id,
                            tap,
                            index,
                            destination: send.destination?,
                        });
                    }
                }
            }
        }
        None
    }
}

#[derive(Clone)]
pub(super) struct Change {
    pub(super) epoch: u64,
    shared: bool,
    revision: u32,
    target: DynamicMixerTarget,
    site: Site,
    topology: Arc<()>,
    definition: Option<Arc<EngineAutomation>>,
    needs_owner: bool,
}

// Keep the most recent queued or in-flight author until its receipt. A
// sibling refusal can suspend previews before the first assignment lands.
struct Reservation {
    revision: u32,
    topology: Arc<()>,
    target: DynamicMixerTarget,
    site: Site,
    assigning: bool,
}

#[derive(Default)]
pub(super) struct Lanes {
    // A gate refreshes the host handles but cannot grant a new endpoint.
    // Keep active automation authority independent of manual preview eligibility.
    topology: Arc<()>,
    pub(super) topology_pending: bool,
    // A queued writer can name this topology, but cannot use it until
    // the exact preceding shared route receives fresh control handles.
    successor: Option<(u32, Arc<()>)>,
    handles: Option<Arc<[DynamicMixerControl]>>,
    known: Vec<DynamicMixerTarget>,
    restricted: bool,
    pub(super) deferred_manual: Option<u32>,
    pub(super) deferred_topology: Option<u32>,
    awaiting_gate: bool,
    released: Group,
    pending: BTreeMap<String, Reservation>,
    active: BTreeMap<String, Change>,
}

impl Lanes {
    pub(super) fn begin_topology(&mut self, revision: u32, shared: bool) {
        self.successor = (shared
            && !self.topology_pending
            && !self.restricted
            && !self.awaiting_gate
            && self.pending.is_empty()
            && !self.active.is_empty())
        .then(|| (revision, Arc::new(())));
        self.topology_pending = true;
    }

    pub(super) fn finish_topology(&mut self, revision: u32, confirmed: bool) {
        if let Some((expected, next)) = self.successor.take()
            && confirmed
            && expected == revision
            && !self.restricted
        {
            self.topology = next;
        }
    }

    pub(super) fn has_writers(&self) -> bool {
        !self.pending.is_empty() || !self.active.is_empty()
    }

    pub(super) fn restricted(&self) -> bool {
        self.restricted
    }

    // The caller must require an exact return to the confirmed origin
    // while a topology change is pending. Lane edits still wait for it.
    pub(super) fn retained(&self) -> Option<Vec<Change>> {
        (!self.active.is_empty()
            && self.pending.is_empty()
            && !self.awaiting_gate
            && self.active.values().all(|c| self.known.contains(&c.target)))
        .then(|| self.active.values().cloned().collect())
    }

    // A gate can renew the handles between projection and delivery. Recheck
    // the run, clock and each receipt before admitting the retained graph.
    pub(super) fn matches_required(
        &self,
        targets: &[DynamicMixerTarget],
        revision: u32,
        epoch: u64,
        shared: bool,
    ) -> bool {
        self.active.len() == targets.len()
            && targets.iter().all(|t| {
                !self.awaiting_gate
                    // A reservation *behind* this barrier does not supply
                    // its proof. The active writer below must still match.
                    && self.pending.get(&t.parameter_id).is_none_or(|p| {
                        shared && p.revision > revision && &p.target == t
                            && self.successor.as_ref().is_some_and(|(at,next)| {
                                *at == revision && Arc::ptr_eq(next,&p.topology)
                            })
                    })
                    && self.known.contains(t)
                    && self
                        .active
                        .get(&t.parameter_id)
                        .is_some_and(|c| c.epoch == epoch && c.shared == shared && &c.target == t)
            })
    }

    pub(super) fn defer_manual(&mut self, revision: u32) {
        // A refused assignment can still leave the authored route image
        // preview-only. A live lane is not required for the amount fence.
        self.restrict();
        self.deferred_manual.get_or_insert(revision);
    }

    pub(super) fn restrict(&mut self) {
        self.restricted = true;
        self.released.clear();
    }

    pub(super) fn receipt(
        &mut self,
        gate: bool,
        fresh: bool,
        handles: Option<Arc<[DynamicMixerControl]>>,
    ) {
        if handles.is_none() {
            // A refusal gives no preview authority. Keep an existing lane
            // identifiable for a later successful gate-only confirmation.
            self.restrict();
            self.known
                .retain(|t| self.active.contains_key(&t.parameter_id));
            self.awaiting_gate = gate;
            if !gate {
                self.topology = Arc::new(());
            }
            return;
        }
        let targets = handles
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|c| c.target().clone())
            .collect();
        self.refresh(gate, fresh, targets);
        self.handles = handles;
    }

    pub(super) fn refresh(&mut self, gate: bool, fresh: bool, targets: Vec<DynamicMixerTarget>) {
        self.awaiting_gate = false;
        if gate {
            self.known.retain(|t| targets.contains(t));
        } else {
            self.topology = Arc::new(());
            self.known = targets;
            self.released.clear();
            self.restricted = !fresh;
            if fresh {
                self.deferred_manual = None;
                self.deferred_topology = None;
            }
        }
    }

    pub(super) fn released(&self, owner: &str, id: &str) -> Option<&DynamicMixerControl> {
        if !self.released.contains(id) {
            return None;
        }
        self.handles.as_ref()?.iter().find(|c| {
            let target = c.target();
            target.owner == owner && target.parameter_id == id && self.known.contains(target)
        })
    }

    #[cfg(test)]
    pub(super) fn applied_revision(&self, id: &str) -> Option<u32> {
        self.active.get(id).map(|change| change.revision)
    }

    pub(super) fn locked(&self, id: &str) -> bool {
        self.pending.contains_key(id) || self.active.contains_key(id)
    }

    pub(super) fn reserve(&mut self, change: &Change) {
        self.pending.insert(
            change.target.parameter_id.clone(),
            Reservation {
                revision: change.revision,
                topology: change.topology.clone(),
                target: change.target.clone(),
                site: change.site.clone(),
                assigning: change.definition.is_some(),
            },
        );
    }

    fn owns(&self, target: &DynamicMixerTarget, site: &Site) -> Result<bool, DeliveryError> {
        match self.active.get(&target.parameter_id) {
            Some(old) if &old.target != target || &old.site != site => Err(DeliveryError::Fenced),
            Some(_) => Ok(true),
            None => Ok(false),
        }
    }

    fn complete(&mut self, change: &Change, accepted: bool, fresh: bool) {
        let id = &change.target.parameter_id;
        if self
            .pending
            .get(id)
            .is_some_and(|p| p.revision == change.revision)
        {
            self.pending.remove(id);
        }
        if !accepted {
            return;
        }
        if change.definition.is_some() {
            self.released.remove(id);
            self.active.insert(id.clone(), change.clone());
        } else if self.active.remove(id).is_some() && fresh && self.restricted {
            self.released.insert(id.clone());
        }
    }
}

impl Change {
    pub(super) fn retained_by(
        &self,
        queue: &Queue,
        state: &EngineLiveState,
        doc: &ProjectDocument,
        old: &blue_data::project::LiveMixerRoutingOwners,
        new: &blue_data::project::LiveMixerRoutingOwners,
    ) -> bool {
        new.required_automation().contains(&self.target)
            && new.retains_automation_site(old, &self.target)
            && Site::resolve(doc, &self.target).as_ref() == Some(&self.site)
            && queue
                .projection(state.enabled_dynamic_automation(&self.target))
                .is_ok_and(|definition| Some(&definition) == self.definition.as_deref())
    }
}

impl Live {
    pub(super) fn dynamic_automation(
        &self,
        next: &EngineLiveState,
        owners: &Group,
        doc: &ProjectDocument,
    ) -> Result<Option<Vec<Change>>, String> {
        if owners.is_empty() {
            return Ok(None);
        }
        let mut changes = Vec::new();
        for id in owners {
            let Some(change) = self.dynamic_change(next, id, doc, owners.len() == 1)? else {
                return Ok(None);
            };
            changes.push(change);
        }
        Ok(Some(changes))
    }

    fn dynamic_change(
        &self,
        next: &EngineLiveState,
        id: &str,
        doc: &ProjectDocument,
        single: bool,
    ) -> Result<Option<Change>, String> {
        let (target, topology, retained, needs_owner, before) = {
            let desired = self.queue.desired()?;
            let lanes = &desired.dynamic_lanes;
            if desired.epoch != self.epoch
                || desired.shared_routes.is_some() != self.live_input
                || !matches!(desired.mixer, Mailbox::Active(_))
            {
                return Ok(None);
            }
            let mut targets = lanes.known.iter().filter(|t| t.parameter_id == id);
            let Some(target) = targets.next() else {
                return Ok(None);
            };
            let id = &target.parameter_id;
            let active = lanes.active.get(id);
            let pending = lanes.pending.get(id);
            let topology = if lanes.topology_pending {
                let Some((at, future)) = &lanes.successor else {
                    return Ok(None);
                };
                if !single
                    || !self.live_input
                    || *at >= doc.revision()
                    || active.is_none()
                    || lanes.restricted
                    || lanes.awaiting_gate
                {
                    return Ok(None);
                }
                future
            } else {
                &lanes.topology
            };
            if targets.next().is_some()
                || pending
                    .is_some_and(|p| !Arc::ptr_eq(&p.topology, topology) || &p.target != target)
                || active.is_some_and(|old| &old.target != target)
            {
                return Ok(None);
            }
            let retained = pending
                .map(|p| &p.site)
                .or_else(|| active.map(|old| &old.site));
            if lanes.restricted && retained.is_none() && !lanes.released.contains(id) {
                return Ok(None);
            }
            // Before the first shared edit only the admitted projection
            // carries the launcher's project clock. Never borrow another
            // layout's clock, even for an identical parameter.
            let before = match &self.routed {
                Some((layout, state)) if self.live_input => {
                    if !desired
                        .routing
                        .as_ref()
                        .is_some_and(|r| Arc::ptr_eq(r, layout))
                    {
                        return Ok(None);
                    }
                    state
                }
                _ => &self.state,
            };
            (
                target.clone(),
                topology.clone(),
                retained.cloned(),
                pending.map_or(active.is_some(), |p| p.assigning),
                before,
            )
        };
        let Some(site) = Site::resolve(doc, &target) else {
            return Ok(None);
        };
        if retained.is_some_and(|path| path != site) {
            return Ok(None);
        }
        // A rejected projection remains a normal deferred automation edit.
        // It must not invalidate handles for other confirmed routes.
        // Undo of a failed release re-enables a disabled authored lane,
        // even when the host still reserves its control. Only a retained
        // writer can recover from a stale preceding route projection.
        let projection = match before.dynamic_automation_to(next, &target) {
            Err(blue_data::project::LiveControlError::StateUnavailable) => {
                return Err(self.queue.fail());
            }
            Err(_) if needs_owner => before.retained_dynamic_automation_to(next, &target),
            result => result,
        };
        let definition = match self.queue.projection(projection) {
            Ok(definition) => definition,
            Err(_) => {
                self.queue.check()?;
                return Ok(None);
            }
        };
        Ok(Some(Change {
            epoch: self.epoch,
            shared: self.live_input,
            revision: doc.revision(),
            target,
            topology,
            site,
            definition: definition.map(Arc::new),
            needs_owner,
        }))
    }
}

impl Delivery {
    #[cfg(test)]
    pub(in crate::engine) fn simulate_saved_curve(
        &mut self,
        queue: &Queue,
        doc: &ProjectDocument,
        prepared: &blue_data::project::PreparedAutomatedLauncher,
        targets: Vec<DynamicMixerTarget>,
    ) -> Result<(), String> {
        queue.lock().dynamic_lanes.refresh(false, true, targets);
        self.accept_startup_curve(queue, doc, prepared)
    }

    #[cfg(test)]
    pub(in crate::engine) fn expect_saved_release(
        &mut self,
        queue: &Queue,
        prepared: &blue_data::project::PreparedAutomatedLauncher,
    ) {
        let mut sent = false;
        self.drain(prepared.plan(), queue, |write| {
            let Write::DynamicAutomation(target, None) = write else {
                panic!("expected only a saved Send release")
            };
            assert_eq!(&target, prepared.target());
            assert!(!sent);
            sent = true;
            Ok(())
        })
        .unwrap();
        assert!(sent);
        assert!(
            !queue
                .lock()
                .dynamic_lanes
                .locked(&prepared.target().parameter_id)
        );
    }

    /// The parked host installs every required curve before handoff. Resolve
    /// all sites and verify the ordered receipt before confirming any writer.
    pub(in crate::engine) fn accept_startup_curve(
        &mut self,
        queue: &Queue,
        doc: &ProjectDocument,
        prepared: &blue_data::project::PreparedAutomatedLauncher,
    ) -> Result<(), String> {
        let curves = prepared.curves();
        let sites = curves
            .iter()
            .map(|(target, _)| Site::resolve(doc, target).ok_or("Missing saved Send attachment."))
            .collect::<Result<Vec<_>, _>>()?;
        let mut desired = queue.desired()?;
        if desired.epoch != 0
            || desired.dynamic_lanes.has_writers()
            || desired
                .dynamic_lanes
                .known
                .iter()
                .ne(curves.iter().map(|(target, _)| target))
            || !self.confirmed_dynamic.is_empty()
        {
            return Err("The engine did not confirm the saved Send owners.".into());
        }
        for ((target, curve), site) in curves.iter().zip(sites) {
            let change = Change {
                epoch: desired.epoch,
                shared: true,
                revision: doc.revision(),
                target: target.clone(),
                site,
                topology: desired.dynamic_lanes.topology.clone(),
                definition: Some(Arc::new(curve.clone())),
                needs_owner: false,
            };
            desired.dynamic_lanes.complete(&change, true, true);
            self.confirm_dynamic(change, &desired.dynamic_lanes);
        }
        Ok(())
    }

    pub(super) fn unresolved_group(&self) -> bool {
        self.deferred
            .iter()
            .any(|g| g.iter().any(|id| self.confirmed_dynamic.contains_key(id)))
    }

    // Rebind only the actual sounding writer. A release from the old
    // topology cannot count toward a later manual handback.
    pub(super) fn refresh_retained(&mut self, queue: &Queue) -> Result<(), String> {
        let desired = queue.desired()?;
        let lanes = &desired.dynamic_lanes;
        if lanes.restricted {
            return Ok(());
        }
        for (id, last) in &mut self.confirmed_dynamic {
            if last.epoch == desired.epoch
                && lanes.known.contains(&last.target)
                && lanes.active.get(id).is_some_and(|active| {
                    active.revision == last.revision
                        && active.target == last.target
                        && active.site == last.site
                })
            {
                last.topology = lanes.topology.clone();
            }
        }
        Ok(())
    }

    // A grouped edit has no native batch writer. Undo can nevertheless
    // restore exactly what is still sounding, without a single engine call.
    pub(super) fn compare_dynamic_group(
        &mut self,
        queue: &Queue,
        changes: &[Change],
    ) -> Result<(), String> {
        // Compare potentially long curves off the queue lock. Each receipt
        // belongs to one pass and its projection onto that pass's clock.
        let ids: Group = changes
            .iter()
            .map(|c| c.target.parameter_id.clone())
            .collect();
        let same = changes.iter().all(|change| {
            let id = &change.target.parameter_id;
            !self.failed_dynamic_releases.contains(id)
                && self.confirmed_dynamic.get(id).is_some_and(|last| {
                    last.epoch == change.epoch
                        && last.shared == change.shared
                        && Arc::ptr_eq(&last.topology, &change.topology)
                        && last.target == change.target
                        && last.site == change.site
                        && last.definition == change.definition
                })
        });
        let mut desired = queue.desired()?;
        if desired.epoch != changes[0].epoch {
            return Ok(());
        }
        let lanes = &desired.dynamic_lanes;
        let restored = same
            && matches!(desired.mixer, Mailbox::Active(_))
            && desired.pending_switch.is_none()
            && !lanes.awaiting_gate
            && changes.iter().all(|change| {
                desired.shared_routes.is_some() == change.shared
                    && lanes.known.contains(&change.target)
                    && Arc::ptr_eq(&change.topology, &lanes.topology)
                    && lanes.owns(&change.target, &change.site).ok()
                        == Some(change.definition.is_some())
            });
        if restored {
            self.deferred.retain(|g| !g.is_subset(&ids));
        } else {
            super::automation::fence(&mut self.deferred, ids);
            let when = if changes[0].shared {
                super::SHARED_DEFERRED
            } else {
                "The lines are saved and heard together on the next Play."
            };
            desired.event = Some(format!(
                "Mixer automation at revision {} was deferred. {when}",
                changes[0].revision
            ));
        }
        Ok(())
    }

    fn confirm_dynamic(&mut self, change: Change, lanes: &Lanes) {
        self.confirmed_dynamic
            .retain(|_, c| c.epoch == change.epoch && Arc::ptr_eq(&c.topology, &change.topology));
        let id = change.target.parameter_id.clone();
        let released = change.definition.is_none();
        self.confirmed_dynamic.insert(id.clone(), change);
        if !released {
            return;
        }

        // Only explicit, confirmed handbacks on this same topology and
        // pass can retire the group. A partial or failed release cannot.
        let handed_back = |member: &String| {
            !self.failed_dynamic_releases.contains(member)
                && self.confirmed_dynamic.get(member).is_some_and(|last| {
                    last.definition.is_none()
                        && Arc::ptr_eq(&last.topology, &lanes.topology)
                        && lanes.known.contains(&last.target)
                })
        };
        self.deferred
            .retain(|group| !group.contains(&id) || !group.iter().all(handed_back));
    }

    pub(super) fn deliver_dynamic_automation(
        &mut self,
        queue: &Queue,
        change: Change,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        let epoch = change.epoch;
        let revision = change.revision;
        let target = &change.target;
        let definition = &change.definition;
        let mut attempted = false;
        let id = &target.parameter_id;
        let assign = definition.is_some();
        let (current, switching, active) = {
            let desired = queue.desired()?;
            if desired.epoch != epoch {
                return Ok(());
            }
            (
                matches!(desired.mixer, Mailbox::Active(_))
                    && desired.shared_routes.is_some() == change.shared
                    && !desired.dynamic_lanes.awaiting_gate
                    && Arc::ptr_eq(&desired.dynamic_lanes.topology, &change.topology)
                    && desired.dynamic_lanes.known.contains(target),
                desired.pending_switch.is_some(),
                desired.dynamic_lanes.owns(target, &change.site),
            )
        };
        let outcome = if !current || active.is_err() {
            Err(DeliveryError::Fenced)
        } else if !assign && matches!(active, Ok(false)) {
            // Undo after a rejected assignment has nothing to delete.
            Ok(())
        } else if change.needs_owner && matches!(active, Ok(false)) {
            // A queued curve edit cannot create a lane after its assignment failed.
            Err(DeliveryError::Fenced)
        } else if switching
            // A lane may have been deleted without restoring its fixed
            // value. Only that lane may write until its state is known.
            || (!self.failed_dynamic_releases.is_empty()
                && !self.failed_dynamic_releases.contains(id))
            || self.pending_restore
            || self.awaiting_automation_value()
            || !self.declined.is_empty()
            || self.held_back
        {
            Err(DeliveryError::Rejected(
                "Mixer control changes are not confirmed.".into(),
            ))
        } else if assign && self.deferred.iter().any(|group| group.contains(id)) {
            Err(DeliveryError::Rejected(
                "A previous multi-line change must be applied together.".into(),
            ))
        } else {
            // All admitted Mixer lanes have continuous resolution.
            let curve = definition
                .as_ref()
                .map(|value| Curve::projected(value, "-1"));
            attempted = true;
            send(Write::DynamicAutomation(target.clone(), curve))
        };
        if let Err(error @ DeliveryError::Unresolved(_)) = &outcome {
            return Err(error.to_string());
        }
        let mut desired = queue.desired()?;
        if desired.epoch != epoch {
            return Ok(());
        }
        let fresh = revision >= desired.dynamic_floor;
        desired
            .dynamic_lanes
            .complete(&change, outcome.is_ok(), fresh);
        if let Err(error) = outcome {
            if attempted && !assign && matches!(active, Ok(true)) {
                // Deletion may have landed even if the fixed amount did not.
                self.failed_dynamic_releases.insert(id.clone());
            }
            let control = match target.kind {
                DynamicMixerKind::Send => "Send",
                DynamicMixerKind::Level => "Subchannel level",
                DynamicMixerKind::Pan => "Subchannel Balance",
            };
            let when = if change.shared {
                super::SHARED_DEFERRED
            } else {
                "It is saved and is heard on the next Play."
            };
            desired.event = Some(format!(
                "{control} automation at revision {revision} was deferred. {when} {error}"
            ));
        } else {
            self.failed_dynamic_releases.remove(id);
            if attempted {
                self.confirm_dynamic(change, &desired.dynamic_lanes);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(incarnation: u64) -> DynamicMixerTarget {
        DynamicMixerTarget {
            owner: "send".into(),
            parameter_id: "amount".into(),
            token: 2,
            incarnation,
            amount: 0.25,
            kind: DynamicMixerKind::Send,
        }
    }

    fn change(lanes: &Lanes, revision: u32, assign: bool) -> Change {
        Change {
            epoch: 0,
            shared: false,
            revision,
            needs_owner: false,
            topology: lanes.topology.clone(),
            target: target(1),
            site: Site::Send {
                channel: "source".into(),
                tap: MixerTap::Pre,
                index: 0,
                destination: "room".into(),
            },
            definition: assign.then(|| {
                Arc::new(EngineAutomation {
                    curve: blue_data::project::EngineCurve::Linear,
                    points: vec![(0., 0.5), (1., 0.5)],
                })
            }),
        }
    }

    #[test]
    fn manual_input_waits_for_the_latest_receipt_and_a_failed_release_keeps_its_owner() {
        let mut lanes = Lanes::default();
        let assign = change(&lanes, 1, true);
        let release = change(&lanes, 2, false);
        let latest = change(&lanes, 3, true);
        lanes.reserve(&latest);
        lanes.complete(&assign, true, true);
        lanes.complete(&release, true, true);
        assert!(lanes.locked("amount"));
        lanes.complete(&latest, true, true);
        let retry = change(&lanes, 4, false);
        lanes.complete(&retry, false, true);
        assert!(lanes.locked("amount"));
        assert!(lanes.owns(&target(1), &retry.site).unwrap());
        assert!(lanes.owns(&target(2), &retry.site).is_err());
        let mut moved = retry.site.clone();
        let Site::Send { destination, .. } = &mut moved else {
            unreachable!()
        };
        *destination = "different".into();
        assert!(lanes.owns(&target(1), &moved).is_err());
        lanes.complete(&retry, true, true);
        assert!(!lanes.locked("amount"));
    }

    #[test]
    fn a_retired_pass_cannot_lend_its_lane_to_the_next_pass() {
        let queue = Queue::default();
        let assign = change(&queue.desired().unwrap().dynamic_lanes, 1, true);
        queue
            .desired()
            .unwrap()
            .dynamic_lanes
            .complete(&assign, true, true);
        queue.finish_pass().unwrap();
        assert!(!queue.desired().unwrap().dynamic_lanes.locked("amount"));
    }

    #[test]
    fn queued_move_cannot_install_a_refused_assignment_and_release_is_a_no_op() {
        let queue = Queue::default();
        let mut delivery = Delivery::default();
        let (assign, mut movement, release) = {
            let mut state = queue.desired().unwrap();
            state.mixer = Mailbox::Active(None);
            let lanes = &mut state.dynamic_lanes;
            lanes.refresh(false, true, vec![target(1)]);
            let assign = change(lanes, 1, true);
            let movement = change(lanes, 2, true);
            let release = change(lanes, 3, false);
            lanes.reserve(&release);
            (assign, movement, release)
        };
        movement.needs_owner = true;
        delivery
            .deliver_dynamic_automation(&queue, assign, &mut |_| {
                Err(DeliveryError::Rejected("refused".into()))
            })
            .unwrap();
        for edit in [movement, release] {
            delivery
                .deliver_dynamic_automation(&queue, edit, &mut |_| panic!("no sounding owner"))
                .unwrap();
        }
        assert!(!queue.desired().unwrap().dynamic_lanes.locked("amount"));
        assert!(!delivery.blocks_opening());
    }

    #[test]
    fn blocked_switch_or_stale_release_preserves_only_the_affected_lane() {
        for refusal in 0..3 {
            let queue = Queue::default();
            let mut delivery = Delivery::default();
            let release = {
                let mut state = queue.desired().unwrap();
                state.mixer = Mailbox::Active(None);
                let lanes = &mut state.dynamic_lanes;
                lanes.refresh(false, true, vec![target(1)]);
                let assign = change(lanes, 1, true);
                lanes.complete(&assign, true, true);
                let release = change(lanes, 2, false);
                lanes.reserve(&release);
                match refusal {
                    0 => state.pending_switch = Some(2),
                    1 => lanes.refresh(true, true, vec![target(2)]),
                    _ => lanes.refresh(false, true, vec![target(1)]),
                }
                release
            };
            delivery
                .deliver_dynamic_automation(&queue, release, &mut |_| {
                    panic!("unconfirmed endpoint")
                })
                .unwrap();
            assert!(queue.desired().unwrap().dynamic_lanes.locked("amount"));
            assert!(!delivery.blocks_opening());
            assert!(queue.take_notice().unwrap().contains("deferred"));
        }
    }
}
