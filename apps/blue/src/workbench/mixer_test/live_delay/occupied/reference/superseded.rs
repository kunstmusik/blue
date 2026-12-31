//! B crosses D and E only on the final receipt. C retires at its original
//! Pre site. A corrected X starts dry and keeps fading in through B's move.
use super::*;

impl Study {
    fn superseded(&mut self, n: usize, c_wet: f64, moved: bool, x_wet: f64) -> Pair {
        let [l, r] = input(n);
        let a = [l * 0.5, r * 0.25];
        let b = |[l, r]: Pair| [r * 0.75, l * 0.625];
        let [l, r] = if moved { a } else { b(a) };
        let c = [l * (1. - 0.75 * c_wet), r * (1. - 0.5 * c_wet)];
        let d = [self.source * c[0] * 0.875, self.source * c[1] * 0.5];
        let e = [d[1] * 0.5, d[0] * 0.875];
        let [l, r] = if moved { b(e) } else { e };
        let x = [
            l * (1. - x_wet) + r * 0.375 * x_wet,
            r * (1. - x_wet) + l * 0.75 * x_wet,
        ];
        self.master.process(x, 1.)
    }
}

pub(in super::super) fn verify_disk(csd: &str, corrected: bool) {
    let mut study = Study::new(false);
    disk::verify(csd, |n| {
        study.superseded(n, 0., true, if corrected { 1. } else { 0. })
    });
}

fn fade(age: usize) -> f64 {
    (age as f64 / (FADE - 1) as f64).min(1.)
}

pub(in super::super) fn verify(path: &std::path::Path, frames: &[usize]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, true, frames);
    let (c_changes, correction, movement) = match *frames {
        [_, movement] => (&frames[..1], None, movement),
        [_, x, movement] | [_, _, _, x, movement] => {
            assert!(movement >= x + BLOCK);
            (&frames[..frames.len() - 2], Some(x), movement)
        }
        _ => panic!("unexpected adoptions {frames:?}"),
    };
    assert!(frames.iter().all(|n| n.is_multiple_of(BLOCK)));
    assert!(frames[0] >= 3 * TAP && movement + 3 * TAP < RELEASE);
    for pair in frames[..=c_changes.len()].windows(2) {
        assert!(pair[1] >= pair[0] + 3 * TAP);
    }
    let mut study = Study::new(false);
    let mut previous = [0.; 2];
    let mut offset: Pair = [0.; 2];
    let mut peak = [0_f64; 2];
    for (n, frame) in pcm[..END].iter().enumerate() {
        // Remove, optional Undo and Redo all fade at the original Pre
        // site. Keep the same Master feedback history across all three.
        let c = match c_changes.partition_point(|&start| start <= n) {
            0 => 1.,
            2 => fade(n - c_changes[1]),
            count => 1. - fade(n - c_changes[count - 1]),
        };
        let x = correction
            .and_then(|start| n.checked_sub(start))
            .map_or(0., fade);
        let raw = study.superseded(n, c, n >= movement, x);
        // Only the move corrects the final output, outside the retained delay.
        if n == movement {
            offset = std::array::from_fn(|i| previous[i] - raw[i]);
        }
        let remaining = n.checked_sub(movement).map_or(0., |age| 1. - fade(age));
        for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
            let expected = raw[lane] + offset[lane] * remaining;
            let actual = f64::from_le_bytes(*bytes);
            let error = (expected - actual).abs();
            assert!(
                error < 1e-7,
                "adoptions {frames:?}, frame {n}, lane {lane}: {actual} vs {expected}"
            );
            peak[lane] = peak[lane].max(error);
            previous[lane] = expected;
            if n == RELEASE + TAP {
                assert!(actual.abs() > 1e-4);
            }
            if n == END - 1 {
                assert!(actual.abs() < 1e-8);
            }
        }
    }
    eprintln!("superseded Score peak errors={peak:?}");
}

#[test]
fn superseded_score_distinguishes_early_movement_and_late_correction() {
    let mut reference = Study::new(false);
    let mut early = reference.clone();
    let mut late = reference.clone();
    let mut peak = [[0_f64; 2]; 2];
    // B moves one block after X begins. An early B or a late X must still
    // leave evidence in the Master's echo beyond the output correction.
    for n in 0..4 * TAP {
        let x = n.checked_sub(TAP).map_or(0., fade);
        let moved = n >= TAP + BLOCK;
        let expected = reference.superseded(n, 0., moved, x);
        let wrong = [
            early.superseded(n, 0., n >= TAP, x),
            late.superseded(n, 0., moved, n.checked_sub(TAP + BLOCK).map_or(0., fade)),
        ];
        if n >= 2 * TAP {
            for (errors, signal) in peak.iter_mut().zip(wrong) {
                for i in 0..2 {
                    errors[i] = errors[i].max((expected[i] - signal[i]).abs());
                }
            }
        }
    }
    assert!(peak.iter().flatten().all(|d| *d > 1e-5), "{peak:?}");
}
