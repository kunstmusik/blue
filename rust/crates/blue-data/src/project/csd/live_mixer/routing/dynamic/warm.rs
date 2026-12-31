//! The processor identity and definition belong to the startup rack.
//! Its placement belongs to a route receipt, never to a speculative edit.
use super::*;
use crate::project::csd::live_mixer::{Effect, LiveMixerDelay, LiveMixerProcessor, delay};

pub(in super::super) fn eligible(mixer: &Mixer, initial: &LiveMixerCandidate) -> bool {
    // Called after startup graph and Master Post qualification.
    mixer.subs.is_empty()
        && mixer
            .sources
            .iter()
            .all(|c| c.chains.iter().all(Vec::is_empty))
        && matches!(initial.processors.as_slice(), [p] if p.enabled && (p.stateful.is_some() != p.binding.is_some()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Placement {
    pub(super) strip: NodeId,
    tap: MixerTap,
    before: usize,
}

impl Placement {
    pub(super) fn startup(strips: &Strips) -> Self {
        Self {
            strip: *strips.strip_keys.last().expect("qualified Master"),
            tap: MixerTap::Post,
            before: 0,
        }
    }

    pub(super) fn subchannel(strips: &Strips, slot: usize) -> Self {
        Self {
            strip: strips.strip_keys[slot],
            tap: MixerTap::Pre,
            before: 0,
        }
    }

    pub(super) fn physical(self, strips: &Bank) -> Option<(usize, usize)> {
        let slot = strips.get(&self.strip)?.slot;
        Some((usize::from(slot) * 2 + self.tap.slot(), self.before))
    }
}

impl LiveMixerRoutingOwners {
    /// Compare stable strip identity, tap and preceding Sends even before
    /// assigning physical slots to a newly proposed graph.
    pub fn matches_warm_placement(&self, candidate: &LiveMixerRoutingCandidate) -> bool {
        (self.confirmed.warm.is_some()
            || self.retired.is_some() && self.retired_ordered_strip().is_none())
            && candidate.matches_binding(&self.binding)
            && candidate
                .dynamic
                .as_ref()
                .is_some_and(|p| self.confirmed.matches_warm(p))
    }
}

fn same_template(project: &BlueData, initial: &LiveMixerProcessor, effect: &Effect) -> bool {
    match (&initial.stateful, &initial.binding) {
        (Some(delay), None) => LiveMixerDelay::qualify(project, effect).as_ref() == Some(delay),
        (None, Some(binding)) => binding.matches_template(effect),
        _ => false,
    }
}

impl Startup {
    pub(super) fn saved_delay(&self) -> bool {
        self.warm.is_some_and(|p| p.tap == MixerTap::Pre)
    }

    // Compare authored sites before resolving tokens. A new Pre Send may
    // precede the saved Post Send in document order, and Master moves in
    // logical order when a Subchannel is appended.
    pub(super) fn delay_paths(&self, mixer: &Mixer, keys: &Keys, bindings: &[Binding]) -> bool {
        let [saved] = self.bindings.as_slice() else {
            return false;
        };
        let Some((source, tap, index, _)) = saved.site.send else {
            return false;
        };
        let sources = mixer.sources.len();
        let master = keys.strips.last().copied();
        if mixer.subs.is_empty() {
            let mut corrected = saved.site.clone();
            let Some(master) = master else {
                return false;
            };
            corrected.destination = master;
            return mixer.channels().all(|(_, ch)| ch.output == "Master")
                && keys.sends.len() == 1
                && matches!(bindings, [b] if !b.automated && b.site == corrected
                    && b.owner == saved.owner && b.parameter_id == saved.parameter_id);
        }
        if mixer.subs.len() > 2
            || mixer.channels().any(|(_, ch)| ch.output != "Master")
            || !(1..=mixer.subs.len()).contains(&keys.sends.len())
            || bindings.len() != keys.sends.len() + mixer.subs.len() - 1
            || bindings.iter().any(|b| b.automated)
        {
            return false;
        }
        let extra = (mixer.subs.len() == 2).then(|| keys.strips[sources + 1]);
        let mut retained = false;
        for binding in bindings {
            let site = &binding.site;
            if binding.kind == DynamicMixerKind::Level && Some(site.key) == extra {
                continue;
            }
            let Some((strip, current_tap, position, _)) = site.send else {
                return false;
            };
            if site.key == saved.site.key {
                if (strip, current_tap, position) != (source, tap, index)
                    || binding.owner != saved.owner
                    || binding.parameter_id != saved.parameter_id
                    || (site.destination != saved.site.destination
                        && Some(site.destination) != master)
                {
                    return false;
                }
                if mixer.subs[0].chains[MixerTap::Pre.slot()].is_empty() && site != &saved.site {
                    return false;
                }
                retained = true;
            } else if !keys.strips[..sources].contains(&strip) || Some(site.destination) != extra {
                return false;
            }
        }
        retained
    }

    /// Return the exact authorized entry so graph construction cannot treat
    /// an unrelated insert as a Send or silently omit it.
    pub(super) fn processor<'a>(
        &self,
        startup: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        project: &'a BlueData,
    ) -> Result<Option<(Placement, &'a Entry)>, CompileError> {
        if self.warm.is_none() {
            return Ok(None);
        }
        let refusal = || error("Replay to change the retained Mixer processor or its writers.");
        let initial = &startup.strips.startup_rack.processors[0];
        if self.saved_delay() {
            let mixer = &project.mixer;
            let vacant = || {
                mixer.subs.len() <= 1
                    && mixer.master.chains.iter().all(Vec::is_empty)
                    && matches!(
                        doc.resolve_mixer_entry(&initial.key),
                        Err(crate::project::EditError::MissingMixerEntryTarget)
                    )
                    && delay::independent_sources(project)
            };
            let Some(sub) = mixer.subs.first() else {
                return vacant().then_some(None).ok_or_else(refusal);
            };
            // Even away from home the original receiving strip must survive.
            let home = MixerChannelSlot::Submix(0);
            if self.warm.map(|p| p.strip) != Some(doc.identities.mixer_channel_key(home))
                || !mixer.master.chains[MixerTap::Pre.slot()].is_empty()
            {
                return Err(refusal());
            }
            let (slot, tap, entry) = match (
                sub.chains[MixerTap::Pre.slot()].as_slice(),
                mixer.master.chains[MixerTap::Post.slot()].as_slice(),
            ) {
                ([entry], []) => (home, MixerTap::Pre, entry),
                ([], []) if vacant() => return Ok(None),
                ([], [entry]) if mixer.subs.len() == 1 => {
                    (MixerChannelSlot::Master, MixerTap::Post, entry)
                }
                _ => return Err(refusal()),
            };
            let Entry::Effect(fx) = entry else {
                return Err(refusal());
            };
            let [key] = doc.identities.mixer_entry_keys(slot, tap) else {
                return Err(refusal());
            };
            let placement = Placement {
                strip: doc.identities.mixer_channel_key(slot),
                tap,
                before: 0,
            };
            if (slot == MixerChannelSlot::Master && !fx.enabled)
                || self.delay_code.as_deref() != Some(fx.code.as_str())
                || doc.mixer_entry_id(*key) != initial.key
                || !delay::independent_sources(project)
                || LiveMixerDelay::qualify_shared(project, fx).as_ref() != initial.stateful.as_ref()
            {
                return Err(refusal());
            }
            return Ok(Some((placement, entry)));
        }
        if initial.binding.is_some()
            && !self
                .gain_channel
                .as_ref()
                .is_some_and(|channel| delay::bound_gain_ports_clear(project, channel))
        {
            return Err(refusal());
        }
        let mut found = None;
        for (slot, channel) in project.mixer.channels() {
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let chain = &channel.chains[tap.slot()];
                // Ordinary Master Post edits keep their rack path. The sole
                // automated gain must prove its original manual template here.
                let home = slot == MixerChannelSlot::Master && tap == MixerTap::Post;
                if home
                    && !(initial.binding.is_some()
                        && matches!(chain.as_slice(), [Entry::Effect(fx)] if fx.parameters.iter().any(|p| p.automation.enabled)))
                {
                    continue;
                }
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                if keys.len() != chain.len() {
                    return Err(refusal());
                }
                for (index, entry) in chain.iter().enumerate() {
                    let Entry::Effect(effect) = entry else {
                        continue;
                    };
                    if found.is_some()
                        || (!home && !project.mixer.master.chains[MixerTap::Post.slot()].is_empty())
                        || doc.mixer_entry_id(keys[index]) != initial.key
                        || !same_template(project, initial, effect)
                        || !delay::independent_sources(project)
                    {
                        return Err(refusal());
                    }
                    found = Some((
                        Placement {
                            strip: doc.identities.mixer_channel_key(slot),
                            tap,
                            // All other entries must be Sends. Disabled Sends
                            // still occupy a position in the native chain.
                            before: index,
                        },
                        entry,
                    ));
                }
            }
        }
        Ok(found)
    }
}

impl LiveMixerRoutingCandidate {
    /// Authored site and preceding Send count for a transfer out of Master
    /// Post. Compare together with strip identities and the desired rack.
    /// Only the host can resolve this position to a physical site.
    pub fn warm_transfer(&self) -> Option<(usize, usize)> {
        if self.gates_only() {
            return None;
        }
        let projection = self.dynamic.as_ref()?;
        let placement = projection.warm?;
        let strips = &projection.keys.strips;
        if placement.tap == MixerTap::Post && strips.last() == Some(&placement.strip) {
            return None;
        }
        let ordinal = strips.iter().position(|key| *key == placement.strip)?;
        Some((ordinal * 2 + placement.tap.slot(), placement.before))
    }
}

impl LiveMixerRoutingStartup {
    /// Initial authored transfer in the same coordinates as
    /// `LiveMixerRoutingCandidate::warm_transfer`. Master Post is implicit.
    pub fn startup_warm_transfer(&self) -> Option<(usize, usize)> {
        let profile = self.dynamic.as_ref()?;
        if !profile.saved_delay() {
            return None;
        }
        let placement = profile.warm?;
        let ordinal = self
            .strips
            .strip_keys
            .iter()
            .position(|key| *key == placement.strip)?;
        Some((ordinal * 2 + placement.tap.slot(), placement.before))
    }
}

// The site remains reserved while empty. Undo restores the authored key,
// but after a confirmed retirement only a new native instance can use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SavedDelay {
    Original,
    Absent,
    Restored,
}

impl Confirmed {
    pub(super) fn matches_warm(&self, projection: &Projection) -> bool {
        self.warm == projection.warm
            && (self.delay == Some(SavedDelay::Absent)) == projection.delay_absent
    }
}

impl LiveMixerRoutingOwners {
    /// Presence in the acknowledged rack, independent of the reserved site.
    pub fn saved_delay_present(&self) -> Option<bool> {
        self.confirmed
            .delay
            .map(|state| state != SavedDelay::Absent)
    }

    /// A restored entry owns fresh storage, never the compiled token.
    pub fn saved_delay_restored(&self) -> bool {
        self.confirmed.delay == Some(SavedDelay::Restored)
    }

    pub(super) fn resolve_saved_delay(
        &self,
        candidate: &LiveMixerRoutingCandidate,
        projection: &Projection,
        graph: &LiveMixerRoutingGraph,
    ) -> Result<Option<SavedDelay>, CompileError> {
        let Some(current) = self.confirmed.delay else {
            return Ok(None);
        };
        let refusal = || error("Apply the saved delay change separately on its original path.");
        // With no physical tap, the whole-strip comparison in check_removal
        // proves the processor change together with the route correction.
        let whole_strip = self.confirmed.warm.is_none() || projection.warm.is_none();
        let changed = !self.confirmed.matches_warm(projection);
        if changed
            && !whole_strip
            && (!self.matches_routed_graph(self.confirmed.graph.clone(), graph)
                || self.confirmed.switches != projection.switches
                || candidate.retain_effect)
        {
            return Err(refusal());
        }
        let next = if projection.delay_absent {
            SavedDelay::Absent
        } else if current == SavedDelay::Absent {
            SavedDelay::Restored
        } else {
            current
        };
        if whole_strip && candidate.retain_effect {
            return Err(refusal());
        }
        if !whole_strip && next != SavedDelay::Original {
            // Removal and installation must happen at home. Once the host
            // confirms the fresh instance, placement may change without a
            // second installation. The host verifies its physical token.
            let moving_restored = current == SavedDelay::Restored && next == SavedDelay::Restored;
            let [send] = projection.bindings.as_slice() else {
                return Err(refusal());
            };
            if (!moving_restored && self.confirmed.warm != projection.warm)
                || graph.strips.len() != self.startup.0.len()
                || self.startup_sites.get(&send.parameter_id) != Some(&send.site)
                || candidate.retain_effect
            {
                return Err(refusal());
            }
        }
        if changed || next != SavedDelay::Original {
            match (next, candidate.effect.processors.as_slice()) {
                (SavedDelay::Absent, []) => {}
                (SavedDelay::Original | SavedDelay::Restored, [p]) if p.enabled => {}
                _ => return Err(refusal()),
            }
        }
        Ok(Some(next))
    }
}
