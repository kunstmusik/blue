//! The source fader always affects the dry path, but only feeds a Post Send.
use super::{BLOCK, Delay, END, FADE, Pair, RELEASE, SR, TAP, capture, input_with_ramp};

fn paths(pre: bool, start: Option<usize>, n: usize) -> (Pair, Pair) {
    let source = 10_f64.powf(-6. / 20.);
    let room = 10_f64.powf(-9. / 20.);
    // The ramp must not repeat during the take. Otherwise a pause of
    // exactly one input period could conceal processing while bypassed.
    let [l, r] = input_with_ramp(n, n as f64 / (524_288. * 256.), 1.);
    let trim = [l * 0.5, r * 0.25];
    let dry = trim.map(|x| source * x);
    // A newly added Send ramps over 5 ms, stepping once per control block.
    let gate = match start {
        None => 1., // Reopened project already has its Send at frame zero.
        Some(start) => n.checked_sub(start).map_or(0., |age| {
            (((age / BLOCK + 1) * BLOCK) as f64 / (0.005 * SR as f64)).min(1.)
        }),
    };
    let tap = if pre { trim } else { dry };
    (dry, tap.map(|x| x * gate * room))
}

// The fade ends inside a control block. Its remaining samples advance
// the delay with zero wet gain. Only subsequent complete blocks pause it.
fn wet(n: usize, bypass: usize, resume: usize) -> Option<f64> {
    let last = FADE - 1;
    if n < bypass {
        Some(1.)
    } else if n < bypass + FADE.next_multiple_of(BLOCK) {
        Some(last.saturating_sub(n - bypass) as f64 / last as f64)
    } else if n < resume {
        None
    } else {
        Some((n - resume).min(last) as f64 / last as f64)
    }
}

pub(in super::super::super) fn verify(path: &std::path::Path, pre: bool, frames: [usize; 4]) {
    let bytes = std::fs::read(path).unwrap();
    let pcm = capture(&bytes, pre, &frames);
    let [activation, start, bypass, resume] = frames;
    assert!(frames.iter().all(|n| n.is_multiple_of(BLOCK)));
    assert!(frames.windows(2).all(|f| f[1] >= f[0] + 3 * TAP));
    assert!(activation > 0 && resume + 3 * TAP < RELEASE);
    // A fixed, linear room fader commutes with this delay. Feeding the
    // post-fader component models either room tap without a second path.
    let mut delay = Delay::empty();
    // Feed the room on time but miss the first block of delay processing.
    let mut late = Delay::empty();
    super::reject_late(&pcm[start..], |age| {
        let (dry, sent) = paths(pre, Some(start), start + age);
        let wrong = if age < BLOCK {
            sent
        } else {
            late.process(sent, 1.)
        };
        std::array::from_fn(|i| dry[i] + wrong[i])
    });
    let mut peak = [0_f64; 2];
    // Compare against two wrong histories over the first resumed echo.
    let mut running = Delay::empty();
    let mut reset = Delay::empty();
    let mut running_error = [0_f64; 2];
    let mut reset_error = [0_f64; 2];
    for (n, frame) in pcm[..END].iter().enumerate() {
        let (dry, send) = paths(pre, Some(start), n);
        let mix = wet(n, bypass, resume);
        let processed = mix.map_or(send, |w| delay.process(send, w));
        let uninterrupted = running.process(send, mix.unwrap_or_default());
        let restarted = if n >= resume {
            reset.process(send, mix.unwrap())
        } else {
            send
        };
        for (i, sample) in frame.as_chunks::<8>().0.iter().enumerate() {
            let actual = f64::from_le_bytes(*sample);
            let expected = dry[i] + processed[i];
            let error = (expected - actual).abs();
            peak[i] = peak[i].max(error);
            assert!(
                error < 1e-7,
                "pre={pre} frame {n}, lane {i}: {actual} vs {expected}"
            );
            if n == start {
                assert!((actual - dry[i]).abs() > 1e-4);
            }
            if n == start + TAP {
                assert!((actual - dry[i] - send[i]).abs() > 1e-4);
            }
            if (resume + FADE..resume + TAP).contains(&n) {
                running_error[i] = running_error[i].max((actual - dry[i] - uninterrupted[i]).abs());
                reset_error[i] = reset_error[i].max((actual - dry[i] - restarted[i]).abs());
            }
            if n == RELEASE + TAP {
                assert!(actual.abs() > 1e-4);
            }
            if n == END - 1 {
                assert!(actual.abs() < 1e-8);
            }
        }
    }
    eprintln!(
        "silent Subchannel Pre={pre}, activation={activation}, Send={start}, bypass={bypass}, resume={resume}, peak errors={peak:?}, running={running_error:?}, reset={reset_error:?}"
    );
    assert!(running_error.iter().all(|&x| x > 1e-6));
    assert!(reset_error.iter().all(|&x| x > 1e-4));
}

#[test]
fn silent_subchannel_witness_distinguishes_source_tap_and_late_send() {
    let start = 64 * BLOCK;
    for pre in [true, false] {
        let (dry, sent) = paths(pre, Some(start), start);
        let (other_dry, other_tap) = paths(!pre, Some(start), start);
        assert_eq!(dry, other_dry);
        let (_, late) = paths(pre, Some(start + BLOCK), start);
        for lane in 0..2 {
            assert!((sent[lane] - other_tap[lane]).abs() > 1e-4);
            assert!((sent[lane] - late[lane]).abs() > 1e-4);
        }
    }
}

pub(in super::super::super) fn verify_disk(csd: &str, pre: bool) {
    let mut delay = Delay::empty();
    super::disk::verify(csd, |n| {
        let (dry, send) = paths(pre, None, n);
        let processed = delay.process(send, 1.);
        std::array::from_fn(|i| dry[i] + processed[i])
    });
}

#[test]
fn silent_subchannel_detects_one_block_late_processing_with_on_time_send() {
    let start = 64 * BLOCK;
    for pre in [true, false] {
        let mut on_time = Delay::empty();
        let mut late = Delay::empty();
        for age in 0..=TAP {
            let (_, sent) = paths(pre, Some(start), start + age);
            let expected = on_time.process(sent, 1.);
            let wrong = if age < BLOCK {
                sent
            } else {
                late.process(sent, 1.)
            };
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

#[test]
fn silent_subchannel_pauses_only_after_the_final_fade_block() {
    let off = 4 * TAP;
    let on = 8 * TAP;
    let pause = off + FADE.next_multiple_of(BLOCK);
    assert_eq!(wet(off, off, on), Some(1.));
    assert_eq!(wet(off + FADE - 1, off, on), Some(0.));
    assert_eq!(wet(pause - 1, off, on), Some(0.));
    assert_eq!(wet(pause, off, on), None);
    assert_eq!(wet(on - 1, off, on), None);
    assert_eq!(wet(on, off, on), Some(0.));
    assert_eq!(wet(on + FADE - 1, off, on), Some(1.));
}
