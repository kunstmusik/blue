use super::*;
use crate::engine::{MachineApplyStatus as Status, Player};
use gpui_kit::EntityInputHandler;

fn scheduled(
    cx: &mut TestAppContext,
) -> (Study, VisualTestContext, VisualTestContext, Entity<Player>) {
    let (study, mut main) = study_from(
        cx,
        include_str!("../../../../../../rust/fixtures/scheduled-track-piano.blue"),
    );
    let child = open(&study, &mut main);
    let player = cx.read(|cx| study.shell.read(cx).player.clone());
    let doc = cx.read(|cx| study.project.read(cx).document().unwrap().clone());
    player.update(cx, |player, cx| {
        player.install_test_schedule(&doc, true);
        cx.notify();
    });
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Current);
    (study, main, child, player)
}

fn status(study: &Study, cx: &TestAppContext) -> Status {
    cx.read(|cx| {
        study
            .shell
            .read(cx)
            .player
            .read(cx)
            .track_apply_status(study.project.read(cx).document().unwrap(), &study.track)
    })
}

fn shortcut(child: &mut VisualTestContext) {
    child.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-enter"
    } else {
        "ctrl-shift-enter"
    });
    child.run_until_parked();
}

#[gpui::test]
fn track_apply_without_a_pass_leaves_the_draft_alone(cx: &mut TestAppContext) {
    let (study, mut main) = study(cx);
    create(&study, &mut main, TrackInstrumentKind::Generic);
    let before = xml(&study, cx);
    let mut child = draft_body(&study, &mut main);
    shortcut(&mut child);
    click(&mut child, "track-apply");
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    assert_eq!(status(&study, cx), Status::Unavailable);
}

fn mark_body(
    study: &Study,
    child: &mut VisualTestContext,
) -> Entity<gpui_kit::component::input::EditorState> {
    click(child, "instrument-body");
    child.update(|window, cx| {
        let input = study
            .project
            .read(cx)
            .editor_of(&study.track, InstrumentTab::Body)
            .unwrap()
            .clone();
        input.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "五", None, window, cx)
        });
        input
    })
}

#[gpui::test]
fn track_apply_waits_for_body_composition_and_coalesces_clicks(cx: &mut TestAppContext) {
    let (study, _main, mut child, _player) = scheduled(cx);
    let before = xml(&study, cx);
    let input = mark_body(&study, &mut child);
    click(&mut child, "track-apply");
    click(&mut child, "track-apply");
    assert!(cx.read(|cx| study.project.read(cx).project_code_composing(cx)));
    assert_eq!(status(&study, cx), Status::Current);
    assert_eq!(xml(&study, cx), before);
    child.update(|window, cx| input.update(cx, |editor, cx| editor.unmark_text(window, cx)));
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Applying);
    assert!(xml(&study, cx).contains('五'));
}

#[gpui::test]
fn track_apply_click_does_not_follow_composition_to_a_replayed_pass(cx: &mut TestAppContext) {
    let (study, _main, mut child, player) = scheduled(cx);
    let before = xml(&study, cx);
    let input = mark_body(&study, &mut child);
    click(&mut child, "track-apply");
    let doc = cx.read(|cx| study.project.read(cx).document().unwrap().clone());
    player.update(cx, |player, cx| {
        player.stop();
        player.install_test_schedule(&doc, true);
        cx.notify();
    });
    child.update(|window, cx| input.update(cx, |editor, cx| editor.unmark_text(window, cx)));
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Current);
    assert_eq!(xml(&study, cx), before);
    assert!(text(&study, cx, InstrumentTab::Body).contains('五'));
}

#[gpui::test]
fn track_apply_retries_the_committed_body_without_duplicate_history(cx: &mut TestAppContext) {
    let (study, mut main, mut child, player) = scheduled(cx);
    let before = xml(&study, cx);
    type_body(&mut child, "outs 0, 0");
    shortcut(&mut child);
    assert_eq!(status(&study, cx), Status::Applying);
    let after = xml(&study, cx);
    assert!(after.contains("outs 0, 0"));
    let applied = cx.read(|cx| study.project.read(cx).document().unwrap().revision());
    click(&mut child, "track-apply");
    assert_eq!(status(&study, cx), Status::Applying);
    player.update(cx, |player, cx| {
        player.reject_test_track_apply(&player.test_track_token(), "invalid opcode");
        cx.notify();
    });
    child.run_until_parked();
    assert!(matches!(status(&study, cx), Status::Failed(_)));
    assert!(child.debug_bounds("track-output").is_some());
    click(&mut child, "track-dismiss");
    assert!(child.debug_bounds("track-apply-message").is_none());
    click(&mut child, "track-apply");
    assert_eq!(status(&study, cx), Status::Applying);
    assert_eq!(
        cx.read(|cx| study.project.read(cx).document().unwrap().revision()),
        applied
    );
    player.update(cx, |player, cx| {
        player.stop();
        cx.notify();
    });
    main.run_until_parked();
    undo(&mut main);
    assert_eq!(xml(&study, cx), before);
    main.dispatch_action(crate::RedoProject);
    main.run_until_parked();
    assert_eq!(xml(&study, cx), after);
}

#[gpui::test]
fn closing_apply_preserves_other_composition_and_waits_for_explicit_audio_apply(
    cx: &mut TestAppContext,
) {
    use blue_data::project::ProjectCodeField::GlobalScore;
    let (study, mut main, mut child, _player) = scheduled(cx);
    let before = xml(&study, cx);
    type_body(&mut child, "outs 0, 0");
    click(&mut child, "orchestra-tab-comments");
    click(&mut child, "instrument-comments");
    child.simulate_input("same history step");
    child.run_until_parked();
    let input = main.update(|window, cx| {
        let input = study
            .project
            .read(cx)
            .project_code_editor(GlobalScore)
            .unwrap()
            .clone();
        input.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "; 五", None, window, cx)
        });
        input
    });
    main.run_until_parked();
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    child.simulate_prompt_answer("Apply");
    child.run_until_parked();
    assert!(editor(&study, cx).is_none());
    let applied = xml(&study, cx);
    assert!(applied.contains("outs 0, 0") && applied.contains("same history step"));
    assert!(!applied.contains("; 五"));
    assert_eq!(status(&study, cx), Status::Pending);
    main.update(|window, cx| {
        assert_eq!(
            study.project.read(cx).project_code_editor(GlobalScore),
            Some(&input)
        );
        assert!(input.read(cx).is_composing());
        input.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "", window, cx)
        });
    });
    main.run_until_parked();
    undo(&mut main);
    assert_eq!(xml(&study, cx), before);
}

#[gpui::test]
fn track_apply_after_save_and_close_does_not_report_to_reopened_frame(cx: &mut TestAppContext) {
    let (study, mut main, mut child, player) = scheduled(cx);
    type_body(&mut child, "outs 0, 0");
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Pending);
    click(&mut child, "track-apply");
    assert_eq!(status(&study, cx), Status::Applying);
    let old = cx.read(|cx| player.read(cx).test_track_token());
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(editor(&study, cx).is_none());
    let mut reopened = open(&study, &mut main);
    assert_eq!(status(&study, cx), Status::Pending);
    click(&mut reopened, "track-apply");
    let current = cx.read(|cx| player.read(cx).test_track_token());
    assert!(!std::sync::Arc::ptr_eq(&old, &current));
    player.update(cx, |player, cx| {
        player.reject_test_track_apply(&old, "late refusal");
        cx.notify();
    });
    reopened.run_until_parked();
    assert!(reopened.debug_bounds("track-apply-message").is_none());
    assert_eq!(status(&study, cx), Status::Applying);
    assert!(cx.read(|cx| std::sync::Arc::ptr_eq(&current, &player.read(cx).test_track_token())));
}

#[gpui::test]
fn track_apply_does_not_publish_a_newer_draft_for_a_delayed_click(cx: &mut TestAppContext) {
    use super::super::apply::Request;
    let (study, _main, mut child, player) = scheduled(cx);
    let before = xml(&study, cx);
    type_body(&mut child, "outs 0, 0");
    let (request, view) = cx.read(|cx| {
        (
            Request::capture(study.project.read(cx), player.read(cx)).unwrap(),
            study
                .shell
                .read(cx)
                .track_instrument_view(&study.track)
                .unwrap()
                .clone(),
        )
    });
    type_body(&mut child, "outs 1, 1");
    view.update(cx, |_, cx| cx.emit(request));
    child.run_until_parked();
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 1, 1");
    assert_eq!(status(&study, cx), Status::Current);
}

#[gpui::test]
fn track_apply_preserves_competing_udo_and_body_drafts(cx: &mut TestAppContext) {
    let (study, mut main, mut child, _player) = scheduled(cx);
    main.dispatch_action(crate::ShowOpcodes);
    main.run_until_parked();
    click(&mut main, "opcode-add");
    click(&mut main, "opcode-row-0");
    click(&mut main, "opcode-name");
    main.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a backspace"
    } else {
        "ctrl-a backspace"
    });
    main.run_until_parked();
    let before = xml(&study, cx);
    type_body(&mut child, "outs 0, 0");
    click(&mut child, "track-apply");
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    assert!(cx.read(|cx| study.shell.read(cx).opcode_draft(cx)));
    assert!(!matches!(status(&study, cx), Status::Applying));
}

#[gpui::test]
fn track_apply_leaves_ime_enter_to_the_editor(cx: &mut TestAppContext) {
    let (study, _main, mut child, _player) = scheduled(cx);
    let before = xml(&study, cx);
    let input = mark_body(&study, &mut child);
    shortcut(&mut child);
    child.update(|window, cx| input.update(cx, |editor, cx| editor.unmark_text(window, cx)));
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Current);
    assert_eq!(xml(&study, cx), before);
}

#[gpui::test]
fn track_apply_cannot_commit_a_comment_beside_the_body(cx: &mut TestAppContext) {
    let (study, _main, mut child, _player) = scheduled(cx);
    let before = xml(&study, cx);
    type_body(&mut child, "outs 0, 0");
    click(&mut child, "orchestra-tab-comments");
    click(&mut child, "instrument-comments");
    child.simulate_input("keep pending");
    child.run_until_parked();
    click(&mut child, "track-apply");
    assert!(child.has_pending_prompt());
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    assert_eq!(text(&study, cx, InstrumentTab::Comments), "keep pending");
    assert_eq!(status(&study, cx), Status::Current);
}

#[gpui::test]
fn track_apply_does_not_settle_global_score_or_publish_cancelled_preedit(cx: &mut TestAppContext) {
    use blue_data::project::ProjectCodeField;
    let (study, mut main, mut child, _player) = scheduled(cx);
    let before = xml(&study, cx);
    let input = mark_body(&study, &mut child);
    click(&mut child, "track-apply");
    let score = cx.read(|cx| {
        study
            .project
            .read(cx)
            .project_code_editor(ProjectCodeField::GlobalScore)
            .unwrap()
            .clone()
    });
    main.update(|window, cx| {
        score.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "; other", window, cx)
        })
    });
    child.update(|window, cx| {
        input.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "", window, cx)
        })
    });
    child.run_until_parked();
    assert_eq!(status(&study, cx), Status::Current);
    assert!(!child.has_pending_prompt());
    click(&mut child, "track-apply");
    assert!(child.has_pending_prompt());
    assert_eq!(xml(&study, cx), before);
    assert!(cx.read(|cx| score.read(cx).text().to_string().contains("; other")));
}

/// Keep an unchanged second pass sounding while correcting a rejected Track
/// edit. Both captures use the paced null driver, never a hardware output.
#[gpui::test]
#[ignore = "requires Blue Engine scheduled Orchestra and two paced null captures"]
fn track_apply_sounds_only_on_later_notes_in_the_requesting_project(cx: &mut TestAppContext) {
    use crate::workbench::docking_test::{
        click_transport,
        server_playback::{capture, drive},
    };
    use std::time::{Duration, Instant};
    let source = include_str!("../../../../../../rust/fixtures/scheduled-track-piano.blue")
        .replace("<start>9</start>", "<start>5</start>");
    let (study, mut main) = study_from(cx, &source);
    let (other, mut peer) = study_from(cx, &source);
    let mut child = open(&study, &mut main);
    let original = text(&study, cx, InstrumentTab::Body);
    let left = study._dir.path().join("changed.pcm");
    let right = other._dir.path().join("reference.pcm");
    let player = capture(&study.shell, &mut main, &left);
    let reference = capture(&other.shell, &mut peer, &right);
    click_transport(&mut peer, "blue-play");
    click_transport(&mut main, "blue-play");
    let until = |main: &mut VisualTestContext, check: fn(&Status, f64) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(14);
        loop {
            drive(main);
            let done = main.update(|_, cx| {
                let p = player.read(cx);
                let status =
                    p.track_apply_status(study.project.read(cx).document().unwrap(), &study.track);
                assert!(
                    Instant::now() < deadline && p.active(),
                    "waiting for Track at {:?}: {status:?} {} {}",
                    p.elapsed(),
                    p.status(),
                    p.messages()
                );
                check(&status, p.elapsed().unwrap_or_default())
            });
            if done {
                break;
            }
        }
    };
    until(&mut main, |s, t| t > 0.25 && *s == Status::Current);
    type_body(&mut child, "not_an_opcode 1");
    click(&mut child, "track-apply");
    until(&mut main, |s, _| matches!(s, Status::Failed(_)));
    type_body(&mut child, &original.replace(", p4", ", p4 + 550"));
    shortcut(&mut child);
    until(&mut main, |s, _| *s == Status::Applied);
    assert!(cx.read(|cx| player.read(cx).elapsed().unwrap()) < 4.9);
    until(&mut main, |_, t| t > 5.7);
    let deadline = Instant::now() + Duration::from_secs(8);
    while cx.read(|cx| reference.read(cx).elapsed().unwrap_or_default()) < 5.7 {
        assert!(Instant::now() < deadline);
        drive(&mut peer);
    }
    click_transport(&mut main, "blue-stop");
    click_transport(&mut peer, "blue-stop");
    for (path, changed) in [(left, true), (right, false)] {
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        let rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let frames = bytes[16..].as_chunks::<16>().0;
        let level = |time: f64, hz: f64| {
            let from = (time * rate as f64) as usize;
            let data = &frames[from..from + rate / 4];
            let (mut re, mut im) = (0., 0.);
            for (i, frame) in data.iter().enumerate() {
                let sample = f64::from_le_bytes(frame[..8].try_into().unwrap());
                let (sin, cos) = (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin_cos();
                re += cos * sample;
                im += sin * sample;
            }
            2. * re.hypot(im) / data.len() as f64
        };
        let held = level(5.1, 261.626);
        let old = level(5.1, 329.628);
        let new = level(5.1, 879.628);
        eprintln!("changed={changed} held={held}, original={old}, replacement={new}");
        assert!(level(0.5, 261.626) > 0.1 && held > 0.1);
        assert!(if changed {
            new > 0.1 && old < 0.01
        } else {
            old > 0.1 && new < 0.01
        });
    }
}

/// Interrupt a queued Apply while paused, then confirm the saved body
/// twice between attacks from a new editor.
#[gpui::test]
#[ignore = "requires Blue Engine scheduled Orchestra and paced null capture"]
fn track_apply_pause_close_then_reopen_and_confirm_twice(cx: &mut TestAppContext) {
    use crate::engine::OrdinaryPauseCommand::{Pause, Resume};
    use crate::workbench::docking_test::{
        click_transport,
        server_playback::{capture, drive},
    };
    use std::time::{Duration, Instant};
    let source = include_str!("../../../../../../rust/fixtures/scheduled-track-piano.blue")
        .replace("<start>9</start>", "<start>5</start>");
    let (study, mut main) = study_from(cx, &source);
    let mut child = open(&study, &mut main);
    let player = capture(
        &study.shell,
        &mut main,
        &study._dir.path().join("retry.pcm"),
    );
    click_transport(&mut main, "blue-play");
    let until = |main: &mut VisualTestContext, check: fn(&Status, f64, bool) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            drive(main);
            if main.update(|_, cx| {
                let p = player.read(cx);
                let status =
                    p.track_apply_status(study.project.read(cx).document().unwrap(), &study.track);
                assert!(
                    Instant::now() < deadline && p.active(),
                    "Track at {:?}: {status:?} {} {}",
                    p.elapsed(),
                    p.status(),
                    p.messages()
                );
                p.ordinary_pause_status().is_some_and(|state| {
                    state.pending.is_none()
                        && check(&status, p.elapsed().unwrap_or_default(), state.paused)
                })
            }) {
                break;
            }
        }
    };
    until(&mut main, |s, t, _| t > 0.25 && *s == Status::Current);
    let run = cx.read(|cx| player.read(cx).ordinary_pause_status().unwrap().run);
    player.update(cx, |p, _| p.command_ordinary_pause(run, Pause).unwrap());
    until(&mut main, |_, _, paused| paused);
    let changed = text(&study, cx, InstrumentTab::Body).replace(", p4", ", p4 + 110");
    type_body(&mut child, &changed);
    shortcut(&mut child);
    assert_eq!(status(&study, cx), Status::Applying);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(editor(&study, cx).is_none());
    player.update(cx, |p, _| p.command_ordinary_pause(run, Resume).unwrap());
    until(&mut main, |s, t, paused| {
        t > 0.65 && !paused && *s == Status::Pending
    });
    let mut child = open(&study, &mut main);
    assert_eq!(text(&study, cx, InstrumentTab::Body), changed);
    click(&mut child, "instrument-body");
    shortcut(&mut child);
    assert_eq!(status(&study, cx), Status::Applying);
    let revision = cx.read(|cx| study.project.read(cx).document().unwrap().revision());
    until(&mut main, |s, _, _| *s == Status::Applied);
    click(&mut child, "track-apply");
    assert_eq!(status(&study, cx), Status::Applying);
    until(&mut main, |s, _, _| *s == Status::Applied);
    assert!(cx.read(|cx| player.read(cx).elapsed().unwrap()) < 4.9);
    until(&mut main, |s, t, _| t > 5.2 && *s == Status::Applied);
    assert_eq!(
        cx.read(|cx| study.project.read(cx).document().unwrap().revision()),
        revision
    );
    click_transport(&mut main, "blue-stop");
}
