//! A cold private gain has exactly one owner-scoped numeric port. Keep its
//! token through scalar changes so the two processors never fade in series.
use super::wire::NumericWrite;
use super::*;
use crate::engine::unix::mixer::Owner;
use blue_data::project::LiveMixerInput;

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
            initial_gain: None,
            numeric: vec![NumericWrite::gain(old.slot, left.gain)],
        });
    }
    let mut result = chain.propose(rack.clone())?;
    if let [(slot, opcode, source)] = result.definitions.as_mut_slice()
        && let [owner] = result.next.as_mut_slice()
    {
        owner.numeric_ports = 1;
        *opcode = OPCODE.into();
        *source = SOURCE.replace("gkPrivateTarget", &wire::numeric_port(*slot, 0));
        result.initial_gain = Some(left.gain);
    }
    Ok(result)
}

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
    let old_sites = cold::placements(Some(current)).ok_or(Unsupported)?;
    let sites = cold::placements(Some(next)).ok_or(Unsupported)?;
    let old = match (current.cold_manual_gain(), chain.owners.as_slice()) {
        (None, []) if old_sites.is_empty() => None,
        (Some(gain), [owner]) => {
            validate(&owner.processor, gain, old_sites, post_site)?;
            Some((owner, gain.1))
        }
        _ => return Err(Unsupported),
    };
    let Some(gain) = next.cold_manual_gain() else {
        if old.is_none() || !rack.processors.is_empty() || !sites.is_empty() {
            return Err(Unsupported);
        }
        // Retire through the ordinary row publication and fade, without
        // allowing generic racks to retire a compiled control.
        return Ok(EffectProposal {
            next: vec![],
            tokens: vec![],
            definitions: vec![],
            initial_gain: None,
            numeric: Vec::new(),
        });
    };
    let [processor] = rack.processors.as_slice() else {
        return Err(Unsupported);
    };
    validate(processor, gain, sites, post_site)?;
    let value = gain.1;
    let slot = match old {
        Some((owner, previous)) => {
            // The native scoped write requires an active destination.
            if !owner.matches(processor) || (!processor.enabled && previous != value) {
                return Err(Unsupported);
            }
            owner.slot
        }
        None if !processor.enabled => return Err(Unsupported),
        None if chain.next_slot >= wire::MAX_SLOTS => {
            return Err(DeliveryError::Rejected(
                "This performance exhausted its live effect owners. Replay to continue.".into(),
            ));
        }
        None => chain.next_slot,
    };
    let owner = Owner {
        processor: processor.clone(),
        slot,
        numeric_ports: old.map_or(1, |(owner, _)| owner.numeric_ports),
    };
    let mut proposal = EffectProposal {
        tokens: vec![owner.token()],
        next: vec![owner],
        definitions: vec![],
        initial_gain: None,
        numeric: Vec::new(),
    };
    if let Some((owner, previous)) = old {
        // Bypass changes the incarnation and can fence a queued restoration.
        // Re-arm the authored scalar even when it did not change on disk.
        let resume = processor.enabled && !owner.processor.enabled;
        if resume || previous != value {
            proposal.numeric.push(NumericWrite::gain(slot, value));
        }
    } else {
        proposal.definitions.push((
            slot,
            OPCODE.into(),
            SOURCE.replace("gkPrivateTarget", &wire::numeric_port(slot, 0)),
        ));
        proposal.initial_gain = Some(value);
    }
    Ok(proposal)
}

/// Pending only confirms enqueue. A gate can open before a queued restore
/// reaches the callback, so stage the baseline in the adoption itself.
/// Called after no-op detection. Removal and bypass have no active port.
pub(super) fn restore_preview(
    effect: &mut EffectProposal,
    handle: Option<&ManualGainControl>,
    preview_queued: bool,
) {
    if preview_queued
        && let Some(handle) = handle
        && let [next] = effect.next.as_slice()
        && next.processor.enabled
        && next.slot == handle.0.slot
        && next.processor.key == handle.owner()
        && next.processor.binding.as_ref() == Some(handle.binding())
        && !effect
            .numeric
            .iter()
            .any(|write| write.slot == next.slot && write.ordinal == 0)
    {
        effect
            .numeric
            .push(NumericWrite::gain(next.slot, handle.amount()));
    }
}

/// Startup bindings use their compiled writers. Mint this authority only
/// after the worker has adopted the cold rack and its matching owner image.
pub(super) fn bind(
    owners: Option<&LiveMixerRoutingOwners>,
    chain: &EffectChain,
) -> Option<ManualGainControl> {
    let (binding, amount) = owners?.cold_manual_gain()?;
    let [owner] = chain.owners.as_slice() else {
        return None;
    };
    if !owner.processor.enabled || owner.processor.binding.as_ref() != Some(binding) {
        return None;
    }
    Some(ManualGainControl(Arc::new(
        crate::engine::ManualGainBinding {
            owner: owner.processor.key.clone(),
            binding: binding.clone(),
            amount,
            slot: owner.slot,
        },
    )))
}

pub(super) fn confirmed_slot(
    current: Option<&ManualGainControl>,
    handle: &ManualGainControl,
    owners: Option<&LiveMixerRoutingOwners>,
    chain: &EffectChain,
    value: f64,
) -> Result<u16, DeliveryError> {
    let [owner] = chain.owners.as_slice() else {
        return Err(DeliveryError::Fenced);
    };
    if !current.is_some_and(|active| Arc::ptr_eq(&active.0, &handle.0))
        || !owner.processor.enabled
        || owner.slot != handle.0.slot
        || owner.processor.key != handle.0.owner
        || owner.processor.binding.as_ref() != Some(handle.binding())
        || owners.and_then(LiveMixerRoutingOwners::cold_manual_gain)
            != Some((handle.binding(), handle.amount()))
    {
        return Err(DeliveryError::Fenced);
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(DeliveryError::InvalidInput(
            "Manual gain must be between zero and one.".into(),
        ));
    }
    Ok(owner.slot)
}

fn validate(
    processor: &blue_data::project::LiveMixerProcessor,
    (binding, value): (&blue_data::project::LiveMixerGain, f64),
    sites: &[cold::Placement],
    post_site: usize,
) -> Result<(), DeliveryError> {
    let [left, right] = processor.lanes;
    if !matches!(sites, [(key, site, 0)] if !key.is_empty() && key == &processor.key && *site == post_site)
        || binding.parameter_id().is_empty()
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{BsbEdit, EffectEdit, MixerEdit, ProjectOperation};

    #[test]
    fn manual_gain_requires_a_confirmed_matching_owner_and_a_fresh_token_after_retirement() {
        let mut doc = super::super::super::tests::bound_gain_doc();
        let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let remove = MixerEdit::RemoveSubchannel { target: room.id };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
            .unwrap();
        let remove = MixerEdit::RemoveEntry {
            target: master.post[0].id.clone(),
        };
        let removed = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
            .unwrap()
            .unwrap();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let empty = pass.dynamic_owners().unwrap();
        let post = pass.post_site;
        let mut chain = EffectChain::startup(pass.initial());

        doc.replay(&removed.inverse).unwrap();
        let mut image = doc.live_mixer_routing_update(&pass).unwrap();
        let confirmed = image.resolve_dynamic(&empty, 256, 1024).unwrap();
        let rack = image.effect();
        let (binding, value) = confirmed.cold_manual_gain().unwrap();
        assert_eq!(value, 0.75);
        let sites = confirmed.cold_placements();
        let processor = &rack.processors[0];
        for bad in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            assert!(validate(processor, (binding, bad), sites, post).is_err());
        }
        assert!(manual(&chain, rack, post - 1, &empty, &confirmed).is_err());
        assert!(chain.propose(rack.clone()).is_err());
        let refused = manual(&chain, rack, post, &empty, &confirmed).unwrap();
        assert_eq!(refused.initial_gain, Some(value));
        assert_eq!(refused.tokens, [0]);
        chain.reserve(&refused);
        assert!(manual(&chain, rack, post, &confirmed, &confirmed).is_err());
        let fresh = manual(&chain, rack, post, &empty, &confirmed).unwrap();
        assert_eq!(fresh.tokens, [1]);
        assert_eq!(
            fresh.definitions[0].2,
            SOURCE.replace("gkPrivateTarget", &wire::numeric_port(1, 0))
        );
        chain.reserve(&fresh);
        chain.adopt(fresh);
        let handle = bind(Some(&confirmed), &chain).unwrap();
        let slot = |active, owners, chain: &EffectChain, amount| {
            confirmed_slot(active, &handle, owners, chain, amount)
        };
        for amount in [0., 0.5, 1.] {
            assert_eq!(
                slot(Some(&handle), Some(&confirmed), &chain, amount).unwrap(),
                1
            );
        }
        let mut retained = chain.propose_routed(None).unwrap();
        restore_preview(&mut retained, Some(&handle), false);
        assert!(retained.numeric.is_empty());
        restore_preview(&mut retained, Some(&handle), true);
        assert_eq!(retained.numeric, [NumericWrite::gain(1, value)]);
        assert!(retained.batch().is_ok());
        retained.numeric.push(NumericWrite {
            slot: 1,
            ordinal: 1,
            value,
        });
        assert!(retained.batch().is_err());
        retained.numeric.clear();
        retained.next[0].processor.enabled = false;
        restore_preview(&mut retained, Some(&handle), true);
        assert!(retained.numeric.is_empty());
        retained.next.clear();
        restore_preview(&mut retained, Some(&handle), true);
        assert!(retained.numeric.is_empty());
        let clone = handle.clone();
        assert!(slot(Some(&clone), Some(&confirmed), &chain, 0.5).is_ok());
        let foreign = bind(Some(&confirmed), &chain).unwrap();
        assert!(slot(Some(&foreign), Some(&confirmed), &chain, 0.5).is_err());
        assert!(slot(None, Some(&confirmed), &chain, 0.5).is_err());
        assert!(slot(Some(&handle), Some(&empty), &chain, 0.5).is_err());
        for change in 0..5 {
            let mut bad = EffectChain {
                owners: chain.owners.clone(),
                ..EffectChain::default()
            };
            match change {
                0 => bad.owners[0].processor.enabled = false,
                1 => bad.owners[0].processor.key.push('x'),
                2 => bad.owners[0].processor.binding = None,
                3 => bad.owners[0].slot += 1,
                _ => bad.owners.push(chain.owners[0].clone()),
            }
            assert!(slot(Some(&handle), Some(&confirmed), &bad, 0.5).is_err());
        }
        assert!(chain.unchanged(&manual(&chain, rack, post, &confirmed, &confirmed).unwrap()));
        for change in 0..4 {
            let mut bad = rack.clone();
            match change {
                0 => bad.processors[0].key.push_str("-other"),
                1 => bad.processors[0].binding = None,
                2 => bad.processors[0].lanes[0].gain = 0.5,
                _ => bad.processors.push(processor.clone()),
            }
            assert!(manual(&chain, &bad, post, &confirmed, &confirmed).is_err());
        }
        assert_eq!(chain.owners[0].token(), 1);
        let mut bypassed = EffectChain {
            owners: chain.owners.clone(),
            ..EffectChain::default()
        };
        bypassed.owners[0].processor.enabled = false;
        let resumed = manual(&bypassed, rack, post, &confirmed, &confirmed).unwrap();
        assert_eq!(resumed.numeric, [NumericWrite::gain(1, value)]);
        let change = MixerEdit::EditEffect {
            target: processor.key.clone(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget: "post-knob".into(),
                    value: 0.25,
                },
            }],
        };
        let changed = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
            .unwrap()
            .unwrap();
        let mut update = doc.live_mixer_routing_update(&pass).unwrap();
        let pending = update.resolve_dynamic(&confirmed, 256, 1024).unwrap();
        let mut write = manual(&chain, update.effect(), post, &confirmed, &pending).unwrap();
        assert!(slot(Some(&handle), Some(&pending), &chain, 0.5).is_err());
        assert_eq!(write.numeric, [NumericWrite::gain(1, 0.25)]);
        restore_preview(&mut write, Some(&handle), true);
        assert_eq!(write.numeric, [NumericWrite::gain(1, 0.25)]);
        assert!(!chain.unchanged(&write));
        assert!(write.definitions.is_empty());
        assert_eq!(confirmed.cold_manual_gain().unwrap().1, 0.75);
        doc.replay(&changed.inverse).unwrap();
        // The intervening widget edit branched history. The old redo no
        // longer authorizes removing this instance.
        let remove = MixerEdit::RemoveEntry {
            target: processor.key.clone(),
        };
        let undone = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
            .unwrap()
            .unwrap();
        let mut removal = doc.live_mixer_routing_update(&pass).unwrap();
        let retired = removal.resolve_dynamic(&confirmed, 256, 1024).unwrap();
        let remove = manual(&chain, removal.effect(), post, &confirmed, &retired).unwrap();
        assert!(remove.tokens.is_empty());
        chain.adopt(remove);
        doc.replay(&undone.inverse).unwrap();
        let mut restore = doc.live_mixer_routing_update(&pass).unwrap();
        let returned = restore.resolve_dynamic(&retired, 256, 1024).unwrap();
        let fresh = manual(&chain, restore.effect(), post, &retired, &returned).unwrap();
        assert_eq!(fresh.tokens, [2]);
        chain.next_slot = wire::MAX_SLOTS;
        assert!(matches!(
            manual(&chain, restore.effect(), post, &retired, &returned),
            Err(DeliveryError::Rejected(_))
        ));
    }
}
