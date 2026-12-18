//! Merge local UDOs in order. An equivalent definition reuses the original's
//! name. A collision with a different body needs a fresh compilation-local name.
use super::{Opcode, OpcodeList};
use crate::project::{instrument::GenericInstrument, mixer::Effect};

fn equivalent(a: &Opcode, b: &Opcode) -> bool {
    if a.modern != b.modern || a.code != b.code || a.inputs != b.inputs {
        return false;
    }
    if !a.modern {
        return a.outputs == b.outputs;
    }
    let normalized = |s: &str| {
        s.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(s)
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(",")
    };
    normalized(&a.outputs) == normalized(&b.outputs)
}

fn merge(
    master: &mut OpcodeList,
    local: &mut OpcodeList,
    counter: &mut usize,
) -> Vec<(String, String)> {
    let mut renames = Vec::<(String, String)>::new();
    for mut op in std::mem::take(&mut local.0) {
        for (from, to) in &renames {
            op.code = replace(&op.code, from, to, false);
        }
        let original = op.name.clone();
        let resolved = if let Some(existing) = master.0.iter().find(|old| equivalent(old, &op)) {
            existing.name.clone()
        } else {
            while master.0.iter().any(|old| old.name == op.name) {
                op.name = format!("uniqueUDO{counter}");
                *counter += 1;
            }
            let name = op.name.clone();
            master.0.push(op);
            name
        };
        if original != resolved && !original.is_empty() {
            renames.push((original, resolved));
        }
    }
    renames
}

pub(super) fn append_effect(master: &mut OpcodeList, fx: &mut Effect, counter: &mut usize) {
    for (from, to) in merge(master, &mut fx.opcodes, counter) {
        fx.code = replace(&fx.code, &from, &to, false);
    }
}

pub(super) fn append(
    master: &mut OpcodeList,
    instrument: &mut GenericInstrument,
    counter: &mut usize,
) {
    for (from, to) in merge(master, &mut instrument.opcodes, counter) {
        instrument.text = replace(&instrument.text, &from, &to, false);
        instrument.always_on = replace(&instrument.always_on, &from, &to, false);
        instrument.global_orc = replace(&instrument.global_orc, &from, &to, true);
    }
}

fn replace(text: &str, from: &str, to: &str, global: bool) -> String {
    let declared = global
        && text.lines().any(|line| {
            line.trim_start()
                .strip_prefix("declare")
                .and_then(|s| s.trim_start().strip_prefix(from))
                .is_some_and(|tail| tail.trim_start().starts_with('('))
        });
    let mut out = String::new();
    let mut cursor = 0;
    for (i, _) in text.match_indices(from) {
        let end = i + from.len();
        let left = text[..i].chars().next_back();
        let right = &text[end..];
        let positional = left.is_none_or(char::is_whitespace)
            && right.chars().next().is_none_or(char::is_whitespace);
        let call = declared
            && !left.is_some_and(|c| c.is_ascii_alphanumeric() || "_.$".contains(c))
            && (right.trim_start().starts_with('(')
                || right.strip_prefix(':').is_some_and(|s| {
                    s.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "_[]".contains(c))
                        .trim_start()
                        .starts_with('(')
                }));
        if positional || call {
            out.push_str(&text[cursor..i]);
            out.push_str(to);
            cursor = end;
        }
    }
    out.push_str(&text[cursor..]);
    out
}
