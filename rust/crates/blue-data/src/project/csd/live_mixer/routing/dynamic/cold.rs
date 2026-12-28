//! Authored placement is independent of the host's processor allocation.
//! Disabled new inserts have a position even before they have a token.
use super::*;
use crate::project::csd::live_mixer::{
    LiveMixerDelay, LiveMixerGain, LiveMixerPrivateGainOwner, LiveMixerProcessor,
    MAX_LIVE_MIXER_PROCESSORS, delay, private_gain, stereo_lanes,
};

#[derive(Clone, Debug, PartialEq)]
struct Insert {
    processor: LiveMixerProcessor,
    private: Option<private_gain::Owner>,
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
    direct_taps: DirectTaps,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    let refusal = || {
        error(
            "Cold Mixer inserts require independent unbound stereo lanes, a private gain or a private delay.",
        )
    };
    let mut image = Image::default();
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
                let lanes = if fx.opcodes.len() != 0 {
                    let lanes = private_gain::lanes(project, fx).ok_or_else(refusal)?;
                    private = Some(private_gain::entry_owner(doc, entry_id, fx)?);
                    lanes
                } else if stateful.is_some() {
                    LiveMixerGain::lanes()
                } else {
                    let Some((lanes, None)) = stereo_lanes(fx) else {
                        return Err(refusal());
                    };
                    lanes
                };
                entries.push(entry);
                image.0.push(Insert {
                    private,
                    processor: LiveMixerProcessor {
                        key,
                        enabled: fx.enabled,
                        lanes,
                        binding: None,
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
    // Private lanes already verified all current writers against their
    // opcode. Also require independent sources at the original startup.
    if image.private_owner().is_some() {
        if layout.is_none() || !private_ports_clear || !delay::private_gain_ports_clear(project) {
            return Err(refusal());
        }
    } else if !entries.is_empty()
        && (!delay::independent_sources(project) || !image.rack().matches_delay_layout(layout))
    {
        return Err(refusal());
    }
    Ok((image, entries))
}

impl LiveMixerRoutingOwners {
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
