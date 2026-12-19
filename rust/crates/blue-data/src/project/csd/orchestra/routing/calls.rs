//! Locate pseudo-opcodes in executable Csound text. Masked spans keep the
//! original byte offsets so trailing comments and inline prefixes survive.
use super::{CompileError, error};
#[derive(Default)]
pub(in crate::project) enum State {
    #[default]
    Code,
    Block,
    LongString,
    Quote,
}
impl State {
    pub(in crate::project) fn active(&mut self, line: &str) -> String {
        let mut result = String::with_capacity(line.len());
        let mut rest = line;
        while !rest.is_empty() {
            let marker = match self {
                Self::Code => {
                    if rest.starts_with(';') || rest.starts_with("//") {
                        break;
                    }
                    if rest.starts_with("/*") {
                        *self = Self::Block;
                        result.push_str("  ");
                        rest = &rest[2..];
                        continue;
                    }
                    if rest.starts_with("{{") {
                        *self = Self::LongString;
                        result.push_str("{{");
                        rest = &rest[2..];
                        continue;
                    }
                    let c = rest.chars().next().unwrap();
                    result.push(c);
                    rest = &rest[c.len_utf8()..];
                    if c == '"' {
                        *self = Self::Quote;
                    }
                    continue;
                }
                Self::Block => "*/",
                Self::LongString => "}}",
                Self::Quote => {
                    let Some(end) = quote_end(rest) else { break };
                    result.push_str(&" ".repeat(end));
                    rest = &rest[end..];
                    *self = Self::Code;
                    continue;
                }
            };
            let Some(i) = rest.find(marker) else { break };
            let end = i + marker.len();
            result.push_str(&" ".repeat(end));
            rest = &rest[end..];
            *self = Self::Code;
        }
        result
    }
}

fn quote_end(text: &str) -> Option<usize> {
    let mut escape = false;
    for (i, c) in text.char_indices() {
        if escape {
            escape = false;
        } else if c == '\\' {
            escape = true;
        } else if c == '"' {
            return Some(i + 1);
        }
    }
    None
}

/// The mask and literal text refer to the same line. Keep leading comments
/// and UTF-8 offsets intact when extracting the pseudo-opcode arguments.
pub(in crate::project) fn output_text<'a>(line: &'a str, active: &str) -> Option<&'a str> {
    let prefix = active.trim_start();
    let suffix = prefix.strip_prefix("blueMixerOut")?;
    if suffix.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_') {
        return None;
    }
    Some(line[active.len() - suffix.len()..].trim_end())
}

pub(in crate::project) fn output_arguments(
    text: &str,
) -> Result<(Vec<String>, &str), CompileError> {
    let mut body = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if rest.starts_with(';') || rest.starts_with("//") {
            break;
        }
        if let Some(comment) = rest.strip_prefix("/*") {
            let Some(i) = comment.find("*/") else { break };
            let end = i + 4;
            body.push_str(&" ".repeat(rest[..end].encode_utf16().count()));
            rest = &rest[end..];
            continue;
        }
        let len = if let Some(quoted) = rest.strip_prefix('"') {
            1 + quote_end(quoted).ok_or_else(|| error("Unterminated mixer string."))?
        } else {
            rest.chars().next().unwrap().len_utf8()
        };
        body.push_str(&rest[..len]);
        rest = &rest[len..];
    }
    let mut depth = 0usize;
    let mut commas = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut first_end = None;
    for (i, c) in body.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| error("Unbalanced mixer argument."))?;
                if depth == 0 && first_end.is_none() {
                    first_end = Some(i + 1);
                }
            }
            ',' => commas.push((i, depth)),
            _ => {}
        }
    }
    if quoted || depth != 0 {
        return Err(error("Malformed mixer argument list."));
    }
    let wrapped = body.trim_start().starts_with('(') && first_end == Some(body.trim_end().len());
    let mut start = if wrapped {
        body.len() - body.trim_start().len() + 1
    } else {
        0
    };
    let end = if wrapped {
        body.trim_end().len() - 1
    } else {
        body.len()
    };
    let mut args = Vec::new();
    for (i, d) in commas {
        if d == usize::from(wrapped) {
            args.push(body[start..i].to_owned());
            start = i + 1;
        }
    }
    args.push(body[start..end].to_owned());
    Ok((args, rest))
}
