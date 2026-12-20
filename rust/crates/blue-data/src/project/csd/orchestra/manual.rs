//! Qualify only complete authored DSP fragments with a proven control-rate path
//! from a compiled scalar to audio. Other Csound remains available on replay.

use std::collections::{HashMap, HashSet};

/// Prove that each effect output is assigned once and directly follows its
/// input, optionally scaled by a compiled control. Unknown statements could
/// overwrite an output, bypass a read, or capture a value at init time.
pub(super) fn effect_gains(code: &str, width: usize) -> Option<Vec<&str>> {
    let mut outputs = HashSet::new();
    let mut gains = Vec::new();
    for line in statements(code) {
        let (output, expression) = line.split_once('=')?;
        let output = output.trim();
        let lane = output.strip_prefix("aout")?.parse::<usize>().ok()?;
        if !(1..=width).contains(&lane) || output != format!("aout{lane}") || !outputs.insert(lane)
        {
            return None;
        }
        let input = format!("ain{lane}");
        if let Some((left, right)) = expression.split_once('*') {
            let (left, right) = (left.trim(), right.trim());
            let gain = if left == input {
                right
            } else if right == input {
                left
            } else {
                return None;
            };
            gains.push(scalar(gain)?);
        } else if expression.trim() != input {
            return None;
        }
    }
    (outputs.len() == width).then_some(gains)
}

/// A direct Csound poscil reads amplitude at control rate. Only admit
/// scalars whose oscillator reaches an explicit output without intervening DSP.
pub(super) fn oscillator_gains(code: &str) -> Option<Vec<&str>> {
    let mut lines: Vec<_> = statements(code).collect();
    let (output, args) = lines.pop()?.split_once(char::is_whitespace)?;
    let sources: Vec<_> = args.split(',').map(str::trim).collect();
    let direct = match output {
        "out" => sources.len() == 1,
        "outs" => sources.len() == 2,
        "outc" | "blueMixerOut" => true,
        _ => false,
    };
    if !direct {
        return None;
    }
    let mut oscillators = HashMap::new();
    for line in lines {
        let (signal, definition) = oscillator(line)?;
        if oscillators.insert(signal, definition).is_some() {
            return None;
        }
    }
    let mut gains = Vec::new();
    for signal in sources {
        if let Some(gain) = *oscillators.get(signal)? {
            gains.push(gain);
        }
    }
    Some(gains)
}

fn oscillator(line: &str) -> Option<(&str, Option<&str>)> {
    let (signal, opcode) = line.split_once(char::is_whitespace)?;
    let tail = signal.strip_prefix('a')?;
    if !tail.starts_with(|c: char| c.is_ascii_alphabetic())
        || !tail.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let (opcode, args) = opcode.trim_start().split_once(char::is_whitespace)?;
    if opcode != "poscil" {
        return None;
    }
    let (amp, frequency) = args.split_once(',')?;
    if !frequency
        .trim()
        .parse::<f64>()
        .is_ok_and(|n| n.is_finite() && n > 0.)
    {
        return None;
    }
    let amp = amp.trim();
    let read = if let Some((left, right)) = amp.split_once('*') {
        let (left, right) = (left.trim(), right.trim());
        if nonzero_number(left) {
            Some(scalar(right)?)
        } else if nonzero_number(right) {
            Some(scalar(left)?)
        } else {
            return None;
        }
    } else if amp.parse::<f64>().is_ok_and(f64::is_finite) {
        None
    } else {
        Some(scalar(amp)?)
    };
    Some((signal, read))
}

fn nonzero_number(text: &str) -> bool {
    text.parse::<f64>().is_ok_and(|n| n.is_finite() && n != 0.)
}

fn scalar(text: &str) -> Option<&str> {
    let index = text.strip_prefix("gk_blue_auto")?;
    (!index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())).then_some(text)
}

fn statements(code: &str) -> impl Iterator<Item = &str> {
    code.lines()
        .map(|line| {
            line.split_once(';')
                .map_or(line, |(before, _)| before)
                .trim()
        })
        .filter(|line| !line.is_empty())
}
