//! A cold private gain has exactly one owner-scoped numeric port. Keep its
//! token through scalar changes so the two processors never fade in series.
use super::wire::NumericWrite;
use super::*;
use crate::engine::unix::mixer::{ColdDefinition, Owner};
use blue_data::project::{LiveMixerGain, LiveMixerInput, LiveMixerProcessor};

const OPCODE: &str = "blueRustMixerGain";
// Retime from the current sample, including a second edit during the ramp.
// Cold preparation initializes the port before the instrument is constructed.
const SOURCE: &str = ";@blue-live-mixer-instr-v1
;@blue-live-mixer-body
iLast = max(1, round(sr * 0.010) - 1)
kFrom init i(gkPrivateTarget)
kTarget init i(gkPrivateTarget)
kAge init iLast
if kTarget != gkPrivateTarget then
  kFrom = kFrom + (kTarget - kFrom) * (kAge / iLast)
  kTarget = gkPrivateTarget
  kAge = 0
endif
aPhase phasor sr / ksmps
aIndex = int(aPhase * ksmps + 0.5) % ksmps
aProgress limit (kAge + aIndex) / iLast, 0, 1
aGain = kFrom + (kTarget - kFrom) * aProgress
gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * aGain
gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * aGain
kAge = min(iLast, kAge + ksmps)
";

pub(super) fn propose(
    chain: &EffectChain,
    rack: &LiveMixerCandidate,
    same_site: bool,
) -> Result<EffectProposal, DeliveryError> {
    let [processor] = rack.processors.as_slice() else {
        return Err(DeliveryError::Unsupported);
    };
    let [left, right] = processor.lanes;
    if left.input != LiveMixerInput::Left
        || right.input != LiveMixerInput::Right
        || left.gain != right.gain
        || !(0.0..=1.0).contains(&left.gain)
        || processor.binding.is_some()
        || processor.stateful.is_some()
    {
        return Err(DeliveryError::Unsupported);
    }
    if let [old] = chain.owners.as_slice()
        && old.processor.lanes != processor.lanes
        && processor.enabled
    {
        if !same_site
            || old.processor.key != processor.key
            || old.processor.binding.is_some()
            || old.processor.stateful.is_some()
        {
            return Err(DeliveryError::Unsupported);
        }
        let owner = Owner {
            processor: processor.clone(),
            slot: old.slot,
            numeric_ports: old.numeric_ports,
        };
        return Ok(EffectProposal {
            tokens: vec![owner.token()],
            next: vec![owner],
            definitions: vec![],
            numeric: vec![NumericWrite::gain(old.slot, left.gain)],
        });
    }
    let mut result = chain.propose(rack.clone())?;
    if let [definition] = result.definitions.as_mut_slice()
        && let [owner] = result.next.as_mut_slice()
    {
        owner.numeric_ports = 1;
        *definition = gain_definition(definition.slot, left.gain);
    }
    Ok(result)
}

fn gain_definition(slot: u16, value: f64) -> ColdDefinition {
    ColdDefinition {
        slot,
        opcode: OPCODE.into(),
        source: SOURCE.replace("gkPrivateTarget", &wire::numeric_port(slot, 0)),
        initial_gain: Some(value),
    }
}

type Gain<'a> = (&'a str, &'a LiveMixerGain, f64);

// Unlike a compiled gain, a cold manual gain has no startup writer. Its
// only port belongs to a logical token and lasts until confirmed removal.
pub(super) fn manual(
    chain: &EffectChain,
    rack: &LiveMixerCandidate,
    post_site: usize,
    current: &LiveMixerRoutingOwners,
    next: &LiveMixerRoutingOwners,
) -> Result<EffectProposal, DeliveryError> {
    use DeliveryError::Unsupported;
    let old = current.cold_manual_gains();
    let gains = next.cold_manual_gains();
    validate(
        chain.owners.iter().map(|o| &o.processor),
        &old,
        current,
        post_site,
    )?;
    validate(rack.processors.iter(), &gains, next, post_site)?;
    let removing = old
        .iter()
        .any(|(key, ..)| !gains.iter().any(|g| g.0 == *key));
    let mut proposal = EffectProposal::default();
    for (processor, (key, _, value)) in rack.processors.iter().zip(gains) {
        // Position determines execution order only. A surviving key must
        // keep the entire binding and the same physical control destination.
        let (slot, numeric_ports) = if let Some(index) = old.iter().position(|g| g.0 == key) {
            let owner = &chain.owners[index];
            let changed = old[index].2 != value;
            if owner.numeric_ports != 1
                || !owner.matches(processor)
                || (changed && !processor.enabled)
            {
                return Err(Unsupported);
            }
            // A bypass can fence an earlier queued restoration. Re-arm the
            // authored value on resume even if the scalar is unchanged.
            if changed || (processor.enabled && !owner.processor.enabled) {
                proposal.numeric.push(NumericWrite::gain(owner.slot, value));
            }
            (owner.slot, owner.numeric_ports)
        } else {
            if removing || !processor.enabled {
                return Err(Unsupported);
            }
            let slot = chain.fresh_slot(proposal.definitions.len())?;
            proposal.definitions.push(gain_definition(slot, value));
            (slot, 1)
        };
        let owner = Owner {
            processor: processor.clone(),
            slot,
            numeric_ports,
        };
        proposal.tokens.push(owner.token());
        proposal.next.push(owner);
    }
    Ok(proposal)
}

fn validate<'a>(
    processors: impl ExactSizeIterator<Item = &'a LiveMixerProcessor>,
    gains: &[Gain<'_>],
    owners: &LiveMixerRoutingOwners,
    post_site: usize,
) -> Result<(), DeliveryError> {
    let sites = cold::placements(Some(owners)).ok_or(DeliveryError::Unsupported)?;
    if gains.len() != sites.len() || processors.len() != gains.len() {
        return Err(DeliveryError::Unsupported);
    }
    for (index, (processor, &(key, binding, value))) in processors.zip(gains).enumerate() {
        let [left, right] = processor.lanes;
        let (placed, site, before) = &sites[index];
        if key.is_empty()
            || placed != key
            || *site != post_site
            || *before != 0
            || key != processor.key
            || binding.parameter_id().is_empty()
            || gains[..index]
                .iter()
                .any(|g| g.0 == key || g.1.parameter_id() == binding.parameter_id())
            || processor.binding.as_ref() != Some(binding)
            || !(0.0..=1.0).contains(&value)
            || processor.stateful.is_some()
            || left.input != LiveMixerInput::Left
            || right.input != LiveMixerInput::Right
            || left.gain != 1.0
            || right.gain != 1.0
        {
            return Err(DeliveryError::Unsupported);
        }
    }
    Ok(())
}

fn matches(handle: &ManualGainControl, owner: &Owner) -> bool {
    owner.numeric_ports == 1
        && owner.processor.enabled
        && owner.slot == handle.0.slot
        && owner.processor.key == handle.owner()
        && owner.processor.binding.as_ref() == Some(handle.binding())
}

/// Pending only confirms enqueue. A gate can open before a queued restore
/// reaches the callback, so stage the baseline in the adoption itself.
/// Called after no-op detection. Removal and bypass have no active port.
pub(super) fn restore_preview(
    effect: &mut EffectProposal,
    handles: &[ManualGainControl],
    queued: &[u16],
) {
    for handle in handles {
        let slot = handle.0.slot;
        if queued.contains(&slot)
            && effect.next.iter().any(|owner| matches(handle, owner))
            && !effect
                .numeric
                .iter()
                .any(|write| write.slot == slot && write.ordinal == 0)
        {
            effect
                .numeric
                .push(NumericWrite::gain(slot, handle.amount()));
        }
    }
}

/// Startup bindings use their compiled writers. Mint this authority only
/// after the worker has adopted the cold rack and its matching owner image.
pub(super) fn bind(
    owners: Option<&LiveMixerRoutingOwners>,
    chain: &EffectChain,
) -> Vec<ManualGainControl> {
    let Some(owners) = owners else {
        return Vec::new();
    };
    let gains = owners.cold_manual_gains();
    if gains.len() != chain.owners.len() {
        return Vec::new();
    }
    let mut handles = Vec::new();
    for (owner, (key, binding, amount)) in chain.owners.iter().zip(gains) {
        if owner.numeric_ports != 1
            || owner.processor.key != key
            || owner.processor.binding.as_ref() != Some(binding)
        {
            return Vec::new();
        }
        if owner.processor.enabled {
            handles.push(ManualGainControl(Arc::new(
                crate::engine::ManualGainBinding {
                    owner: key.into(),
                    binding: binding.clone(),
                    amount,
                    slot: owner.slot,
                },
            )));
        }
    }
    handles
}

pub(super) fn confirmed_slot(
    current: &[ManualGainControl],
    handle: &ManualGainControl,
    owners: Option<&LiveMixerRoutingOwners>,
    chain: &EffectChain,
    value: f64,
) -> Result<u16, DeliveryError> {
    let gains = owners.ok_or(DeliveryError::Fenced)?.cold_manual_gains();
    if !current
        .iter()
        .any(|active| Arc::ptr_eq(&active.0, &handle.0))
        || gains.len() != chain.owners.len()
        || !chain.owners.iter().zip(gains).any(|(owner, gain)| {
            matches(handle, owner) && gain == (handle.owner(), handle.binding(), handle.amount())
        })
    {
        return Err(DeliveryError::Fenced);
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(DeliveryError::InvalidInput(
            "Manual gain must be between zero and one.".into(),
        ));
    }
    Ok(handle.0.slot)
}

#[cfg(test)]
mod tests;
