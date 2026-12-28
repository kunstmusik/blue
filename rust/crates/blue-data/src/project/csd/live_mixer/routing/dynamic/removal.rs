//! Compare both directions of a Subchannel edit as one reduction. Allocation
//! already preserves surviving keys and reserves their physical addresses.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct RetiredStrip {
    placement: warm::Placement,
    strip: LiveMixerRouteStrip,
}

fn refusal() -> CompileError {
    error(
        "Removing a Subchannel requires the confirmed routes and gates. Restore the Subchannel and apply other edits separately.",
    )
}

impl LiveMixerRoutingCandidate {
    /// Supply the delivery worker's committed ordinary controls immediately
    /// before resolution. A route receipt alone does not track those writes.
    /// Neither previews nor speculative document levels are receipts.
    pub fn confirm_compiled_faders(
        &mut self,
        doc: &ProjectDocument,
        committed: &[crate::project::EngineManualValue],
    ) {
        let Some(projection) = &mut self.dynamic else {
            return;
        };
        projection.confirmed_levels.clear();
        if doc.revision() != self.revision || projection.resolved {
            return;
        }
        for value in committed {
            if value.level
                && value.belongs_to(&self.binding_generation)
                && let Ok((key, _)) = doc.resolve_mixer_channel(&value.owner)
                && doc.mixer_control_parameter_id(&value.owner, None)
                    == Some(value.parameter_id.as_str())
            {
                projection.confirmed_levels.push((key, value.value));
            }
        }
    }
}

impl LiveMixerRoutingOwners {
    pub(super) fn check_removal(
        &self,
        strips: &Bank,
        next: &Confirmed,
        sites: &HashMap<String, Site>,
        levels: &[(NodeId, f64)],
    ) -> Result<Option<RetiredStrip>, CompileError> {
        // Undo is the same comparison with the larger image on the right.
        // An unrelated addition can never stand in for the reserved key.
        let restoring = self.retired.is_some() && strips.len() > self.strips.len();
        let (larger, smaller, full, reduced, full_sites) = if restoring {
            (strips, &self.strips, next, self.confirmed.as_ref(), sites)
        } else {
            (
                &self.strips,
                strips,
                self.confirmed.as_ref(),
                next,
                self.sites.as_ref(),
            )
        };
        let mut removed = larger.iter().filter(|(key, _)| !smaller.contains_key(*key));
        let Some((&key, owner)) = removed.next() else {
            return Ok(self.retired);
        };
        if removed.next().is_some()
            || smaller.len() + 1 != larger.len()
            || full.cold != reduced.cold
            || reduced
                .warm
                .is_some_and(|placement| !smaller.contains_key(&placement.strip))
        {
            return Err(refusal());
        }

        let mut expected = full.graph.clone();
        let master = expected.strips.last().ok_or_else(refusal)?.slot;
        let at = expected
            .strips
            .iter()
            .position(|strip| strip.slot == owner.slot && strip.incarnation == owner.incarnation)
            .ok_or_else(refusal)?;
        let strip = expected.strips.remove(at);
        let mut switches = full.switches.clone();
        if strip.role != 1
            || strip.output != master
            || strip.gate == 0.
            || switches.remove(at) != (false, false)
            || switches != reduced.switches
        {
            return Err(refusal());
        }

        let site = usize::from(strip.slot) * 2;
        let outgoing: HashSet<_> = expected.chains[site..site + 2]
            .iter_mut()
            .flat_map(|chain| chain.drain(..))
            .collect();
        expected
            .sends
            .retain(|send| !outgoing.contains(&send.token));
        for send in &mut expected.sends {
            if send.destination == strip.slot {
                send.destination = master;
            }
        }
        for survivor in &mut expected.strips {
            if survivor.output == strip.slot {
                survivor.output = master;
            }
        }

        if full.warm == reduced.warm && !restoring {
            // Unaffected processors retain their sites. Compiled faders
            // have independent writers for ordinary routing revisions.
            return self
                .matches_routed_graph(expected, &reduced.graph)
                .then_some(None)
                .ok_or_else(refusal);
        }

        // A processor may leave only together with its compiled home.
        // Require the exact qualified input sites on the full side. The
        // reduced graph must change only edges touching the retired owner,
        // including no simultaneous changes to independently written faders.
        // Reconcile the older side only. The native graph keeps the startup
        // values for these slots and cannot publish an independent fader.
        let mut prior = self.retired;
        let mut reduced_graph = std::borrow::Cow::Borrowed(&reduced.graph);
        for &(id, value) in levels {
            let Some(slot) = self.startup.0.get(&id).map(|owner| owner.slot) else {
                continue;
            };
            if restoring && id == key {
                prior.as_mut().ok_or_else(refusal)?.strip.level_db = value;
            } else {
                let receipt = if restoring {
                    reduced_graph.to_mut()
                } else {
                    &mut expected
                };
                receipt
                    .strips
                    .iter_mut()
                    .find(|s| s.slot == slot)
                    .ok_or_else(refusal)?
                    .level_db = value;
            }
        }
        let placement = full.warm.ok_or_else(refusal)?;
        if placement.strip != key
            || !self.startup.0.contains_key(&key)
            || larger.len() != self.startup.0.len()
            || !full.warm_enabled
            || reduced.warm.is_some()
            || full_sites != self.startup_sites.as_ref()
            || expected != *reduced_graph
        {
            return Err(refusal());
        }
        if let Some(old) = prior {
            if !restoring
                || old.placement != placement
                || strip.incarnation <= old.strip.incarnation
                || strip
                    != (LiveMixerRouteStrip {
                        incarnation: strip.incarnation,
                        ..old.strip
                    })
            {
                return Err(refusal());
            }
            Ok(None)
        } else {
            Ok(Some(RetiredStrip { placement, strip }))
        }
    }
}
