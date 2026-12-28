//! Authored placement is independent of the host's processor allocation.
//! Disabled new inserts have a position even before they have a token.
use super::*;
use crate::project::csd::live_mixer::{
    LiveMixerDelay, LiveMixerGain, LiveMixerPrivateGainOwner, LiveMixerProcessor,
    MAX_LIVE_MIXER_PROCESSORS, delay, private_gain, stereo_lanes,
};
use crate::project::{EnginePlan, LiveMixerGainAutomation};

#[derive(Clone, Debug, PartialEq)]
struct Insert {
    processor: LiveMixerProcessor,
    private: Option<private_gain::Owner>,
    // The proposal carries the committed value separately from the
    // processor's definition so a knob write does not allocate a new token.
    manual_values: Vec<f64>,
    strip: NodeId,
    tap: MixerTap,
    before: usize,
}

/// Authored order breaks ties between inserts following the same Send.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in super::super) struct Image(Vec<Insert>);

type Site = (String, usize, usize);

impl Image {
    /// The entire ordered subsequence must survive, including bypassed
    /// entries that never held a token. Private UDOs use a separate owner.
    pub(super) fn removes_only(&self, strip: NodeId, reduced: &Self) -> bool {
        self.private_owner().is_none()
            && self.0.len() > reduced.0.len()
            && self
                .0
                .iter()
                .filter(|entry| entry.strip != strip)
                .eq(&reduced.0)
    }

    pub(super) fn excludes_retired(&self, strip: NodeId, next: &Self) -> bool {
        self.0
            .iter()
            .filter(|entry| entry.strip == strip)
            .all(|old| {
                !next
                    .0
                    .iter()
                    .any(|new| new.processor.key == old.processor.key)
            })
    }

    // lanes() proves that the private UDO is the sole effect. Sends may
    // share its chain, so the count preceding it is part of the site.
    fn private_owner(&self) -> Option<&private_gain::Owner> {
        match self.0.as_slice() {
            [only] => only.private.as_ref(),
            _ => None,
        }
    }

    // walk() rules out mixed banks and duplicate authored owners.
    pub(super) fn manual_bank(&self) -> bool {
        self.0
            .first()
            .is_some_and(|entry| !entry.manual_values.is_empty())
    }

    fn manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.0
            .iter()
            .filter(|entry| !entry.manual_values.is_empty())
            .map(|entry| {
                (
                    entry.processor.key.as_str(),
                    entry.processor.manual_bindings(),
                    entry.manual_values.as_slice(),
                )
            })
            .collect()
    }

    fn manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.0
            .iter()
            .flat_map(|entry| {
                entry
                    .processor
                    .manual_bindings()
                    .iter()
                    .zip(&entry.manual_values)
                    .map(|(binding, &value)| (entry.processor.key.as_str(), binding, value))
            })
            .collect()
    }

    fn manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        let [only] = self.0.as_slice() else {
            return None;
        };
        let [value] = only.manual_values.as_slice() else {
            return None;
        };
        Some((only.processor.binding.as_ref()?, *value))
    }

    // Authored keys are unique in both images. All common keys must
    // retain the entire binding, and a retire-and-replace needs a removal
    // receipt first, even when other owners survive unchanged.
    fn preserves_manual_owners(&self, old: &Self) -> bool {
        if self.0.is_empty() || old.0.is_empty() {
            return true;
        }
        let shared = self
            .0
            .iter()
            .filter(|new| {
                old.0
                    .iter()
                    .any(|prior| prior.processor.matches_owner(&new.processor))
            })
            .count();
        shared == self.0.len().min(old.0.len())
    }

    // Keep unrelated edits. A new disabled owner has no token, while
    // a previously installed one still owns its last confirmed scalar.
    fn holding_bypass(&self, old: &Self) -> Option<Self> {
        if !self.manual_bank()
            || self.0.iter().all(|insert| insert.processor.enabled)
            || !self.preserves_manual_owners(old)
        {
            return None;
        }
        let mut effective = self.clone();
        effective.0.retain_mut(|new| {
            if new.processor.enabled {
                return true;
            }
            let Some(prior) = old.0.iter().find(|p| p.processor.key == new.processor.key) else {
                return false;
            };
            new.manual_values.clone_from(&prior.manual_values);
            true
        });
        (effective != *self).then_some(effective)
    }

    // Gate-only openings may disregard pending bypass values, but never
    // an unrelated scalar, reorder, removal or enabled-state change.
    pub(super) fn can_hold_bypass(&self, old: &Self) -> bool {
        self.holding_bypass(old).as_ref() == Some(old)
    }

    fn same_private_site(&self, next: &Self) -> bool {
        matches!((self.0.as_slice(), next.0.as_slice()), ([old], [new])
            if old.private.is_some() && old.private == new.private
                && old.strip == new.strip && old.tap == new.tap && old.before == new.before)
    }

    pub(in super::super) fn rack(&self) -> LiveMixerCandidate {
        LiveMixerCandidate::from(
            self.0
                .iter()
                .map(|insert| insert.processor.clone())
                .collect::<Vec<_>>(),
        )
    }

    pub(in super::super) fn authored_sites(&self, keys: &[NodeId]) -> Vec<Site> {
        self.0
            .iter()
            .map(|insert| {
                let ordinal = keys
                    .iter()
                    .position(|key| *key == insert.strip)
                    .expect("qualified Mixer insert strip");
                insert.site(ordinal)
            })
            .collect()
    }

    pub(super) fn resolve(
        &self,
        strips: &Bank,
        owners: &LiveMixerRoutingOwners,
    ) -> Result<Arc<[Site]>, CompileError> {
        let previous = owners
            .confirmed
            .cold
            .as_ref()
            .ok_or_else(|| error("Missing cold Mixer startup."))?;
        // Never infer identity from identical lowered lanes. A different
        // owner needs a confirmed removal before it can be installed.
        if !previous.0.is_empty()
            && !self.0.is_empty()
            && previous.private_owner() != self.private_owner()
        {
            return Err(error(
                "The private gain owner changed. Replay to hear this effect.",
            ));
        }
        if (previous.manual_bank() || self.manual_bank()) && !self.preserves_manual_owners(previous)
        {
            return Err(error(
                "Remove the installed gain before changing its control owner.",
            ));
        }
        // The ordinary Master rack permits replacing only stateless lane
        // programs in place. The host installs a fresh token for each edit.
        let master = owners.confirmed.graph.strips.last().map(|s| s.slot);
        let replace_lanes = previous.same_private_site(self)
            || previous.0.len() == self.0.len()
                && previous.0.iter().zip(&self.0).all(|(old, new)| {
                    old.processor.key == new.processor.key
                        && old.processor.stateful.is_none()
                        && new.processor.stateful.is_none()
                        && old.strip == new.strip
                        && old.tap == MixerTap::Post
                        && new.tap == MixerTap::Post
                        && strips.get(&new.strip).map(|o| o.slot) == master
                });
        let mut sites = Vec::with_capacity(self.0.len());
        for insert in &self.0 {
            if !replace_lanes
                && previous.0.iter().any(|old| {
                    old.processor.key == insert.processor.key
                        && !old.processor.matches_owner(&insert.processor)
                })
            {
                return Err(error(
                    "Replay to change an installed Mixer processor definition.",
                ));
            }
            let owner = strips
                .get(&insert.strip)
                .ok_or_else(|| error("Missing Mixer insert strip."))?;
            sites.push(insert.site(usize::from(owner.slot)));
        }
        Ok(sites.into())
    }
}

impl Insert {
    fn site(&self, slot: usize) -> Site {
        (
            self.processor.key.clone(),
            slot * 2 + self.tap.slot(),
            self.before,
        )
    }
}

/// Only the exact entries returned by this walk may be omitted from the
/// Send graph. Keep the ordinary Master and warm profiles independent.
pub(super) fn project<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    strips: &Strips,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    walk(
        doc,
        project,
        strips.delay_layout,
        strips.private_gain_ports_clear,
        strips.shared_sources.is_none() && strips.startup_rack.processors.is_empty(),
        if strips.shared_sources.is_some() {
            DirectTaps::Unavailable
        } else {
            DirectTaps::Score
        },
    )
}

// At startup a private UDO must remain on its dedicated path. Only the
// ordinary independent processors can share the indexed bank.
pub(in super::super) fn startup<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    layout: Option<(u32, u32)>,
    shared: bool,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    walk(
        doc,
        project,
        layout,
        false,
        false,
        if shared {
            DirectTaps::SharedStartup
        } else {
            DirectTaps::Score
        },
    )
}

#[derive(Clone, Copy)]
enum DirectTaps {
    Unavailable,
    SharedStartup,
    Score,
}

fn walk<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    layout: Option<(u32, u32)>,
    private_ports_clear: bool,
    allow_manual: bool,
    direct_taps: DirectTaps,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    let refusal = || {
        error(
            "Cold Mixer inserts require independent stereo lanes, manual Source Pre or Master Post gains, an isolated UDO or a private delay.",
        )
    };
    let mut image = Image::default();
    let mut parameters = None;
    let mut entries = Vec::new();
    for (slot, channel) in project.mixer.channels() {
        for tap in [MixerTap::Pre, MixerTap::Post] {
            let chain = &channel.chains[tap.slot()];
            let keys = doc.identities.mixer_entry_keys(slot, tap);
            if keys.len() != chain.len() {
                return Err(refusal());
            }
            for (index, (&key, entry)) in keys.iter().zip(chain).enumerate() {
                let Entry::Effect(fx) = entry else {
                    continue;
                };
                if image.0.len() == MAX_LIVE_MIXER_PROCESSORS {
                    return Err(error(format!(
                        "Cold routing supports up to {MAX_LIVE_MIXER_PROCESSORS} inserts across the Mixer."
                    )));
                }
                let entry_id = key;
                let key = doc.mixer_entry_id(key);
                if image.0.iter().any(|insert| insert.processor.key == key) {
                    return Err(refusal());
                }
                let stateful = LiveMixerDelay::qualify(project, fx).or_else(|| match direct_taps {
                    DirectTaps::Unavailable => None,
                    DirectTaps::SharedStartup => LiveMixerDelay::qualify_shared(project, fx),
                    DirectTaps::Score => LiveMixerDelay::independent(project, fx, true),
                });
                let mut private = None;
                let mut manual_values = Vec::new();
                let mut binding = None;
                let lanes = if fx.opcodes.len() != 0 {
                    let lanes = private_gain::lanes(project, fx).ok_or_else(refusal)?;
                    private = Some(private_gain::entry_owner(doc, entry_id, fx)?);
                    lanes
                } else if stateful.is_some() {
                    LiveMixerGain::lanes()
                } else {
                    let (lanes, gain) = if allow_manual && fx.parameters.len() == 2 {
                        (
                            LiveMixerGain::lanes(),
                            Some(LiveMixerGain::cold_pair(fx).ok_or_else(refusal)?),
                        )
                    } else {
                        stereo_lanes(fx).ok_or_else(refusal)?
                    };
                    if let Some(gain) = gain {
                        if !allow_manual
                            || !matches!(
                                (slot, tap),
                                (MixerChannelSlot::Source(_), MixerTap::Pre)
                                    | (MixerChannelSlot::Master, MixerTap::Post)
                            )
                        {
                            return Err(refusal());
                        }
                        // The widget proves a local binding. The project inventory
                        // additionally rejects ambiguous IDs across owners.
                        let inventory =
                            parameters.get_or_insert_with(|| doc.automation_parameters());
                        for control in gain.controls() {
                            if !inventory.iter().any(|p| {
                                p.owner == key
                                    && p.id == control.parameter_id()
                                    && p.eligible
                                    && !p.enabled
                            }) {
                                return Err(refusal());
                            }
                            manual_values.push(control.cold_value(fx).ok_or_else(refusal)?);
                        }
                        binding = Some(gain);
                    }
                    lanes
                };
                if !image.0.is_empty() && image.manual_bank() == manual_values.is_empty() {
                    return Err(refusal());
                }
                entries.push(entry);
                image.0.push(Insert {
                    private,
                    manual_values,
                    processor: LiveMixerProcessor {
                        key,
                        enabled: fx.enabled,
                        lanes,
                        binding,
                        stateful,
                    },
                    strip: doc.identities.mixer_channel_key(slot),
                    tap,
                    // Count only Sends, including those currently disabled.
                    before: chain[..index]
                        .iter()
                        .filter(|entry| matches!(entry, Entry::Send(_)))
                        .count(),
                });
            }
        }
    }
    // Gate-only projections skip Send qualification. The walk has already
    // qualified every effect, but a Master Post Send is never a valid site.
    if image.manual_bank()
        && project.mixer.master.chains[MixerTap::Post.slot()]
            .iter()
            .any(|entry| matches!(entry, Entry::Send(_)))
    {
        return Err(refusal());
    }
    // Both numeric profiles use the same native ports. Check current
    // sources and the original pass even if its code has since changed.
    if (image.private_owner().is_some() || image.manual_bank())
        && (layout.is_none() || !private_ports_clear || !delay::private_gain_ports_clear(project))
    {
        return Err(refusal());
    }
    // The private UDO has already proved independence with its own opcode.
    if image.private_owner().is_none()
        && !entries.is_empty()
        && (!delay::independent_sources(project) || !image.rack().matches_delay_layout(layout))
    {
        return Err(refusal());
    }
    Ok((image, entries))
}

impl LiveMixerRoutingStartup {
    /// Describe a single new automated gain on the unchanged ordinary Score
    /// graph. This is a projection only. walk() still refuses to build a
    /// publishable cold image or a manual binding for this authored entry.
    pub fn project_inserted_gain_automation(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Option<LiveMixerGainAutomation> {
        let profile = self.dynamic.as_ref()?;
        let project = doc.compilable().ok()?;
        let mixer = &project.mixer;
        if self.shared
            || !self.matches_pass(plan, true)
            || self.strips.document != doc.document
            || self.strips.document != plan.document
            || plan.revision != profile.revision
            || doc.revision <= profile.revision
            || self.assignment_layout_changed(doc)
            || !profile.cold.as_ref()?.0.is_empty()
            || !self.strips.startup_rack.processors.is_empty()
            || self.strips.delay_layout.is_none()
            || !self.strips.private_gain_ports_clear
            || !delay::private_gain_ports_clear(project)
            || !delay::independent_sources(project)
            || mixer.panning != profile.panning
            || doc.dynamic_route_keys() != profile.route_keys
        {
            return None;
        }

        profile
            .check_inputs(&self.strips, mixer, &Keys::new(doc, mixer))
            .ok()?;

        // Master Post normally admits unrelated manual processors. Count
        // all effects here before passing the lone entry to the graph proof.
        let mut found = None;
        for (ordinal, (slot, channel)) in mixer.channels().enumerate() {
            for tap in MixerTap::ALL {
                for (before, entry) in channel.chains[tap.slot()].iter().enumerate() {
                    let Entry::Effect(effect) = entry else {
                        continue;
                    };
                    if found.is_some()
                        || !matches!(
                            (slot, tap),
                            (MixerChannelSlot::Source(_), MixerTap::Pre)
                                | (MixerChannelSlot::Master, MixerTap::Post)
                        )
                    {
                        return None;
                    }
                    let key = *doc.identities.mixer_entry_keys(slot, tap).get(before)?;
                    found = Some((ordinal, tap, before, key, entry, effect));
                }
            }
        }
        let (ordinal, tap, before, key, entry, effect) = found?;
        if !effect.enabled
            || project_graph(mixer, true, true, &[entry], &[], None).ok()? != profile.graph
        {
            return None;
        }
        let owner = doc.mixer_entry_id(key);
        let binding = LiveMixerGain::template(effect)?;
        let parameter = doc
            .automation_parameters()
            .into_iter()
            .find(|p| p.owner == owner && p.id == binding.parameter_id())?;
        Some(LiveMixerGainAutomation {
            owner,
            site: ordinal * 2 + tap.slot(),
            before,
            binding,
            automation: plan.inserted_gain_curve(project, &parameter)?,
        })
    }
}

impl LiveMixerRoutingOwners {
    /// Confirmed manual processors in authored order, including bypassed owners.
    pub fn cold_manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.confirmed
            .cold
            .as_ref()
            .map_or_else(Vec::new, Image::manual_processors)
    }

    /// Confirmed manual knobs in processor then lane order, including bypassed owners.
    pub fn cold_manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.confirmed
            .cold
            .as_ref()
            .map_or_else(Vec::new, Image::manual_gains)
    }

    /// The last resolved manual binding and its value. A gate-only update
    /// preserves these even when newer authored values are still pending.
    pub fn cold_manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        self.confirmed.cold.as_ref()?.manual_gain()
    }

    /// Both receipts identify one isolated gain UDO at the same physical
    /// and authored position. Numeric factors may change without a move.
    pub fn same_private_gain_site(&self, next: &Self) -> bool {
        Arc::ptr_eq(&self.binding.0, &next.binding.0)
            && self.cold_sites == next.cold_sites
            && self
                .confirmed
                .cold
                .as_ref()
                .zip(next.confirmed.cold.as_ref())
                .is_some_and(|(a, b)| a.same_private_site(b))
    }

    /// Startup and new inserts share the ordered placement bank.
    pub fn supports_cold_placements(&self) -> bool {
        self.confirmed.cold.is_some()
    }

    /// Compare authored owners, bypass states and placement on the same pass,
    /// including disabled inserts which have not claimed any native token.
    pub fn matches_cold_inserts(&self, candidate: &LiveMixerRoutingCandidate) -> bool {
        self.supports_cold_placements()
            && candidate.matches_binding(&self.binding)
            && candidate
                .dynamic
                .as_ref()
                .is_some_and(|p| p.cold == self.confirmed.cold)
    }

    /// Authored key, physical site and number of preceding Sends (including
    /// disabled Sends). Match by key because new disabled inserts lack tokens.
    pub fn cold_placements(&self) -> &[(String, usize, usize)] {
        &self.cold_sites
    }
}

impl LiveMixerRoutingCandidate {
    /// A bypassed manual gain has no active destination for a scalar write.
    /// Defer only that owner’s pending write or disabled insertion.
    /// Publish independent edits. Never borrow a scalar across passes or replacement owners.
    pub fn hold_bypassed_gain(&mut self, owners: &LiveMixerRoutingOwners) -> bool {
        if self.gates_only() || !self.matches_binding(&owners.binding) {
            return false;
        }
        let Some(projection) = self
            .dynamic
            .as_mut()
            .filter(|p| !p.resolved && p.held_bypass.is_none())
        else {
            return false;
        };
        let Some((next, old)) = projection.cold.as_mut().zip(owners.confirmed.cold.as_ref()) else {
            return false;
        };
        let Some(effective) = next.holding_bypass(old) else {
            return false;
        };
        projection.held_bypass = Some(old.clone());
        *next = effective;
        self.effect = next.rack();
        true
    }

    /// Proposed manual processors in authored order. A gate-only proposal
    /// carries no control updates, even when confirmed owners still exist.
    pub fn cold_manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.dynamic
            .as_ref()
            .filter(|_| !self.gates_only())
            .and_then(|projection| projection.cold.as_ref())
            .map_or_else(Vec::new, Image::manual_processors)
    }

    /// Proposed manual knobs in processor then lane order. A gate-only proposal
    /// carries no control updates, even when confirmed owners still exist.
    pub fn cold_manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.dynamic
            .as_ref()
            .filter(|_| !self.gates_only())
            .and_then(|projection| projection.cold.as_ref())
            .map_or_else(Vec::new, Image::manual_gains)
    }

    /// Owner-local numeric port for the sole manual processor. A gate
    /// proposal cannot install a processor or change a committed value.
    pub fn cold_manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        let projection = self.dynamic.as_ref().filter(|_| !self.gates_only())?;
        projection.cold.as_ref()?.manual_gain()
    }

    /// Compare alongside cold placements and lanes when coalescing proposals.
    pub fn cold_private_gain_owner(&self) -> Option<LiveMixerPrivateGainOwner> {
        let projection = self.dynamic.as_ref().filter(|_| !self.gates_only())?;
        projection
            .cold
            .as_ref()?
            .private_owner()
            .cloned()
            .map(LiveMixerPrivateGainOwner)
    }

    /// Compare authored positions before allocation. The site uses the strip
    /// ordinal, not a physical slot. Gate-only candidates offer no inserts.
    pub fn cold_placements(&self) -> Vec<(String, usize, usize)> {
        let Some(projection) = self.dynamic.as_ref().filter(|_| !self.gates_only()) else {
            return Vec::new();
        };
        let Some(image) = &projection.cold else {
            return Vec::new();
        };
        image.authored_sites(&projection.keys.strips)
    }
}
