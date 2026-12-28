//! Insert a gain during ordinary Score playback, then control its private
//! writer through the actual detached BSB interface and project history.
use super::super::{Modifiers, MouseButton, STUDY as INSERTS, windows};
use super::*;
use crate::project::MixerClipboard;
use blue_data::project::{BsbKind, ProjectDocument};
use gpui_kit::{point, px};

#[gpui::test]
fn installed_gain_drag_history(cx: &mut TestAppContext) {
    exercise(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn installed_gain_drag_playback(cx: &mut TestAppContext) {
    exercise(cx, true);
}

fn exercise(cx: &mut TestAppContext, play: bool) {
    // Restore the fixture's full pulse alongside its independently held ramp.
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    assert!(xml.contains("i1 0 4 1 0"));
    let (dir, shell, project, mut main) = setup_with_xml_focus(cx, &xml, "mixer-chain-1-post");
    assert!(mixer(cx, &project).channels[1].post.is_empty());
    // Seed the project's typed clipboard from the study. No startup processor
    // or compiled control in the playing project can serve as the preview.
    let mut donor = ProjectDocument::default();
    assert!(donor.load_xml(INSERTS, "gain.blue", "study").ok);
    let effect = donor
        .copy_effect(&donor.mixer_snapshot().channels[2].post[0].id)
        .unwrap();
    // Keep only the two-channel multiply and its authored interface.
    let xml = effect.xml();
    let (before, tail) = xml.split_once("<opcodeList>").unwrap();
    let (_, after) = tail.split_once("</opcodeList>").unwrap();
    let gain = format!("{before}{after}");
    let base = main.update(|_, cx| {
        project.update(cx, |editor, _| {
            let doc = editor.history().unwrap().document();
            let transfer = doc.detached_effect_transfer(&gain).unwrap();
            let revision = doc.revision();
            editor.set_mixer_clipboard(MixerClipboard::Effect(transfer));
            revision
        })
    });
    let path = dir.path().join("manual-gain.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut main, &path));
    insertion::command(&mut main, "mixer-chain-1-post", "mixer-paste");
    let target = mixer(cx, &project).channels[1].post[0].id.clone();
    let check = |step: u32, cursor, label, expected: f64| {
        assert_history(cx, &project, true, Some(label));
        let position = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!(
            (position.cursor, position.len, position.revision),
            (cursor, step.min(2) as usize, base + step)
        );
        let effect = windows::snapshot(cx, &project, &target);
        let BsbKind::Knob { value, binding, .. } = &effect.interface.widgets[1].kind else {
            panic!("missing pasted knob");
        };
        assert!(binding.parameter_id.is_some());
        assert_eq!(binding.fixed_value, Some(*value));
        assert!(
            (*value - expected).abs() < 1e-6,
            "expected {expected}, got {value}"
        );
    };
    let paste = "Paste Project Effect";
    check(1, 1, paste, 0.75);
    let mut samples = Vec::new();
    if let Some(pass) = &playing {
        pass.wait(&mut main, base + 1, 1);
        samples.push(sample_window(pass, &mut main, "paste", 0.75));
    }
    insertion::command(&mut main, FIRST, "mixer-open-effect");
    let mut child = windows::effect_window(cx, windows::handle(cx, &shell, &target));
    // Creating a simulated detached frame does not activate it. Only an
    // active interface can acquire a sounding preview on pointer down.
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    assert!(child.update(|window, _| window.is_window_active()));
    let top = windows::dial_top(&mut child);
    let zoom = child.update(|window, _| f32::from(window.rem_size()) / 16.);
    // 36 px origin, 16 px caption, 30 px radius. Straight left selects 1/6.
    let left = top + point(px(-18. * zoom), px(14. * zoom));
    let mods = Modifiers::default();
    let button = MouseButton::Left;
    for cancel in [true, false] {
        child.simulate_mouse_down(left, button, mods);
        child.run_until_parked();
        child.simulate_mouse_move(top, Some(button), mods);
        child.run_until_parked();
        check(1, 1, paste, 0.75);
        if let Some(pass) = &playing {
            samples.push(sample_window(pass, &mut child, "drag", 0.5));
        }
        if cancel {
            key(&mut child, "escape");
            check(1, 1, paste, 0.75);
            if let Some(pass) = &playing {
                samples.push(sample_window(pass, &mut child, "Escape", 0.75));
            }
            child.simulate_mouse_up(top, button, mods);
            child.run_until_parked();
            check(1, 1, paste, 0.75);
        } else {
            child.simulate_mouse_move(left, Some(button), mods);
            child.run_until_parked();
            check(1, 1, paste, 0.75);
            if let Some(pass) = &playing {
                samples.push(sample_window(pass, &mut child, "before release", 1. / 6.));
            }
            child.simulate_mouse_up(left, button, mods);
            child.run_until_parked();
        }
    }
    check(2, 2, "Edit Project Effect", 1. / 6.);
    if let Some(pass) = &playing {
        pass.wait(&mut main, base + 2, 2);
        samples.push(sample_window(pass, &mut main, "release", 1. / 6.));
    }
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    check(3, 1, paste, 0.75);
    if let Some(pass) = playing {
        pass.wait(&mut main, base + 3, 3);
        samples.push(sample_window(&pass, &mut main, "Undo", 0.75));
        pass.finish(&mut main, 6.1);
        verify(&path, samples);
    }
}

// Leave the knob held while audio progresses through each observation.
// The transient writes have no project revision or adoption receipt.
fn sample_window(
    pass: &Performance,
    view: &mut VisualTestContext,
    stage: &'static str,
    gain: f64,
) -> (&'static str, usize, f64) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let start = view.update(|_, cx| pass.player.read(cx).elapsed().unwrap());
    loop {
        drive(view);
        let time = view.update(|_, cx| {
            let player = pass.player.read(cx);
            assert!(
                player.runs_score(&pass.token) && Instant::now() < deadline,
                "{stage}: {}",
                player.messages()
            );
            player.elapsed().unwrap()
        });
        if time >= start + 0.25 {
            return (stage, (time * 48_000.) as usize, gain);
        }
    }
}

fn verify(path: &Path, windows: Vec<(&str, usize, f64)>) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (pcm, remainder) = bytes[16..].as_chunks::<16>();
    assert!(remainder.is_empty());
    for (stage, end, gain) in windows {
        assert!(
            (2400..4 * 48_000).contains(&end) && end <= pcm.len(),
            "{stage} missed the held voice"
        );
        for (n, frame) in pcm.iter().enumerate().take(end).skip(end - 2400) {
            let pulse = if n.is_multiple_of(64) {
                0.15625
            } else {
                0.03125
            };
            let witness = (n % 1024) as f64 / (1024. * 256.);
            let input = [pulse + witness, pulse * 0.5 - witness];
            for (sample, raw) in frame.as_chunks::<8>().0.iter().zip(input) {
                let actual = f64::from_le_bytes(*sample);
                assert!(
                    (actual - raw * gain).abs() < 1e-6,
                    "{stage} frame {n}: {actual} vs {}",
                    raw * gain
                );
            }
        }
    }
}
