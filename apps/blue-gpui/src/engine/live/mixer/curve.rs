//! A point edit can replace an acknowledged private writer. Neither an
//! authored parameter nor a paste still in flight is a writer receipt.
use super::*;
use crate::engine::live::{Delivery, Desired, Write, automation::Group};
use blue_data::project::LiveMixerRoutingOwners;

pub(in crate::engine::live) struct Curve {
    epoch: u64,
    startup: Arc<LiveMixerRoutingStartup>,
    before: Arc<LiveMixerRoutingOwners>,
    proposal: LiveMixerRoutingCandidate,
}

impl Live {
    pub(in crate::engine::live) fn inserted_curve(
        &self,
        doc: &ProjectDocument,
        startup: &Arc<LiveMixerRoutingStartup>,
        ids: &Group,
    ) -> Option<Curve> {
        if ids.len() != 1
            || self.live_input
            || self.catching_up
            || self.held_layout
            || self.revision.checked_add(1) != Some(doc.revision())
            || !self.dependencies.has_gain_paste()
        {
            return None;
        }
        let before = {
            let desired = self.queue.desired().ok()?;
            let owners = desired.settled_graph(self.epoch)?;
            let old = owners.inserted_gain_automation()?;
            if !ids.contains(old.binding.parameter_id())
                || !desired
                    .pending
                    .iter()
                    .all(|p| matches!(p, Pending::InsertedCurve(_)))
            {
                return None;
            }
            owners.clone()
        };
        let proposal = self
            .queue
            .compiled(doc.live_mixer_routing_with_inserted_gain(startup, &self.plan))
            .ok()?;
        let lane = proposal.inserted_gain_automation()?;
        if !ids.contains(lane.binding.parameter_id()) {
            return None;
        }
        // Undo after refusal can match the sounding curve. The host
        // confirms that later revision without issuing a native write.
        before
            .with_inserted_gain_curve(proposal.clone(), 256, 1024)
            .ok()?;
        Some(Curve {
            epoch: self.epoch,
            startup: startup.clone(),
            before,
            proposal,
        })
    }
}

impl Curve {
    fn current(&self, desired: &Desired) -> bool {
        desired.epoch == self.epoch
            && desired.shared_routes.is_none()
            && matches!(desired.mixer, Mailbox::Active(None))
            && desired
                .routing
                .as_ref()
                .is_some_and(|s| Arc::ptr_eq(s, &self.startup))
            && desired
                .gate_owners
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(o, &self.before))
    }

    pub(in crate::engine::live) fn enqueue(
        mut self,
        desired: &mut Desired,
    ) -> Result<Pending, String> {
        let unavailable = "The inserted gain is not settled.";
        let owners = desired.settled_graph(self.epoch).ok_or(unavailable)?;
        // The previous point request may have landed during projection.
        // Revalidate against its receipt, never against its intended value.
        if !Arc::ptr_eq(owners, &self.before) {
            owners
                .with_inserted_gain_curve(self.proposal.clone(), 256, 1024)
                .map_err(|_| unavailable)?;
            self.before = owners.clone();
        }
        if !self.current(desired)
            || desired.pending_inserts.upgrade().is_some()
            || desired.blocked_cold_inserts.is_some()
        {
            return Err(unavailable.into());
        }
        // Only an adjacent, unsent request for this exact receipt may be
        // superseded. A command already popped is ordered by the worker.
        if !desired.pending.is_empty() {
            if desired.pending.len() != 1
                || !matches!(desired.pending.front(),
                Some(Pending::InsertedCurve(old)) if old.current(desired)
                    && old.proposal.revision() < self.proposal.revision())
            {
                return Err(unavailable.into());
            }
            desired.pending.pop_front();
        }
        Ok(Pending::InsertedCurve(Arc::new(self)))
    }

    pub(in crate::engine::live) fn replace(
        &self,
        session: &mut EngineSession,
    ) -> Result<(), DeliveryError> {
        let lost =
            || DeliveryError::Unresolved(EngineError::Protocol("Lost the inserted gain writer."));
        let handle = session.confirmed_inserted_gain().ok_or_else(lost)?.clone();
        if Some(handle.lane()) != self.before.inserted_gain_automation() {
            return Err(lost());
        }
        session.replace_inserted_gain_curve(&handle, self.proposal.clone())?;
        if session.confirmed_inserted_gain().map(|h| h.lane())
            != self.proposal.inserted_gain_automation()
        {
            return Err(lost());
        }
        Ok(())
    }
}

impl Delivery {
    pub(in crate::engine::live) fn deliver_inserted_curve(
        &mut self,
        queue: &Queue,
        change: Arc<Curve>,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        // A later gate can already be queued. It must see this receipt
        // before resolving its own witness, in either direction.
        let revision = change.proposal.revision();
        let old = change
            .before
            .inserted_gain_automation()
            .ok_or_else(|| queue.fail())?;
        let next = change
            .before
            .with_inserted_gain_curve(change.proposal.clone(), 256, 1024)
            .map_err(|_| queue.fail())?;
        let result = if !change.current(&*queue.desired()?) {
            return Err(queue.fail());
        } else if self.blocks_opening()
            || !self.declined.is_empty()
            || self
                .deferred
                .iter()
                .any(|group| group.contains(old.binding.parameter_id()))
        {
            Err(DeliveryError::Fenced)
        } else {
            send(Write::InsertedCurve(change.clone()))
        };
        if let Err(error @ DeliveryError::Unresolved(_)) = &result {
            return Err(error.to_string());
        }
        let mut state = queue.desired()?;
        if !change.current(&state) {
            return Err(queue.fail());
        }
        match result {
            Ok(()) => {
                let next = Arc::new(next);
                // The composer may have undone the edit during the host
                // call. Only its immediate successor on this same receipt
                // can follow the ACK. A refusal leaves its preimage intact.
                if let Some(Pending::InsertedCurve(successor)) = state.pending.front_mut()
                    && Arc::ptr_eq(&successor.before, &change.before)
                {
                    Arc::get_mut(successor).ok_or_else(|| queue.fail())?.before = next.clone();
                }
                state.gate_owners = Some(next);
            }
            Err(error) => {
                state.event = Some(format!(
                    "Inserted gain automation at revision {revision} was deferred to the next Play. {error}"
                ))
            }
        }
        Ok(())
    }
}
