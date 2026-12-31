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

// Csound numbers stock effects in DSP order. Slot ownership instead
// follows stored strip and entry order. Resolve the two exactly once and
// verify each live delay at its compiled tap before referencing its UDO.
pub(super) fn ordered_bind(
    out: &mut String,
    initial: &LiveMixerCandidate,
    plan: &EnginePlan,
    sites: &[(String, usize, usize)],
    buses: &[String],
) -> Option<()> {
    out.push_str(super::BIND);
    if !initial.has_delay() {
        storage(out, initial, 0);
        return Some(());
    }
    let positions = plan.playback.live_mixer.as_ref()?.routing.as_ref()?;
    let mut ids = vec![None; sites.len()];
    let mut id = 0;
    for strip in &positions.strips {
        let bus = buses.get(strip.slot)?;
        let [start, pre_end, post, post_end, ..] = strip.dsp;
        for (tap, span) in [start..pre_end, post..post_end].into_iter().enumerate() {
            let calls = plan.playback.csd_text.get(span)?;
            for (slot, (_, site, _)) in sites.iter().enumerate() {
                if *site != strip.slot * 2 + tap {
                    continue;
                }
                if ids[slot].replace(id).is_some() {
                    return None;
                }
                let processor = &initial.processors[slot];
                if processor.enabled && processor.stateful.is_some() {
                    verify_call(calls, bus, id, 2)?;
                }
                id += 1;
            }
        }
    }
    if id != sites.len() {
        return None;
    }
    storage_with_ids(out, initial, |slot| {
        ids[slot].expect("verified Mixer processor site")
    });
    Some(())
}

fn signals(width: u32, name: impl Fn(u32) -> String) -> String {
    (0..width).map(name).collect::<Vec<_>>().join(", ")
}

fn wet(width: u32) -> String {
    signals(width, |lane| format!("aMixWet{}", lane + 1))
}

fn inputs(width: u32, bus: &str) -> String {
    signals(width, |lane| format!("{bus}_{lane}"))
}

pub(super) fn verify_call(calls: &str, bus: &str, id: usize, width: u32) -> Option<()> {
    let outputs = signals(width, |lane| format!("aBlueWet{id}_{lane}"));
    let call = format!("{outputs} = blueEffect{id}({})", inputs(width, bus));
    (calls.lines().filter(|line| *line == call).count() == 1).then_some(())
}

pub(super) fn storage(out: &mut String, initial: &LiveMixerCandidate, first: usize) {
    storage_with_ids(out, initial, |slot| first + slot);
}

fn storage_with_ids(
    out: &mut String,
    initial: &LiveMixerCandidate,
    stock_id: impl Fn(usize) -> usize,
) {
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
            format!("blueEffect{}", stock_id(slot))
        } else {
            format!("blueMixerWarmStage{slot}")
        };
        let width = p.output_channels();
        let outputs = wet(width);
        let zeros = signals(width, |_| "aBlueWarmZero".into());
        writeln!(
            out,
            "blueWarm[{slot}] create opcoderef(\"{name}\")\n\
            {outputs} init blueWarm[{slot}], {zeros}"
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
pub(super) fn dispatch(out: &mut String, token: &str, mode: &str, bus: &str, width: u32) {
    let outputs = wet(width);
    let inputs = inputs(width, bus);
    writeln!(out, "if {token} >= 0 && {token} < iBlueWarmSize then\n\
        kMixColdStatus = -1\n\
        if kBlueWarmOwned[{token}] == 1 && kBlueWarmSeen[{token}] != kBlueWarmCycle && ({mode} == 0 || {mode} == 1 || {mode} == 2) then\n\
        kBlueWarmSeen[{token}] = kBlueWarmCycle\n\
        {outputs} perf blueWarm[{token}], {inputs}\n\
        kMixColdStatus = 0\n\
        endif").unwrap();
}
