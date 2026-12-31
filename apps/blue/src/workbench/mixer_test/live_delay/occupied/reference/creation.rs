//! Three independent delay instances can be created. The two before the
//! Send process both paths. The one appended by New affects only the main path.
use super::{BLOCK, Delay, END, FADE, Pair, RELEASE, Study, TAP, capture, input};

type Active = [bool; 3];
const SAVED: Active = [false; 3];
const NEW: Active = [false, false, true];
const DROP: Active = [true, false, false];
const PAIR: Active = [true, true, false];

#[derive(Clone)]
struct Chain {
    study: Study,
    duplicate: Delay,
    appended: Delay,
}

impl Chain {
    fn new(pre: bool) -> Self {
        Self {
            study: Study::new(pre),
            duplicate: Delay::empty(),
            appended: Delay::empty(),
        }
    }

    fn begin(&mut self, old: Active, next: Active) {
        // Restoring an authored key after its retirement allocates empty
        // memory. No surviving owner, including Master, is ever reset.
        for (i, delay) in [
            &mut self.study.copy,
            &mut self.duplicate,
            &mut self.appended,
        ]
        .into_iter()
        .enumerate()
        {
            if next[i] && !old[i] {
                *delay = Delay::empty();
            }
        }
    }

    fn sample(&mut self, n: usize, wet: [Option<f64>; 3]) -> Pair {
        let study = &mut self.study;
        let (before, after) = if study.pre {
            (1., study.source)
        } else {
            (study.source, 1.)
        };
        let [l, r] = input(n);
        let trimmed = [l * before * 0.5, r * before * 0.25];
        // None skips processing entirely. Some(0.) writes the first samples
        // even though no wet signal reaches the output yet.
        let first = wet[0].map_or(trimmed, |w| study.copy.process(trimmed, w));
        let sent = wet[1].map_or(first, |w| self.duplicate.process(first, w));
        let direct = wet[2].map_or(sent, |w| self.appended.process(sent, w));
        let sum = std::array::from_fn(|i| after * direct[i] + study.send * sent[i]);
        study.master.process(sum, 1.)
    }
}

pub(in super::super) fn verify(path: &std::path::Path, pre: bool, frames: &[usize]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, pre, frames);
    let sequence = [
        SAVED, NEW, SAVED, DROP, PAIR, DROP, // create, undo, drop, duplicate and Cut
        PAIR, DROP, SAVED, // Undo through the branch
        DROP, PAIR, DROP, // Redo through Cut
    ];
    assert_eq!(frames.len() + 1, sequence.len());
    let mut chain = Chain::new(pre);
    let mut old = SAVED;
    let mut start = 0;
    let mut peak_error = [0_f64; 2];
    for (next, end) in sequence
        .into_iter()
        .zip(frames.iter().copied().chain([END]))
    {
        assert!(end.is_multiple_of(BLOCK) && end >= start + 3 * TAP);
        assert!(start + 3 * TAP < RELEASE);
        chain.begin(old, next);
        if (0..3).any(|i| next[i] && !old[i]) {
            let mut late = chain.clone();
            super::reject_late(&pcm[start..end], |age| {
                let wet = std::array::from_fn(|i| {
                    if old[i] {
                        Some(1.)
                    } else if next[i] && age >= BLOCK {
                        Some(((age - BLOCK) as f64 / (FADE - 1) as f64).min(1.))
                    } else {
                        None
                    }
                });
                late.sample(start + age, wet)
            });
        }
        for (age, frame) in pcm[start..end].iter().enumerate() {
            let n = start + age;
            let remaining = (FADE - 1).saturating_sub(age) as f64 / (FADE - 1) as f64;
            let wet = std::array::from_fn(|i| match (old[i], next[i]) {
                (false, false) => None,
                (false, true) => Some(1. - remaining),
                (true, false) => (remaining > 0.).then_some(remaining),
                (true, true) => Some(1.),
            });
            let expected = chain.sample(n, wet);
            for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
                let actual = f64::from_le_bytes(*bytes);
                peak_error[lane] = peak_error[lane].max((actual - expected[lane]).abs());
                assert!(
                    (actual - expected[lane]).abs() < 1e-7,
                    "pre={pre}, active={next:?} from {start}, frame {n}, lane {lane}: {actual} vs {}",
                    expected[lane]
                );
                if n == RELEASE + TAP {
                    assert!(actual.abs() > 1e-4);
                }
                if n == END - 1 {
                    assert!(actual.abs() < 1e-8);
                }
            }
        }
        old = next;
        start = end;
    }
    eprintln!("creation Pre={pre}, peak stereo error {peak_error:?}");
}

#[test]
fn occupied_score_creation_detects_inherited_duplicate_and_reset_sibling() {
    for pre in [true, false] {
        let mut chain = Chain::new(pre);
        for n in 0..8 * TAP {
            chain.sample(n, [Some(1.), None, None]);
        }
        chain.begin(DROP, PAIR);
        let mut inherited = chain.clone();
        inherited.duplicate = inherited.study.copy.clone();
        let mut reset = chain.clone();
        reset.study.copy = Delay::empty();
        for mut wrong in [inherited, reset] {
            let mut reference = chain.clone();
            let mut error = [0_f64; 2];
            for n in 8 * TAP..11 * TAP {
                let expected = reference.sample(n, [Some(1.), Some(1.), None]);
                let alternate = wrong.sample(n, [Some(1.), Some(1.), None]);
                if n >= 8 * TAP + FADE {
                    for i in 0..2 {
                        error[i] = error[i].max((expected[i] - alternate[i]).abs());
                    }
                }
            }
            assert!(error.iter().all(|d| *d > 1e-4), "pre={pre}: {error:?}");
        }
    }
}

#[test]
fn occupied_score_creation_detects_one_block_late_duplicate() {
    for pre in [true, false] {
        let mut on_time = Chain::new(pre);
        let start = 8 * TAP;
        for n in 0..start {
            on_time.sample(n, [Some(1.), None, None]);
        }
        on_time.begin(DROP, PAIR);
        let mut late = on_time.clone();
        for age in 0..=TAP {
            let wet = Some((age as f64 / (FADE - 1) as f64).min(1.));
            let expected = on_time.sample(start + age, [Some(1.), wet, None]);
            let delayed = if age < BLOCK { None } else { wet };
            let wrong = late.sample(start + age, [Some(1.), delayed, None]);
            if age < TAP {
                assert_eq!(expected, wrong);
            } else {
                for i in 0..2 {
                    assert!((expected[i] - wrong[i]).abs() > 1e-4);
                }
            }
        }
    }
}
