//! The Notes ruler is anchored to local beat zero. As in Electron's
//! pianoroll/TimeBar.tsx, elapsed time and samples use the initial tempo,
//! while SMPTE follows the project tempo map. Only lay out visible marks.
use super::{MARK_LIMIT, Mark, clock_label, fixed, measure_marks, nice_number, smpte_marks};
use blue_data::project::Transport;
use std::ops::RangeInclusive;

pub(in crate::workbench) fn piano_marks(
    transport: &Transport,
    unit: &str,
    visible: RangeInclusive<f64>,
    total: f64,
    scale: f64,
) -> Vec<Mark> {
    let (start, end) = (*visible.start(), *visible.end());
    if !total.is_finite()
        || !scale.is_finite()
        || scale <= 0.
        || !(0. ..=total).contains(&end)
        || !(0. ..=end).contains(&start)
    {
        return Vec::new();
    }
    let marks = match unit {
        "BBT" | "BBST" | "BBF" => measure_marks(transport, end, scale, Some(start)),
        "SMPTE" => smpte_marks(transport, total, scale, Some(visible.clone())),
        "SECONDS" | "TIME" | "FRAME" => {
            let rate = if unit == "FRAME" {
                transport.piano_roll_sample_rate()
            } else {
                1.
            };
            let seconds_per_beat = 60. / transport.initial_tempo();
            // Derive spacing from the whole canvas so scrolling never moves a tick.
            let count = (total * scale / 80.).max(2.);
            let step = nice_number(
                nice_number(total * seconds_per_beat * rate, false) / (count - 1.),
                true,
            );
            let precision = ((-step.log10().floor()) as usize).min(15);
            ticks(start, end, seconds_per_beat, rate, step, |v| match unit {
                "SECONDS" => fixed(v, precision.clamp(1, 6)),
                "TIME" => clock_label(v, precision),
                _ => sample_count(v, precision),
            })
        }
        _ => {
            let step = 2_f64.powf(-(scale / 100.).log2().floor());
            ticks(start, end, 1., 1., step, |beat| {
                fixed(beat, usize::from(beat.fract() != 0.))
            })
        }
    };
    marks
        .into_iter()
        .filter(|m| visible.contains(&m.beat))
        .collect()
}

fn ticks(
    start: f64,
    end: f64,
    seconds_per_beat: f64,
    rate: f64,
    step: f64,
    format: impl Fn(f64) -> String,
) -> Vec<Mark> {
    if !step.is_finite() || step <= 0. || !rate.is_finite() || rate <= 0. {
        return Vec::new();
    }
    let first = (start * seconds_per_beat * rate / step).floor();
    let mut previous = f64::NEG_INFINITY;
    (0..MARK_LIMIT)
        .map(|i| (first + i as f64) * step)
        .take_while(|&value| {
            let beat = value / rate / seconds_per_beat;
            let advances = beat > previous && beat <= end;
            previous = beat;
            advances
        })
        .map(|value| Mark::major(value / rate / seconds_per_beat, format(value)))
        .collect()
}

// Unlike the score, the piano roll retains a decimal on whole thousands.
fn sample_count(value: f64, precision: usize) -> String {
    if value >= 1_000_000. {
        format!(
            "{}M",
            fixed(value / 1_000_000., precision.saturating_sub(5).clamp(1, 3))
        )
    } else if value >= 1_000. {
        format!(
            "{}k",
            fixed(value / 1_000., precision.saturating_sub(2).clamp(1, 3))
        )
    } else {
        fixed(value, if value.fract() == 0. { 0 } else { precision })
    }
}
