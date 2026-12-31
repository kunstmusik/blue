//! Independent stereo histories for the two live-delay.blue processors.
pub(super) mod creation;
pub(super) mod dependent;
pub(super) mod disk;
pub(super) mod grouped;
pub(in super::super) mod silent;
pub(super) mod superseded;
use std::collections::VecDeque;

type Pair = [f64; 2];
const SR: usize = 48_000;
const BLOCK: usize = 64;
const TAP: usize = SR / 25;
const FADE: usize = SR / 100;
const RELEASE: usize = 8 * SR;
const END: usize = 10 * SR;
const CURSORS: [usize; 12] = [1, 2, 3, 4, 3, 2, 1, 0, 1, 2, 3, 4];

#[derive(Clone)]
struct Delay {
    line: VecDeque<Pair>,
    feedback: VecDeque<Pair>,
}

impl Delay {
    fn empty() -> Self {
        Self {
            line: vec![[0.; 2]; TAP].into(),
            feedback: vec![[0.; 2]; BLOCK].into(),
        }
    }

    fn process(&mut self, [l, r]: Pair, wet: f64) -> Pair {
        // Each lane uses the opposite echo from the previous control block.
        let [left, right] = self.feedback.pop_front().unwrap();
        let echo = self.line.pop_front().unwrap();
        self.line.push_back([l + right * 0.5, r + left * 0.5]);
        self.feedback.push_back(echo);
        [l + wet * echo[0], r + wet * echo[1]]
    }
}

fn input(n: usize) -> Pair {
    input_with_ramp(n, (n % 1024) as f64 / (1024. * 256.), -1.)
}

fn input_with_ramp(n: usize, ramp: f64, right_sign: f64) -> Pair {
    if n >= RELEASE {
        return [0.; 2];
    }
    let pulse = if n.is_multiple_of(BLOCK) {
        0.15625
    } else {
        0.03125
    };
    [pulse + ramp, pulse * 0.5 + right_sign * ramp]
}

#[derive(Clone)]
struct Study {
    source: f64,
    send: f64,
    pre: bool,
    master: Delay,
    copy: Delay,
}

impl Study {
    fn new(pre: bool) -> Self {
        Self {
            source: 10_f64.powf(-6. / 20.),
            send: 0.5 * 10_f64.powf(-9. / 20.),
            pre,
            master: Delay::empty(),
            copy: Delay::empty(),
        }
    }

    fn sample(&mut self, n: usize, cursor: usize, wet: f64) -> Pair {
        let raw = input(n);
        let bus = if self.pre {
            raw
        } else {
            raw.map(|x| x * self.source)
        };
        let trim = |[l, r]: Pair| [l * 0.5, r * 0.25];
        // Cursor zero includes the retiring copy at its last position
        // before the Send. Its fade therefore enters Master's memory.
        let direct = match cursor {
            0 if wet == 0. => trim(bus),
            2 => trim(self.copy.process(bus, wet)),
            _ => self.copy.process(trim(bus), wet),
        };
        let sent = if cursor == 4 { trim(bus) } else { direct };
        let main = if self.pre { self.source } else { 1. };
        let sum = std::array::from_fn(|i| main * direct[i] + self.send * sent[i]);
        self.master.process(sum, 1.)
    }
}

fn capture<'a>(bytes: &'a [u8], pre: bool, frames: &[usize]) -> &'a [[u8; 16]] {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (pcm, remainder) = bytes[16..].as_chunks::<16>();
    assert!(remainder.is_empty() && pcm.len() >= END);
    eprintln!(
        "occupied Pre={pre}, frames={}, adoptions={frames:?}",
        pcm.len()
    );
    for frame in &pcm[END..] {
        for sample in frame.as_chunks::<8>().0 {
            assert!(
                f64::from_le_bytes(*sample).abs() < 1e-8,
                "signal after tail"
            );
        }
    }
    pcm
}

// Start the copied delay one block late with empty memory. Its first
// missing input block becomes audible 40 ms later, after all fades.
fn reject_late(pcm: &[[u8; 16]], mut sample: impl FnMut(usize) -> Pair) {
    let mut peak = [0_f64; 2];
    for (age, frame) in pcm[..TAP + BLOCK].iter().enumerate() {
        let late = sample(age);
        if age >= TAP {
            for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
                peak[lane] = peak[lane].max((late[lane] - f64::from_le_bytes(*bytes)).abs());
            }
        }
    }
    assert!(peak.iter().all(|&d| d > 1e-4), "one block late: {peak:?}");
}

pub(super) fn verify(path: &std::path::Path, pre: bool, frames: &[usize]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, pre, frames);
    assert_eq!(frames.len(), CURSORS.len());
    let mut study = Study::new(pre);
    let mut previous = [0.; 2];
    let mut start = 0;
    let mut cursor = 0;
    let mut prior = 0;
    for (&end, next) in frames.iter().zip(CURSORS).chain([(&END, 0)]) {
        assert!(end.is_multiple_of(BLOCK) && end >= start + 3 * TAP);
        assert!(start + 3 * TAP < RELEASE);
        let moving = prior != 0 && cursor != 0;
        if prior == 0 && cursor != 0 {
            study.copy = Delay::empty();
            let mut late = study.clone();
            reject_late(&pcm[start..end], |age| {
                if age < BLOCK {
                    late.sample(start + age, 0, 0.)
                } else {
                    let wet = ((age - BLOCK) as f64 / (FADE - 1) as f64).min(1.);
                    late.sample(start + age, cursor, wet)
                }
            });
        }
        let mut offset = [0.; 2];
        for (age, frame) in pcm[start..end].iter().enumerate() {
            let n = start + age;
            let remaining = (FADE - 1).saturating_sub(age) as f64 / (FADE - 1) as f64;
            let wet = match (prior, cursor) {
                (0, 0) => 0.,
                (0, _) => 1. - remaining,
                (_, 0) => remaining,
                _ => 1.,
            };
            let output = study.sample(n, cursor, wet);
            for (lane, bytes) in frame.as_chunks::<8>().0.iter().enumerate() {
                // Only moves correct the final output. The offset decays
                // over 10 ms and never feeds back into either delay.
                if moving && age == 0 {
                    offset[lane] = previous[lane] - output[lane];
                }
                let expected = output[lane] + offset[lane] * remaining;
                let actual = f64::from_le_bytes(*bytes);
                assert!(
                    (actual - expected).abs() < 1e-7,
                    "pre={pre} cursor {cursor} adopted at {start}, frame {n}, lane {lane}: {actual} vs {expected}"
                );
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
        prior = cursor;
        cursor = next;
    }
}

#[test]
fn occupied_score_paste_witness_detects_order_and_memory_errors() {
    for pre in [true, false] {
        let mut warm = Study::new(pre);
        for n in 0..8 * TAP {
            warm.sample(n, 1, 1.);
        }
        let mut fresh = warm.clone();
        fresh.copy = Delay::empty();
        let mut lost_master = warm.clone();
        lost_master.master = Delay::empty();
        // Compare outside the correction, both before the first new tap
        // and after the cross-channel feedback has made another round trip.
        for (mut left, a, mut right, b) in [
            (fresh.clone(), 1, fresh.clone(), 4), // appended after Send
            (warm.clone(), 2, warm.clone(), 1),   // missed move across trim
            (warm.clone(), 2, fresh.clone(), 2),  // reset on move
            (fresh.clone(), 1, warm.clone(), 1),  // inherited on Paste or Redo
            (warm.clone(), 2, lost_master, 2),    // downstream restart
        ] {
            let mut difference = [0_f64; 2];
            for n in 8 * TAP..11 * TAP {
                let expected = left.sample(n, a, 1.);
                let wrong = right.sample(n, b, 1.);
                if n >= 8 * TAP + FADE {
                    for lane in 0..2 {
                        difference[lane] =
                            difference[lane].max((expected[lane] - wrong[lane]).abs());
                    }
                }
            }
            assert!(
                difference.iter().all(|d| *d > 1e-4),
                "pre={pre}, cursors {a}/{b}: {difference:?}"
            );
        }
    }
}
