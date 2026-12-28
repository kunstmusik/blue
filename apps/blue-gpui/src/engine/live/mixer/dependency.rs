//! A local placement failure does not give a later edit authority to
//! publish a snapshot. Keep only the consecutive gestures we can prove.
use super::*;
use blue_data::project::{LiveMixerRoutingOwners, PendingMixerDependency, Publication};

pub(in crate::engine::live) struct Dependencies {
    last: Publication,
    topology_revision: u32,
    deliveries: [std::sync::Weak<AtomicU32>; 2],
    blocked: Option<(PendingMixerDependency, Arc<LiveMixerRoutingOwners>)>,
}

impl Drop for Dependencies {
    fn drop(&mut self) {
        self.cancel_delivery();
    }
}

impl Dependencies {
    pub(in crate::engine::live) fn new(last: Publication, topology_revision: u32) -> Self {
        Self {
            last,
            topology_revision,
            blocked: None,
            deliveries: Default::default(),
        }
    }

    // Only the current final publication can authorize either waiting stage.
    pub(in crate::engine::live) fn cancel_delivery(&mut self) -> bool {
        let mut cancelled = false;
        for fence in std::mem::take(&mut self.deliveries) {
            if let Some(fence) = fence.upgrade() {
                cancelled |= fence.swap(0, Ordering::AcqRel) != 0;
            }
        }
        cancelled
    }

    pub(in crate::engine::live) fn accepted(
        &mut self,
        doc: &ProjectDocument,
        kind: LiveEdit,
        previous: u32,
    ) {
        // A gap may hide an unobserved structural edit. Stored text
        // alone can only carry confirmation across an adjacent edit.
        if kind != LiveEdit::Stored || previous.checked_add(1) != Some(doc.revision()) {
            self.topology_revision = doc.revision();
        }
        self.blocked = None;
        self.last = doc.publication();
    }
}

impl super::super::Desired {
    // Refusals issued by the host are terminal for this attempt. A local
    // failure may be tracked only on an otherwise settled ordinary pass.
    fn settled_owners(&self, epoch: u64) -> Option<&Arc<LiveMixerRoutingOwners>> {
        let owners = self.gate_owners.as_ref()?;
        (self.epoch == epoch
            && matches!(self.mixer, Mailbox::Active(None))
            && owners.supports_cold_placements()
            && self.shared_routes.is_none()
            && self.pending.is_empty()
            && self.pending_switch.is_none()
            && !self.dynamic_pending
            && !self.dynamic_lanes.has_writers()
            && self.dynamic_lanes.deferred_topology.is_none()
            && self.dynamic_lanes.deferred_manual.is_none()
            && self.preview.is_none()
            && self.cold_delivery_refusal.is_none()
            && self.declined_bypasses.is_empty()
            && !self.blocked_warm_switch)
            .then_some(owners)
    }
}

impl Live {
    pub(in crate::engine::live) fn observe_blocked_placement(&mut self, doc: &ProjectDocument) {
        let pending = self.dependencies.blocked.take();
        if self.live_input
            || self.catching_up
            || self.held_layout
            || doc.document_id() != self.plan.document
        {
            return;
        }
        let (layout, owners, confirmed) = {
            let Ok(state) = self.queue.desired() else {
                return;
            };
            let (Some(layout), Some(owners)) = (&state.routing, state.settled_owners(self.epoch))
            else {
                return;
            };
            let confirmed = state.blocked_cold_inserts.is_none()
                && (self.dependencies.topology_revision == self.plan.revision
                    || self.dependencies.topology_revision == state.bypasses_confirmed_at);
            (layout.clone(), owners.clone(), confirmed)
        };
        if let Some((mut proof, base)) = pending {
            if Arc::ptr_eq(&base, &owners) && proof.advance(doc) {
                self.dependencies.blocked = Some((proof, base));
            }
        } else if confirmed
            && let Some(proof) =
                PendingMixerDependency::start(doc, &self.dependencies.last, self.revision)
            && doc.live_mixer_routing_update(&layout).is_err()
        {
            self.dependencies.blocked = Some((proof, owners));
        }
    }

    pub(super) fn release_move(
        &mut self,
        doc: &ProjectDocument,
        layout: &LiveMixerRoutingStartup,
        final_routes: &Routes,
    ) -> Option<Box<ProjectDocument>> {
        let (proof, owners) = self.dependencies.blocked.take()?;
        let projection = proof.release(doc)?;
        {
            let state = self.queue.desired().ok()?;
            if !Arc::ptr_eq(&owners, state.settled_owners(self.epoch)?)
                || state.blocked_cold_inserts != Some(self.revision)
            {
                return None;
            }
        }
        // Only the original move and the final document may cross the
        // boundary. Each must qualify under the ordinary routing rules.
        let mut moved = self
            .queue
            .compiled(projection.live_mixer_routing_update(layout))
            .ok()?;
        if moved.retain_effect() {
            return None;
        }
        let authored = moved.cold_placements();
        let physical = moved.resolve_dynamic(&owners, 256, 1024).ok()?;
        let placed = moved.effect();
        let group = final_routes.rack.as_ref()?;
        let installed = {
            let state = self.queue.desired().ok()?;
            state.audible_rack.clone()?
        };
        // A disabled, never-installed mover or a wholly disabled group
        // legitimately has no native receipt. Leave such edits deferred.
        // Compare physical sites for the installed rack, then authored
        // sites for the consecutive edits. Adding a Subchannel changes
        // Master's ordinal without moving its running processor.
        if !ordered_rows_changed(
            &installed,
            placed,
            owners.cold_placements(),
            physical.cold_placements(),
        ) || !ordered_rows_changed(placed, group, &authored, &final_routes.cold)
        {
            return None;
        }
        layout.installed_controls(&self.plan, &projection).ok()?;
        Some(projection)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stage {
    epoch: u64,
    after: Option<u32>,
}

impl Stage {
    pub(super) fn ready(
        self,
        state: &super::super::Desired,
        layout: &Arc<LiveMixerRoutingStartup>,
    ) -> bool {
        state.epoch == self.epoch
            && matches!(state.mixer, Mailbox::Active(_))
            && state
                .routing
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, layout))
            && state.cold_delivery_refusal.is_none()
            && self
                .after
                .is_none_or(|revision| state.bypasses_confirmed_at == revision)
    }
}

impl Dependencies {
    pub(super) fn queue_pair(
        &mut self,
        state: &mut super::super::Desired,
        layout: Arc<LiveMixerRoutingStartup>,
        movement: Box<ProjectDocument>,
        group: Box<ProjectDocument>,
        decision: Option<Box<LiveMixerRoutingCandidate>>,
    ) -> Result<(), String> {
        // Both dynamic barriers fit on the empty queue. No other producer
        // can interleave while we hold Desired. Preserve the global refusal
        // fence until the entire group succeeds. Only these two revisions
        // carry authority to cross the original local exclusion.
        if state.settled_owners(state.epoch).is_none() {
            return Err("The Mixer changed while waiting to apply the dependent effects.".into());
        }
        let moved = movement.revision();
        state.queue_route(layout.clone(), movement, false, true, None)?;
        state.queue_route(layout, group, false, true, decision)?;
        for (index, entry) in state.pending.iter_mut().enumerate() {
            if let Pending::Routing(update) = entry {
                update.cold_refusal = None;
                update.dependency = Some(Stage {
                    epoch: state.epoch,
                    after: (index == 1).then_some(moved),
                });
                self.deliveries[index] = Arc::downgrade(&update.desired);
            }
        }
        Ok(())
    }
}
