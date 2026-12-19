//! Reversible tuning changes and the Scala interval format.
//! See https://www.huygens-fokker.org/scala/scl_format.html.
use super::super::tuning::cents_ratio;
use super::{Action, ChangeKind, EditError, Piano, PianoRollAction, PianoRollEdit, Scale};
use crate::project::xml::valid_text;
use std::mem;

const MAX_SCALE_BYTES: usize = 1024 * 1024;
const MAX_INTERVALS: usize = 4096;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

pub(super) fn swap(
    piano: &mut Piano,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let replacement = match &mut action.0 {
        Action::Edit(PianoRollEdit::ImportScale { text }) => parse(text)?,
        Action::Edit(PianoRollEdit::ResetScale {}) => Scale::default(),
        Action::RestoreScale(scale) => {
            mem::swap(&mut piano.scale, scale);
            return Ok(Some(ChangeKind::PianoRoll));
        }
        _ => unreachable!("piano roll tuning operation"),
    };
    if replacement == piano.scale {
        return Ok(None);
    }
    action.0 = Action::RestoreScale(mem::replace(&mut piano.scale, replacement));
    Ok(Some(ChangeKind::PianoRoll))
}

fn parse(text: &str) -> Result<Scale, EditError> {
    if text.len() > MAX_SCALE_BYTES {
        return Err(EditError::PianoRollScaleTextLimit);
    }
    if !valid_text(text) {
        return Err(EditError::InvalidProjectText);
    }

    // Blue's data parser keeps the description line even when it is empty.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = text.replace("\r\n", "\n");
    let mut records = normalized
        .split(['\r', '\n'])
        .filter(|line| !line.trim_start_matches(scala_whitespace).starts_with('!'));
    let name = records.next().unwrap_or_default();
    let count_record = records
        .next()
        .unwrap_or_default()
        .trim_matches(scala_whitespace);
    let count = count_record
        .parse::<usize>()
        .ok()
        .filter(|count| {
            count_record.bytes().all(|byte| byte.is_ascii_digit())
                && (1..=MAX_INTERVALS).contains(count)
        })
        .ok_or(EditError::InvalidScalaIntervalCount)?;
    if records.clone().nth(count - 1).is_none() {
        return Err(EditError::InvalidScalaIntervalCount);
    }

    let mut ratios = Vec::with_capacity(count + 1);
    ratios.push(1.);
    for line in records.take(count) {
        let token = line
            .trim_start_matches(scala_whitespace)
            .split(scala_whitespace)
            .next()
            .unwrap_or_default();
        ratios.push(interval(token)?);
    }
    // The final interval repeats the scale. Only implicit unison and the
    // preceding intervals occupy degrees within that period.
    let octave = ratios.pop().expect("Scala count is positive");
    Ok(Scale {
        name: name.into(),
        octave,
        ratios,
        ..Scale::default()
    })
}

fn scala_whitespace(ch: char) -> bool {
    ch == '\u{feff}' || (ch.is_whitespace() && ch != '\u{85}')
}

fn interval(token: &str) -> Result<f64, EditError> {
    let ratio = if token.contains('.') {
        let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
        let (whole, fraction) = unsigned
            .split_once('.')
            .ok_or(EditError::InvalidScalaCents)?;
        if (whole.is_empty() && fraction.is_empty())
            || !whole.bytes().all(|byte| byte.is_ascii_digit())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(EditError::InvalidScalaCents);
        }
        let cents = token
            .parse::<f64>()
            .map_err(|_| EditError::InvalidScalaCents)?;
        cents_ratio(cents)
    } else {
        let (numerator, denominator) = token.split_once('/').unwrap_or((token, "1"));
        safe_integer(numerator)? / safe_integer(denominator)?
    };
    if !ratio.is_finite() || ratio <= 0. {
        return Err(EditError::InvalidScalaInterval);
    }
    Ok(ratio)
}

fn safe_integer(digits: &str) -> Result<f64, EditError> {
    digits
        .parse::<u64>()
        .ok()
        .filter(|value| {
            digits.bytes().all(|byte| byte.is_ascii_digit())
                && (1..=MAX_SAFE_INTEGER).contains(value)
        })
        .map(|value| value as f64)
        .ok_or(EditError::InvalidScalaRatio)
}
