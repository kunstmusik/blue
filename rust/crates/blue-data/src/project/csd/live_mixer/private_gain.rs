//! Validate a private opcode and recognize a scalar gain. A replacement never
//! redefines a named opcode or forwards the editor's text to the engine.
use super::{BlueData, Effect, LiveMixerGain, LiveMixerLane, delay};
use super::{CompileError, Entry, MixerChannelSlot, MixerTap, ProjectDocument, error};
use crate::project::{ProjectOpcodeStyle, editing::identity::NodeId};

// Scalar and stateful private definitions both retain these runtime keys.
// Only the scalar path exposes the separate gain replacement witness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Owner {
    entry: NodeId,
    opcode: NodeId,
    name: String,
}

pub(super) fn owner(
    doc: &ProjectDocument,
    project: &BlueData,
) -> Result<Option<Owner>, CompileError> {
    let tap = MixerTap::Post;
    let [Entry::Effect(fx)] = project.mixer.master.chains[tap.slot()].as_slice() else {
        return Ok(None);
    };
    if fx.opcodes.len() == 0 {
        return Ok(None);
    }
    let [entry] = doc
        .identities
        .mixer_entry_keys(MixerChannelSlot::Master, tap)
    else {
        return Err(error("Missing private gain effect identity."));
    };
    entry_owner(doc, *entry, fx).map(Some)
}

pub(super) fn entry_owner(
    doc: &ProjectDocument,
    entry: NodeId,
    fx: &Effect,
) -> Result<Owner, CompileError> {
    let op = fx
        .opcodes
        .definitions()
        .next()
        .ok_or_else(|| error("Missing private Mixer opcode."))?;
    let [opcode] = doc.identities.effect_opcodes(entry) else {
        return Err(error("Missing private Mixer opcode identity."));
    };
    Ok(Owner {
        entry,
        opcode: *opcode,
        name: op.name.clone(),
    })
}

pub(super) fn valid_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Check the declaration here. Each program separately checks its callers,
// body and the isolation of its symbol in the running and current sources.
pub(super) fn definition(fx: &Effect, inputs: &str) -> Option<crate::project::OpcodeDefinition> {
    if fx.modern
        || fx.inputs != 2
        || fx.outputs != 2
        || fx.opcodes.len() != 1
        || !fx.parameters.is_empty()
        || !fx
            .interface
            .root
            .projection(&fx.parameters, None, vec![], fx.interface.grid())
            .ok()?
            .widgets
            .is_empty()
    {
        return None;
    }
    let op = fx.opcodes.definitions().next()?;
    if op.style != ProjectOpcodeStyle::Classic
        || op.inputs != inputs
        || op.out_types != "a"
        || !valid_name(&op.name)
    {
        return None;
    }
    Some(op)
}

pub(super) fn lanes(project: &BlueData, fx: &Effect) -> Option<[LiveMixerLane; 2]> {
    let op = definition(fx, "a")?;
    let name = op.name.as_str();
    if !delay::independent_with(project, Some((fx, name))) {
        return None;
    }
    let mut calls = lines(&fx.code);
    for (out, input) in [("aout1", "ain1"), ("aout2", "ain2")] {
        if !calls
            .next()?
            .split_ascii_whitespace()
            .eq([out, name, input])
        {
            return None;
        }
    }
    if calls.next().is_some() {
        return None;
    }

    let mut body = lines(&op.code);
    let mut inputs = body.next()?.split_ascii_whitespace();
    let local = inputs.next()?;
    if !local.starts_with('a')
        || local.len() < 2
        || !local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !inputs.eq(["xin"])
    {
        return None;
    }
    let (output, coefficient) = body.next()?.split_once('*')?;
    let coefficient = coefficient.trim_ascii();
    if !output.split_ascii_whitespace().eq(["xout", local])
        || body.next().is_some()
        || !coefficient.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || !matches!(coefficient.split_once('.'), Some(("0" | "1", fraction)) if !fraction.is_empty() && fraction.len() <= 12)
    {
        return None;
    }
    let gain = coefficient.parse::<f64>().ok()?;
    (0.0..=1.0)
        .contains(&gain)
        .then(|| LiveMixerGain::lanes().map(|lane| LiveMixerLane { gain, ..lane }))
}

pub(super) fn lines(code: &str) -> impl Iterator<Item = &str> {
    code.lines()
        .map(str::trim_ascii)
        .filter(|line| !line.is_empty())
}
