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

/// The portable witness covers authored identities, including uninstalled
/// bypasses. Check the physical reduction and installed owners separately.
#[derive(Clone, Copy)]
pub(super) enum Ordered {
    Remove(LiveMixerRouteStrip),
    Restore(LiveMixerRouteStrip),
}

type Image<'a> = (&'a LiveMixerRoutingGraph, &'a [bool], &'a [cold::Placement]);

impl Ordered {
    pub(super) fn validate(
        self,
        startup: &LiveMixerRoutingGraph,
        current: Image<'_>,
        next: Image<'_>,
        installed: &EffectChain,
        rack: &LiveMixerCandidate,
    ) -> Result<(), DeliveryError> {
        use DeliveryError::Unsupported;
        let (mut witness, (full, switches, positions), reduced) = match self {
            Self::Remove(strip) => (strip, current, next),
            Self::Restore(strip) => (strip, next, current),
        };
        let slot = witness.slot;
        let home = startup.strips.get(usize::from(slot)).ok_or(Unsupported)?;
        // Both native images use the compiled fader. The portable witness
        // already reconciled separate, committed channel writes.
        witness.level_db = home.level_db;
        let index = full
            .strips
            .iter()
            .position(|s| s.slot == slot)
            .ok_or(Unsupported)?;
        let strip = full.strips[index];
        let master = full.strips.last().ok_or(Unsupported)?;
        let identity = match self {
            Self::Remove(_) => strip == witness,
            Self::Restore(_) => restores(witness, strip),
        };
        let survivors = positions.iter().filter(|p| p.1 / 2 != usize::from(slot));
        if home.role != 1
            || home.slot != slot
            || strip.role != 1
            || strip.output != master.slot
            || master.role != 2
            || strip.gate != 1.
            || switches.get(index) != Some(&false)
            || !identity
            || positions.len() <= reduced.2.len()
            || !survivors.eq(reduced.2)
            || !cold::valid_order(next.2, rack)
        {
            return Err(Unsupported);
        }
        let mut expected = full.clone();
        expected.strips.remove(index);
        let mut mutes = switches.to_vec();
        mutes.remove(index);
        for survivor in &mut expected.strips {
            if survivor.output == slot {
                survivor.output = master.slot;
            }
        }
        for send in &mut expected.sends {
            if send.destination == slot {
                send.destination = master.slot;
            }
        }
        // No outgoing Send may disappear or move with the rack.
        if (&expected, mutes.as_slice()) != (reduced.0, reduced.1) {
            return Err(Unsupported);
        }

        // A survivor must keep its complete installed descriptor. A bypass
        // without an installation must stay uninstalled. Restoration alone
        // may introduce new enabled processors, never a retained token.
        for ((key, site, _), processor) in next.2.iter().zip(&rack.processors) {
            let old = installed.owners.iter().find(|o| o.processor.key == *key);
            let matches = match old {
                Some(owner) => *site / 2 != usize::from(slot) && owner.processor == *processor,
                None => *site / 2 == usize::from(slot) || !processor.enabled,
            };
            if !matches {
                return Err(Unsupported);
            }
        }
        Ok(())
    }
}

// Startup ordinals include gaps. A later logical owner uses a cold rack
// even during bypass. Materialization already verified unique bounded slots.
pub(super) fn cold_count(owners: &[super::super::Owner], startup_len: usize) -> u16 {
    owners
        .iter()
        .filter(|owner| usize::from(owner.slot) >= startup_len)
        .count() as u16
}

fn require_settled(
    completed_frame: &mut u64,
    snapshot: &wire::Snapshot<'_>,
    cold: u16,
    check_age: bool,
) -> Result<(), DeliveryError> {
    if snapshot.frame < *completed_frame || !snapshot.cold.confirms(cold) {
        return Err(DeliveryError::Unresolved(malformed()));
    }
    // recordBoundary reports the start of a completed block. Even when
    // a fade prevents this edit, a later adoption must follow that block.
    *completed_frame = snapshot.frame;
    // The engine counts a retiring warm owner only in draining, and a
    // newly installed processor is already owned throughout its fade-in.
    let fade = ((u64::from(snapshot.rate) + 50) / 100).max(2);
    if snapshot.cold.settled().is_none()
        || (check_age && snapshot.frame.saturating_sub(snapshot.applied.frame) < fade)
    {
        return Err(DeliveryError::Rejected(
            "Undo the edit and wait for the previous Mixer change to finish fading before trying again.".into(),
        ));
    }
    Ok(())
}

impl Session {
    pub(super) fn check_transition(
        &mut self,
        peer: &mut Peer<'_>,
        rows: Vec<Vec<u16>>,
        strip_change: bool,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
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
            || snapshot.frame % u64::from(self.quantum) != 0
            || snapshot.chains != rows
        {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        let cold = cold_count(&self.effect.owners, self.startup.initial.processors.len());
        require_settled(
            &mut self.completed_frame,
            snapshot,
            cold,
            strip_change && self.last_applied.is_some(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_installation_must_finish_fading_even_after_the_last_tail_expires() {
        let mut completed = 1000;
        let mut status = wire::Snapshot {
            frame: 1479,
            rate: 48000,
            document: "held",
            cold: wire::ColdStatus {
                owned: 1,
                ..Default::default()
            },
            chains: vec![],
            applied: wire::Applied {
                request: 3,
                desired: 7,
                frame: 1000,
                order: 0,
            },
        };
        assert!(matches!(
            require_settled(&mut completed, &status, 1, true),
            Err(DeliveryError::Rejected(_))
        ));
        assert_eq!(completed, 1479);
        status.frame += 1;
        require_settled(&mut completed, &status, 1, true).unwrap();
        assert!(matches!(
            require_settled(&mut completed, &status, 0, true),
            Err(DeliveryError::Unresolved(_))
        ));
        status.frame += 64;
        status.cold.draining = 1;
        for cold in [0, 1] {
            assert!(matches!(
                require_settled(&mut completed, &status, cold, true),
                Err(DeliveryError::Rejected(_))
            ));
        }
        assert_eq!(completed, 1544);
        status.cold = wire::ColdStatus::default();
        assert!(matches!(
            require_settled(&mut completed, &status, 1, false),
            Err(DeliveryError::Unresolved(_))
        ));
        require_settled(&mut completed, &status, 0, true).unwrap();
        status.frame -= 64;
        assert!(matches!(
            require_settled(&mut completed, &status, 0, true),
            Err(DeliveryError::Unresolved(_))
        ));
        assert_eq!(completed, 1544);
    }
}
