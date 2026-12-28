//! The host allocates tokens, the model supplies physical sites. Keep
//! graph.chains Send-only so gate-only updates cannot resurrect inserts.
use super::*;

pub(super) type Placement = (String, usize, usize);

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

pub(super) fn validate_movement(
    graph: &LiveMixerRoutingGraph,
    current: &[Placement],
    next: &[Placement],
    replacement: Replacement,
    rack: Option<&LiveMixerCandidate>,
    chain: &EffectChain,
    effect: &EffectProposal,
) -> Result<bool, DeliveryError> {
    if let Some(rack) = rack {
        // Only an authenticated private gain can replace its numeric
        // factors outside Master Post. A simultaneous move cannot qualify.
        let master_post = current == next
            && graph.strips.last().is_some_and(|master| {
                master.role == 2
                    && next.iter().all(|(_, site, before)| {
                        *site == usize::from(master.slot) * 2 + 1 && *before == 0
                    })
            });
        let replace_lanes = (master_post
            || current == next && replacement == Replacement::PrivateGain)
            && chain
                .owners
                .iter()
                .all(|o| o.processor.stateful.is_none() && o.processor.binding.is_none())
            && rack.processors.iter().all(|p| p.stateful.is_none());
        // The host must actually prepare a fresh processor at the unchanged
        // physical Master Post site, never rebind a sounding token.
        let replace_filter = replacement == Replacement::FilterCutoff
            && master_post
            && matches!((chain.owners.as_slice(), effect.tokens.as_slice(), effect.definitions.as_slice()),
                ([old], [token], [new]) if *token == new.slot && *token != old.slot);
        if !valid_order(next, rack)
            || !replace_filter
                && !replace_lanes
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

    Ok(sounding_order_changed(current, next, effect))
}

// Both the generic and numeric banks place installed tokens among Sends.
// Skipping a disabled insertion without a token must not mask a real move.
pub(super) fn sounding_order_changed(
    current: &[Placement],
    next: &[Placement],
    effect: &EffectProposal,
) -> bool {
    let sounding = |p: &&Placement| effect.next.iter().any(|o| o.processor.key == p.0);
    !current
        .iter()
        .filter(sounding)
        .eq(next.iter().filter(sounding))
}
