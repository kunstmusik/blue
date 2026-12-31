//! The source and Subchannel sum into a retained Master delay. A move
//! corrects Master output for 10 ms. A following insert has its own clock.
use super::*;

#[derive(Clone, Copy)]
enum Route {
    Original,
    Moved,
    Reversed(f64),
    Swapped(f64),
    Group { delay: f64, trim: f64 },
}

impl Study {
    fn dependent(&mut self, n: usize, route: Route, x_wet: f64, independent: f64) -> Pair {
        let [l, r] = input(n);
        let a = [self.source * l * 0.5, self.source * r * 0.25];
        let c = |[l, r]: Pair| [l * 0.25, r * 0.5];
        // X is upstream of the Send, downstream of R and T. Its fade
        // continues across both later adoptions, including the move.
        // Cross the lanes so X and the asymmetric mover cannot commute.
        let x = |[l, r]: Pair| {
            [
                l * (1. - x_wet) + 0.75 * r * x_wet,
                r * (1. - x_wet) + 0.625 * l * x_wet,
            ]
        };
        let (main, room) = match route {
            Route::Original => (x(a), c(x(a))),
            Route::Moved => (x(c(a)), x(c(a))),
            Route::Swapped(wet) => {
                let [l, r] = self.copy.process(a, wet);
                let swapped = c(x([l * (1. - 0.5 * wet), r * (1. - 0.75 * wet)]));
                (swapped, swapped)
            }
            Route::Reversed(wet) => {
                let trimmed = [a[0] * (1. - 0.5 * wet), a[1] * (1. - 0.75 * wet)];
                let moved = c(self.copy.process(trimmed, wet));
                (x(moved), x(moved))
            }
            Route::Group { delay, trim } => {
                let [l, r] = self.copy.process(a, delay);
                let moved = c([l * (1. - 0.5 * trim), r * (1. - 0.75 * trim)]);
                (x(moved), x(moved))
            }
        };
        // I is a copy of A on Master Pre. Its own 10 ms ramp affects
        // both incoming paths before they reach the retained delay.
        let sum = std::array::from_fn(|i| {
            (main[i] + self.send * room[i]) * (1. - [0.5, 0.75][i] * independent)
        });
        self.master.process(sum, 1.)
    }
}

fn fade(age: usize) -> f64 {
    (age as f64 / (FADE - 1) as f64).min(1.)
}

fn opening(age: usize) -> Route {
    let wet = fade(age);
    Route::Group {
        delay: wet,
        trim: wet,
    }
}

pub(in super::super) fn verify_disk(csd: &str, corrected: bool, independent: bool) {
    let mut study = Study::new(false);
    disk::verify(csd, |n| {
        study.dependent(
            n,
            opening(FADE),
            if corrected { 1. } else { 0. },
            if independent { 1. } else { 0. },
        )
    });
}

pub(in super::super) fn verify(path: &std::path::Path, frames: &[usize], independent: bool) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, false, frames);
    let (insertion, movement, paste) = match frames[usize::from(independent)..] {
        [movement, paste] => (None, movement, paste),
        [x, movement, paste] => {
            assert!(x >= 3 * TAP && movement >= x + BLOCK);
            (Some(x), movement, paste)
        }
        _ => panic!("unexpected adoptions: {frames:?}"),
    };
    let i_wet = |n: usize| {
        if independent {
            n.checked_sub(frames[0]).map_or(0., fade)
        } else {
            0.
        }
    };
    if independent {
        assert!(frames[0] >= 3 * TAP);
        assert!(frames[1] >= frames[0] + SR * 15 / 100);
    }
    let x_wet = |n: usize| insertion.and_then(|x| n.checked_sub(x)).map_or(0., fade);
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
                let raw = late.dependent(n + age, route, x_wet(n + age), i_wet(n + age));
                std::array::from_fn(|i| raw[i] + offset[i] * correction(n + age))
            });
        }
        let route = if n < movement {
            Route::Original
        } else {
            n.checked_sub(paste).map_or(Route::Moved, opening)
        };
        let raw = study.dependent(n, route, x_wet(n), i_wet(n));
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
        before.dependent(n, Route::Original, 0., 0.);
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
            let wanted = good.dependent(n, route, 0., 0.);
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
            let actual = wrong.dependent(n, other, 0., 0.);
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

#[test]
fn dependent_score_correction_detects_wrong_adoption_order_and_restarted_fade() {
    let mut before = Study::new(false);
    let start = 8 * TAP;
    for n in 0..start {
        before.dependent(n, Route::Original, 0., 0.);
    }
    // Adjacent adoption blocks leave the three fades overlapping. Wrong
    // transitions must still be detectable after Master's move correction.
    let route = |age: usize, movement: usize| match age.checked_sub(3 * BLOCK) {
        Some(t) => opening(t),
        None if age >= movement => Route::Moved,
        None => Route::Original,
    };
    for (scenario, insertion, movement) in [
        ("premature X", 0, 2 * BLOCK),
        ("C acknowledged before X", 2 * BLOCK, BLOCK),
        ("X ahead of C in the final chain", BLOCK, 2 * BLOCK),
        ("X and C together", 2 * BLOCK, 2 * BLOCK),
        ("X with group", 3 * BLOCK, 2 * BLOCK),
        ("X missing", usize::MAX, 2 * BLOCK),
        ("restart X at movement", BLOCK, 2 * BLOCK),
    ] {
        let mut good = before.clone();
        let mut wrong = before.clone();
        let mut error = [0_f64; 2];
        for age in 0..4 * TAP {
            let wet = |at| age.checked_sub(at).map_or(0., fade);
            let wanted = good.dependent(start + age, route(age, 2 * BLOCK), wet(BLOCK), 0.);
            let at = if scenario == "restart X at movement" && age >= movement {
                movement
            } else {
                insertion
            };
            let ordered = match (scenario, route(age, movement)) {
                ("X ahead of C in the final chain", Route::Group { trim, .. }) => {
                    Route::Swapped(trim)
                }
                (_, other) => other,
            };
            let actual = wrong.dependent(start + age, ordered, wet(at), 0.);
            if age >= 3 * BLOCK + FADE {
                for i in 0..2 {
                    error[i] = error[i].max((wanted[i] - actual[i]).abs());
                }
            }
        }
        assert!(error.iter().all(|x| *x > 1e-5), "{scenario}: {error:?}");
    }
}

#[test]
fn independent_score_post_detects_missing_insert_and_restart_on_release() {
    let start = 8 * TAP;
    let movement = start + 4 * TAP;
    let mut good = Study::new(false);
    let mut missing = good.clone();
    let mut restarted = good.clone();
    let mut peak = [[0_f64; 2]; 2];
    for n in 0..movement + 4 * TAP {
        let route = if n < movement {
            Route::Original
        } else {
            n.checked_sub(movement + BLOCK)
                .map_or(Route::Moved, opening)
        };
        let wet = n.checked_sub(start).map_or(0., fade);
        let wanted = good.dependent(n, route, 0., wet);
        let omitted = missing.dependent(n, route, 0., 0.);
        let reset = restarted.dependent(n, route, 0., n.checked_sub(movement).map_or(wet, fade));
        // Listen after the fades. Even a brief fade restart leaves its
        // own signature in the delayed feedback after the move correction.
        if (start + FADE..movement).contains(&n) || n >= movement + TAP {
            for lane in 0..2 {
                peak[0][lane] = peak[0][lane].max((wanted[lane] - omitted[lane]).abs());
                peak[1][lane] = peak[1][lane].max((wanted[lane] - reset[lane]).abs());
            }
        }
    }
    assert!(peak.iter().flatten().all(|d| *d > 1e-5), "{peak:?}");
}
