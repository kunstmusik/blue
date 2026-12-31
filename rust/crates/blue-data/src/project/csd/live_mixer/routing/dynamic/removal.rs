//! Compare both directions of a Subchannel edit as one reduction. Allocation
//! already preserves surviving keys and reserves their physical addresses.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct RetiredStrip {
    profile: Profile,
    strip: LiveMixerRouteStrip,
}

#[derive(Clone, Debug)]
enum Profile {
    Warm(warm::Placement),
    Ordered {
        key: NodeId,
        full: Arc<Confirmed>,
        sites: Arc<HashMap<String, Site>>,
    },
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
    /// A settled ordered retirement has a physical owner even when the last
    /// insert left with the strip. Neither a warm nor a bare removal sets it.
    pub fn retired_ordered_strip(&self) -> Option<LiveMixerRouteStrip> {
        let retired = self.retired.as_ref()?;
        matches!(retired.profile, Profile::Ordered { .. }).then_some(retired.strip)
    }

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
            // A removed processor cannot be smuggled back on a surviving
            // strip by undoing and moving it before the next delivery.
            if let Some(RetiredStrip {
                profile: Profile::Ordered { key, full, .. },
                ..
            }) = &self.retired
                && !full
                    .cold
                    .as_ref()
                    .zip(next.cold.as_ref())
                    .is_some_and(|(image, reduced)| image.excludes_retired(*key, reduced))
            {
                return Err(refusal());
            }
            return Ok(self.retired.clone());
        };
        if removed.next().is_some()
            || smaller.len() + 1 != larger.len()
            || !restoring && self.retired_ordered_strip().is_some()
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

        let ordered = full.cold != reduced.cold;
        if !ordered && full.warm == reduced.warm && !restoring {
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
        let mut prior = self.retired.clone();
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
        if !self.startup.0.contains_key(&key)
            || reduced.warm.is_some()
            || expected != *reduced_graph
        {
            return Err(refusal());
        }
        let profile = if ordered {
            let reduced_sites = if restoring {
                self.sites.as_ref()
            } else {
                sites
            };
            // Each Send keeps its token, authored position and control
            // identity. Outgoing Sends would require independent restoration.
            let master_key = smaller
                .iter()
                .find(|(_, owner)| owner.slot == master)
                .map(|(&id, _)| id)
                .ok_or_else(refusal)?;
            // Added Subchannels also contribute level controls to the site map.
            let send_count = full_sites
                .values()
                .filter(|site| site.send.is_some())
                .count();
            if !full.manual_score
                || !reduced.manual_score
                || !outgoing.is_empty()
                || !full
                    .cold
                    .as_ref()
                    .zip(reduced.cold.as_ref())
                    .is_some_and(|(image, rest)| image.removes_only(key, rest))
                || send_count != full.graph.sends.len()
                || full_sites.len() != reduced_sites.len()
                || full_sites.iter().any(|(parameter, site)| {
                    let mut corrected = site.clone();
                    if corrected.destination == key {
                        corrected.destination = master_key;
                    }
                    reduced_sites.get(parameter) != Some(&corrected)
                })
            {
                return Err(refusal());
            }
            Profile::Ordered {
                key,
                full: self.confirmed.clone(),
                sites: self.sites.clone(),
            }
        } else {
            let placement = full.warm.ok_or_else(refusal)?;
            if placement.strip != key
                || larger.len() != self.startup.0.len()
                || !full.warm_enabled
                || full_sites != self.startup_sites.as_ref()
            {
                return Err(refusal());
            }
            Profile::Warm(placement)
        };

        if let Some(old) = prior {
            let matches = match old.profile {
                Profile::Warm(placement) => full.warm == Some(placement),
                Profile::Ordered {
                    key: saved,
                    full: original,
                    sites,
                } => {
                    // Redirection to Master erases which inputs originally
                    // reached this strip. Require that exact full image too.
                    saved == key
                        && original.cold == full.cold
                        && sites.as_ref() == full_sites
                        && original.graph.sends == full.graph.sends
                        && original
                            .graph
                            .strips
                            .iter()
                            .map(|s| (s.slot, s.output))
                            .eq(full.graph.strips.iter().map(|s| (s.slot, s.output)))
                }
            };
            if !restoring
                || !matches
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
            Ok(Some(RetiredStrip { profile, strip }))
        }
    }
}
