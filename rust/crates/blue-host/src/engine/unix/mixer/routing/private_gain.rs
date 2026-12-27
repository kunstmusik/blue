//! A cold private gain has exactly one owner-scoped numeric port. Keep its
//! token through scalar changes so the two processors never fade in series.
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
        };
        return Ok(EffectProposal {
            tokens: vec![owner.token()],
            next: vec![owner],
            definitions: vec![],
            initial_gain: None,
            gain_write: Some((old.slot, left.gain)),
        });
    }
    let mut result = chain.propose(rack.clone())?;
    if let [(slot, opcode, source)] = result.definitions.as_mut_slice() {
        *opcode = OPCODE.into();
        *source = SOURCE.replace("gkPrivateTarget", &wire::gain_port(*slot));
        result.initial_gain = Some(left.gain);
    }
    Ok(result)
}
