//! Convert the declaration and one simple binding statement. Electron's
//! source formatting is the behavioral reference. Csound 7 uses different
//! parameter passing for the two styles, so reject evident input writes.
use super::{
    Opcode,
    names::mask_inactive,
    signatures::{Types, identifier, input_types, modern_argument, modern_inputs, output_types},
};
use crate::project::EditError;

const SIGNATURE: EditError = EditError::UnsupportedProjectOpcodeConversionSignature;
const DEFAULT: EditError = EditError::UnsupportedProjectOpcodeConversionDefault;
const XIN: EditError = EditError::UnsupportedProjectOpcodeConversionXin;
const INPUT_WRITE: EditError = EditError::UnsupportedProjectOpcodeConversionInputWrite;

pub(super) fn convert(udo: &Opcode) -> Result<Opcode, EditError> {
    let inputs = input_types(udo.modern, &udo.inputs).ok_or(SIGNATURE)?;
    let outputs = output_types(udo.modern, &udo.outputs).ok_or(SIGNATURE)?;
    let modern = !udo.modern;
    // Classic K initializes a k-rate input. Modern Csound has no :K
    // parameter annotation with that behavior.
    if modern && inputs.iter().any(|&(rate, _)| rate == 'K') {
        return Err(SIGNATURE);
    }
    let converted_outputs = if outputs.is_empty() {
        if modern { "void".into() } else { "0".into() }
    } else {
        types_text(&outputs, if modern { ", " } else { "" })
    };
    if output_types(modern, &converted_outputs).as_ref() != Some(&outputs) {
        return Err(SIGNATURE);
    }
    let active = conversion_code(&udo.code)?;
    let (converted_inputs, code) = if modern {
        to_modern(&udo.code, &active, &inputs)?
    } else {
        check_classic_xout(&active, &udo.inputs, &outputs)?;
        to_classic(&udo.inputs, &udo.code, &active, &inputs)?
    };
    if input_types(modern, &converted_inputs).as_ref() != Some(&inputs) {
        return Err(SIGNATURE);
    }

    Ok(Opcode {
        modern,
        name: udo.name.clone(),
        outputs: converted_outputs,
        inputs: converted_inputs,
        code,
        comments: udo.comments.clone(),
    })
}

fn conversion_code(body: &str) -> Result<String, EditError> {
    let mut multiline = false;
    let active = mask_inactive(body, extended_string, |literal| {
        multiline |= literal.contains(&b'\n') || literal.contains(&b'\r');
    });
    if multiline {
        return Err(EditError::UnsupportedProjectOpcodeConversionMultilineString);
    }
    Ok(active)
}

// Both extended Csound string forms nest their own delimiter pairs.
// The new declaration formatter indents physical lines within the body.
pub(super) fn extended_string(tail: &[u8], previous: Option<u8>) -> Option<usize> {
    let (open, close) = if tail.starts_with(b"{{") {
        (b"{{", b"}}")
    } else if tail.starts_with(b"R{")
        && !previous.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
    {
        (b"R{", b"}R")
    } else {
        return None;
    };
    let mut depth = 1;
    let mut end = 2;
    while let Some(pair) = tail.get(end..end + 2) {
        if pair == open {
            depth += 1;
            end += 2;
        } else if pair == close {
            depth -= 1;
            end += 2;
            if depth == 0 {
                return Some(end);
            }
        } else {
            end += 1;
        }
    }
    Some(tail.len())
}

fn types_text(types: &Types, separator: &str) -> String {
    types
        .iter()
        .map(|ty| type_text(*ty))
        .collect::<Vec<_>>()
        .join(separator)
}

fn type_text((rate, array): (char, bool)) -> String {
    if array {
        format!("{rate}[]")
    } else {
        rate.to_string()
    }
}

fn to_modern(body: &str, active: &str, types: &Types) -> Result<(String, String), EditError> {
    let mut offset = 0;
    let mut binding = None;
    let mut preceding_code = false;
    for code in active.split_inclusive('\n') {
        let start = offset;
        offset += code.len();
        if code.split(token_separator).any(|token| token == "xin") {
            let raw = &body[start..offset];
            if binding.is_some() || preceding_code || raw != code {
                return Err(XIN);
            }
            let declaration = code.trim_end().strip_suffix("xin").ok_or(XIN)?;
            if !declaration.ends_with(char::is_whitespace) {
                return Err(XIN);
            }
            binding = Some((start, offset, declaration.trim()));
        }
        preceding_code |= !code.trim().is_empty();
    }

    let (declaration, code) = match binding {
        Some((start, end, arguments)) if !types.is_empty() => {
            let variables: Vec<_> = arguments.split(',').map(str::trim).collect();
            if variables.len() != types.len() {
                return Err(XIN);
            }
            let mut modern_args = Vec::with_capacity(types.len());
            let mut names = Vec::with_capacity(types.len());
            for (variable, &ty) in variables.into_iter().zip(types) {
                let name = variable.strip_suffix("[]").unwrap_or(variable);
                if !identifier(name) || names.contains(&name) || !classic_variable(name, ty.0) {
                    return Err(XIN);
                }
                if variable.ends_with("[]") != ty.1 {
                    return Err(XIN);
                }
                names.push(name);
                if name.starts_with(ty.0) {
                    modern_args.push(variable.to_owned());
                } else {
                    modern_args.push(format!("{name}:{}", type_text(ty)));
                }
            }
            if writes_input(&active[end..], &names) {
                return Err(INPUT_WRITE);
            }
            let code = format!("{}{}", &body[..start], &body[end..]);
            (modern_args.join(", "), code)
        }
        None if types.is_empty() => (String::new(), body.into()),
        _ => return Err(XIN),
    };
    Ok((declaration, code.trim_start_matches('\n').into()))
}

fn to_classic(
    arguments: &str,
    body: &str,
    active: &str,
    types: &Types,
) -> Result<(String, String), EditError> {
    if active.split(token_separator).any(|token| token == "xin") {
        return Err(XIN);
    }
    let cleaned = body.trim_start_matches('\n');
    if types.is_empty() {
        return Ok(("0".into(), cleaned.into()));
    }
    let mut variables = Vec::with_capacity(types.len());
    let mut names = Vec::with_capacity(types.len());
    for declaration in modern_inputs(arguments).ok_or(SIGNATURE)? {
        if declaration.contains('=') {
            return Err(DEFAULT);
        }
        let (name, ty) = modern_argument(declaration).ok_or(SIGNATURE)?;
        if !classic_variable(name, ty.0) {
            return Err(SIGNATURE);
        }
        variables.push(if ty.1 {
            format!("{name}[]")
        } else {
            name.to_owned()
        });
        names.push(name);
    }
    if writes_input(active, &names) {
        return Err(INPUT_WRITE);
    }
    Ok((
        types_text(types, ""),
        format!("{}\txin\n{cleaned}", variables.join(", ")),
    ))
}

fn check_classic_xout(active: &str, inputs: &str, types: &Types) -> Result<(), EditError> {
    let mut statements = active.match_indices("xout").filter(|&(offset, name)| {
        !active[..offset].ends_with(|ch| !token_separator(ch))
            && !active[offset + name.len()..].starts_with(|ch| !token_separator(ch))
    });
    let Some((offset, name)) = statements.next() else {
        return Ok(());
    };
    let diagnostic = EditError::UnsupportedProjectOpcodeConversionXout;
    if statements.next().is_some() {
        return Err(diagnostic);
    }
    // Recognize obvious types in a simple argument list. Full expression
    // inference belongs to Csound.
    let tail = &active[offset + name.len()..];
    let args = tail.lines().next().unwrap_or_default().trim();
    let args = if let Some(paren) = args.strip_prefix('(') {
        let Some(inner) = paren.strip_suffix(')') else {
            return Ok(());
        };
        inner
    } else {
        args.strip_prefix(',').unwrap_or(args)
    };
    let Some(args) = modern_inputs(args) else {
        return Ok(());
    };
    if args.into_iter().zip(types).any(|(argument, &expected)| {
        let Some(actual) = return_type(argument, active, inputs) else {
            return false;
        };
        actual != expected && !(actual == ('i', false) && expected == ('k', false))
    }) {
        return Err(diagnostic);
    }
    Ok(())
}

fn return_type(argument: &str, active: &str, inputs: &str) -> Option<(char, bool)> {
    let argument = argument.trim();
    if argument.parse::<f64>().is_ok() {
        return Some(('i', false));
    }
    if !identifier(argument) {
        return None;
    }
    if let Some((_, ty)) = modern_inputs(inputs)?
        .into_iter()
        .filter_map(modern_argument)
        .find(|&(name, _)| name == argument)
    {
        return Some((variable_rate(ty.0), ty.1));
    }
    let mut inferred_array = false;
    for (offset, name) in active.match_indices(argument) {
        if active[..offset].ends_with(|ch| !token_separator(ch)) {
            continue;
        }
        let tail = &active[offset + name.len()..];
        inferred_array |= tail.trim_start().starts_with("[]");
        if let Some(annotation) = tail.strip_prefix(':') {
            let ty = annotation.split(token_separator).next()?;
            let mut chars = ty.chars();
            if let Some(rate) = chars.next()
                && chars.next().is_none()
            {
                return Some((rate, annotation[ty.len()..].trim_start().starts_with("[]")));
            }
        }
    }
    let name = argument.strip_prefix('g').unwrap_or(argument);
    if name
        .strip_prefix('p')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|ch| ch.is_ascii_digit()))
    {
        return Some(('i', false));
    }
    let rate = name.chars().next()?;
    "akiSf".contains(rate).then_some((rate, inferred_array))
}

fn classic_variable(name: &str, rate: char) -> bool {
    name.starts_with(variable_rate(rate))
}

fn variable_rate(rate: char) -> char {
    match rate {
        'K' | 'O' | 'P' | 'V' | 'J' => 'k',
        'o' | 'p' | 'j' => 'i',
        rate => rate,
    }
}

fn token_separator(ch: char) -> bool {
    !(ch.is_ascii_alphanumeric() || ch == '_')
}

fn writes_loop_counter(active: &str, inputs: &[&str]) -> bool {
    active.match_indices("loop").any(|(offset, _)| {
        if active[..offset].ends_with(|ch| !token_separator(ch)) {
            return false;
        }
        let call = &active[offset..];
        let name = call.split(token_separator).next().unwrap_or_default();
        if !matches!(
            name,
            "loop_lt"
                | "loop_le"
                | "loop_gt"
                | "loop_ge"
                | "looplt"
                | "loople"
                | "loopgt"
                | "loopge"
        ) {
            return false;
        }
        let tail = &call[name.len()..];
        // The registrations have both i- and k-rate suffixes. The first
        // input is writable in positional, comma, and functional calls.
        let tail = [".i", ".k", ":i", ":k"]
            .into_iter()
            .find_map(|rate| tail.strip_prefix(rate))
            .unwrap_or(tail);
        let counter = tail
            .trim_start_matches([' ', '\t', '\r', '\n', '\\', ',', '('])
            .split(token_separator)
            .next()
            .unwrap_or_default();
        inputs.contains(&counter)
    })
}

fn writes_input(active: &str, inputs: &[&str]) -> bool {
    if writes_loop_counter(active, inputs) {
        return true;
    }
    active.lines().any(|line| {
        // These statements can assign to a leading output, with multiple
        // outputs separated by commas. Stop before opcode input arguments.
        let line = line.trim_start();
        let label = line.split(token_separator).next().unwrap_or_default();
        let mut rest = line[label.len()..]
            .strip_prefix(':')
            .filter(|after| after.starts_with(char::is_whitespace))
            .map_or(line, str::trim_start);
        loop {
            let name = rest.split(token_separator).next().unwrap_or_default();
            if name.is_empty() {
                return false;
            }
            if inputs.contains(&name) {
                return true;
            }
            rest = rest[name.len()..].trim_start();
            if let Some(indexed) = rest.strip_prefix('[') {
                let Some((_, tail)) = indexed.split_once(']') else {
                    return false;
                };
                rest = tail.trim_start();
            }
            let Some(tail) = rest.strip_prefix(',') else {
                return false;
            };
            rest = tail.trim_start();
        }
    })
}
