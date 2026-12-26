//! Authoring coordinates and their inspector presentation.
use super::time_for_beat;
use crate::project::EditError;
use crate::time::{
    MeterChange, TimeContext, TimeDuration, TimeInput, TimePosition, TimeValue, format_smpte,
    parse_smpte,
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTimeBase {
    Beats,
    Bbt,
    Bbst,
    Bbf,
    Time,
    Seconds,
    Smpte,
    Frame,
}

impl ObjectTimeBase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Beats => "BEATS",
            Self::Bbt => "BBT",
            Self::Bbst => "BBST",
            Self::Bbf => "BBF",
            Self::Time => "TIME",
            Self::Seconds => "SECONDS",
            Self::Smpte => "SMPTE",
            Self::Frame => "FRAME",
        }
    }
}

impl From<TimeValue> for ObjectTimeBase {
    fn from(value: TimeValue) -> Self {
        match value {
            TimeValue::Beats(_) => Self::Beats,
            TimeValue::Bbt(..) => Self::Bbt,
            TimeValue::Bbst(..) => Self::Bbst,
            TimeValue::Bbf(..) => Self::Bbf,
            TimeValue::Time(..) => Self::Time,
            TimeValue::Seconds(_) => Self::Seconds,
            TimeValue::Frame(_) => Self::Frame,
        }
    }
}

pub(in crate::project) fn authored_time_for_beat(
    beat: f64,
    base: &str,
    duration: bool,
    context: &TimeContext,
) -> Result<TimeValue, EditError> {
    if !beat.is_finite() || beat < 0. {
        return Err(EditError::InvalidObjectTime);
    }
    match (duration, base) {
        (true, "BBT" | "BBST" | "BBF") => musical_duration(beat, base, context),
        // Clock/frame durations are measured from the origin. Moving an object
        // does not recalculate its authored duration.
        _ => time_for_beat(beat, base, context),
    }
}

/// Musical durations use the first meter and zero-based units even when the
/// placement starts after a meter change. Decompose into authored whole and
/// fractional units without using a position's bar index.
fn musical_duration(beats: f64, base: &str, context: &TimeContext) -> Result<TimeValue, EditError> {
    encode_musical_duration(beats, base, context.meter_starts()[0].0, false)
}

/// Construct the meter-at-onset candidate used by Electron's meter edit.
/// A duration is still decoded in the initial meter, so the caller must
/// check whether this candidate actually preserves the original span.
pub(in crate::project) fn meter_edit_duration(
    beats: f64,
    base: &str,
    onset: f64,
    context: &TimeContext,
) -> Result<TimeValue, EditError> {
    let meters = context.meter_starts();
    let slot = meters
        .partition_point(|(_, start)| *start <= onset.max(0.))
        .saturating_sub(1);
    encode_musical_duration(beats, base, meters[slot].0, true)
}

fn encode_musical_duration(
    beats: f64,
    base: &str,
    meter: MeterChange,
    carry_fraction: bool,
) -> Result<TimeValue, EditError> {
    let per_bar = f64::from(meter.numerator);
    let scaled = beats * f64::from(meter.denominator) / 4.;
    let bars = (scaled / per_bar).floor();
    if !bars.is_finite() || bars > f64::from(u32::MAX) {
        return Err(EditError::InvalidPlacementBounds);
    }
    let local = (scaled - bars * per_bar).clamp(0., per_bar);
    let unit = local.floor();
    let parts = if base == "BBF" { 100. } else { 960. };
    let mut fraction = ((local - unit) * parts).round() as u32;
    let mut bars = bars as u32;
    let mut units = unit as u64;
    if (carry_fraction || base == "BBST") && fraction == parts as u32 {
        units += 1;
        fraction = 0;
    } else {
        // Electron caps BBT ticks and BBF hundredths within the final beat.
        fraction = fraction.min(parts as u32 - 1);
    }
    if units >= u64::from(meter.numerator) {
        bars = bars
            .checked_add(1)
            .ok_or(EditError::InvalidPlacementBounds)?;
        units = 0;
    }
    let units = units as u32;
    Ok(match base {
        "BBF" => TimeValue::Bbf(bars, units, fraction),
        "BBT" => TimeValue::Bbt(bars, units, fraction),
        _ => TimeValue::Bbst(bars, units, fraction / 240, fraction % 240),
    })
}

pub(in crate::project) fn format_object_time(
    beats: f64,
    base: ObjectTimeBase,
    duration: bool,
    context: &TimeContext,
    smpte_rate: &str,
) -> Result<String, EditError> {
    let actual_base = if base == ObjectTimeBase::Smpte {
        ObjectTimeBase::Seconds
    } else {
        base
    };
    let value = authored_time_for_beat(beats, actual_base.as_str(), duration, context)
        .map_err(|_| EditError::InvalidObjectTime)?;
    Ok(match value {
        TimeValue::Beats(beats) => display_decimal(beats, 4),
        TimeValue::Bbt(bar, beat, ticks) => format!("{bar}.{beat}.{ticks}"),
        TimeValue::Bbst(bar, beat, sixteenth, ticks) => format!("{bar}.{beat}.{sixteenth}.{ticks}"),
        TimeValue::Bbf(bar, beat, hundredths) => format!("{bar}.{beat}.{hundredths:02}"),
        TimeValue::Time(h, m, s, ms) => format!("{h}:{m:02}:{s:02}.{ms:03}"),
        TimeValue::Seconds(seconds) if base == ObjectTimeBase::Smpte => {
            // A delayed first tempo point can lose low bits on the return
            // trip from TIME to beats to seconds. Recover a whole millisecond
            // only when it maps to this exact beat, preserving subframe inputs.
            let rounded = (seconds * 1000.).round() / 1000.;
            let seconds = if context.tempo.seconds_to_beats(rounded) == beats {
                rounded
            } else {
                seconds
            };
            format_smpte(seconds, smpte_rate).map_err(|_| EditError::InvalidObjectTime)?
        }
        TimeValue::Seconds(seconds) => display_decimal(seconds, 6),
        TimeValue::Frame(frames) => frames.to_string(),
    })
}

fn display_decimal(value: f64, places: usize) -> String {
    let fixed = format!("{value:.places$}");
    fixed.trim_end_matches('0').trim_end_matches('.').into()
}

pub(in crate::project) fn parse_object_time(
    text: &str,
    base: ObjectTimeBase,
    duration: bool,
    context: &TimeContext,
    smpte_rate: &str,
) -> Result<f64, EditError> {
    let text = text.trim();
    let invalid = EditError::InvalidObjectTime;
    let value = match base {
        ObjectTimeBase::Beats => TimeValue::Beats(decimal(text).ok_or(invalid)?),
        ObjectTimeBase::Seconds => TimeValue::Seconds(decimal(text).ok_or(invalid)?),
        ObjectTimeBase::Frame => TimeValue::Frame(integer(text).ok_or(invalid)?),
        ObjectTimeBase::Time => TimeValue::Seconds(clock_seconds(text).ok_or(invalid)?),
        ObjectTimeBase::Smpte => {
            // TIME stores whole milliseconds. Rounding a typed frame down
            // can put it in the preceding frame (e.g. 2/24 s becomes 83 ms).
            let seconds = parse_smpte(text, smpte_rate).map_err(|_| invalid)?;
            let millis = seconds * 1000.;
            let nearest = millis.round();
            let ms = if (millis - nearest).abs() <= 8. * f64::EPSILON * millis.max(1.) {
                nearest
            } else {
                millis.ceil()
            };
            TimeValue::Seconds(ms / 1000.)
        }
        _ => musical_time(text, base).ok_or(invalid)?,
    };
    let input = if duration {
        TimeInput::Duration(TimeDuration(value))
    } else {
        TimeInput::Position(TimePosition(value))
    };
    context
        .resolve(input, None)
        .map(|resolved| resolved.beats)
        .map_err(|_| invalid)
}

fn integer<T: std::str::FromStr>(text: &str) -> Option<T> {
    let text = text.trim();
    text.bytes()
        .all(|ch| ch.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

fn decimal(text: &str) -> Option<f64> {
    let number: f64 = text.parse().ok()?;
    (number.is_finite() && !number.is_sign_negative()).then_some(number)
}

fn clock_seconds(text: &str) -> Option<f64> {
    let (leading, seconds) = text.rsplit_once(':')?;
    let (hours, minutes): (u32, u32) = match leading.split_once(':') {
        Some((h, m)) => {
            let minutes = integer(m)?;
            (minutes < 60).then_some((integer(h)?, minutes))?
        }
        None => (0, integer(leading)?),
    };
    // Both H:MM:SS.mmm and M:SS.mmm are accepted.
    let whole = match seconds.split_once('.') {
        None => seconds,
        Some((whole, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|c| c.is_ascii_digit()) =>
        {
            whole
        }
        Some(_) => return None,
    };
    if !(1..=2).contains(&whole.len())
        || !whole.bytes().all(|c| c.is_ascii_digit())
        || leading.contains(char::is_whitespace)
    {
        return None;
    }
    let seconds = decimal(seconds)?;
    (seconds < 60.).then_some(f64::from(hours) * 3600. + f64::from(minutes) * 60. + seconds)
}

fn musical_time(text: &str, base: ObjectTimeBase) -> Option<TimeValue> {
    let mut parts = text.split('.');
    let bar = integer(parts.next()?)?;
    let beat = integer(parts.next()?)?;
    let value = match base {
        ObjectTimeBase::Bbt => TimeValue::Bbt(bar, beat, integer(parts.next().unwrap_or("0"))?),
        ObjectTimeBase::Bbst => TimeValue::Bbst(
            bar,
            beat,
            integer(parts.next()?)?,
            integer(parts.next().unwrap_or("0"))?,
        ),
        ObjectTimeBase::Bbf => {
            let digits = parts.next().unwrap_or("0").trim();
            if !digits.bytes().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            let hundredths = (decimal(&format!("0.{digits}"))? * 100.).round() as u32;
            // The input fraction may round onto the next beat. Resolve that
            // coordinate before applying the model's normal BBF quantization.
            if hundredths == 100 {
                TimeValue::Bbt(bar, beat, 960)
            } else {
                TimeValue::Bbf(bar, beat, hundredths)
            }
        }
        _ => return None,
    };
    parts.next().is_none().then_some(value)
}
