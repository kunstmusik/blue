//! The startup ordinal owns the Opcode. A route determines only where and
//! when to perform it. Additions keep their independent native Instr bank.
use super::{EnginePlan, LiveMixerCandidate, initial_owners};
use std::fmt::Write;

// Emit after the playback globals, before the Mixer instrument. The exact
// validated lane expressions and control channel are the live definitions.
// Delays instead reference the verified stock opcode, including its memory.
pub(super) fn definitions(
    out: &mut String,
    initial: &LiveMixerCandidate,
    plan: &EnginePlan,
) -> Option<()> {
    if initial
        .processors
        .iter()
        .any(|p| p.binding.is_some() && !p.enabled)
    {
        return None;
    }
    if initial_owners(initial).next().is_none() {
        return Some(());
    }
    // Only the emitted wrapper names share the project's opcode namespace.
    // Local variables are scoped to the generated Mixer instrument. Mask
    // comments, string literals and media paths before matching identifiers.
    let stock = &plan.playback.csd_text;
    if stock.contains("blueMixerWarmStage") {
        let mut mask = crate::project::csd::mixer_calls::State::default();
        let names: std::collections::HashSet<_> = initial_owners(initial)
            .filter(|(_, p)| p.stateful.is_none())
            .map(|(slot, _)| format!("blueMixerWarmStage{slot}"))
            .collect();
        if stock.lines().any(|line| {
            mask.active(line)
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| names.contains(word))
        }) {
            return None;
        }
    }
    let mut owners = std::collections::HashSet::new();
    for (slot, p) in initial_owners(initial) {
        if !owners.insert(&p.key) {
            return None;
        }
        if p.stateful.is_some() {
            continue;
        }
        writeln!(
            out,
            "opcode blueMixerWarmStage{slot}, aa, aa\naLeft, aRight xin"
        )
        .unwrap();
        if let Some(binding) = &p.binding {
            let channel = binding.channel(plan, &p.key)?;
            writeln!(
                out,
                "aMixWet1 = aLeft * {channel}\naMixWet2 = aRight * {channel}"
            )
            .unwrap();
        } else {
            p.emit(out, ["aLeft", "aRight"], ["aMixWet1", "aMixWet2"]);
        }
        out.push_str("xout aMixWet1, aMixWet2\nendop\n");
    }
    Some(())
}

pub(super) fn storage(out: &mut String, initial: &LiveMixerCandidate, first: usize) {
    if initial_owners(initial).next().is_none() {
        return;
    }
    let count = initial.processors.len();
    writeln!(
        out,
        "igoto BlueWarmInit\nkgoto BlueWarmReady\nBlueWarmInit:\n\
        aBlueWarmZero init 0\nblueWarm:Opcode[] init {count}\n\
        iBlueWarmSize = {count}\nkBlueWarmSeen[] init {count}\nkBlueWarmOwned[] init {count}\nkBlueWarmCycle init 0"
    )
    .unwrap();
    for (slot, p) in initial_owners(initial) {
        let name = if p.stateful.is_some() {
            format!("blueEffect{}", first + slot)
        } else {
            format!("blueMixerWarmStage{slot}")
        };
        writeln!(
            out,
            "blueWarm[{slot}] create opcoderef(\"{name}\")\n\
            aMixWet1, aMixWet2 init blueWarm[{slot}], aBlueWarmZero, aBlueWarmZero"
        )
        .unwrap();
    }
    // A single first-block arm avoids a variable-length opcode argument
    // list and does no per-owner work on subsequent control cycles.
    out.push_str("BlueWarmReady:\nif kBlueWarmCycle == 0 then\n");
    for (slot, _) in initial_owners(initial) {
        writeln!(out, "kBlueWarmOwned[{slot}] = 1").unwrap();
    }
    out.push_str("endif\nkBlueWarmCycle += 1\n");
}

// Check bounds before evaluating any subscript. A stamp shared by all
// sites rejects a second use in this block without clearing a token bank.
// Callers latch failure in kMixColdOk until the next control block.
pub(super) fn dispatch(out: &mut String, token: &str, mode: &str, bus: &str) {
    writeln!(out, "if {token} >= 0 && {token} < iBlueWarmSize then\n\
        kMixColdStatus = -1\n\
        if kBlueWarmOwned[{token}] == 1 && kBlueWarmSeen[{token}] != kBlueWarmCycle && ({mode} == 0 || {mode} == 1 || {mode} == 2) then\n\
        kBlueWarmSeen[{token}] = kBlueWarmCycle\n\
        aMixWet1, aMixWet2 perf blueWarm[{token}], {bus}_0, {bus}_1\n\
        kMixColdStatus = 0\n\
        endif").unwrap();
}
