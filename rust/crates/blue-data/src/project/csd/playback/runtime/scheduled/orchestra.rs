//! Positively qualify a simple stock oscillator, optional finite envelope,
//! and direct output. Other orchestra programs retain ordinary playback.
use crate::project::{CompileError, MAX_SCHEDULED_PFIELDS};
use std::collections::HashSet;

const PATH: &str = "/blueData/arrangement/instrumentAssignment/instrument/instrumentText";

pub(in super::super) fn statements(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .map(|line| line.split(';').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
}

pub(super) fn unsupported_global(statement: &str) -> CompileError {
    if statement.starts_with('#') {
        CompileError::new(
            PATH,
            "Scheduled Score does not admit orchestra includes or directives.",
        )
    } else {
        CompileError::new(
            PATH,
            "Scheduled Score does not admit authored Global Orchestra statements.",
        )
    }
}

pub(in super::super) fn qualify(
    body: &str,
    channels: u32,
    mixer: bool,
    controls: &HashSet<String>,
) -> Result<usize, CompileError> {
    let invalid = |reason| CompileError::new(PATH, reason);
    let mut statements = statements(body).peekable();
    let mut signals = HashSet::new();
    let mut fields = 3;
    let mut oscillators = 0;
    while let Some(statement) = statements.next() {
        if statement.starts_with('#') {
            return Err(invalid(
                "Scheduled Score does not admit orchestra includes or directives.",
            ));
        }
        let tokens = statement.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'));
        for token in tokens {
            if matches!(
                token,
                "alwayson"
                    | "turnon"
                    | "event"
                    | "event_i"
                    | "schedule"
                    | "schedulek"
                    | "schedwhen"
                    | "schedkwhen"
                    | "schedkwhennamed"
                    | "scoreline"
                    | "scorelinei"
                    | "scoreline_i"
                    | "readscore"
            ) {
                return Err(invalid(
                    "Scheduled Score does not admit autonomous orchestra scheduling.",
                ));
            }
            if matches!(
                token,
                "timek" | "times" | "date" | "date_i" | "rtclock" | "clockon" | "clockoff"
            ) {
                return Err(invalid(
                    "Scheduled Score does not admit orchestra clocks that depend on warm uptime.",
                ));
            }
        }
        let Some((first, rest)) = statement.split_once(char::is_whitespace) else {
            return Err(invalid(
                "Scheduled Score requires a direct oscillator and output.",
            ));
        };
        let rest = rest.trim();
        if first == "seed" {
            let digits = rest.strip_prefix('+').unwrap_or(rest);
            if !digits.bytes().all(|b| b.is_ascii_digit())
                || !digits.parse::<u32>().is_ok_and(|seed| seed > 0)
            {
                return Err(invalid(
                    "Scheduled Score requires a fixed positive random seed.",
                ));
            }
            continue;
        }
        if matches!(first, "out" | "outs" | "outc" | "blueMixerOut") {
            if mixer && first != "blueMixerOut" {
                return Err(invalid(
                    "Scheduled Score requires blueMixerOut for an enabled mixer.",
                ));
            }
            let args: Vec<_> = rest.split(',').map(str::trim).collect();
            let width = match first {
                "out" => 1,
                "outs" => 2,
                _ => channels as usize,
            };
            return if statements.peek().is_none()
                && oscillators > 0
                && args.len() == width
                && width == channels as usize
                && args.iter().all(|arg| signals.contains(arg))
            {
                Ok(fields)
            } else {
                Err(invalid(
                    "Scheduled Score requires direct output on every project channel.",
                ))
            };
        }
        let (opcode, args) = rest
            .split_once(char::is_whitespace)
            .ok_or_else(|| invalid("Scheduled Score requires a direct oscillator and output."))?;
        let signal = first.strip_prefix('a').filter(|name| {
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if signal.is_none() || signals.contains(first) || !matches!(opcode, "poscil" | "linseg") {
            return Err(invalid(
                "Scheduled Score does not admit this orchestra statement.",
            ));
        }
        let args: Vec<_> = args.split(',').map(str::trim).collect();
        if (opcode == "poscil" && args.len() != 2)
            || (opcode == "linseg" && (args.len() < 3 || args.len() % 2 == 0))
        {
            return Err(invalid(
                "Scheduled Score does not admit this oscillator or envelope form.",
            ));
        }
        for expression in args {
            fields = fields.max(
                expression_fields(expression, &signals, (opcode == "poscil").then_some(controls))
                    .ok_or_else(|| {
                        invalid("Scheduled Score requires numeric or bound oscillator and envelope expressions.")
                    })?,
            );
        }
        oscillators += usize::from(opcode == "poscil");
        signals.insert(first);
    }
    Err(invalid(
        "Scheduled Score requires a direct oscillator and output.",
    ))
}

fn expression_fields(
    expression: &str,
    signals: &HashSet<&str>,
    controls: Option<&HashSet<String>>,
) -> Option<usize> {
    let mut highest = 3;
    for operand in expression.split(['+', '-', '*', '/']).map(str::trim) {
        if operand.parse::<f64>().is_ok_and(f64::is_finite)
            || signals.contains(operand)
            || controls.is_some_and(|controls| controls.contains(operand))
        {
            continue;
        }
        let field = operand.strip_prefix('p')?.parse::<usize>().ok()?;
        if !(2..=MAX_SCHEDULED_PFIELDS).contains(&field) {
            return None;
        }
        highest = highest.max(field);
    }
    Some(highest)
}
