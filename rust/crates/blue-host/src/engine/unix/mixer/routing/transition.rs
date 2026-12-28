//! Compare acknowledged physical owners before spending a processor token.
use super::*;

/// Validate either direction by projecting the larger image onto the smaller
/// one. The single incoming Send must survive at its exact tap. Master retains
/// its physical slot even when its authored index changes.
pub(super) fn retiring_strip(
    site: usize,
    full: (&LiveMixerRoutingGraph, &[bool]),
    reduced: (&LiveMixerRoutingGraph, &[bool]),
) -> Result<LiveMixerRouteStrip, DeliveryError> {
    use DeliveryError::Unsupported;
    let (graph, mutes) = full;
    let [send] = graph.sends.as_slice() else {
        return Err(Unsupported);
    };
    let [sources @ .., strip, master] = graph.strips.as_slice() else {
        return Err(Unsupported);
    };
    if strip.role != 1
        || usize::from(strip.slot) * 2 != site
        || strip.gate != 1.
        || strip.output != master.slot
        || master.role != 2
        || sources.iter().any(|s| s.role != 0)
        || mutes.get(sources.len()) != Some(&false)
        || !send.enabled
        || send.destination != strip.slot
    {
        return Err(Unsupported);
    }
    let mut expected = graph.clone();
    expected.strips.remove(sources.len());
    expected.sends[0].destination = master.slot;
    let mut switches = mutes.to_vec();
    switches.remove(sources.len());
    if reduced != (&expected, switches.as_slice()) {
        return Err(Unsupported);
    }
    Ok(*strip)
}

pub(super) fn restores(retired: LiveMixerRouteStrip, incoming: LiveMixerRouteStrip) -> bool {
    incoming.incarnation > retired.incarnation
        && incoming
            == LiveMixerRouteStrip {
                incarnation: incoming.incarnation,
                ..retired
            }
}

/// After removal, a separate revision may still change gates and the
/// retained manual Send amount. Neither operation may change its route.
pub(super) fn same_routes(before: &LiveMixerRoutingGraph, after: &LiveMixerRoutingGraph) -> bool {
    let mut expected = before.clone();
    for (old, new) in expected.strips.iter_mut().zip(&after.strips) {
        old.gate = new.gate;
    }
    for (old, new) in expected.sends.iter_mut().zip(&after.sends) {
        old.gate = new.gate;
        old.amount = new.amount;
    }
    &expected == after
}

fn settled(snapshot: &wire::Snapshot<'_>, cold: u16, check_age: bool) -> bool {
    // The engine counts a retiring warm owner only in draining, and a
    // newly installed processor is already owned throughout its fade-in.
    let fade = ((u64::from(snapshot.rate) + 50) / 100).max(2);
    snapshot.settled_cold == Some(cold)
        && (!check_age || snapshot.frame.saturating_sub(snapshot.applied.frame) >= fade)
}

impl Session {
    pub(super) fn check_transition(
        &self,
        peer: &mut Peer<'_>,
        layout: Layout<'_>,
        strip_change: bool,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let rows = layout.materialize(&self.audible, &self.effect.owners)?;
        let observed = peer
            .send(Request::RouteStatus, &[], deadline)
            .and_then(status)
            .map_err(DeliveryError::Unresolved)?;
        let snapshot = observed
            .mixer
            .snapshot
            .as_ref()
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        let lineage = match self.last_applied {
            Some(last) => snapshot.document == self.startup.document && snapshot.applied == last,
            // The decoder requires an all-zero receipt at revision zero.
            // A preview can bind the document before the first revision.
            None => {
                self.base == 0
                    && (snapshot.document.is_empty() || snapshot.document == self.startup.document)
            }
        };
        if !lineage
            || observed.limits != self.limits
            || !observed.mixer.ready
            || !observed.mixer.cold
            || observed.epoch != self.audible.ingress_epoch
            || observed.mixer.generation != self.generation
            || observed.mixer.audible != self.base
            || observed.strips != self.audible.strips
            || observed.sends != self.audible.sends
            || snapshot.rate != self.rate
            || snapshot.chains != rows
        {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        let cold = match self.effect.owners.as_slice() {
            [] => 0,
            [owner] => u16::from(owner.slot != 0),
            _ => return Err(DeliveryError::Unsupported),
        };
        if !settled(snapshot, cold, strip_change && self.last_applied.is_some()) {
            return Err(DeliveryError::Rejected(
                "Undo the edit and wait for the previous Mixer change to finish fading before trying again.".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_installation_must_finish_fading_even_after_the_last_tail_expires() {
        let mut status = wire::Snapshot {
            frame: 1479,
            rate: 48000,
            document: "held",
            settled_cold: Some(1),
            chains: vec![],
            applied: wire::Applied {
                request: 3,
                desired: 7,
                frame: 1000,
                order: 0,
            },
        };
        assert!(!settled(&status, 1, true));
        status.frame += 1;
        assert!(settled(&status, 1, true));
        assert!(!settled(&status, 0, true));
        status.settled_cold = None;
        assert!(!settled(&status, 1, true));
        assert!(!settled(&status, 0, true));
        status.settled_cold = Some(0);
        assert!(settled(&status, 0, true));
    }
}
