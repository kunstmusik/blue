//! The host allocates tokens, the model supplies physical sites. Keep
//! graph.chains Send-only so gate-only updates cannot resurrect inserts.
use super::*;

type Placement = (String, usize, usize);

pub(super) fn placements(owners: Option<&LiveMixerRoutingOwners>) -> Option<&[Placement]> {
    owners
        .filter(|o| o.supports_cold_placements())
        .map(LiveMixerRoutingOwners::cold_placements)
}

pub(super) fn valid_order(positions: &[Placement], rack: &LiveMixerCandidate) -> bool {
    positions.len() == rack.processors.len()
        && positions
            .iter()
            .zip(&rack.processors)
            .all(|((key, ..), processor)| {
                !key.is_empty()
                    && key == &processor.key
                    && processor.binding.is_none()
                    && processor.lanes.iter().all(|lane| lane.gain.is_finite())
            })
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
        if !valid_order(next, rack)
            || !replace_lanes
                && rack.processors.iter().any(|p| {
                    chain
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

    let rows = rows(graph, next, &effect.next)?;
    let sounding = |p: &&Placement| effect.next.iter().any(|o| o.processor.key == p.0);
    let moved = !current
        .iter()
        .filter(sounding)
        .eq(next.iter().filter(sounding));
    Ok((rows, moved))
}

pub(super) fn rows(
    graph: &LiveMixerRoutingGraph,
    next: &[Placement],
    owners: &[super::super::Owner],
) -> Result<Vec<Vec<u16>>, DeliveryError> {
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
        if let Some(owner) = owners.iter().find(|o| o.processor.key == *key) {
            rows[*site].insert(*before, owner.token());
            installed += 1;
        }
    }
    if installed != owners.len() {
        return Err(DeliveryError::Unsupported);
    }
    Ok(rows)
}
