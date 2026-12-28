//! A local placement failure does not give a later edit authority to
//! publish a snapshot. Keep only the consecutive gestures we can prove.
use super::*;
use blue_data::project::{LiveMixerRoutingOwners, PendingMixerDependency, Publication};

pub(in crate::engine::live) struct Dependencies {
    last: Publication,
    topology_revision: u32,
    deliveries: [std::sync::Weak<AtomicU32>; 3],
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

    // Only the current final publication can authorize the waiting stages.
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

    pub(super) fn qualifies_release(
        &self,
        release: &Release,
        layout: &LiveMixerRoutingStartup,
        group: &ProjectDocument,
    ) -> bool {
        let mut installed = {
            let Ok(state) = self.queue.desired() else {
                return false;
            };
            let Some(rack) = state.audible_rack.clone() else {
                return false;
            };
            rack
        };
        let mut owners = release.owners.clone();
        // Resolve each proposal on the preceding physical image. A new
        // Subchannel can shift Master's authored ordinal without moving it.
        for doc in release
            .paste
            .as_deref()
            .into_iter()
            .chain([release.movement.as_ref(), group])
        {
            let Ok(mut candidate) = self.queue.compiled(doc.live_mixer_routing_update(layout))
            else {
                return false;
            };
            if candidate.retain_effect() || layout.installed_controls(&self.plan, doc).is_err() {
                return false;
            }
            let Ok(next) = candidate.resolve_dynamic(&owners, 256, 1024) else {
                return false;
            };
            if !ordered_rows_changed(
                &installed,
                candidate.effect(),
                owners.cold_placements(),
                next.cold_placements(),
            ) {
                // A disabled X, mover or whole group may have no wire change.
                return false;
            }
            // Match receipt handling. A disabled processor with no previous
            // token cannot make the next stage look like an audible move.
            let mut rack = candidate.effect().clone();
            retain_installed(&mut rack, Some(&installed));
            installed = rack;
            owners = Arc::new(next);
        }
        true
    }
}

pub(super) struct Release {
    owners: Arc<LiveMixerRoutingOwners>,
    paste: Option<Box<ProjectDocument>>,
    movement: Box<ProjectDocument>,
}

impl Dependencies {
    pub(in crate::engine::live) fn is_correction(&self, doc: &ProjectDocument) -> bool {
        self.blocked
            .as_ref()
            .is_some_and(|(proof, _)| proof.is_correction(doc))
    }

    pub(super) fn release(&mut self, doc: &ProjectDocument, correction: bool) -> Option<Release> {
        let (proof, owners) = self.blocked.take()?;
        let (paste, movement) = if correction {
            let (paste, movement) = proof.release_correction(doc)?;
            (Some(paste), movement)
        } else {
            (None, proof.release(doc)?)
        };
        Some(Release {
            owners,
            paste,
            movement,
        })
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
    pub(super) fn queue_release(
        &mut self,
        state: &mut super::super::Desired,
        layout: Arc<LiveMixerRoutingStartup>,
        release: Release,
        group: Box<ProjectDocument>,
        decision: Option<Box<LiveMixerRoutingCandidate>>,
    ) -> Result<(), String> {
        // Recheck before the first write. At most three dynamic barriers
        // fit on the empty queue under this lock. Keep the global exclusion
        // until the final receipt, exempting only this exact sequence.
        if !state
            .settled_owners(state.epoch)
            .is_some_and(|base| Arc::ptr_eq(base, &release.owners))
            || !state
                .routing
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, &layout))
            || state.blocked_cold_inserts.and_then(|at| at.checked_add(1)) != Some(group.revision())
        {
            return Err("The Mixer changed while waiting to apply the dependent effects.".into());
        }
        for image in release.paste.into_iter().chain([release.movement]) {
            state.push_route(layout.clone(), image, false, true, false, None);
        }
        state.push_route(layout, group, false, true, false, decision);
        let mut after = None;
        for (entry, fence) in state.pending.iter_mut().zip(&mut self.deliveries) {
            if let Pending::Routing(update) = entry {
                update.cold_refusal = None;
                update.dependency = Some(Stage {
                    epoch: state.epoch,
                    after,
                });
                *fence = Arc::downgrade(&update.desired);
                after = Some(update.document.revision());
            }
        }
        Ok(())
    }
}
