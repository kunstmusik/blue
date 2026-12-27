//! The host allocates tokens, the model supplies physical sites. Keep
//! graph.chains Send-only so gate-only updates cannot resurrect inserts.
use super::*;

type Placement = (String, usize, usize);

pub(super) fn placements(owners: Option<&LiveMixerRoutingOwners>) -> Option<&[Placement]> {
    owners
        .filter(|o| o.supports_cold_placements())
        .map(LiveMixerRoutingOwners::cold_placements)
}

pub(super) fn materialize(
    graph: &LiveMixerRoutingGraph,
    current: &[Placement],
    next: &[Placement],
    private_gain: bool,
    rack: Option<&LiveMixerCandidate>,
    chain: &EffectChain,
    effect: &EffectProposal,
) -> Result<(Vec<Vec<u16>>, bool), DeliveryError> {
    if let Some(rack) = rack {
        // Only an authenticated private gain can replace its numeric
        // factors outside Master Post. A simultaneous move cannot qualify.
        let replace_lanes = current == next
            && (private_gain
                || graph.strips.last().is_some_and(|master| {
                    master.role == 2
                        && next.iter().all(|(_, site, before)| {
                            *site == usize::from(master.slot) * 2 + 1 && *before == 0
                        })
                }))
            && chain
                .owners
                .iter()
                .all(|o| o.processor.stateful.is_none() && o.processor.binding.is_none())
            && rack.processors.iter().all(|p| p.stateful.is_none());
        if rack.processors.len() != next.len()
            || rack.processors.iter().any(|p| {
                p.binding.is_some()
                    || !next.iter().any(|(key, ..)| *key == p.key)
                    || !replace_lanes
                        && chain
                            .owners
                            .iter()
                            .any(|o| o.processor.key == p.key && !o.matches(p))
            })
        {
            return Err(DeliveryError::Unsupported);
        }
    } else if current != next {
        return Err(DeliveryError::Unsupported);
    }

    let mut rows = graph.chains.clone();
    let mut installed = 0;
    // Work backwards. Offsets count only preceding Sends. Inserts tied
    // at one offset keep their authored order, including retained bypasses.
    for (index, (key, site, before)) in next.iter().enumerate().rev() {
        let sends = graph.chains.get(*site).ok_or(DeliveryError::Unsupported)?;
        if *before > sends.len()
            || !graph
                .strips
                .iter()
                .any(|s| usize::from(s.slot) == *site / 2)
            || next[..index]
                .iter()
                .any(|(k, s, b)| k == key || (s == site && b > before))
        {
            return Err(DeliveryError::Unsupported);
        }
        // An initially disabled insert has no native definition until
        // first enabled. A previously audible bypass keeps its own token.
        if let Some(owner) = effect.next.iter().find(|o| o.processor.key == *key) {
            rows[*site].insert(*before, owner.token());
            installed += 1;
        }
    }
    if installed != effect.next.len() {
        return Err(DeliveryError::Unsupported);
    }
    let sounding = |p: &&Placement| effect.next.iter().any(|o| o.processor.key == p.0);
    let moved = !current
        .iter()
        .filter(sounding)
        .eq(next.iter().filter(sounding));
    Ok((rows, moved))
}
