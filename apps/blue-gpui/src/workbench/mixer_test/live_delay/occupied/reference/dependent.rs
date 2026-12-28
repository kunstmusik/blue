//! The source and Subchannel sum into a retained Master delay. A move
//! corrects Master output for 10 ms. A following insert has its own clock.
use super::*;

#[derive(Clone, Copy)]
enum Route {
    Original,
    Moved,
    Reversed(f64),
    Group { delay: f64, trim: f64 },
}

impl Study {
    fn dependent(&mut self, n: usize, route: Route) -> Pair {
        let [l, r] = input(n);
        let a = [self.source * l * 0.5, self.source * r * 0.25];
        let c = |[l, r]: Pair| [l * 0.25, r * 0.5];
        let (main, room) = match route {
            Route::Original => (a, c(a)),
            Route::Moved => (c(a), c(a)),
            Route::Reversed(wet) => {
                let trimmed = [a[0] * (1. - 0.5 * wet), a[1] * (1. - 0.75 * wet)];
                let moved = c(self.copy.process(trimmed, wet));
                (moved, moved)
            }
            Route::Group { delay, trim } => {
                let [l, r] = self.copy.process(a, delay);
                let moved = c([l * (1. - 0.5 * trim), r * (1. - 0.75 * trim)]);
                (moved, moved)
            }
        };
        let sum = std::array::from_fn(|i| main[i] + self.send * room[i]);
        self.master.process(sum, 1.)
    }
}

fn opening(age: usize) -> Route {
    let wet = (age as f64 / (FADE - 1) as f64).min(1.);
    Route::Group {
        delay: wet,
        trim: wet,
    }
}

pub(in super::super) fn verify_disk(csd: &str) {
    let mut study = Study::new(false);
    disk::verify(csd, |n| study.dependent(n, opening(FADE)));
}

pub(in super::super) fn verify(path: &std::path::Path, frames: [usize; 2]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, false, &frames);
    let [movement, paste] = frames;
    assert!(frames.iter().all(|n| n.is_multiple_of(BLOCK)));
    assert!(movement >= 3 * TAP && paste >= movement + BLOCK && paste + 3 * TAP < RELEASE);
    let mut study = Study::new(false);
    let mut last = [0.; 2];
    let mut offset = [0.; 2];
    let mut peak = [0_f64; 2];
    let correction = |n: usize| (FADE - 1).saturating_sub(n - movement) as f64 / (FADE - 1) as f64;
    for (n, frame) in pcm[..END].iter().enumerate() {
        if n == paste {
            let mut late = study.clone();
            reject_late(&pcm[paste..], |age| {
                let route = age.checked_sub(BLOCK).map_or(Route::Moved, opening);
                let raw = late.dependent(n + age, route);
                std::array::from_fn(|i| raw[i] + offset[i] * correction(n + age))
            });
        }
        let route = if n < movement {
            Route::Original
        } else {
            n.checked_sub(paste).map_or(Route::Moved, opening)
        };
        let raw = study.dependent(n, route);
        for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
            if n == movement {
                offset[lane] = last[lane] - raw[lane];
            }
            let expected = if n < movement {
                raw[lane]
            } else {
                raw[lane] + offset[lane] * correction(n)
            };
            let actual = f64::from_le_bytes(*bytes);
            let error = (actual - expected).abs();
            peak[lane] = peak[lane].max(error);
            assert!(
                error < 1e-7,
                "move={movement}, paste={paste}, frame {n}, lane {lane}: {actual} vs {expected}"
            );
            if n == RELEASE + TAP {
                assert!(actual.abs() > 1e-4);
            }
            if n == END - 1 {
                assert!(actual.abs() < 1e-8);
            }
            last[lane] = expected;
        }
    }
    eprintln!("dependent Score move={movement}, paste={paste}, peak errors={peak:?}");
}

#[test]
fn dependent_score_detects_early_movement_reversed_or_partial_group_and_reset() {
    let mut before = Study::new(false);
    let start = 8 * TAP;
    for n in 0..start {
        before.dependent(n, Route::Original);
    }
    // The actual pair may be only one block apart. Start the reference
    // another block earlier to catch a move while X is still present.
    for scenario in [
        "early move",
        "missing move",
        "simultaneous",
        "reversed",
        "delay alone",
        "trim alone",
        "repeat",
        "lost Master",
    ] {
        let mut good = before.clone();
        let mut wrong = before.clone();
        let mut error = [0_f64; 2];
        for age in 0..4 * TAP {
            let n = start + age;
            let route = match age.checked_sub(2 * BLOCK) {
                Some(t) => opening(t),
                None if age >= BLOCK => Route::Moved,
                None => Route::Original,
            };
            let wanted = good.dependent(n, route);
            let other = match (scenario, route) {
                ("early move", Route::Original) => Route::Moved,
                ("missing move", Route::Moved) => Route::Original,
                ("simultaneous", _) if age >= BLOCK => opening(age - BLOCK),
                ("reversed", Route::Group { trim, .. }) => Route::Reversed(trim),
                ("delay alone", Route::Group { delay, .. }) => Route::Group { delay, trim: 0. },
                ("trim alone", Route::Group { trim, .. }) => Route::Group { delay: 0., trim },
                ("repeat", _) if age == 2 * TAP => {
                    wrong.copy = Delay::empty();
                    route
                }
                ("lost Master", _) if age == BLOCK => {
                    wrong.master = Delay::empty();
                    route
                }
                _ => route,
            };
            let actual = wrong.dependent(n, other);
            // Even past the output correction, wrong intermediate images
            // survive in the feedback line. Check both lanes independently.
            if age >= 2 * BLOCK + FADE {
                for i in 0..2 {
                    error[i] = error[i].max((wanted[i] - actual[i]).abs());
                }
            }
        }
        assert!(error.iter().all(|x| *x > 1e-5), "{scenario}: {error:?}");
    }
}
