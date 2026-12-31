//! Bounded subset of Blue's note.ts and utilities/{score,score-expression}.ts (MIT).
use super::*;

// Bound both left-associative work and recursive unary, power and grouping chains.
const MAX_EXPRESSION_BYTES: usize = 4096;
const MAX_DEPTH: usize = 48;

struct Expression<'a>(&'a str);

impl Expression<'_> {
    fn decimal(&mut self) -> Option<f64> {
        let source = self.0;
        let digits = |c: char| c.is_ascii_digit();
        self.0 = source.trim_start_matches(digits);
        if let Some(rest) = self.0.strip_prefix('.') {
            self.0 = rest.trim_start_matches(digits);
        }
        if let Some(rest) = self.0.strip_prefix(['e', 'E']) {
            self.0 = rest
                .strip_prefix(['+', '-'])
                .unwrap_or(rest)
                .trim_start_matches(digits);
        }
        numeric(&source[..source.len() - self.0.len()])
    }

    fn evaluate(&mut self, min: u8, depth: usize) -> Option<f64> {
        if depth == MAX_DEPTH {
            return None;
        }
        self.0 = self.0.trim_start();
        let mut value = if let Some(rest) = self.0.strip_prefix('(') {
            self.0 = rest;
            let result = self.evaluate(1, depth + 1)?;
            self.0 = self.0.strip_prefix(')')?;
            result
        } else if let Some(rest) = self.0.strip_prefix(['+', '-']) {
            let negative = self.0.starts_with('-');
            self.0 = rest;
            let operand = self.evaluate(3, depth + 1)?;
            if negative { -operand } else { operand }
        } else {
            self.decimal()?
        };
        loop {
            self.0 = self.0.trim_start();
            let (op, precedence) = match self.0.as_bytes() {
                [b'*', b'*', ..] => ("**", 3),
                [b'*' | b'/', ..] => (&self.0[..1], 2),
                [b'+' | b'-', ..] => (&self.0[..1], 1),
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.0 = &self.0[op.len()..];
            // Power binds on the right, including in a unary operand.
            let rhs = self.evaluate(precedence + u8::from(op != "**"), depth + 1)?;
            value = match op {
                "+" => value + rhs,
                "-" => value - rhs,
                "*" => value * rhs,
                "/" => value / rhs,
                "**" => value.powf(rhs),
                _ => unreachable!(),
            };
            if !value.is_finite() {
                return None;
            }
        }
        Some(value)
    }
}

// Match the runtime score's field capacities. Charge all materialized
// fields and payload bytes in one generation, including copied placements.
const MAX_FIELDS: usize = 32_767;

pub(super) struct FieldBudget {
    count: usize,
    bytes: usize,
}

impl FieldBudget {
    pub(super) fn new() -> Self {
        Self {
            count: 524_288,
            bytes: 16 * 1024 * 1024,
        }
    }

    pub(super) fn charge(&mut self, count: usize, bytes: usize) -> Result<(), CompileError> {
        let over = || CompileError::new(PATH, "Score exceeds the p-field work limit.");
        if count > MAX_FIELDS {
            return Err(over());
        }
        self.count = self.count.checked_sub(count).ok_or_else(over)?;
        self.bytes = self.bytes.checked_sub(bytes).ok_or_else(over)?;
        Ok(())
    }

    pub(super) fn placement(&mut self, n: &Note) -> Result<(), CompileError> {
        self.charge(
            3 + n.fields.len(),
            n.instrument.len()
                + n.p2.as_ref().map_or(0, String::len)
                + n.p3.len()
                + n.fields.iter().map(String::len).sum::<usize>(),
        )
    }

    pub(super) fn copy(&mut self, notes: &[Note]) -> Result<Vec<Note>, CompileError> {
        for n in notes {
            self.placement(n)?;
        }
        Ok(notes.to_vec())
    }
}

fn quoted_instrument(input: &str) -> Option<(&str, &str)> {
    let name = input.strip_prefix('"')?.split_once('"')?.0;
    let (token, tail) = input.split_at(name.len() + 2);
    if name.trim().is_empty()
        || name.contains('\\')
        || name.chars().any(char::is_control)
        || !(tail.is_empty() || tail.starts_with(char::is_whitespace))
    {
        return None;
    }
    Some((token, tail))
}

fn strip_comment(line: &str, named: bool) -> &str {
    // A comment delimiter inside a quoted PianoRoll instrument is part of
    // its name. Other score sources keep their existing comment grammar.
    let suffix = if named {
        line.trim_start()
            .strip_prefix('i')
            .and_then(|body| quoted_instrument(body.trim_start()))
            .map_or(line, |(_, tail)| tail)
    } else {
        line
    };
    let uncommented = suffix.split_once(';').map_or(suffix, |(head, _)| head);
    let uncommented = uncommented
        .split_once("//")
        .map_or(uncommented, |(head, _)| head);
    line[..line.len() - suffix.len() + uncommented.len()].trim()
}

fn fields(mut input: &str, named: bool, audition: bool) -> Option<Vec<String>> {
    let mut values = Vec::new();
    while !input.trim_start().is_empty() {
        if values.len() >= MAX_FIELDS {
            return None;
        }
        input = input.trim_start();
        if named && values.is_empty() && input.starts_with('"') {
            let (instrument, tail) = quoted_instrument(input)?;
            values.push(instrument.to_owned());
            input = tail;
        } else if audition && input.starts_with('"') {
            let (value, tail) = quoted_audition_field(input)?;
            values.push(value.to_owned());
            input = tail;
        } else if let Some(rest) = input.strip_prefix('[') {
            let (body, tail) = rest.split_once(']')?;
            if body.len() > MAX_EXPRESSION_BYTES
                || !(tail.is_empty() || tail.starts_with(char::is_whitespace))
            {
                return None;
            }
            let mut expr = Expression(body);
            let value = expr.evaluate(1, 0)?;
            if !expr.0.is_empty() {
                return None;
            }
            values.push(number(value));
            input = tail;
        } else {
            let (field, tail) = input.split_once(char::is_whitespace).unwrap_or((input, ""));
            values.push(field.to_owned());
            input = tail;
        }
    }
    Some(values)
}

fn quoted_audition_field(input: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    for (index, ch) in input.strip_prefix('"')?.char_indices() {
        if ch == '"' && !escaped {
            let (field, tail) = input.split_at(index + 2);
            return (tail.is_empty() || tail.starts_with(char::is_whitespace))
                .then_some((field, tail));
        }
        escaped = ch == '\\' && !escaped;
    }
    None
}

fn audition_without_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if ch == '"' && !escaped {
            quoted = !quoted;
        } else if !quoted && (ch == ';' || line[index..].starts_with("//")) {
            return line[..index].trim();
        }
        escaped = quoted && ch == '\\' && !escaped;
    }
    line.trim()
}

// Keep a simple, dot-terminated Csound macro reference literal. Only Csound
// resolves macros, and numeric processors must still reject unresolved fields.
pub(super) fn valid_field(text: &str) -> bool {
    if numeric(text).is_some() {
        return true;
    }
    text.strip_prefix('$')
        .and_then(|s| s.strip_suffix('.'))
        .is_some_and(|name| {
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

pub(super) fn symbolic_instrument(token: &str) -> bool {
    token.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.$:-".contains(&b))
}

fn same_instrument(a: &str, b: &str) -> bool {
    // Self targets are literal until the Machine has parsed all notes.
    a == b
        || (!a.contains("<MACHINE_ID>")
            && !b.contains("<MACHINE_ID>")
            && !a.starts_with('"')
            && !b.starts_with('"')
            && !symbolic_instrument(a)
            && !symbolic_instrument(b)
            && a.starts_with('-') == b.starts_with('-')
            && instrument_id(a) == instrument_id(b))
}

fn self_target(token: &str) -> bool {
    token
        .strip_prefix('-')
        .unwrap_or(token)
        .strip_prefix("<MACHINE_ID>")
        .is_some_and(|suffix| {
            suffix.is_empty()
                || suffix.strip_prefix('.').is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                })
        })
}

// Objective duration considers only authored note statements, as Electron's
// getNotes does. This reader does not evaluate Csound directives or macros.
pub(super) fn objective_score(text: &str) -> String {
    let mut notes = String::new();
    let mut statement = None;
    let mut quoted = false;
    let mut cursor = 0;
    while cursor < text.len() {
        let tail = &text[cursor..];
        let ch = tail.chars().next().expect("nonempty suffix");
        if !quoted && (ch == ';' || tail.starts_with("//")) {
            cursor += tail.find('\n').map_or(tail.len(), |line| line + 1);
        } else if !quoted && tail.starts_with("/*") {
            let end = tail[2..].find("*/").map_or(tail.len(), |close| close + 4);
            cursor += end;
            if !tail[..end].contains('\n') {
                continue;
            }
        } else if ch == '\n' {
            cursor += 1;
            if text
                .as_bytes()
                .get(cursor)
                .is_some_and(|next| matches!(*next, b'0'..=b'9' | b'.' | b'"'))
            {
                if statement == Some('i') {
                    notes.push(' ');
                }
                continue;
            }
        } else {
            let len = if quoted
                && ch == '\\'
                && tail
                    .as_bytes()
                    .get(1)
                    .is_some_and(|next| matches!(*next, b'"' | b'\\'))
            {
                2
            } else {
                if ch == '"' {
                    quoted = !quoted;
                }
                ch.len_utf8()
            };
            if ch > ' ' && statement.is_none() {
                statement = Some(ch);
            }
            if statement == Some('i') {
                notes.push_str(&tail[..len]);
            }
            cursor += len;
            continue;
        }
        if statement == Some('i') {
            notes.push('\n');
        }
        statement = None;
        quoted = false;
    }
    notes
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InstrumentSyntax {
    Numeric,
    Machine,
    PianoRoll,
    PianoAudition,
    Track,
    ObjectiveDuration,
}

impl FieldBudget {
    pub(super) fn parse(&mut self, text: &str) -> Result<Vec<Note>, CompileError> {
        self.parse_score(text, InstrumentSyntax::Numeric)
    }

    pub(super) fn parse_score(
        &mut self,
        text: &str,
        syntax: InstrumentSyntax,
    ) -> Result<Vec<Note>, CompileError> {
        let named = matches!(
            syntax,
            InstrumentSyntax::PianoRoll
                | InstrumentSyntax::PianoAudition
                | InstrumentSyntax::Track
                | InstrumentSyntax::ObjectiveDuration
        );
        let quoted_fields = matches!(
            syntax,
            InstrumentSyntax::PianoAudition | InstrumentSyntax::ObjectiveDuration
        );
        let mut notes: Vec<Note> = Vec::new();
        let mut relative = false;
        for (index, line) in text.lines().enumerate() {
            let line = if quoted_fields {
                audition_without_comment(line)
            } else {
                strip_comment(line, named)
            };
            if line.is_empty() {
                continue;
            }
            let invalid = || {
                let target = if named
                    && line
                        .strip_prefix('i')
                        .is_some_and(|body| body.trim_start().starts_with('"'))
                {
                    "a nonzero numeric instrument or quoted instrument name"
                } else {
                    "a nonzero numeric instrument"
                };
                CompileError::new(
                    PATH,
                    format!(
                        "Expected an i event with {target}, start, duration and supported p-fields on line {}.",
                        index + 1
                    ),
                )
            };
            if notes.len() == MAX_REPEAT_EVENTS {
                return Err(CompileError::new(PATH, "Score exceeds 8192 events."));
            }
            if line.len() > MAX_SCORE_EVENT_BYTES {
                return Err(CompileError::new(PATH, "Score event exceeds 16 MiB."));
            }
            let raw = fields(
                line.strip_prefix('i').ok_or_else(invalid)?,
                named,
                quoted_fields,
            )
            .ok_or_else(invalid)?;
            self.charge(raw.len(), raw.iter().map(String::len).sum())?;
            let mut tokens = raw.into_iter();
            let mut instrument = tokens.next().ok_or_else(invalid)?;
            let mut p2 = tokens.next().ok_or_else(invalid)?;
            let mut p3 = tokens.next().ok_or_else(invalid)?;
            let mut fields: Vec<_> = tokens.collect();
            if let Some(prev) = notes.last() {
                let mut copy = |value: &String| {
                    self.charge(1, value.len())?;
                    Ok::<_, CompileError>(value.clone())
                };
                // Java Note performs implicit trailing carry before replacing dots.
                if same_instrument(&prev.instrument, &instrument) {
                    for value in prev.fields.iter().skip(fields.len()) {
                        fields.push(copy(value)?);
                    }
                }
                if instrument == "." {
                    instrument = copy(&prev.instrument)?;
                }
                // A dot inherits the unexpanded plus, so advance again in this case.
                if p2 == "." {
                    p2 = if relative {
                        "+".into()
                    } else {
                        copy(prev.p2.as_ref().ok_or_else(invalid)?)?
                    };
                }
                if p3 == "." {
                    p3 = copy(&prev.p3)?;
                }
                for (i, value) in fields.iter_mut().enumerate() {
                    if value == "." {
                        *value = copy(prev.fields.get(i).ok_or_else(invalid)?)?;
                    }
                }
            }
            if !(valid_instrument(&instrument)
                || syntax == InstrumentSyntax::Machine && self_target(&instrument)
                || matches!(
                    syntax,
                    InstrumentSyntax::Track | InstrumentSyntax::ObjectiveDuration
                ) && symbolic_instrument(&instrument)
                || named && quoted_instrument(&instrument).is_some_and(|(_, tail)| tail.is_empty()))
                || !fields.iter().all(|s| {
                    valid_field(s)
                        || quoted_fields
                            && quoted_audition_field(s).is_some_and(|(_, tail)| tail.is_empty())
                })
            {
                return Err(invalid());
            }
            relative = p2 == "+";
            let start = if relative {
                let prev = notes.last().ok_or_else(invalid)?;
                let value = finite(prev.start + prev.duration)?;
                p2 = number(value);
                value
            } else {
                numeric(&p2).ok_or_else(invalid)?
            };
            let duration = numeric(&p3).ok_or_else(invalid)?;
            notes.push(Note {
                envelope: None,
                private_instrument_target: false,
                instrument,
                p2: Some(p2),
                p3,
                start,
                duration: duration.abs(),
                tied: duration < 0.,
                fields,
            });
        }
        Ok(notes)
    }
}
