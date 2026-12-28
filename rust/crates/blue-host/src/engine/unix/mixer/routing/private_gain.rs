//! One logical gain owns one shared port or two independent lane ports.
//! Keep its token through edits so two processors never fade in series.
use super::wire::{NumericWrite, Selector};
use super::*;
use crate::engine::unix::mixer::{ColdDefinition, Owner};
use blue_data::project::{LiveMixerGain, LiveMixerInput, LiveMixerProcessor};

const OPCODE: &str = "blueRustMixerGain";
// Retime from the current sample, including a second edit during the ramp.
// Cold preparation initializes the port before the instrument is constructed.
const HEADER: &str = ";@blue-live-mixer-instr-v1
;@blue-live-mixer-body
iLast = max(1, round(sr * 0.010) - 1)
aPhase phasor sr / ksmps
aIndex = int(aPhase * ksmps + 0.5) % ksmps
";
const INIT: &str = "kFromN init i(gkPrivateTarget)
kTargetN init i(gkPrivateTarget)
kAgeN init iLast
";
const RAMP: &str = "if kTargetN != gkPrivateTarget then
  kFromN = kFromN + (kTargetN - kFromN) * (kAgeN / iLast)
  kTargetN = gkPrivateTarget
  kAgeN = 0
endif
aProgressN limit (kAgeN + aIndex) / iLast, 0, 1
aGainN = kFromN + (kTargetN - kFromN) * aProgressN
kAgeN = min(iLast, kAgeN + ksmps)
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
            selectors: vec![],
        });
    }
    let mut result = chain.propose(rack.clone())?;
    if let [definition] = result.definitions.as_mut_slice()
        && let [owner] = result.next.as_mut_slice()
    {
        owner.numeric_ports = 1;
        *definition = gain_definition(definition.slot, &[left.gain]);
    }
    Ok(result)
}

fn gain_definition(slot: u16, values: &[f64]) -> ColdDefinition {
    gain_processor(slot, values, None, None)
}

pub(super) fn automated_definition(slot: u16, initial: f64) -> ColdDefinition {
    let mut definition = gain_processor(slot, &[initial], Some(wire::numeric_port(slot, 1)), None);
    definition.initial_gains.push(1.0);
    definition
}

fn gain_processor(
    slot: u16,
    values: &[f64],
    automatic: Option<String>,
    selector: Option<Selector>,
) -> ColdDefinition {
    let mut source = String::from(HEADER);
    for ordinal in 0..values.len() {
        let target = wire::numeric_port(slot, ordinal as u16);
        let bind = |text: &str| {
            text.replace('N', &ordinal.to_string())
                .replace("gkPrivateTarget", &target)
        };
        source.push_str(&bind(INIT));
        if let Some(mode) = &automatic {
            // Make the ramp flat at this exact Score block. Both endpoints
            // retain the last sounding value for the first manual block.
            source.push_str(&format!(
                "if {mode} == 1 then\n  kFrom{ordinal} = {target}\n  kTarget{ordinal} = {target}\n  kAge{ordinal} = iLast\nendif\n"
            ));
        }
        source.push_str(&bind(RAMP));
    }
    if selector.is_some() {
        // Only the validated logical alias enters this fixed program.
        source.push_str(&format!(
            "kDiff strcmpk {}, \"new.wav\"\nkFile = (kDiff == 0 ? 0.5 : 1)\ngaBlueMixerColdOut1 = gaBlueMixerColdIn2 * aGain0 * kFile\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2\n",
            Selector::port(slot)
        ));
    } else {
        let right = if values.len() == 2 { 1 } else { 0 };
        source.push_str(&format!("gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * aGain0\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2 * aGain{right}\n"));
    }
    ColdDefinition {
        slot,
        initial_selector: selector,
        recording: None,
        opcode: OPCODE.into(),
        source,
        initial_gains: values.to_vec(),
    }
}

type Gain<'a> = (&'a str, &'a [LiveMixerGain], &'a [f64]);

// Unlike compiled gains, cold manual gains have no startup writers.
// All ports on one logical token live until confirmed removal.
pub(super) fn manual(
    chain: &EffectChain,
    rack: &LiveMixerCandidate,
    graphs: (&LiveMixerRoutingGraph, &LiveMixerRoutingGraph),
    current: &LiveMixerRoutingOwners,
    next: &LiveMixerRoutingOwners,
) -> Result<EffectProposal, DeliveryError> {
    use DeliveryError::Unsupported;
    let old = current.cold_manual_processors();
    let gains = next.cold_manual_processors();
    let old_selectors = validate(
        chain.owners.iter().map(|o| &o.processor),
        &old,
        current,
        graphs.0,
    )?;
    let selectors = validate(rack.processors.iter(), &gains, next, graphs.1)?;
    let removing = old
        .iter()
        .any(|(key, ..)| !gains.iter().any(|g| g.0 == *key));
    let mut proposal = EffectProposal::default();
    for (position, (processor, (key, _, values))) in rack.processors.iter().zip(gains).enumerate() {
        let selector = selectors.get(position).copied();
        // Position determines execution order only. A surviving key must
        // keep the entire binding and the same physical control destination.
        let numeric_ports = values.len() as u16; // validate admits one or two controls
        let slot = if let Some(index) = old.iter().position(|g| g.0 == key) {
            let owner = &chain.owners[index];
            if owner.numeric_ports != numeric_ports || !owner.matches(processor) {
                return Err(Unsupported);
            }
            // A bypass can fence earlier queued restorations. Re-arm every
            // port on resume, even when the scalars are unchanged.
            for (ordinal, &value) in values.iter().enumerate() {
                let changed = old[index].2[ordinal] != value;
                if changed && !processor.enabled {
                    return Err(Unsupported);
                }
                if changed || (processor.enabled && !owner.processor.enabled) {
                    proposal.numeric.push(NumericWrite {
                        slot: owner.slot,
                        ordinal: ordinal as u16,
                        value,
                    });
                }
            }
            if let Some(label) = selector
                && selector != old_selectors.get(index).copied()
            {
                proposal.selectors.push((owner.slot, label));
            }
            owner.slot
        } else {
            if removing || !processor.enabled {
                return Err(Unsupported);
            }
            let slot = chain.fresh_slot(proposal.definitions.len())?;
            proposal
                .definitions
                .push(gain_processor(slot, values, None, selector));
            slot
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

// Use the physical slot, not the authored index. Dynamic Subchannels can
// precede Master in execution order while owning a higher slot number.
fn manual_site(graph: &LiveMixerRoutingGraph, site: usize, before: usize) -> bool {
    let Some(row) = graph.chains.get(site) else {
        return false;
    };
    let Some(master) = graph.strips.last().filter(|strip| strip.role == 2) else {
        return false;
    };
    if site == usize::from(master.slot) * 2 + 1 {
        return before == 0 && row.is_empty();
    }
    site.is_multiple_of(2)
        && before <= row.len()
        && graph
            .strips
            .iter()
            .any(|strip| strip.role == 0 && usize::from(strip.slot) == site / 2)
}

fn validate<'a>(
    processors: impl ExactSizeIterator<Item = &'a LiveMixerProcessor>,
    gains: &[Gain<'_>],
    owners: &LiveMixerRoutingOwners,
    graph: &LiveMixerRoutingGraph,
) -> Result<Vec<Selector>, DeliveryError> {
    let sites = cold::placements(Some(owners)).ok_or(DeliveryError::Unsupported)?;
    if gains.len() != sites.len() || processors.len() != gains.len() {
        return Err(DeliveryError::Unsupported);
    }
    let labels = owners.cold_selectors();
    if !labels.is_empty() && (labels.len() != gains.len() || labels.len() > 2) {
        return Err(DeliveryError::Unsupported);
    }
    let mut selectors = Vec::with_capacity(labels.len());
    let mut parameters = std::collections::BTreeSet::new();
    for (index, (processor, &(key, bindings, values))) in processors.zip(gains).enumerate() {
        let [left, right] = processor.lanes;
        let (placed, site, before) = &sites[index];
        let eligible = if let Some(&(owner, label)) = labels.get(index) {
            if owner != key || !matches!(bindings, [binding] if binding.has_selector()) {
                return Err(DeliveryError::Unsupported);
            }
            selectors.push(Selector::parse(label).ok_or(DeliveryError::Unsupported)?);
            let master_pre = *before == 0
                && graph.chains.get(*site).is_some_and(Vec::is_empty)
                && graph.strips.last().is_some_and(|master| {
                    master.role == 2 && *site == usize::from(master.slot) * 2
                });
            processor.enabled && (master_pre || manual_site(graph, *site, *before))
        } else {
            !bindings.iter().any(LiveMixerGain::has_selector) && manual_site(graph, *site, *before)
        };
        if key.is_empty()
            || placed != key
            || !eligible
            || key != processor.key
            || gains[..index].iter().any(|g| g.0 == key)
            || !matches!(bindings.len(), 1 | 2)
            || bindings.len() != values.len()
            || processor.manual_bindings() != bindings
            || bindings.iter().any(|binding| {
                binding.parameter_id().is_empty() || !parameters.insert(binding.parameter_id())
            })
            || bindings
                .iter()
                .zip(values)
                .any(|(binding, value)| !binding.accepts_manual_value(*value))
            || processor.stateful.is_some()
            || left.input != LiveMixerInput::Left
            || right.input != LiveMixerInput::Right
            || left.gain != 1.0
            || right.gain != 1.0
        {
            return Err(DeliveryError::Unsupported);
        }
    }
    Ok(selectors)
}

fn matches(handle: &ManualGainControl, owner: &Owner) -> bool {
    usize::from(owner.numeric_ports) == handle.0.bindings.len()
        && owner.processor.enabled
        && owner.slot == handle.0.slot
        && owner.processor.key == handle.owner()
        && owner.processor.manual_bindings() == handle.0.bindings.as_ref()
}

/// Pending only confirms enqueue. A gate can open before a queued restore
/// reaches the callback, so stage the baseline in the adoption itself.
/// Called after no-op detection. Removal and bypass have no active port.
pub(super) fn restore_preview(
    effect: &mut EffectProposal,
    handles: &[ManualGainControl],
    queued: &[(u16, u16)],
) {
    for handle in handles {
        let slot = handle.0.slot;
        let ordinal = handle.0.ordinal;
        if queued.contains(&(slot, ordinal))
            && effect.next.iter().any(|owner| matches(handle, owner))
            && !effect
                .numeric
                .iter()
                .any(|write| write.slot == slot && write.ordinal == ordinal)
        {
            effect.numeric.push(NumericWrite {
                slot,
                ordinal,
                value: handle.amount(),
            });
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
    let gains = owners.cold_manual_processors();
    if gains.len() != chain.owners.len() {
        return Vec::new();
    }
    let mut handles = Vec::new();
    for (owner, (key, bindings, values)) in chain.owners.iter().zip(gains) {
        if usize::from(owner.numeric_ports) != bindings.len()
            || owner.processor.key != key
            || owner.processor.manual_bindings() != bindings
            || values.len() != bindings.len()
        {
            return Vec::new();
        }
        if owner.processor.enabled {
            let bindings: Arc<[LiveMixerGain]> = bindings.into();
            for (ordinal, &amount) in values.iter().enumerate() {
                handles.push(ManualGainControl(Arc::new(
                    crate::engine::ManualGainBinding {
                        owner: key.into(),
                        bindings: bindings.clone(),
                        ordinal: ordinal as u16,
                        amount,
                        slot: owner.slot,
                    },
                )));
            }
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
    let gains = owners
        .ok_or(DeliveryError::Fenced)?
        .cold_manual_processors();
    if !current
        .iter()
        .any(|active| Arc::ptr_eq(&active.0, &handle.0))
        || gains.len() != chain.owners.len()
        || !chain.owners.iter().zip(gains).any(|(owner, gain)| {
            matches(handle, owner)
                && gain.0 == handle.owner()
                && gain.1 == handle.0.bindings.as_ref()
                && gain.2.get(usize::from(handle.0.ordinal)) == Some(&handle.amount())
        })
    {
        return Err(DeliveryError::Fenced);
    }
    if !handle.binding().accepts_manual_value(value) {
        return Err(DeliveryError::InvalidInput(
            "Manual gain must be between zero and one and match the control step.".into(),
        ));
    }
    Ok(handle.0.slot)
}

#[cfg(test)]
mod tests;
