//! Project ruler marks in authored beats, using the unscaled timeline magnification.
//! Spacing and labels follow Blue's GPL-3.0-or-later Electron renderer,
//! packages/blue-app/src/renderer/components/workbench/panels/score/ColumnHeader.tsx
//! at revision 414821b75.

use blue_data::project::Transport;

const MARK_LIMIT: usize = 2048;
const TICK_INTERVALS: f64 = (MARK_LIMIT - 1) as f64;

mod piano;
pub(in crate::workbench) use piano::piano_marks;

#[derive(Debug)]
pub(in crate::workbench) struct Mark {
    pub(in crate::workbench) beat: f64,
    pub(in crate::workbench) label: Option<String>,
    pub(in crate::workbench) major: bool,
}

impl Mark {
    fn major(beat: f64, label: String) -> Self {
        Self {
            beat,
            label: Some(label),
            major: true,
        }
    }
}

pub(super) fn compute(
    t: &Transport,
    unit: &str,
    total_beats: f64,
    pixels_per_beat: f64,
) -> Vec<Mark> {
    if !total_beats.is_finite()
        || total_beats < 0.
        || !pixels_per_beat.is_finite()
        || pixels_per_beat <= 0.
    {
        return Vec::new();
    }

    match unit {
        "BBT" | "BBST" | "BBF" => measure_marks(t, total_beats, pixels_per_beat, None),
        "TIME" | "SECONDS" | "FRAME" => elapsed_marks(t, unit, total_beats, pixels_per_beat),
        "SMPTE" => smpte_marks(t, total_beats, pixels_per_beat, None),
        _ => beat_marks(total_beats, pixels_per_beat),
    }
}

fn beat_marks(total: f64, scale: f64) -> Vec<Mark> {
    let step = 2_f64.powf(-(scale / 100.).log2().floor());
    let minimum_step = 2_f64.powf((total / TICK_INTERVALS).log2().ceil());
    let step = step.max(minimum_step);
    if !step.is_finite() {
        return vec![Mark::major(0., "0".into())];
    }
    (0..MARK_LIMIT)
        .map(|i| i as f64 * step)
        .take_while(|beat| *beat <= total)
        .map(|beat| Mark::major(beat, fixed(beat, usize::from(beat.fract() != 0.))))
        .collect()
}

fn measure_marks(t: &Transport, total: f64, scale: f64, roll_start: Option<f64>) -> Vec<Mark> {
    let meters = t.ruler_meters();
    let first = meters[0].0;
    let first_bar_width = (4. / f64::from(first.denominator)) * f64::from(first.numerator) * scale;
    let show_labels = first_bar_width >= 60. && scale >= 60.;
    // Electron groups measures at low magnifications, starting with measure 1.
    let grouping = 2_f64
        .powf((60. / first_bar_width).log2().ceil())
        .clamp(1., 512.);

    let bar_at = |beat: f64| {
        let (meter, start) = meters[meters.partition_point(|&(_, start)| start <= beat) - 1];
        let length = (4. / f64::from(meter.denominator)) * f64::from(meter.numerator);
        f64::from(meter.bar) + ((beat - start) / length).floor()
    };
    let first_bar = roll_start.map_or(1., bar_at);
    let last_bar = bar_at(total);
    let grouping =
        grouping.max(2_f64.powf(((last_bar - first_bar) / TICK_INTERVALS).log2().ceil()));
    if !grouping.is_finite() {
        return vec![Mark::major(0., "1".into())];
    }

    let origin = 1. + ((first_bar - 1.) / grouping).floor() * grouping;
    let bar_count = (1. + ((last_bar - origin) / grouping).floor()) as usize;
    let bars = (0..bar_count.min(MARK_LIMIT))
        .map(|index| {
            let bar = origin + index as f64 * grouping;
            let (meter, start) =
                meters[meters.partition_point(|&(meter, _)| f64::from(meter.bar) <= bar) - 1];
            let beat_length = 4. / f64::from(meter.denominator);
            let bar_start =
                start + (bar - f64::from(meter.bar)) * (f64::from(meter.numerator) * beat_length);
            let mut minors = 0;
            // The roll also draws unlabeled subdivisions on grouped measures.
            if grouping == 1. || roll_start.is_some() {
                minors =
                    (meter.numerator - 1).min(((total - bar_start) / beat_length).ceil() as u32);
                if bar_start + f64::from(minors) * beat_length > total {
                    minors = minors.saturating_sub(1);
                }
            }
            // A roll can scroll into the middle of one very long measure.
            // Keep its beat numbers, but don't spend the viewport's entire
            // tick budget on subdivisions before its left edge.
            let skip = roll_start.map_or(0, |left| {
                let before = ((left - bar_start) / beat_length).ceil() as u32;
                before.saturating_sub(1).min(minors)
            });
            (
                bar,
                bar_start,
                beat_length,
                u64::from(skip),
                u64::from(minors - skip),
            )
        })
        .take_while(|&(_, start, _, _, _)| start <= total);

    // Count the whole grid without visiting each minor tick. Thin across all
    // measures only when the exact count exceeds the space left by major ticks.
    let (major_count, minor_count) = bars
        .clone()
        .fold((0, 0), |(majors, minors), (_, _, _, _, bar_minors)| {
            (majors + 1, minors + bar_minors)
        });
    let minor_budget = MARK_LIMIT - major_count;
    let minor_stride = minor_count.div_ceil(minor_budget.max(1) as u64).max(1);

    let mut marks = Vec::new();
    let (mut offset, mut next_minor) = (0, 0);
    for (bar, bar_start, beat_length, skip, bar_minors) in bars {
        marks.push(Mark::major(bar_start, fixed(bar, 0)));
        let limit = offset + bar_minors;
        while minor_budget > 0 && next_minor < limit {
            let index = next_minor - offset + skip;
            marks.push(Mark {
                beat: bar_start + (index + 1) as f64 * beat_length,
                label: (show_labels && grouping == 1.).then(|| format!("{bar}|{}", index + 2)),
                major: false,
            });
            next_minor += minor_stride;
        }
        offset = limit;
    }
    marks
}

fn elapsed_marks(t: &Transport, unit: &str, total: f64, scale: f64) -> Vec<Mark> {
    let rate = if unit == "FRAME" { t.sample_rate() } else { 1. };
    let start = if unit == "FRAME" {
        0.
    } else {
        t.project_seconds_at(0.)
    };
    let end = t.project_seconds_at(total) * rate;
    if !start.is_finite() || !end.is_finite() || end < 0. || end <= start {
        return Vec::new();
    }

    let max_ticks = (total * scale / 80.).clamp(2., MARK_LIMIT as f64);
    let step = nice_number(nice_number(end - start, false) / (max_ticks - 1.), true)
        .max(nice_number((end - start) / TICK_INTERVALS, false));
    if !step.is_finite() || step <= 0. {
        return Vec::new();
    }

    let precision = (-step.log10().floor()) as usize;
    let origin = ((start / step).floor() * step).max(0.);
    (0..MARK_LIMIT)
        .map(|index| origin + index as f64 * step)
        .take_while(|&coordinate| coordinate <= end)
        .filter_map(|coordinate| {
            let beat = elapsed_beat(t, coordinate / rate, total)?;
            let label = match unit {
                "TIME" => clock_label(coordinate, precision.min(15)),
                "FRAME" => sample_label(coordinate, precision.min(15)),
                _ => fixed(coordinate, precision.clamp(1, 6)),
            };
            Some(Mark::major(beat, label))
        })
        .collect()
}

fn elapsed_beat(t: &Transport, seconds: f64, total: f64) -> Option<f64> {
    let beat = t.project_beat_at(seconds);
    // Inverting a tick at the score end can land one representable beat past it.
    (beat.is_finite() && (0. ..=total.next_up()).contains(&beat)).then(|| beat.min(total))
}

fn nice_number(value: f64, nearest: bool) -> f64 {
    if value == 0. {
        return 0.;
    }
    let power = 10_f64.powf(value.log10().floor());
    let fraction = value / power;
    let factor = if nearest {
        if fraction < 1.5 {
            1.
        } else if fraction < 3. {
            2.
        } else if fraction < 7. {
            5.
        } else {
            10.
        }
    } else if fraction <= 1. {
        1.
    } else if fraction <= 2. {
        2.
    } else if fraction <= 5. {
        5.
    } else {
        10.
    };
    factor * power
}

// For fixed-point labels JS rounds exact binary ties away from zero.
fn fixed(value: f64, precision: usize) -> String {
    if value >= 1e21 {
        return format!("{value:e}");
    }
    let tie = value * 2_f64.powi(precision as i32 + 1) % 2. == 1.;
    let value = if tie { value.next_up() } else { value };
    format!("{value:.precision$}")
}

fn clock_label(seconds: f64, precision: usize) -> String {
    let whole = seconds.floor();
    let minutes = (whole / 60.).floor();
    let secs = (whole % 60.) as u8;
    let mut label = if minutes >= 60. {
        let hours = fixed((minutes / 60.).floor(), 0);
        let minutes = (minutes % 60.) as u8;
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    };
    if precision > 0 {
        let fraction = ((seconds - whole) * 10_f64.powi(precision as i32)).round() as u64;
        label.push_str(&format!(".{fraction:0precision$}"));
    }
    label
}

fn sample_label(samples: f64, precision: usize) -> String {
    for (scale, suffix, places) in [(1_000_000., "M", 6), (1_000., "k", 3)] {
        if samples >= scale {
            let value = samples / scale;
            let display = if precision <= places && value.fract() == 0. {
                0
            } else {
                precision.saturating_sub(places - 1).clamp(1, 3)
            };
            return format!("{}{suffix}", fixed(value, display));
        }
    }
    let display = if samples.fract() == 0. { 0 } else { precision };
    fixed(samples, display)
}

fn smpte_marks(
    t: &Transport,
    total: f64,
    scale: f64,
    roll: Option<std::ops::RangeInclusive<f64>>,
) -> Vec<Mark> {
    // A rounded UI rate such as 29.97 selects the exact 30000/1001 rate.
    let rate = t.smpte_frame_rate();
    let nominal = rate.round();
    let (numerator, denominator) = match rate {
        23.976 | 29.97 | 59.94 => (nominal * 1000., 1001.),
        _ => (nominal, 1.),
    };
    let end = t.project_seconds_at(total);
    let visible = roll.clone().unwrap_or(0. ..=total);
    // The project clock can start later than beat zero. Extrapolating
    // backwards through a linear ramp can put beat zero after its own end.
    let first_frame = if *visible.start() == 0. || *visible.start() <= t.project_beat_at(0.) {
        0.
    } else {
        t.project_seconds_at(*visible.start()).max(0.) * numerator / denominator
    };
    let coordinate = t.project_seconds_at(*visible.end()) * numerator / denominator;
    let rounded = coordinate.round();
    let tolerance = 8. * f64::EPSILON * coordinate.max(1.);
    let last_frame = if (coordinate - rounded).abs() <= tolerance {
        rounded
    } else {
        coordinate.floor()
    };
    const MAX_FRAME: f64 = (((1_u64 << f64::MANTISSA_DIGITS) - 1) / 1001) as f64;
    if total == 0. || end < 0. || !(0. ..=MAX_FRAME).contains(&last_frame) {
        return Vec::new();
    }

    // Match each editor's order of operations at frame-stride thresholds.
    let interval = if roll.is_some() {
        (80. * end) / (total * scale)
    } else {
        80. / (total * scale / end)
    };
    let minimum_stride =
        (interval * numerator / denominator).max((last_frame - first_frame) / TICK_INTERVALS);
    let strides = [
        1.,
        2.,
        5.,
        10.,
        nominal,
        2. * nominal,
        5. * nominal,
        10. * nominal,
        30. * nominal,
        60. * nominal,
        600. * nominal,
    ];
    let stride = strides
        .into_iter()
        .find(|&stride| stride >= minimum_stride)
        .unwrap_or_else(|| minimum_stride.ceil().min(MAX_FRAME + 1.));
    let first = (first_frame / stride).floor();
    (0..MARK_LIMIT)
        .map(|index| (first + index as f64) * stride)
        .take_while(|&frame| frame <= last_frame)
        .filter_map(|frame| {
            let seconds = frame * denominator / numerator;
            let beat = elapsed_beat(t, seconds, *visible.end())?;
            t.smpte_at(seconds).map(|label| Mark::major(beat, label))
        })
        .collect()
}

#[cfg(test)]
mod tests;
