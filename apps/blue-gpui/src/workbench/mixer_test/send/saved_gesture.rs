//! A single held Score note through a saved Pre Send, edited from the Mixer.
use super::*;
use crate::{
    test_support::saved_shared_send,
    workbench::docking_test::{
        click_transport,
        server_playback::{capture, clips, drive},
    },
};
use blue_data::project::MixerTap;
use std::{
    fs,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum Gesture {
    Amount,
    Move,
}

const SAVED: f64 = 0.375;
const WINDOW: usize = 4_800; // 100 ms at 48 kHz

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn saved_send_gestures_and_history_keep_the_score_sounding(cx: &mut TestAppContext) {
    exercise(cx, Gesture::Amount);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn moving_a_saved_send_across_the_fader_and_history_keeps_the_score_sounding(
    cx: &mut TestAppContext,
) {
    exercise(cx, Gesture::Move);
}

fn exercise(cx: &mut TestAppContext, gesture: Gesture) {
    // Two cycles per control block. A fresh attack on the right exposes
    // even a phase-aligned restart that the left oscillator cannot reveal.
    let study = clips::dry_score_with_clips("i1 0 60 1500 0.12").replace(
        "blueMixerOut aTone, aTone",
        "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
    );
    let (level, action) = match gesture {
        Gesture::Amount => (0., LABEL),
        Gesture::Move => (-12., "Move Send"),
    };
    let study = study.replacen("<level>0</level>", &format!("<level>{level}</level>"), 1);
    let xml = saved_shared_send(&study, MixerTap::Pre);
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, SOURCE_SEND);
    let initial = mixer(cx, &project);
    let source = &initial.channels[0];
    assert_eq!(source.level, level);
    assert_eq!(source.pre[0].send.as_ref().unwrap().amount, SAVED);
    let fader = 10_f64.powf(level / 20.);
    // Room and Master each attenuate by 6 dB. Only Post also sends the
    // attenuated source to Room. The direct path always follows the fader.
    let db = 10_f64.powf(-6. / 20.);
    let gain = |amount: f64, tap| {
        let input = match tap {
            MixerTap::Pre => 1.,
            MixerTap::Post => fader,
        };
        db * (fader + input * amount * db)
    };
    let saved = gain(SAVED, MixerTap::Pre);
    let revision = || cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let base = revision();
    let pcm = dir.path().join("saved-gesture.pcm");
    let player = capture(&shell, &mut view, &pcm);
    click_transport(&mut view, "blue-play");
    clips::settle(&player, &mut view, 0);
    let receipts = matches!(gesture, Gesture::Move)
        .then(|| cx.read(|cx| player.read(cx).watch_mixer_adoptions()));
    let pass = || {
        cx.read(|cx| {
            let p = player.read(cx);
            let status = p.clips_status().expect("shared Score");
            let state = status.state.as_ref().unwrap();
            assert!(
                state.score_participating && !status.powered,
                "{}",
                p.messages()
            );
            (status.run, state.run_token, state.beat)
        })
    };
    let (run, token, mut beat) = pass();
    let mut cursor = 0;
    let mut previous = None;
    let mut check = |view: &mut VisualTestContext, label: &str, step: u32, target_gain: f64| {
        let size = || fs::metadata(&pcm).map_or(0, |file| file.len());
        let target = size() + (4 * WINDOW * 16) as u64;
        let deadline = Instant::now() + Duration::from_secs(5);
        while size() < target {
            drive(view);
            cx.read(|cx| {
                let p = player.read(cx);
                assert!(
                    p.active() && !p.failed && Instant::now() < deadline,
                    "{label}: {}",
                    p.messages()
                );
            });
        }
        let (current, transport, next) = pass();
        assert_eq!((current, transport), (run, token), "{label}");
        assert!(next > beat, "{label}: Score beat {beat} to {next}");
        beat = next;
        let boundary = receipts.as_ref().filter(|_| step > 0).map(|receipts| {
            let (revision, audible, frame) = receipts.try_recv().expect("Send move receipt");
            assert_eq!(
                (revision, audible),
                (base + step, u64::from(step)),
                "{label}"
            );
            usize::try_from(frame).unwrap()
        });
        check_signal(
            &fs::read(&pcm).unwrap(),
            &mut cursor,
            previous,
            target_gain,
            saved,
            label,
            boundary,
        );
        previous = Some(target_gain);

        let changed = step % 2 == 1;
        assert_eq!(revision(), base + step, "{label}");
        assert_history(cx, &project, changed, changed.then_some(action));
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
            (step == 2).then_some(action)
        );
        let mut expected = initial.clone();
        if changed {
            let strip = &mut expected.channels[0];
            match gesture {
                Gesture::Amount => strip.pre[0].send.as_mut().unwrap().amount = 0.,
                Gesture::Move => strip.post = std::mem::take(&mut strip.pre),
            }
        }
        assert_eq!(mixer(cx, &project), expected, "{label}");
    };

    check(&mut view, "saved", 0, saved);
    let edited = match gesture {
        Gesture::Amount => {
            let dry = gain(0., MixerTap::Pre);
            open(&mut view);
            down(&mut view, "end", false);
            check(&mut view, "key preview", 0, gain(1., MixerTap::Pre));
            key(&mut view, "escape");
            up(&mut view, "end");
            assert!(view.debug_bounds(EDITOR).is_some());
            check(&mut view, "cancel", 0, saved);

            let start = press(&mut view);
            let left = point(view.debug_bounds(AMOUNT).unwrap().left() - px(4.), start.y);
            view.simulate_mouse_move(left, Some(MouseButton::Left), Modifiers::default());
            view.run_until_parked();
            check(&mut view, "drag preview", 0, dry);
            release(&mut view, left);
            check(&mut view, "release", 1, dry);
            click(&mut view, CLOSE);
            dry
        }
        Gesture::Move => {
            click(&mut view, SOURCE_SEND);
            key(&mut view, "alt-m");
            // Source Pre is the current chain, so Source Post is first.
            click(&mut view, "mixer-send-choice-0");
            let post = gain(SAVED, MixerTap::Post);
            check(&mut view, "Post", 1, post);
            post
        }
    };
    project_key(&mut view, "z");
    check(&mut view, "Undo", 2, saved);
    project_key(&mut view, "shift-z");
    check(&mut view, "Redo", 3, edited);

    click_transport(&mut view, "blue-stop");
    // Keep the capture alive until the worker retires, even after the
    // transport detaches. Bound teardown so a stuck worker fails the test.
    let deadline = Instant::now() + Duration::from_secs(8);
    while !cx.read(|cx| {
        let p = player.read(cx);
        assert!(!p.active(), "{}", p.messages());
        p.generation.try_lock().is_ok()
    }) {
        assert!(Instant::now() < deadline, "shared Score failed to retire");
        drive(&mut view);
    }
}

fn check_signal(
    bytes: &[u8],
    cursor: &mut usize,
    previous: Option<f64>,
    target: f64,
    initial: f64,
    label: &str,
    boundary: Option<usize>,
) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let tone = |i: usize| 0.12 * (std::f64::consts::TAU * i as f64 / 32.).sin();
    let handoff = boundary.map(|at| {
        assert!(
            (*cursor..frames.len() - WINDOW).contains(&at),
            "{label}: frame {at}"
        );
        let before = previous.unwrap();
        let correction = tone(at - 1) * before - tone(at) * target;
        (at, before, correction)
    });
    let mut attack = 0.;
    let mut frontier = [previous.unwrap_or(target); 2];
    for (i, frame) in frames.iter().enumerate().skip(*cursor) {
        let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
        let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
        attack += (right - 0.5 * left).abs();
        let dry = tone(i);
        let settled = i >= frames.len() - WINDOW;
        if previous.is_none() && !settled {
            continue; // Initial attack and startup ramp.
        }
        // Even a single block of skew between lanes can pass the
        // integrated attack tolerance. Check each stereo pair as well.
        assert!(
            (right - 0.5 * left).abs() <= 0.00015,
            "{label}: stereo skew at frame {i}: {left}, {right}"
        );
        if let Some((at, before, correction)) = handoff {
            // A topology change bridges the previous sample to the new
            // signal with a single 10 ms correction at the receipt frame.
            let last = 480_usize - 1;
            let expected = if i < at {
                dry * before
            } else {
                dry * target + correction * last.saturating_sub(i - at) as f64 / last as f64
            };
            assert!(
                (left - expected).abs() < 1e-5 && (right - expected * 0.5).abs() < 1e-5,
                "{label}: frame {i} vs adoption {at}, got {left}/{right}, expected left {expected}"
            );
            continue;
        }
        // Before release the preview is already dry. Identical endpoints
        // require that exact stereo signal throughout the handoff. On a
        // change allow steps or ramps, but never overshoot or reverse.
        for (lane, sample) in [left, right].into_iter().enumerate() {
            let source = dry * [1., 0.5][lane];
            let from = if settled { target } else { frontier[lane] };
            let a = source * from;
            let b = source * target;
            assert!(
                sample >= a.min(b) - 0.0001 && sample <= a.max(b) + 0.0001,
                "{label}: frame {i}, lane {lane}, got {sample}, expected between {a} and {b}"
            );
            // Ignore zero crossings when inferring gain. Keep the furthest
            // progress toward the target so small reversals cannot add up.
            if !settled && source.abs() > 0.001 {
                frontier[lane] = (sample / source).clamp(from.min(target), from.max(target));
            }
        }
    }
    // Allow endpoint rounding of the first triangular marker but no
    // additional attacks, including during transitions between windows.
    let expected = if *cursor == 0 { 1. } else { 0. };
    let attacks = attack / (0.03 * initial * 0.020 * 48_000. * 0.5);
    assert!(
        (attacks - expected).abs() < 0.1,
        "{label}: attacks {attacks}, expected {expected}"
    );
    *cursor = frames.len();
}
