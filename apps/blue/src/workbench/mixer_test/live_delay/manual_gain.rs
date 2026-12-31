//! Insert a gain during ordinary Score playback, then control its private
//! writer through the actual detached BSB interface and project history.
mod automation;
mod placement;

use super::super::{Modifiers, MouseButton, STUDY as INSERTS, windows};
use super::*;
use crate::project::MixerClipboard;
use blue_data::project::{BsbKind, ProjectDocument};
use gpui_kit::{point, px};

#[gpui::test]
fn installed_gain_drag_history(cx: &mut TestAppContext) {
    exercise(cx, false, Target::Original);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn installed_gain_drag_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Target::Original);
}

#[gpui::test]
fn duplicate_gain_drag_history(cx: &mut TestAppContext) {
    exercise(cx, false, Target::Duplicate);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn duplicate_gain_drag_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Target::Duplicate);
}

#[gpui::test]
fn stereo_right_gain_drag_history(cx: &mut TestAppContext) {
    exercise(cx, false, Target::Right);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn stereo_right_gain_drag_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Target::Right);
}

enum Target {
    Original,
    Duplicate,
    Right,
}

fn donor_gain(stereo: bool) -> String {
    let source = if stereo {
        include_str!("../../../../../../rust/fixtures/mixer-stereo-gain.blue")
    } else {
        INSERTS
    };
    let mut donor = ProjectDocument::default();
    assert!(donor.load_xml(source, "gain.blue", "study").ok);
    let effect = donor
        .copy_effect(&donor.mixer_snapshot().channels[2].post[0].id)
        .unwrap();
    // Keep only the two-channel multiply and its authored interface.
    let xml = effect.xml();
    if stereo {
        return xml;
    }
    let (before, tail) = xml.split_once("<opcodeList>").unwrap();
    let (_, after) = tail.split_once("</opcodeList>").unwrap();
    format!("{before}{after}")
}

fn seed_gain(main: &mut VisualTestContext, project: &Entity<ProjectEditor>, gain: &str) -> u32 {
    main.update(|_, cx| {
        project.update(cx, |editor, _| {
            let doc = editor.history().unwrap().document();
            let transfer = doc.detached_effect_transfer(gain).unwrap();
            let revision = doc.revision();
            editor.set_mixer_clipboard(MixerClipboard::Effect(transfer));
            revision
        })
    })
}

fn exercise(cx: &mut TestAppContext, play: bool, target: Target) {
    // Restore the fixture's full pulse alongside its independently held ramp.
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    assert!(xml.contains("i1 0 4 1 0"));
    let (dir, shell, project, mut main) = setup_with_xml_focus(cx, &xml, "mixer-chain-1-post");
    assert!(mixer(cx, &project).channels[1].post.is_empty());
    // Seed the project's typed clipboard from the study. No startup processor
    // or compiled control in the playing project can serve as the preview.
    let stereo = matches!(target, Target::Right);
    let gain = donor_gain(stereo);
    let original = if stereo { 0.25 } else { 0.75 };
    let base = seed_gain(&mut main, &project, &gain);
    let path = dir.path().join("manual-gain.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut main, &path));
    insertion::command(&mut main, "mixer-chain-1-post", "mixer-paste");
    let mut samples = Vec::new();
    let paste = "Paste Project Effect";
    let edit = "Edit Project Effect";
    let first = mixer(cx, &project).channels[1].post[0].id.clone();
    if let Some(pass) = &playing {
        pass.wait(&mut main, base + 1, 1);
        samples.push(sample_window(
            pass,
            &mut main,
            "paste",
            if stereo { [0.75, 0.25] } else { [0.75; 2] },
        ));
    }
    let (row, owner, initial, prior, sibling) = match target {
        Target::Original | Target::Right => (FIRST, first.clone(), 1_u32, paste, None),
        Target::Duplicate => {
            assert_history(cx, &project, true, Some(paste));
            insertion::command(&mut main, FIRST, "mixer-duplicate");
            assert_history(cx, &project, true, Some("Duplicate Project Effect"));
            let pair = mixer(cx, &project);
            let [original, copy] = pair.channels[1].post.as_slice() else {
                panic!("expected exactly two gains");
            };
            assert_eq!(original.id, first);
            assert_ne!(original.id, copy.id);
            assert_eq!(original.name, copy.name);
            if let Some(pass) = &playing {
                pass.wait(&mut main, base + 2, 2);
                samples.push(sample_window(
                    pass,
                    &mut main,
                    "duplicate",
                    [0.75 * 0.75; 2],
                ));
            }
            // Equal amounts would hide a preview routed to the wrong writer.
            // Give the first owner a different committed value before dragging
            // its copy, and check its entire authored interface at each step.
            let mut source = open_knob(cx, &shell, &mut main, FIRST, &first);
            let top = windows::dial_top(&mut source);
            source.simulate_click(top, Modifiers::default());
            source.run_until_parked();
            assert_history(cx, &project, true, Some(edit));
            let fixed = windows::snapshot(cx, &project, &first);
            let duplicate = windows::snapshot(cx, &project, &copy.id);
            let left = &fixed.interface.widgets[1];
            let right = &duplicate.interface.widgets[1];
            assert_ne!(left.id, right.id);
            let BsbKind::Knob { value, binding, .. } = &left.kind else {
                panic!("expected the original knob");
            };
            assert!((*value - 0.5).abs() < 1e-6);
            let BsbKind::Knob { binding: other, .. } = &right.kind else {
                panic!("expected the duplicate knob");
            };
            assert!(binding.parameter_id.is_some());
            assert_ne!(binding.parameter_id, other.parameter_id);
            if let Some(pass) = &playing {
                pass.wait(&mut main, base + 3, 3);
                samples.push(sample_window(pass, &mut main, "original", [0.5 * 0.75; 2]));
            }
            main.update(|window, _| window.activate_window());
            (SECOND, copy.id.clone(), 3, edit, Some(fixed))
        }
    };
    let gains = |amount: f64| match target {
        Target::Original => [amount; 2],
        Target::Duplicate => [0.5 * amount; 2],
        Target::Right => [0.75, amount],
    };
    let before = windows::snapshot(cx, &project, &owner);
    let knob = if stereo { 2 } else { 1 };
    let cursor = initial as usize;
    let committed = cursor + 1;
    let check = |step: u32, cursor, label, expected: f64| {
        assert_history(cx, &project, true, Some(label));
        let position = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!(
            (position.cursor, position.len, position.revision),
            (cursor, (step as usize).min(committed), base + step)
        );
        if let Some(fixed) = &sibling {
            assert_eq!(&windows::snapshot(cx, &project, &first), fixed);
        }
        let effect = windows::snapshot(cx, &project, &owner);
        if stereo {
            assert_eq!(effect.interface.widgets[1], before.interface.widgets[1]);
        }
        let BsbKind::Knob { value, binding, .. } = &effect.interface.widgets[knob].kind else {
            panic!("missing pasted knob");
        };
        assert!(binding.parameter_id.is_some());
        assert_eq!(binding.fixed_value, Some(*value));
        assert!(
            (*value - expected).abs() < 1e-6,
            "expected {expected}, got {value}"
        );
    };
    check(initial, cursor, prior, original);
    let mut child = open_knob(cx, &shell, &mut main, row, &owner);
    let mut top = windows::dial_top(&mut child);
    let zoom = child.update(|window, _| f32::from(window.rem_size()) / 16.);
    if stereo {
        // The right knob is 80 authored units to the right of its sibling.
        top += point(px(80. * zoom), px(0.));
        assert!(
            child
                .debug_bounds("bsb-performance")
                .unwrap()
                .contains(&top)
        );
    }
    // 36 px origin, 16 px caption, 30 px radius. Straight left selects 1/6.
    let left = top + point(px(-18. * zoom), px(14. * zoom));
    let mods = Modifiers::default();
    let button = MouseButton::Left;
    for cancel in [true, false] {
        child.simulate_mouse_down(left, button, mods);
        child.run_until_parked();
        child.simulate_mouse_move(top, Some(button), mods);
        child.run_until_parked();
        check(initial, cursor, prior, original);
        if let Some(pass) = &playing {
            samples.push(sample_window(pass, &mut child, "drag", gains(0.5)));
        }
        if cancel {
            key(&mut child, "escape");
            check(initial, cursor, prior, original);
            if let Some(pass) = &playing {
                samples.push(sample_window(pass, &mut child, "Escape", gains(original)));
            }
            child.simulate_mouse_up(top, button, mods);
            child.run_until_parked();
            check(initial, cursor, prior, original);
        } else {
            child.simulate_mouse_move(left, Some(button), mods);
            child.run_until_parked();
            check(initial, cursor, prior, original);
            if let Some(pass) = &playing {
                samples.push(sample_window(
                    pass,
                    &mut child,
                    "before release",
                    gains(1. / 6.),
                ));
            }
            child.simulate_mouse_up(left, button, mods);
            child.run_until_parked();
        }
    }
    check(initial + 1, committed, edit, 1. / 6.);
    if let Some(pass) = &playing {
        pass.wait(&mut main, base + initial + 1, initial + 1);
        samples.push(sample_window(pass, &mut main, "release", gains(1. / 6.)));
    }
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    check(initial + 2, cursor, prior, original);
    if let Some(pass) = playing {
        pass.wait(&mut main, base + initial + 2, initial + 2);
        samples.push(sample_window(&pass, &mut main, "Undo", gains(original)));
        pass.finish(&mut main, 6.1);
        verify(&path, samples);
    }
}

fn open_knob(
    cx: &TestAppContext,
    shell: &Entity<Workbench>,
    main: &mut VisualTestContext,
    row: &'static str,
    target: &str,
) -> VisualTestContext {
    insertion::command(main, row, "mixer-open-effect");
    let mut child = windows::effect_window(cx, windows::handle(cx, shell, target));
    // Creating a simulated detached frame does not activate it. Only an
    // active interface can acquire a sounding preview on pointer down.
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    assert!(child.update(|window, _| window.is_window_active()));
    child
}

// Leave the knob held while audio progresses through each observation.
// The transient writes have no project revision or adoption receipt.
fn sample_window(
    pass: &Performance,
    view: &mut VisualTestContext,
    stage: &'static str,
    gain: [f64; 2],
) -> (&'static str, usize, [f64; 2]) {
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

fn verify(path: &Path, windows: Vec<(&str, usize, [f64; 2])>) {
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
            for ((sample, raw), factor) in frame.as_chunks::<8>().0.iter().zip(input).zip(gain) {
                let actual = f64::from_le_bytes(*sample);
                assert!(
                    (actual - raw * factor).abs() < 1e-6,
                    "{stage} frame {n}: {actual} vs {}",
                    raw * factor
                );
            }
        }
    }
}
