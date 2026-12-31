//! Visible subsets of the gesture grid. Like Electron's snap-grid-utils.ts,
//! thin from a fixed origin, never from the viewport's left edge.
use super::Transport;
use crate::time::smpte::{MAX_FRAME, physical_rate};

const MIN_SPACING: f64 = 8.;
const MAX_GUIDES: usize = 16_384;
const EPSILON: f64 = 1e-9;

impl Transport {
    /// Prepare a read-only projection for a Score scale. Supply the visible
    /// inclusive beat interval at paint time. Captures no markers or player clock.
    pub fn snap_guides(&self, pixels_per_beat: f64) -> impl Fn(f64, f64) -> Vec<f64> + use<> {
        let context = self.project_time_context();
        let step = self.snap_step_at_scale(pixels_per_beat);
        let meter = self.state.snap_uses_meter();
        let frame = self
            .state
            .snap_uses_frames()
            .then(|| physical_rate(self.smpte_frame_rate()));
        let minimum_tempo = self.minimum_tempo;
        move |left, right| {
            let mut guides = Vec::new();
            if !left.is_finite()
                || !right.is_finite()
                || right < left.max(0.)
                || !pixels_per_beat.is_finite()
                || pixels_per_beat <= 0.
            {
                return guides;
            }
            let left = left.max(0.);
            let stride =
                |interval: f64| (MIN_SPACING / (pixels_per_beat * interval)).ceil().max(1.);
            if let Some((num, den)) = frame {
                let skip = stride((minimum_tempo / 60.) * (den / num));
                // Before a late first point, the extrapolated ramp need not be
                // monotone. Start at frame zero until its beat leaves the view.
                let start = if left <= context.tempo.seconds_to_beats(0.) {
                    0.
                } else {
                    context.tempo.beats_to_seconds(left) * num / den
                };
                if !start.is_finite() {
                    return guides;
                }
                for index in indices(start, skip) {
                    let frame = index * skip;
                    if frame > MAX_FRAME as f64 {
                        break;
                    }
                    let beat = context.tempo.seconds_to_beats(frame * den / num);
                    if !beat.is_finite() || beat > right {
                        break;
                    }
                    if beat >= left {
                        guides.push(beat);
                    }
                }
                return guides;
            }
            let Some(step) = step.filter(|step| step.is_finite() && *step > 0.) else {
                return guides;
            };
            let skip = stride(step);
            if !meter {
                for index in indices(left, step * skip) {
                    let beat = index * skip * step;
                    if beat > right {
                        break;
                    }
                    if beat >= left {
                        guides.push(beat);
                    }
                }
                return guides;
            }

            let meters = context.meter_starts();
            let first = meters
                .partition_point(|(_, start)| *start <= left)
                .saturating_sub(1);
            // A dense run of meter changes can exhaust the budget before
            // reaching the next ordinary measure. Keep the first origin in
            // each project-aligned bucket but subdivide from its last change.
            let bucket = |beat: f64| (beat * pixels_per_beat / MIN_SPACING).floor();
            let mut cursor = first;
            for _ in 0..MAX_GUIDES {
                let Some(&(_, start)) = meters.get(cursor) else {
                    break;
                };
                if start > right || guides.len() >= MAX_GUIDES {
                    break;
                }
                let bin = bucket(start);
                let first_in_bin = cursor == 0 || bucket(meters[cursor - 1].1) != bin;
                if first_in_bin && start >= left {
                    guides.push(start);
                }
                cursor += meters[cursor..].partition_point(|&(_, beat)| bucket(beat) == bin);
                let i = cursor - 1;
                let (change, origin) = meters[i];
                if origin > right || guides.len() >= MAX_GUIDES {
                    break;
                }
                let next = meters.get(i + 1).map_or(f64::INFINITY, |entry| entry.1);
                let length = change.length();
                let bars = stride(length);
                for index in indices(left - origin, length * bars) {
                    let bar = origin + index * bars * length;
                    if bar > right || bar >= next || guides.len() >= MAX_GUIDES {
                        break;
                    }
                    if index > 0. && bar >= left {
                        guides.push(bar);
                    }
                    if step >= 4. || bars > 1. {
                        continue;
                    }
                    let end = (bar + length).min(next);
                    let sub = step * skip;
                    for j in indices(left - bar, sub) {
                        let beat = bar + j * sub;
                        if beat >= end - EPSILON || beat > right || guides.len() >= MAX_GUIDES {
                            break;
                        }
                        if j > 0. && beat >= left {
                            guides.push(beat);
                        }
                    }
                }
            }
            guides
        }
    }
}

// Include the preceding interval when clipped inside a measure. Never walk
// from zero, and stop before floating point indices cease to advance.
fn indices(offset: f64, interval: f64) -> impl Iterator<Item = f64> {
    let start = (offset / interval).floor().max(0.);
    (0..MAX_GUIDES)
        .map(move |i| start + i as f64)
        .take_while(move |i| interval.is_finite() && interval > 0. && *i < (1u64 << 53) as f64)
}
