//! A point, mode or amount edit needs an acknowledged private writer. Neither an
//! authored parameter nor a paste still in flight is a writer receipt.
use super::*;
use crate::engine::live::{Delivery, Desired, Drag, PreviewControl, Write, dynamic_preview};
use blue_data::project::LiveMixerRoutingOwners;

// An equal lane on a renewed graph is a different writer, even when a
// no-op amount never changed the audible revision.
#[derive(Clone)]
pub(in crate::engine::live) struct Released {
    epoch: u64,
    owners: Arc<LiveMixerRoutingOwners>,
}

impl Released {
    pub(in crate::engine::live) fn current(&self, desired: &Desired) -> bool {
        self.epoch == desired.epoch
            && desired
                .gate_owners
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(o, &self.owners))
            && matches!(desired.mixer, Mailbox::Active(None))
            && desired.shared_routes.is_none()
    }

    pub(in crate::engine::live) fn check(&self, queue: &Queue) -> Result<(), DeliveryError> {
        if self.current(&*queue.desired().map_err(delivery_failure)?) {
            Ok(())
        } else {
            Err(delivery_failure(queue.fail()))
        }
    }

    pub(in crate::engine::live) fn accepts(
        &self,
        state: &EngineLiveState,
        owner: &str,
        id: &str,
        value: f64,
    ) -> bool {
        self.owners.inserted_gain_automation().is_some_and(|lane| {
            lane.owner == owner
                && lane.manual_value.is_some_and(|committed| {
                    state.manual_gain_preview(owner, id, value) == Some((&lane.binding, committed))
                })
        })
    }

    pub(in crate::engine::live) fn write(
        &self,
        session: &mut EngineSession,
        value: f64,
    ) -> Result<(), DeliveryError> {
        let handle = session
            .confirmed_inserted_gain()
            .filter(|h| Some(h.lane()) == self.owners.inserted_gain_automation())
            .ok_or(DeliveryError::Fenced)?
            .clone();
        let preview = (handle.lane().manual_value != Some(value)).then_some(value);
        session.preview_inserted_gain_amount(&handle, preview)
    }
}

pub(in crate::engine::live) enum Intent<'a> {
    Automation(&'a str),
    Amount(&'a EngineLiveState),
}

pub(in crate::engine::live) struct Curve {
    epoch: u64,
    startup: Arc<LiveMixerRoutingStartup>,
    before: Arc<LiveMixerRoutingOwners>,
    proposal: LiveMixerRoutingCandidate,
    gesture: Option<Arc<()>>,
    // An automatic target may require a restoration or a point change,
    // depending on what the preceding request actually accomplished.
    restoration: Option<Box<LiveMixerRoutingCandidate>>,
}

impl Live {
    pub(in crate::engine::live) fn released_gain(&self, desired: &Desired) -> Option<Released> {
        if self.catching_up
            || !self.dependencies.has_gain_paste()
            || desired.delivering_gain.upgrade().is_some()
            || desired.pending_inserts.upgrade().is_some()
        {
            return None;
        }
        Some(Released {
            epoch: self.epoch,
            owners: desired.settled_gain_graph(self.epoch)?.clone(),
        })
    }

    pub(in crate::engine::live) fn inserted_curve(
        &self,
        doc: &ProjectDocument,
        startup: &Arc<LiveMixerRoutingStartup>,
        intent: Intent<'_>,
    ) -> Option<Curve> {
        if self.live_input
            || self.catching_up
            || self.held_layout
            || self.revision.checked_add(1) != Some(doc.revision())
            || !self.dependencies.has_gain_paste()
        {
            return None;
        }
        let (before, preceding) = {
            let desired = self.queue.desired().ok()?;
            let owners = desired.settled_gain_graph(self.epoch)?;
            if !desired
                .pending
                .iter()
                .all(|p| matches!(p, Pending::InsertedCurve(_)))
            {
                return None;
            }
            (
                owners.clone(),
                !desired.pending.is_empty() || desired.delivering_gain.upgrade().is_some(),
            )
        };
        let old = before.inserted_gain_automation()?;
        let id = old.binding.parameter_id();
        // Only a manual → automatic authored transition can restore the
        // line. A point Undo may match the retained curve exactly while
        // the real restoration is still pending or has been refused.
        let prior = self.state.manual_gain_preview(&old.owner, id, 0.);
        let was_manual = prior.is_some_and(|(binding, _)| binding == &old.binding);
        let mode = || {
            let candidate = self
                .queue
                .compiled(doc.live_mixer_inserted_gain_mode(startup, &self.plan))
                .ok()?;
            (was_manual || candidate.inserted_gain_automation()?.manual_value.is_some())
                .then_some(candidate)
        };
        let proposal = match intent {
            Intent::Automation(target) if target != id => return None,
            Intent::Automation(_) if !preceding && old.manual_value.is_some() => mode()?,
            Intent::Automation(_) => self
                .queue
                .compiled(doc.live_mixer_inserted_gain_curve(startup, &self.plan))
                .ok()
                .or_else(mode)?,
            Intent::Amount(next) => {
                // The model can describe a released knob even before the
                // release lands. Only an amount proof may follow it. Never
                // substitute a mode change if the release was refused.
                let (prior, from) = prior?;
                let (binding, to) = next.manual_gain_preview(&old.owner, id, 0.)?;
                if prior != &old.binding || binding != prior || from == to {
                    return None;
                }
                self.queue
                    .compiled(doc.live_mixer_inserted_gain_amount(startup, &self.plan))
                    .ok()?
            }
        };
        let lane = proposal.inserted_gain_automation()?;
        if lane.owner != old.owner || lane.binding != old.binding {
            return None;
        }
        let restoration = if preceding && was_manual && proposal.inserted_gain_curve_only() {
            Some(Box::new(mode()?))
        } else {
            None
        };
        let change = Curve {
            epoch: self.epoch,
            startup: startup.clone(),
            before,
            proposal,
            gesture: None,
            restoration,
        };
        if !preceding {
            change.next_after(&change.before)?;
        }
        Some(change)
    }
}

impl Curve {
    pub(in crate::engine::live) fn consumes(&self, drag: &Drag<PreviewControl>) -> bool {
        matches!(&drag.control, PreviewControl::Inserted(receipt)
            if self.epoch == receipt.epoch && Arc::ptr_eq(&self.before, &receipt.owners))
            && self
                .gesture
                .as_ref()
                .is_some_and(|id| Arc::ptr_eq(id, &drag.identity))
    }

    // An unstarted Undo can supersede the release. An in-flight release
    // can succeed or fail. Choose only after observing its actual receipt.
    fn proof(&self, owners: &LiveMixerRoutingOwners) -> &LiveMixerRoutingCandidate {
        if let Some(mode) = &self.restoration
            && owners
                .inserted_gain_automation()
                .is_some_and(|old| old.manual_value.is_some())
        {
            return mode;
        }
        &self.proposal
    }

    fn next_after(&self, owners: &LiveMixerRoutingOwners) -> Option<LiveMixerRoutingOwners> {
        let proof = self.proof(owners);
        if proof.inserted_gain_amount_only() {
            owners.with_inserted_gain_amount(proof.clone(), 256, 1024)
        } else if proof.inserted_gain_mode_only() {
            owners.with_inserted_gain_mode(proof.clone(), 256, 1024)
        } else {
            owners.with_inserted_gain_curve(proof.clone(), 256, 1024)
        }
        .ok()
    }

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
        let owners = desired.settled_gain_graph(self.epoch).ok_or(unavailable)?;
        // The previous gain request may have landed during projection.
        // Revalidate against its receipt, never against its intended value.
        self.before = owners.clone();
        if !self.current(desired)
            || desired.pending_inserts.upgrade().is_some()
            || desired.blocked_cold_inserts.is_some()
        {
            return Err(unavailable.into());
        }
        // Keep a prerequisite (point → release, restore → point or
        // release → amount) if the new target cannot stand alone. A popped
        // request may be applying, so test supersession after it too.
        // Nothing projected here is a receipt or survives publication.
        let older = |old: &Curve| {
            old.current(desired) && old.proposal.revision() < self.proposal.revision()
        };
        if !desired
            .pending
            .iter()
            .all(|p| matches!(p, Pending::InsertedCurve(old) if older(old)))
        {
            return Err(unavailable.into());
        }
        let active = desired.delivering_gain.upgrade();
        if active.as_deref().is_some_and(|old| !older(old)) {
            return Err(unavailable.into());
        }
        let projected = active.as_deref().and_then(|old| old.next_after(owners));
        let keep = self
            .required_prefix(desired, projected.as_ref().unwrap_or(owners))
            // A refusal can also leave the original receipt intact.
            .or_else(|| {
                projected
                    .as_ref()
                    .and_then(|_| self.required_prefix(desired, owners))
            })
            .ok_or(unavailable)?;
        if self.proposal.inserted_gain_amount_only() {
            // The first commit clears the UI lease. A keyboard edit or Undo
            // can replace that unstarted amount before the worker drains it.
            // Inherit only the sole, same-receipt amount checked by older()
            // above, never through a mode change or an in-flight request.
            if let Some(preview) = &desired.preview {
                self.gesture = Some(preview.identity.clone());
            } else if keep == 0
                && active.is_none()
                && desired.pending.len() == 1
                && let Some(Pending::InsertedCurve(old)) = desired.pending.front()
                && old.proposal.inserted_gain_amount_only()
            {
                self.gesture = old.gesture.clone();
            }
        }
        desired.pending.truncate(keep);
        Ok(Pending::InsertedCurve(Arc::new(self)))
    }

    fn required_prefix(&self, desired: &Desired, start: &LiveMixerRoutingOwners) -> Option<usize> {
        if self.next_after(start).is_some() {
            return Some(0);
        }
        let mut projected = None;
        for (index, pending) in desired.pending.iter().enumerate() {
            let Pending::InsertedCurve(old) = pending else {
                return None;
            };
            let after = old.next_after(projected.as_ref().unwrap_or(start))?;
            if self.next_after(&after).is_some() {
                return Some(index + 1);
            }
            projected = Some(after);
        }
        None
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
        let proof = self.proof(&self.before);
        if proof.inserted_gain_amount_only() {
            session.replace_inserted_gain_amount(&handle, proof.clone())?;
        } else if proof.inserted_gain_mode_only() {
            session.replace_inserted_gain_mode(&handle, proof.clone())?;
        } else {
            session.replace_inserted_gain_curve(&handle, proof.clone())?;
        }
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
        // A newer point may have been prepared against the old curve
        // while a release was in flight. A compound replacement must wait
        // for Play, without retiring the healthy pass or opening a gate.
        let next = change.next_after(&change.before);
        let result = if !change.current(&*queue.desired()?) {
            return Err(queue.fail());
        } else if next.is_none()
            || self.blocks_opening()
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
        // A confirmed amount consumes the preview atomically, including
        // a no-op. A local fence never reached the host and still owes
        // restoration. A host refusal may already have restored it.
        if result.is_ok() {
            self.dynamic = None;
        } else {
            dynamic_preview::restore(&mut self.dynamic, &mut |c, v| send(Write::Dynamic(c, v)))?;
        }
        let mut state = queue.desired()?;
        if !change.current(&state) || !state.delivering_gain.ptr_eq(&Arc::downgrade(&change)) {
            return Err(queue.fail());
        }
        state.delivering_gain = Default::default();
        match result {
            Ok(()) => {
                let next = Arc::new(next.ok_or_else(|| queue.fail())?);
                // Rebase only the contiguous queue on this exact receipt.
                // Every step must prove itself again before its own write.
                for pending in &mut state.pending {
                    let Pending::InsertedCurve(successor) = pending else {
                        break;
                    };
                    if !Arc::ptr_eq(&successor.before, &change.before) {
                        return Err(queue.fail());
                    }
                    Arc::get_mut(successor).ok_or_else(|| queue.fail())?.before = next.clone();
                }
                state.gate_owners = Some(next);
            }
            // A fenced successor must not hide its prerequisite's error.
            Err(DeliveryError::Fenced) if next.is_none() && state.event.is_some() => {}
            Err(error) => {
                state.event = Some(format!(
                    "Inserted gain automation at revision {revision} was deferred to the next Play. {error}"
                ))
            }
        }
        Ok(())
    }
}
