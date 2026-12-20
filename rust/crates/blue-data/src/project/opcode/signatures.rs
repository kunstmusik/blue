//! Validate authored declaration fields and compare callable types independently
//! of declaration style, whitespace, argument spelling and default values.
//! Classic declaration types and identifiers follow the Csound 7 manual:
//! https://csound.com/manual/opcodes/opcode/
use super::Opcode;
use std::collections::HashSet;

// Keep output validation aligned with the existing modern CSD formatter.
const MODERN_OUTPUT_TYPES: &str = "akiSfoj";
// Both styles support the explicit input types and optional rate modifiers.
const INPUT_TYPES: &str = "akiSfKoOpPVjJ";
const CLASSIC_OUTPUT_TYPES: &str = "akiSfK";

pub(super) fn identifier(name: &str) -> bool {
    name.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub(super) fn opcode_name(name: &str) -> bool {
    identifier(name) && !matches!(name, "instr" | "endin" | "opcode" | "endop" | "declare")
}

pub(super) fn prepare_inputs(modern: bool, value: &str) -> Option<String> {
    let value = single_line(value)?;
    input_types(modern, value)?;
    match (modern, value) {
        (false, "" | "void") => Some("0".into()),
        (true, "void") => Some(String::new()),
        _ => Some(value.into()),
    }
}

fn single_line(value: &str) -> Option<&str> {
    (!value.contains(['\n', '\r'])).then(|| value.trim())
}

pub(super) type Types = Vec<(char, bool)>;

fn packed_types(mut value: &str, allowed: &str) -> Option<Types> {
    let mut tokens = Vec::new();
    while let Some(ch) = value.chars().next() {
        if !allowed.contains(ch) {
            return None;
        }
        value = &value[ch.len_utf8()..];
        let array = value.starts_with("[]");
        if array {
            value = &value[2..];
        }
        tokens.push((ch, array));
    }
    Some(tokens)
}

// Csound also accepts quoted Classic lists. Normalize for comparison
// without rewriting a project's authored spelling.
fn declaration(modern: bool, value: &str) -> Option<&str> {
    let value = single_line(value)?;
    if !modern && value.starts_with('"') {
        let inner = value.strip_prefix('"')?.strip_suffix('"')?;
        return (!inner.is_empty()).then_some(inner);
    }
    Some(value)
}

pub(super) fn output_types(modern: bool, value: &str) -> Option<Types> {
    let value = declaration(modern, value)?;
    if matches!(value, "" | "0" | "void") || (modern && value == "()") {
        return Some(vec![]);
    }
    if !modern {
        return packed_types(value, CLASSIC_OUTPUT_TYPES);
    }
    let mut tokens = Vec::new();
    if let Some(inner) = value
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
    {
        // A parenthesized tuple is rendered as one type per comma-separated item.
        for item in inner.split(',') {
            let token = packed_types(item.trim(), MODERN_OUTPUT_TYPES)?;
            if token.len() != 1 {
                return None;
            }
            tokens.extend(token);
        }
    } else {
        for item in value.split(',') {
            let item = item.trim();
            if item.is_empty() {
                return None;
            }
            for word in item.split_whitespace() {
                tokens.extend(packed_types(word, MODERN_OUTPUT_TYPES)?);
            }
        }
    }
    Some(tokens)
}

pub(super) fn input_types(modern: bool, value: &str) -> Option<Types> {
    let value = declaration(modern, value)?;
    if !modern {
        return match value {
            "" | "0" | "void" => Some(vec![]),
            _ => packed_types(value, INPUT_TYPES),
        };
    }
    if matches!(value, "" | "void") {
        return Some(vec![]);
    }
    let mut names = HashSet::new();
    modern_inputs(value)?
        .into_iter()
        .map(|arg| {
            let (name, types) = modern_argument(arg)?;
            names.insert(name).then_some(types)
        })
        .collect()
}

pub(super) fn modern_argument(value: &str) -> Option<(&str, (char, bool))> {
    let (declaration, default) = value
        .split_once('=')
        .map_or((value, None), |(left, right)| (left, Some(right.trim())));
    if default.is_some_and(|value| value.is_empty() || value.starts_with('=')) {
        return None;
    }
    let declaration = declaration.trim();
    let (variable, annotated) = if let Some((name, annotation)) = declaration.split_once(':') {
        (name, Some(annotation.trim()))
    } else if let Some((annotation, name)) = declaration.split_once(char::is_whitespace) {
        (name, Some(annotation))
    } else {
        (declaration, None)
    };
    let variable = variable.trim();
    let array = variable.ends_with("[]");
    let name = variable.strip_suffix("[]").unwrap_or(variable);
    if !identifier(name) {
        return None;
    }
    if let Some(annotation) = annotated {
        let tokens = packed_types(annotation, INPUT_TYPES)?;
        let [token] = tokens.as_slice() else {
            return None;
        };
        return Some((name, (token.0, token.1 || array)));
    }
    let rate = name.chars().next()?;
    "akiSf".contains(rate).then_some((name, (rate, array)))
}

pub(super) fn modern_inputs(value: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut closing = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '(' => closing.push(')'),
            '[' => closing.push(']'),
            '{' => closing.push('}'),
            ')' | ']' | '}' if closing.pop() != Some(ch) => return None,
            ',' if closing.is_empty() => {
                parts.push(&value[start..index]);
                start = index + 1;
            }
            ';' | '#' => return None,
            '/' if value[index..].starts_with("//") || value[index..].starts_with("/*") => {
                return None;
            }
            _ => {}
        }
    }
    if quoted || !closing.is_empty() {
        return None;
    }
    parts.push(&value[start..]);
    Some(parts)
}

fn equivalent(first: &str, second: &str, a: Option<Types>, b: Option<Types>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        (None, None) => first == second,
        _ => false,
    }
}

pub(super) fn callable_changed(before: &Opcode, after: &Opcode) -> bool {
    !equivalent(
        &before.inputs,
        &after.inputs,
        input_types(before.modern, &before.inputs),
        input_types(after.modern, &after.inputs),
    ) || !equivalent(
        &before.outputs,
        &after.outputs,
        output_types(before.modern, &before.outputs),
        output_types(after.modern, &after.outputs),
    )
}

/// Existing callers may omit an argument that previously had a default even
/// when the old and new type lists denote the same overload.
pub(super) fn removed_default(before: &Opcode, after: &Opcode) -> bool {
    if !before.modern || before.inputs == after.inputs {
        return false;
    }
    match (modern_inputs(&before.inputs), modern_inputs(&after.inputs)) {
        (Some(before), Some(after)) => before
            .into_iter()
            .zip(after)
            .any(|(old, new)| old.contains('=') && !new.contains('=')),
        _ => false,
    }
}

pub(super) fn same_callable(a: &Opcode, b: &Opcode) -> bool {
    let a_inputs = input_types(a.modern, &a.inputs);
    let a_outputs = output_types(a.modern, &a.outputs);
    // Historical incomplete fields remain editable, but cannot be conflated
    // with an inferred signature from the other style.
    if a_inputs.is_none() || a_outputs.is_none() {
        return a.modern == b.modern && a.inputs == b.inputs && a.outputs == b.outputs;
    }
    a_inputs == input_types(b.modern, &b.inputs) && a_outputs == output_types(b.modern, &b.outputs)
}
