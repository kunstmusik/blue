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

const SAVED: f64 = 0.375;
const WINDOW: usize = 4_800; // 100 ms at 48 kHz

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn saved_send_gestures_and_history_keep_the_score_sounding(cx: &mut TestAppContext) {
    // Two cycles per control block. A fresh attack on the right exposes
    // even a phase-aligned restart that the left oscillator cannot reveal.
    let study = clips::dry_score_with_clips("i1 0 60 1500 0.12").replace(
        "blueMixerOut aTone, aTone",
        "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
    );
    let xml = saved_shared_send(&study, MixerTap::Pre);
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, SOURCE_SEND);
    let initial = entry(cx, &project);
    assert_eq!(initial.send.as_ref().unwrap().amount, SAVED);
    let revision = || cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let base = revision();
    let pcm = dir.path().join("saved-gesture.pcm");
    let player = capture(&shell, &mut view, &pcm);
    click_transport(&mut view, "blue-play");
    clips::settle(&player, &mut view, 0);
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
    let mut check = |view: &mut VisualTestContext, label: &str, step: u32, audible: f64| {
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
        check_signal(
            &fs::read(&pcm).unwrap(),
            &mut cursor,
            previous,
            audible,
            label,
        );
        previous = Some(audible);

        let changed = step % 2 == 1;
        assert_eq!(revision(), base + step, "{label}");
        assert_history(cx, &project, changed, changed.then_some(LABEL));
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
            (step == 2).then_some(LABEL)
        );
        let mut expected = initial.clone();
        if changed {
            expected.send.as_mut().unwrap().amount = 0.;
        }
        assert_eq!(entry(cx, &project), expected, "{label}");
    };

    check(&mut view, "saved", 0, SAVED);
    open(&mut view);
    down(&mut view, "end", false);
    check(&mut view, "key preview", 0, 1.);
    key(&mut view, "escape");
    up(&mut view, "end");
    assert!(view.debug_bounds(EDITOR).is_some());
    check(&mut view, "cancel", 0, SAVED);

    let start = press(&mut view);
    let left = point(view.debug_bounds(AMOUNT).unwrap().left() - px(4.), start.y);
    view.simulate_mouse_move(left, Some(MouseButton::Left), Modifiers::default());
    view.run_until_parked();
    check(&mut view, "drag preview", 0, 0.);
    release(&mut view, left);
    check(&mut view, "release", 1, 0.);
    click(&mut view, CLOSE);
    project_key(&mut view, "z");
    check(&mut view, "Undo", 2, SAVED);
    project_key(&mut view, "shift-z");
    check(&mut view, "Redo", 3, 0.);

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

fn check_signal(bytes: &[u8], cursor: &mut usize, previous: Option<f64>, amount: f64, label: &str) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let db = 10_f64.powf(-6. / 20.);
    let gain = |send| db * (1. + send * db);
    let mut attack = 0.;
    let target = gain(amount);
    let mut frontier = [gain(previous.unwrap_or(amount)); 2];
    for (i, frame) in frames.iter().enumerate().skip(*cursor) {
        let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
        let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
        attack += (right - 0.5 * left).abs();
        let dry = 0.12 * (std::f64::consts::TAU * i as f64 / 32.).sin();
        let settled = i >= frames.len() - WINDOW;
        if previous.is_none() && !settled {
            continue; // Initial attack and startup ramp.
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
    let attacks = attack / (0.03 * gain(SAVED) * 0.020 * 48_000. * 0.5);
    assert!(
        (attacks - expected).abs() < 0.1,
        "{label}: attacks {attacks}, expected {expected}"
    );
    *cursor = frames.len();
}
