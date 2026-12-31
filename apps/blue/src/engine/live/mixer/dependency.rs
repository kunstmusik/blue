//! A local placement failure does not give a later edit authority to
//! publish a snapshot. Keep only the consecutive gestures we can prove.
use super::*;
use blue_data::project::{
    EnginePlan, HistoryState, PendingMixerDependency, Publication, SupersededMixerRelease,
};

pub(in crate::engine::live) struct Dependencies {
    last: Publication,
    last_history: HistoryState,
    last_revision: u32,
    // A replay supplies no placement intent. Only the exact history edge
    // first observed as a paste on this pass may introduce its writer again.
    gain_paste: Option<(HistoryState, HistoryState)>,
    topology_revision: u32,
    deliveries: [std::sync::Weak<AtomicU32>; 3],
    independent: Option<Arc<Handoff>>,
    blocked: Option<(PendingMixerDependency, Arc<LiveMixerRoutingOwners>)>,
}

impl Drop for Dependencies {
    fn drop(&mut self) {
        self.cancel_delivery();
    }
}

impl Dependencies {
    pub(in crate::engine::live) fn new(plan: &EnginePlan) -> Self {
        Self {
            last: plan.source_publication(),
            last_history: plan.source_state().clone(),
            last_revision: plan.revision,
            gain_paste: None,
            topology_revision: plan.revision,
            blocked: None,
            independent: None,
            deliveries: Default::default(),
        }
    }

    pub(in crate::engine::live) fn begin_commit(&mut self, pending: bool) -> bool {
        // The worker may already have installed the independent owners but
        // still be settling the topology. Decide eligibility under the same
        // lock as cancellation. Settling midway through this edit is too late.
        if pending && let Some(handoff) = &self.independent {
            // Retain the proof to recognize a correction and prevent it
            // from taking the ordinary compiled-edit path.
            handoff.interrupted.store(true, Ordering::Release);
        }
        self.cancel_delivery()
    }

    // Only the current final publication can authorize the waiting stages.
    fn cancel_delivery(&mut self) -> bool {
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
        self.independent = None;
        self.last = doc.publication();
        self.last_history = doc.history_state();
        self.last_revision = doc.revision();
    }

    pub(super) fn permits_gain_paste(&self, doc: &ProjectDocument, owner: &str) -> bool {
        self.last_revision.checked_add(1) == Some(doc.revision())
            && (doc.pasted_mixer_effect(&self.last, self.last_revision, owner)
                || self.gain_paste.as_ref().is_some_and(|(empty, pasted)| {
                    self.last_history == *empty && doc.history_state() == *pasted
                }))
    }

    pub(super) fn has_gain_paste(&self) -> bool {
        self.gain_paste.is_some()
    }

    pub(super) fn remember_gain_paste(&mut self, doc: &ProjectDocument) {
        self.gain_paste = Some((self.last_history.clone(), doc.history_state()));
    }
}

impl super::super::Desired {
    // Refusals issued by the host are terminal for this attempt. A local
    // failure may be tracked only on an otherwise settled ordinary pass.
    fn settled_owners(&self, epoch: u64) -> Option<&Arc<LiveMixerRoutingOwners>> {
        if !self.pending.is_empty() || self.preview.is_some() {
            return None;
        }
        self.settled_gain_graph(epoch)
    }

    pub(super) fn settled_gain_graph(&self, epoch: u64) -> Option<&Arc<LiveMixerRoutingOwners>> {
        let owners = self.gate_owners.as_ref()?;
        (self.epoch == epoch
            && matches!(self.mixer, Mailbox::Active(None))
            && owners.supports_cold_placements()
            && self.shared_routes.is_none()
            && self.pending_switch.is_none()
            && !self.dynamic_pending
            && !self.dynamic_lanes.has_writers()
            && self.dynamic_lanes.deferred_topology.is_none()
            && self.dynamic_lanes.deferred_manual.is_none()
            && self.preview.as_ref().is_none_or(|preview| {
                matches!(preview.dynamic.as_ref().map(|drag| &drag.control),
                    Some(super::super::PreviewControl::Inserted(receipt)) if receipt.current(self))
            })
            && self.cold_delivery_refusal.is_none()
            && self.declined_bypasses.is_empty()
            && !self.blocked_warm_switch)
            .then_some(owners)
    }
}

impl Live {
    pub(in crate::engine::live) fn observe_blocked_placement(
        &mut self,
        doc: &ProjectDocument,
    ) -> Option<Box<ProjectDocument>> {
        let pending = self.dependencies.blocked.take();
        let prior = self.dependencies.independent.take();
        if self.live_input
            || self.catching_up
            || self.held_layout
            || doc.document_id() != self.plan.document
        {
            return None;
        }
        let (layout, owners, confirmed) = {
            let state = self.queue.desired().ok()?;
            let layout = state.routing.as_ref()?;
            let owners = state.settled_owners(self.epoch)?;
            if let Some(prior) = &prior
                && (!prior.matches(&state, layout, owners)
                    || prior.slot.checked_add(3) != Some(self.revision)
                    || state.blocked_cold_inserts != Some(self.revision)
                    || state.waits != self.revision)
            {
                return None;
            }
            let confirmed = state.blocked_cold_inserts.is_none()
                && (self.dependencies.topology_revision == self.plan.revision
                    || self.dependencies.topology_revision == state.bypasses_confirmed_at);
            (layout.clone(), owners.clone(), confirmed)
        };
        if let Some((mut proof, base)) = pending {
            if let Some(prior) = prior {
                // History changes the authored Post chain. Only replay the
                // removal on the confirmed Pre chain, one settled slot at a time.
                if prior.operation == Operation::Insertion || !proof.superseded() {
                    return None;
                }
                let image = proof.advance_superseded_replay(doc)?;
                if prior.slot.checked_add(1) == Some(image.revision())
                    && self.qualifies_images(&owners, &layout, [image.as_ref()], true)
                {
                    self.dependencies.independent = Some(prior);
                    self.dependencies.blocked = Some((proof, owners));
                    return Some(image);
                }
                return None;
            }
            if !Arc::ptr_eq(&base, &owners) {
                return None;
            }
            if proof.awaiting_resolution() {
                let image = proof.advance_independent(doc)?;
                if image.revision().checked_add(2) == Some(self.revision)
                    && self.qualifies_images(&owners, &layout, [image.as_ref()], true)
                {
                    self.dependencies.blocked = Some((proof, base));
                    return Some(image);
                }
            } else if proof.advance(doc) {
                self.dependencies.blocked = Some((proof, base));
            }
        } else if confirmed
            && let Some(proof) =
                PendingMixerDependency::start(doc, &self.dependencies.last, self.revision)
            && doc.live_mixer_routing_update(&layout).is_err()
        {
            self.dependencies.blocked = Some((proof, owners));
        }
        None
    }

    pub(super) fn qualifies_release(
        &self,
        release: &Release,
        layout: &LiveMixerRoutingStartup,
        group: &ProjectDocument,
    ) -> bool {
        self.qualifies_images(
            &release.owners,
            layout,
            release
                .paste
                .as_deref()
                .into_iter()
                .chain(release.movement.as_deref())
                .chain([group]),
            release.independent.is_some(),
        )
    }

    fn qualifies_images<'a>(
        &self,
        base: &Arc<LiveMixerRoutingOwners>,
        layout: &LiveMixerRoutingStartup,
        images: impl IntoIterator<Item = &'a ProjectDocument>,
        preserve_controls: bool,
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
        let mut owners = base.clone();
        // Resolve on the preceding physical image, including any independent receipt.
        for doc in images {
            let Ok(candidate) = self.queue.compiled(doc.live_mixer_routing_update(layout)) else {
                return false;
            };
            if candidate.retain_effect() || layout.installed_controls(&self.plan, doc).is_err() {
                return false;
            }
            let Ok(RoutePreview {
                candidate,
                owners: next,
            }) = preview_route(candidate, &owners)
            else {
                return false;
            };
            if preserve_controls
                && (next.controls() != owners.controls()
                    || !next.required_automation().is_empty()
                    || !next.same_switches(&owners))
            {
                return false;
            }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Insertion,
    Removal,
    Restoration,
}

// Only the worker can bind a delivery slot to the actual post-receipt
// owners. An equal revision watermark or a predicted rack is insufficient.
struct Handoff {
    operation: Operation,
    layout: Arc<LiveMixerRoutingStartup>,
    slot: u32,
    before: Arc<LiveMixerRoutingOwners>,
    interrupted: std::sync::atomic::AtomicBool,
    applied: std::sync::OnceLock<Arc<LiveMixerRoutingOwners>>,
}

impl Handoff {
    fn matches(
        &self,
        state: &super::super::Desired,
        layout: &Arc<LiveMixerRoutingStartup>,
        owners: &Arc<LiveMixerRoutingOwners>,
    ) -> bool {
        !self.interrupted.load(Ordering::Acquire)
            && Arc::ptr_eq(layout, &self.layout)
            && state.bypasses_confirmed_at == self.slot
            && self
                .applied
                .get()
                .is_some_and(|applied| Arc::ptr_eq(owners, applied))
    }
}

pub(super) struct Release {
    independent: Option<Arc<Handoff>>,
    owners: Arc<LiveMixerRoutingOwners>,
    paste: Option<Box<ProjectDocument>>,
    movement: Option<Box<ProjectDocument>>,
}

impl Dependencies {
    // Under the final commit lock, after fencing the full authored
    // revision and posting its deferral. The worker cannot overtake either.
    pub(in crate::engine::live) fn queue_independent(
        &mut self,
        state: &mut super::super::Desired,
        epoch: u64,
        authored: u32,
        image: Box<ProjectDocument>,
    ) {
        let Some((proof, base)) = &self.blocked else {
            return;
        };
        let prior = self.independent.take();
        if let Some(layout) = state.routing.clone()
            && state
                .settled_owners(epoch)
                .is_some_and(|old| Arc::ptr_eq(old, base))
            && state.blocked_cold_inserts == Some(authored)
            && state.bypasses_confirmed_at < image.revision()
            && prior
                .as_ref()
                .is_none_or(|previous| previous.matches(state, &layout, base))
        {
            let handoff = Arc::new(Handoff {
                operation: if proof.restored() {
                    Operation::Restoration
                } else if proof.superseded() {
                    Operation::Removal
                } else {
                    Operation::Insertion
                },
                layout: layout.clone(),
                slot: image.revision(),
                before: base.clone(),
                interrupted: Default::default(),
                applied: Default::default(),
            });
            state.push_route(layout, image, false, true, false, None);
            self.arm(state, prior, Some(handoff.clone()));
            self.independent = Some(handoff);
        } else {
            // Losing eligibility cannot resurrect the original release.
            self.blocked = None;
        }
    }

    pub(in crate::engine::live) fn is_waiting_correction(&self, doc: &ProjectDocument) -> bool {
        self.blocked
            .as_ref()
            .is_some_and(|(proof, _)| proof.is_waiting_correction(doc))
    }

    pub(super) fn requires_handoff(&self) -> bool {
        self.independent.is_some()
    }

    pub(super) fn release(&mut self, doc: &ProjectDocument, correction: bool) -> Option<Release> {
        let (proof, owners) = self.blocked.take()?;
        let independent = self.independent.take();
        let (paste, movement) = if proof.superseded() {
            // The earlier move was cancelled by removing its processor.
            // Only the confirmed removal can release the surviving move.
            if independent.as_ref()?.operation != Operation::Removal {
                return None;
            }
            match proof.release_superseded(doc)? {
                SupersededMixerRelease::Current if !correction => (None, None),
                SupersededMixerRelease::Corrected(image) if correction => (Some(image), None),
                _ => return None,
            }
        } else if correction {
            let (paste, movement) = proof.release_correction(doc)?;
            (Some(paste), Some(movement))
        } else {
            (None, Some(proof.release(doc)?))
        };
        let owners = match &independent {
            Some(handoff) if handoff.interrupted.load(Ordering::Acquire) => return None,
            Some(handoff) => handoff.applied.get()?.clone(),
            None => owners,
        };
        Some(Release {
            independent,
            owners,
            paste,
            movement,
        })
    }
}

pub(in crate::engine::live) const INSERTION_APPLIED: &str =
    "Independent Mixer effect applied. Other Mixer placements are still waiting.";

pub(in crate::engine::live) const REMOVAL_APPLIED: &str =
    "Mixer effect removal applied. Other Mixer placements are still waiting.";

pub(in crate::engine::live) const RESTORATION_APPLIED: &str =
    "Mixer effect restoration applied. Other Mixer placements are still waiting.";

#[derive(Clone)]
pub(super) struct Stage {
    predecessor: Option<Arc<LiveMixerRoutingOwners>>,
    handoff: Option<Arc<Handoff>>,
    pub(super) shifted: Option<&'static str>,
    epoch: u64,
    after: Option<u32>,
}

impl Stage {
    pub(super) fn is_independent(&self) -> bool {
        self.handoff.is_some()
    }

    // Publish through the UI mailbox only after the topology barrier is
    // settled. A receipt alone cannot authorize the next user gesture.
    pub(super) fn announce(&self, state: &mut super::super::Desired) {
        if let Some(handoff) = &self.handoff
            && let Some(owners) = state.settled_owners(self.epoch)
            && let Some(layout) = &state.routing
            && handoff.matches(state, layout, owners)
            && state.blocked_cold_inserts == Some(state.waits)
            && handoff.slot.checked_add(3) == Some(state.waits)
            && state
                .notice
                .as_ref()
                .is_none_or(|notice| notice.starts_with(super::super::DEFERRED))
        {
            let notice = match handoff.operation {
                Operation::Removal => REMOVAL_APPLIED,
                Operation::Restoration => RESTORATION_APPLIED,
                Operation::Insertion => INSERTION_APPLIED,
            };
            state.notice = Some(super::super::DeliveryNotice::MixerWaiting(notice.into()));
        }
    }

    pub(super) fn record(&self, revision: u32, owners: &Arc<LiveMixerRoutingOwners>) {
        if let Some(handoff) = &self.handoff
            && handoff.slot == revision
        {
            let _ = handoff.applied.set(owners.clone());
        }
    }

    pub(super) fn ready(
        &self,
        state: &super::super::Desired,
        layout: &Arc<LiveMixerRoutingStartup>,
    ) -> bool {
        state.epoch == self.epoch
            && self.predecessor.as_ref().is_none_or(|expected| {
                state
                    .gate_owners
                    .as_ref()
                    .is_some_and(|owners| Arc::ptr_eq(owners, expected))
            })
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
            || release.independent.as_ref().is_some_and(|prior| {
                !Arc::ptr_eq(&prior.layout, &layout)
                    || state.bypasses_confirmed_at != prior.slot
                    || prior.slot.checked_add(4) != Some(group.revision())
            })
            || state.blocked_cold_inserts.and_then(|at| at.checked_add(1)) != Some(group.revision())
        {
            return Err("The Mixer changed while waiting to apply the dependent effects.".into());
        }
        for image in release.paste.into_iter().chain(release.movement) {
            state.push_route(layout.clone(), image, false, true, false, None);
        }
        state.push_route(layout, group, false, true, false, decision);
        self.arm(state, release.independent, None);
        Ok(())
    }

    // The queue was settled under this lock. Only the newly pushed
    // images may cross the global refusal fence.
    fn arm(
        &mut self,
        state: &mut super::super::Desired,
        prior: Option<Arc<Handoff>>,
        handoff: Option<Arc<Handoff>>,
    ) {
        let mut after = prior.as_ref().map(|i| i.slot);
        let mut predecessor = prior
            .as_ref()
            .and_then(|i| i.applied.get())
            .cloned()
            .or_else(|| handoff.as_ref().map(|i| i.before.clone()));
        let last = state.pending.len() - 1;
        for (index, (entry, fence)) in state
            .pending
            .iter_mut()
            .zip(&mut self.deliveries)
            .enumerate()
        {
            if let Pending::Routing(update) = entry {
                update.cold_refusal = None;
                update.dependency = Some(Stage {
                    epoch: state.epoch,
                    predecessor: predecessor.take(),
                    handoff: handoff.clone(),
                    shifted: if let Some(current) = &handoff {
                        Some(match current.operation {
                            Operation::Removal => "Mixer effect removal",
                            Operation::Restoration => "Mixer effect restoration",
                            Operation::Insertion => "Independent Mixer effect",
                        })
                    } else if prior.is_none() || index == last {
                        None
                    } else if index + 1 == last
                        && prior
                            .as_ref()
                            .is_some_and(|p| p.operation == Operation::Insertion)
                    {
                        Some("Mixer move")
                    } else {
                        Some("Mixer correction")
                    },
                    after,
                });
                *fence = Arc::downgrade(&update.desired);
                after = Some(update.document.revision());
            }
        }
    }
}
