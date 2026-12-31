use super::SnapMode;
use serde::{Deserialize, Serialize};

/// One position rounded to ticks (960 per beat), sixteenths with ticks,
/// and hundredths. Each tuple begins with a one-based bar and beat.
#[derive(Debug, PartialEq, Serialize)]
pub struct MusicalPosition {
    pub bbt: (u32, u32, u32),
    pub bbst: (u32, u32, u32, u32),
    pub bbf: (u32, u32, u32),
}

/// A time signature starting at a one-based measure.
#[derive(Retained, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeterChange {
    pub bar: u32,
    pub numerator: u32,
    pub denominator: u32,
}

impl MeterChange {
    fn scale(self) -> f64 {
        4.0 / f64::from(self.denominator)
    }
    pub(crate) fn length(self) -> f64 {
        f64::from(self.numerator) * self.scale()
    }
}

/// Cached start coordinates in Csound beats. There is always a meter at bar 1.
#[derive(Retained, Clone, Debug)]
pub(crate) struct MeterMap(Vec<(MeterChange, f64)>);

impl MeterMap {
    pub fn new(changes: Vec<MeterChange>) -> Result<Self, &'static str> {
        let initial = MeterChange {
            bar: 1,
            numerator: 4,
            denominator: 4,
        };
        let mut meters = std::collections::BTreeMap::from([(1, initial)]);
        for change in changes {
            if change.bar == 0 || change.numerator == 0 || change.denominator == 0 {
                return Err("meter bar, numerator and denominator must be positive");
            }
            // Like MeterMap.add, the last change supplied at a given bar wins.
            meters.insert(change.bar, change);
        }
        let mut entries = Vec::with_capacity(meters.len());
        let mut previous = initial;
        let mut start = 0.0;
        for meter in meters.into_values() {
            start += f64::from(meter.bar - previous.bar) * previous.length();
            entries.push((meter, start));
            previous = meter;
        }
        Ok(Self(entries))
    }

    pub(super) fn entries(&self) -> &[(MeterChange, f64)] {
        &self.0
    }

    /// Snaps a nonnegative finite beat to a measure boundary or a subdivision
    /// anchored at the start of its measure. Nearest ties choose the earlier point.
    pub(super) fn snap(&self, beat: f64, subdivision: Option<f64>, mode: SnapMode) -> f64 {
        // Match the tolerance used by the Electron score's snap-grid-utils.ts.
        const EPSILON: f64 = 1e-9;
        let threshold = (beat - EPSILON).max(0.);
        let index = self.0.partition_point(|(_, start)| *start <= threshold) - 1;
        let (meter, origin) = self.0[index];
        let next_change = self.0.get(index + 1);
        let last_measure = next_change.map_or(f64::INFINITY, |(next, _)| {
            f64::from(next.bar - meter.bar - 1)
        });
        let length = meter.length();
        let measure = ((threshold - origin) / length).floor().min(last_measure);
        let start = origin + measure * length;
        if !start.is_finite() {
            return beat;
        }
        if start >= threshold {
            return start;
        }
        let end = (origin + (measure + 1.) * length)
            .min(next_change.map_or(f64::INFINITY, |(_, start)| *start));

        let (previous, next) = if let Some(step) = subdivision {
            let next_index = ((threshold - start) / step).ceil().max(1.);
            // The measure boundary replaces any subdivision within its tolerance.
            let last_index = ((end - EPSILON - start) / step).ceil() - 1.;
            let previous_index = (next_index - 1.).min(last_index).max(0.);
            let previous = start + previous_index * step;
            let next = if next_index <= last_index {
                start + next_index * step
            } else {
                end
            };
            (previous, next)
        } else {
            (start, end)
        };
        let use_next = match mode {
            SnapMode::Nearest => (beat - previous).abs() > (next - beat).abs(),
            SnapMode::Floor => next <= beat + EPSILON,
        };
        if use_next { next } else { previous }
    }

    pub fn at_beat(&self, beats: f64) -> Result<MusicalPosition, &'static str> {
        if !beats.is_finite() || beats < 0.0 {
            return Err("expected a nonnegative beat");
        }
        let index = self.0.partition_point(|(_, start)| *start <= beats);
        let (meter, start) = self.0[index - 1];
        let offset = beats - start;
        let bars = (offset / meter.length()).floor();
        if bars > f64::from(u32::MAX - meter.bar) {
            return Err("bar overflow");
        }
        let bar = meter.bar + bars as u32;
        let remaining = offset - bars * meter.length();
        let units = remaining / meter.scale();
        let whole = units.floor();
        // Round hundredths directly from beats, never from the rounded tick.
        let ticks = ((remaining - whole * meter.scale()) * super::PPQ / meter.scale()).round();
        let hundredths = ((1.0 + units).fract() * 100.0).round();
        let coordinate = |beat: f64, part: f64, base: f64| {
            let beat = beat as u64 + u64::from(part >= base);
            if beat > u64::from(meter.numerator) {
                return Ok((bar.checked_add(1).ok_or("bar overflow")?, 1, 0));
            }
            Ok::<_, &'static str>((bar, beat as u32, if part >= base { 0 } else { part as u32 }))
        };
        let bbt = coordinate(whole + 1.0, ticks, super::PPQ)?;
        let (bar, beat, ticks) = bbt;
        Ok(MusicalPosition {
            bbt,
            bbst: (bar, beat, ticks / 240 + 1, ticks % 240),
            bbf: coordinate((1.0 + units).floor(), hundredths, 100.0)?,
        })
    }

    pub fn position(&self, bar: u32, beat: u32, fraction: f64) -> Result<f64, &'static str> {
        if bar == 0 || beat == 0 {
            return Err("position bar and beat start at one");
        }
        let index = self.0.partition_point(|(meter, _)| meter.bar <= bar);
        let (meter, start) = self.0[index - 1];
        if beat > meter.numerator {
            return Err("beat exceeds active meter");
        }
        Ok(start
            + f64::from(bar - meter.bar) * meter.length()
            + f64::from(beat - 1) * meter.scale()
            + fraction * meter.scale())
    }

    pub fn duration(&self, bars: u32, beats: u32, fraction: f64) -> f64 {
        let meter = self.0[0].0;
        f64::from(bars) * meter.length()
            + f64::from(beats) * meter.scale()
            + fraction * meter.scale()
    }
}
