//! Install a private recording only on the eligible empty Master Pre rack.
//! Only the private filename reaches the native string initializer.
//! The authored reference never enters the reader body or the wire.
use super::*;
use crate::engine::session::mixer::{ColdDefinition, Owner};

const OPCODE: &str = "blueRustMixerSample";

pub(in crate::engine::session::mixer) fn port(slot: u16) -> String {
    format!("gS_{OPCODE}_{slot}")
}

pub(super) fn prepare(
    chain: &EffectChain,
    rack: &LiveMixerCandidate,
    positions: &[cold::Placement],
    graph: &LiveMixerRoutingGraph,
    sample: &crate::PreparedMixerSample,
    stage: impl FnOnce(&crate::PreparedMixerSample) -> Result<String, EngineError>,
) -> Result<EffectProposal, DeliveryError> {
    let [processor] = rack.processors.as_slice() else {
        return Err(DeliveryError::Unsupported);
    };
    let [(key, site, 0)] = positions else {
        return Err(DeliveryError::Unsupported);
    };
    if !chain.owners.is_empty()
        || !rack.matches_delay_layout(chain.delay_layout)
        || key != &processor.key
        || key.is_empty()
        || !graph
            .strips
            .last()
            .is_some_and(|m| m.role == 2 && usize::from(m.slot) * 2 == *site)
    {
        return Err(DeliveryError::Unsupported);
    }
    let (reference, rate) = processor
        .sample_request()
        .ok_or(DeliveryError::Unsupported)?;
    if !sample.matches_request(reference, rate) {
        return Err(DeliveryError::InvalidInput(
            "The prepared recording does not match the requested Mixer sample.".into(),
        ));
    }
    let slot = chain.fresh_slot(0)?;
    let path = stage(sample).map_err(|e| DeliveryError::InvalidInput(e.to_string()))?;
    let source = format!(
        ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\naSample diskin2 {}, 1, 0, 1\ngaBlueMixerColdOut1 = gaBlueMixerColdIn1 * 0.8 + aSample * 0.1\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2\n",
        port(slot)
    );
    Ok(EffectProposal {
        next: vec![Owner {
            processor: processor.clone(),
            slot,
            numeric_ports: 0,
        }],
        tokens: vec![slot],
        definitions: vec![ColdDefinition {
            slot,
            opcode: OPCODE.into(),
            source,
            initial_gains: vec![],
            initial_selector: None,
            recording: Some(path),
        }],
        ..Default::default()
    })
}
