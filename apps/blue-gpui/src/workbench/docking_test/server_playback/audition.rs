use super::{capture, drive, editable, finish, open_input};
use crate::{engine::Player, test_support::SINE, workbench::Playback};
use gpui_kit::{self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::time::{Duration, Instant};

#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn audition_plays_only_the_selected_voice_without_changing_the_project(cx: &mut TestAppContext) {
    let begin = SINE.find("<soundLayer ").unwrap();
    let end = SINE.find("</soundLayer>").unwrap() + "</soundLayer>".len();
    let other = SINE[begin..end]
        .replace("Layer 1", "Other")
        .replace("440", "880");
    let xml = format!("{}{}{}", &SINE[..end], other, &SINE[end..]);
    let (dir, _, input) = editable(&xml);
    let (shell, view) = open_input(cx, input);
    let path = dir.path().join("audition.pcm");
    let player = capture(&shell, view, &path);
    view.run_until_parked();
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    let state = |cx: &gpui::App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        let history = editor.history().unwrap();
        (
            history.document().project().unwrap().save_xml(),
            history.dirty(),
            editor.score_selection().to_vec(),
        )
    };
    let before = view.update(|_, cx| state(cx));
    assert_eq!(before.2.len(), 1);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-a"
    } else {
        "ctrl-shift-a"
    });
    view.run_until_parked();
    let (status, log, _) = finish(&player, view, 2.2);
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{status}: {log}: {e}"));
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let data = &bytes[16 + rate / 4 * 16..16 + rate / 2 * 16];
    let tone = |hz: f64| {
        let mut power = [0.0_f64; 2];
        for (i, frame) in data.as_chunks::<16>().0.iter().enumerate() {
            let value = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let phase = std::f64::consts::TAU * hz * i as f64 / rate as f64;
            power[0] += value * phase.sin();
            power[1] += value * phase.cos();
        }
        power[0].hypot(power[1]) * 8. / rate as f64
    };
    assert!(tone(440.) > 0.1 && tone(880.) < 0.001, "{status}: {log}");
    assert_eq!(view.update(|_, cx| state(cx)), before);
}

fn wait_for_handoff(
    view: &mut VisualTestContext,
    player: &Entity<Player>,
    ready: impl Fn(&Player) -> bool,
) {
    let until = Instant::now() + Duration::from_secs(10);
    while !view.update(|_, cx| ready(player.read(cx))) {
        view.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                !player.failed && Instant::now() < until,
                "{}",
                player.messages()
            );
        });
        drive(view);
    }
}

/// Wait until Project Audio is parked and has published its state, and return
/// the fence seen then. Readiness comes from the live input port, which the
/// engine worker changes at any time, so a second read may differ.
fn wait_until_parked(view: &mut VisualTestContext, player: &Entity<Player>) -> (u64, u64) {
    let seen = std::cell::Cell::new(None);
    wait_for_handoff(view, player, |p| {
        seen.set(
            p.clips_status()
                .filter(|status| status.state.is_some())
                .and_then(|_| p.audition_yield_fence()),
        );
        seen.get().is_some()
    });
    seen.get().unwrap()
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn parked_project_audio_yields_and_rearms_only_for_a_current_audition(cx: &mut TestAppContext) {
    // Keep the scheduled profile but limit the tested selection to two beats.
    let fixture = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");
    let first = fixture.find("<pianoNote>").unwrap();
    let end = fixture.rfind("</pianoNote>").unwrap() + "</pianoNote>".len();
    let note = "<pianoNote><start>0</start><duration>2</duration><octave>8</octave><scaleDegree>0</scaleDegree></pianoNote>";
    let xml = format!("{}{note}{}", &fixture[..first], &fixture[end..]).replace(
        "<csoundBeats>32</csoundBeats>",
        "<csoundBeats>2</csoundBeats>",
    );
    let (dir, _, input) = editable(&xml);
    let (shell, view) = open_input(cx, input);
    let player = capture(&shell, view, &dir.path().join("parked.pcm"));
    // This engine can render the selection inside Project Audio, which needs
    // no yield. It did so whenever its status arrived before the request.
    view.update(|_, cx| player.update(cx, |p, _| p.test_without_shared_audition = true));
    super::click_transport(view, "blue-audio");
    let original = wait_until_parked(view, &player);
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();

    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    assert_eq!(
        view.pending_prompt().unwrap().0,
        "Render selection separately?"
    );
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(wait_until_parked(view, &player), original);

    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    view.update(|_, cx| shell.update(cx, |shell, cx| shell.stop_playback(cx)));
    view.simulate_prompt_answer("Render separately");
    view.run_until_parked();
    view.update(|_, cx| assert!(!player.read(cx).active()));

    super::click_transport(view, "blue-audio");
    let yielded = wait_until_parked(view, &player);
    let previous_input = view.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap()
    });
    let audition = dir.path().join("yielded-audition.pcm");
    view.update(|_, cx| player.update(cx, |p, _| p.test_capture_path = Some(audition.clone())));
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    view.simulate_prompt_answer("Render separately");
    view.run_until_parked();
    wait_for_handoff(view, &player, |p| {
        p.clips_status().is_none() && p.elapsed().is_some()
    });
    assert!(!previous_input.ready());
    let selection = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                unreachable!()
            };
            let editor = project.read(cx);
            (
                editor.editor_revision(),
                editor.history().unwrap().document().revision(),
                (
                    editor.score_selection().to_vec(),
                    editor.inspected_object().cloned(),
                ),
            )
        })
    };
    let before = selection(view);
    view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone().update(cx, |editor, cx| {
            assert!(editor.clear_for_navigation(window, cx))
        });
    });
    view.run_until_parked();
    let after = selection(view);
    assert_ne!(after.0, before.0);
    assert_eq!(after.1, before.1);
    assert_ne!(after.2, before.2);
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            p.test_capture_path = Some(dir.path().join("rearmed.pcm"))
        })
    });
    wait_for_handoff(view, &player, |p| {
        p.audition_yield_fence()
            .is_some_and(|ready| ready.0 != yielded.0)
    });
    assert!(!previous_input.ready());
    let samples = std::fs::read(&audition).unwrap();
    assert_eq!(&samples[..8], b"BLUEMAST");
    assert!(
        samples[16..]
            .as_chunks::<16>()
            .0
            .iter()
            .any(|frame| { f64::from_le_bytes(frame[..8].try_into().unwrap()).abs() > 0.1 })
    );

    wait_until_parked(view, &player);
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    view.simulate_prompt_answer("Render separately");
    view.run_until_parked();
    wait_for_handoff(view, &player, |p| {
        p.clips_status().is_none() && p.elapsed().is_some()
    });
    super::click_transport(view, "blue-stop");
    for _ in 0..5 {
        drive(view);
    }
    view.update(|_, cx| {
        let p = player.read(cx);
        assert!(!p.active() && !p.audition_handoff_active());
    });
}

#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn audition_zak_curve_modulates_only_the_selected_reader(cx: &mut TestAppContext) {
    let begin = SINE.find("<soundLayer ").unwrap();
    let end = SINE.find("</soundLayer>").unwrap() + "</soundLayer>".len();
    let other = SINE[begin..end]
        .replace("Layer 1", "Unselected")
        .replace("440", "880");
    let curve = r#"<soundLayer name="Zak ramp" heightIndex="3">
        <soundObject type="ZakLineObject"><subjectiveDuration>2</subjectiveDuration>
        <zakline channel="3" min="0" max="1" version="2">
        <linePoint x="0" y="0"/><linePoint x="1" y="1"/>
        </zakline></soundObject></soundLayer>"#;
    // A PolyObject selects its control curve and reader as a single unit.
    let group = format!(
        r#"<soundLayer name="Performance"><soundObject type="PolyObject">
        <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
        {}{curve}</soundObject></soundLayer>"#,
        &SINE[begin..end]
    );
    let xml = format!("{}{}{}{}", &SINE[..begin], group, other, &SINE[end..])
        .replace(
            "aout poscil aenv * iamp, ifreq",
            "kZak zkr 3\nkAmp = iamp * kZak\naout poscil aenv * kAmp, ifreq",
        )
        .replace(
            "</blueData>",
            "<globalOrcSco><globalOrc>zakinit 1, 8</globalOrc></globalOrcSco></blueData>",
        );
    let (dir, _, input) = editable(&xml);
    let (shell, view) = open_input(cx, input);
    view.simulate_resize(gpui::size(gpui::px(1300.), gpui::px(920.)));
    let path = dir.path().join("zak-audition.pcm");
    let player = capture(&shell, view, &path);
    view.run_until_parked();
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    let state = |cx: &gpui::App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        let history = editor.history().unwrap();
        (
            history.document().project().unwrap().save_xml(),
            history.dirty(),
            editor.inspected_object().cloned(),
        )
    };
    let before = view.update(|_, cx| state(cx));
    assert!(before.2.is_some());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-a"
    } else {
        "ctrl-shift-a"
    });
    view.run_until_parked();
    let (status, log, _) = finish(&player, view, 2.2);
    assert_eq!(status, "Finished", "{log}");
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{status}: {log}: {e}"));
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    // At the centers of these two windows the 2 s ramp applies gains of 0.15 and 0.75.
    for (start, expected) in [(rate / 5, 0.03), (rate * 7 / 5, 0.15)] {
        let stop = start + rate / 5;
        let frames = bytes[16 + start * 16..16 + stop * 16].as_chunks::<16>().0;
        let tone = |hz: f64| {
            let mut power = [0.0_f64; 2];
            for (i, frame) in frames.iter().enumerate() {
                let value = f64::from_le_bytes(frame[..8].try_into().unwrap());
                let phase = std::f64::consts::TAU * hz * i as f64 / rate as f64;
                power[0] += value * phase.sin();
                power[1] += value * phase.cos();
            }
            power[0].hypot(power[1]) * 2. / frames.len() as f64
        };
        let selected = tone(440.);
        let unselected = tone(880.);
        assert!(
            (selected - expected).abs() < 0.01 && unselected < 0.001,
            "{status}: {log}: 440 Hz {selected} (expected {expected}), 880 Hz {unselected}"
        );
    }
    assert_eq!(view.update(|_, cx| state(cx)), before);
}

#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn track_clip_preview_isolates_the_selected_excerpt(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let xml = include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue");
    let start = xml.find("<audioClip>").unwrap();
    let end = xml.find("</audioClip>").unwrap() + "</audioClip>".len();
    let other = xml[start..end]
        .replace("source.wav", "other.wav")
        .replace("Source", "Unselected");
    let xml = format!("{}{}{}", &xml[..end], other, &xml[end..]);
    let path = root.join("excerpt.blue");
    std::fs::write(&path, xml).unwrap();
    for (file, gain) in [("source.wav", 4096), ("other.wav", 8192)] {
        crate::test_support::write_track_wave(&root.join(file), gain, -gain);
    }
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            root.as_os_str().to_owned(),
            path.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, view) = open_input(cx, input);
    let pcm = root.join("excerpt.pcm");
    let player = capture(&shell, view, &pcm);
    view.run_until_parked();
    // The second overlapping bar receives the click. Only its samples may play.
    for selector in ["timeline-clip-0-0-1", "track-clip-preview"] {
        let bounds = view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"));
        view.simulate_click(bounds.center(), Modifiers::default());
        view.run_until_parked();
    }
    let (status, log, _) = finish(&player, view, 2.);
    let bytes = std::fs::read(pcm).unwrap_or_else(|e| panic!("{status}: {log}: {e}"));
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let frames = bytes[16..].as_chunks::<16>().0;
    let active = frames
        .iter()
        .filter(|frame| {
            let l = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let r = f64::from_le_bytes(frame[8..].try_into().unwrap());
            (l - 0.25).abs() < 1e-5 && (r + 0.25).abs() < 1e-5
        })
        .count();
    assert!(
        active.abs_diff(24144) <= 128,
        "{status}: {log}: {active} of {} frames",
        frames.len()
    );
    view.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}
