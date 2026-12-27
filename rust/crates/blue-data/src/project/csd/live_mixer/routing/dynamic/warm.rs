//! The delay's identity and processor definition belong to the startup rack.
//! Its placement belongs to a route receipt, never to a speculative edit.
use super::*;
use crate::project::csd::live_mixer::{LiveMixerDelay, delay};

pub(in super::super) fn eligible(mixer: &Mixer, initial: &LiveMixerCandidate) -> bool {
    // Called after startup graph and Master Post qualification.
    mixer.subs.is_empty()
        && mixer
            .sources
            .iter()
            .all(|c| c.chains.iter().all(Vec::is_empty))
        && matches!(initial.processors.as_slice(), [p] if p.enabled && p.stateful.is_some() && p.binding.is_none())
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

    pub(super) fn physical(self, strips: &Bank) -> (usize, usize) {
        let slot = strips[&self.strip].slot;
        (usize::from(slot) * 2 + self.tap.slot(), self.before)
    }
}

impl Startup {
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
        let refusal = || {
            error("Replay to change the retained Mixer delay, its writers or its enabled state.")
        };
        let initial = &startup.strips.startup_rack.processors[0];
        let mut found = None;
        for (slot, channel) in project.mixer.channels() {
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let chain = &channel.chains[tap.slot()];
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                if keys.len() != chain.len() {
                    return Err(refusal());
                }
                for (index, entry) in chain.iter().enumerate() {
                    let Entry::Effect(effect) = entry else {
                        continue;
                    };
                    if found.is_some()
                        || doc.mixer_entry_id(keys[index]) != initial.key
                        || !effect.enabled
                        || LiveMixerDelay::qualify(project, effect) != initial.stateful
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
        found.map(Some).ok_or_else(refusal)
    }
}
