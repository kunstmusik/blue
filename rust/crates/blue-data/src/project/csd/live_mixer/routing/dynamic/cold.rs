//! Authored placement is independent of the host's processor allocation.
//! Disabled new inserts have a position even before they have a token.
use super::*;
use crate::project::csd::live_mixer::{
    LiveMixerDelay, LiveMixerGain, LiveMixerProcessor, MAX_LIVE_MIXER_PROCESSORS, delay,
    stereo_lanes,
};

#[derive(Clone, Debug, PartialEq)]
struct Insert {
    processor: LiveMixerProcessor,
    strip: NodeId,
    tap: MixerTap,
    before: usize,
}

/// Authored order breaks ties between inserts following the same Send.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Image(Vec<Insert>);

type Site = (String, usize, usize);

impl Image {
    pub(super) fn rack(&self) -> LiveMixerCandidate {
        LiveMixerCandidate::from(
            self.0
                .iter()
                .map(|insert| insert.processor.clone())
                .collect::<Vec<_>>(),
        )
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
        // The ordinary Master rack permits replacing only stateless lane
        // programs in place. The host installs a fresh token for each edit.
        let master = owners.confirmed.graph.strips.last().map(|s| s.slot);
        let replace_lanes = previous.0.len() == self.0.len()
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
    let refusal =
        || error("Cold Mixer inserts require independent unbound stereo lanes or a private delay.");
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
                let key = doc.mixer_entry_id(key);
                if image.0.iter().any(|insert| insert.processor.key == key) {
                    return Err(refusal());
                }
                let stateful = LiveMixerDelay::qualify(project, fx);
                let lanes = if stateful.is_some() {
                    LiveMixerGain::lanes()
                } else {
                    let Some((lanes, None)) = stereo_lanes(fx) else {
                        return Err(refusal());
                    };
                    lanes
                };
                entries.push(entry);
                image.0.push(Insert {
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
    if !entries.is_empty()
        && (!delay::independent_sources(project)
            || !image.rack().matches_delay_layout(strips.delay_layout))
    {
        return Err(refusal());
    }
    Ok((image, entries))
}

impl LiveMixerRoutingOwners {
    /// True only for the opt-in, initially empty processor bank.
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
    /// Compare authored positions before allocation. The site uses the strip
    /// ordinal, not a physical slot. Gate-only candidates offer no inserts.
    pub fn cold_placements(&self) -> Vec<(String, usize, usize)> {
        let Some(projection) = self.dynamic.as_ref().filter(|_| !self.gates_only()) else {
            return Vec::new();
        };
        let Some(image) = &projection.cold else {
            return Vec::new();
        };
        image
            .0
            .iter()
            .map(|insert| {
                let ordinal = projection
                    .keys
                    .strips
                    .iter()
                    .position(|key| *key == insert.strip)
                    .expect("qualified Mixer insert strip");
                insert.site(ordinal)
            })
            .collect()
    }
}
