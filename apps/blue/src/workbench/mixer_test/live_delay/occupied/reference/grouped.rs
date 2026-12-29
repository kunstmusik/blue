//! Both Sends feed the same Subchannel, but only the saved one sees the second trim.
use super::*;

enum Segment {
    Ordered,
    SendAfterTrim,
    WithoutDelay,
}

impl Study {
    fn group_sample(&mut self, n: usize, wet: f64, gate: f64) -> Pair {
        self.segment(n, wet, gate, Segment::Ordered)
    }

    fn segment(&mut self, n: usize, wet: f64, gate: f64, placement: Segment) -> Pair {
        let source = if self.pre { 1. } else { self.source };
        let [l, r] = input(n);
        let trimmed = [l * source * 0.5, r * source * 0.25];
        let parallel = if (wet > 0. || gate > 0.) && !matches!(placement, Segment::WithoutDelay) {
            // The first sample of the new delay must enter its memory even
            // though the processor fade starts dry.
            self.copy.process(trimmed, wet)
        } else {
            trimmed
        };
        let direct = [
            parallel[0] * (1. - 0.5 * wet),
            parallel[1] * (1. - 0.75 * wet),
        ];
        let tap = if matches!(placement, Segment::SendAfterTrim) {
            direct
        } else {
            parallel
        };
        let main = if self.pre { self.source } else { 1. };
        let sum =
            std::array::from_fn(|i| main * direct[i] + self.send * (direct[i] + gate * tap[i]));
        self.master.process(sum, 1.)
    }
}

fn opening(age: usize) -> (f64, f64) {
    // The Send opens one control quantum at a time over 5 ms. Both
    // processors instead ramp sample by sample over 10 ms.
    let wet = (age as f64 / (FADE - 1) as f64).min(1.);
    let gate = (((age / BLOCK + 1) * BLOCK) as f64 / (0.005 * SR as f64)).min(1.);
    (wet, gate)
}

pub(in super::super) fn verify_disk(csd: &str, pre: bool) {
    let mut study = Study::new(pre);
    disk::verify(csd, |n| study.group_sample(n, 1., 1.));
}

pub(in super::super) fn verify(path: &std::path::Path, pre: bool, frames: [usize; 3]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, pre, &frames);
    let mut study = Study::new(pre);
    let mut previous = [0.; 2];
    let mut start = 0;
    let mut peak_error = [0_f64; 2];
    for (phase, end) in frames.into_iter().chain([END]).enumerate() {
        assert!(end.is_multiple_of(BLOCK) && end >= start + 3 * TAP);
        assert!(start + 3 * TAP < RELEASE);
        if phase == 1 || phase == 3 {
            study.copy = Delay::empty();
            let mut late = study.clone();
            reject_late(&pcm[start..end], |age| {
                let (wet, gate) = age.checked_sub(BLOCK).map_or((0., 0.), opening);
                late.group_sample(start + age, wet, gate)
            });
        }
        let mut offset = [0.; 2];
        for (age, frame) in pcm[start..end].iter().enumerate() {
            let n = start + age;
            let (rise, gate) = opening(age);
            let remaining = 1. - rise;
            let output = match phase {
                0 => study.group_sample(n, 0., 0.),
                // Undo removes the copied Send immediately. The delay and
                // trim retire in order, both before the surviving Send.
                2 => study.group_sample(n, remaining, 0.),
                _ => study.group_sample(n, rise, gate),
            };
            for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
                // Closing the route also corrects the final output, after
                // Master. No correction sample enters the feedback history.
                if phase == 2 && age == 0 {
                    offset[lane] = previous[lane] - output[lane];
                }
                let expected = output[lane] + offset[lane] * remaining;
                let actual = f64::from_le_bytes(*bytes);
                let error = (actual - expected).abs();
                assert!(
                    error < 1e-7,
                    "pre={pre} phase {phase} at {start}, frame {n}, lane {lane}: {actual} vs {expected}"
                );
                peak_error[lane] = peak_error[lane].max(error);
                if n == RELEASE + TAP {
                    assert!(actual.abs() > 1e-4);
                }
                if n == END - 1 {
                    assert!(actual.abs() < 1e-8);
                }
                previous[lane] = expected;
            }
        }
        start = end;
    }
    eprintln!("grouped Pre={pre}, peak stereo error {peak_error:?}");
}

#[test]
fn occupied_score_group_witness_rejects_partial_late_or_restarted_audio() {
    for pre in [true, false] {
        let mut prior = Study::new(pre);
        for n in 0..8 * TAP {
            prior.group_sample(n, 1., 1.);
        }
        let mut fresh = prior.clone();
        fresh.copy = Delay::empty();
        let mut lost = fresh.clone();
        lost.master = Delay::empty();
        let mut correct = fresh.clone();
        let mut missing = fresh.clone();
        let mut late = fresh.clone();
        let mut misplaced = fresh.clone();
        let mut no_delay = fresh;
        let mut differences = [[0_f64; 2]; 6];
        for age in 0..3 * TAP {
            let n = 8 * TAP + age;
            let (wet, gate) = opening(age);
            let expected = correct.group_sample(n, wet, gate);
            let (late_wet, late_gate) = age.checked_sub(BLOCK).map_or((0., 0.), opening);
            let wrong = [
                missing.group_sample(n, 0., 0.),
                late.group_sample(n, late_wet, late_gate),
                misplaced.segment(n, wet, gate, Segment::SendAfterTrim),
                no_delay.segment(n, wet, gate, Segment::WithoutDelay),
                prior.group_sample(n, wet, gate),
                lost.group_sample(n, wet, gate),
            ];
            for (peak, actual) in differences.iter_mut().zip(wrong) {
                for lane in 0..2 {
                    peak[lane] = peak[lane].max((expected[lane] - actual[lane]).abs());
                }
            }
        }
        for (index, peak) in differences.iter().enumerate() {
            assert!(
                peak.iter().all(|d| *d > 1e-4),
                "pre={pre}, witness {index}: {peak:?}"
            );
        }
    }
}
