use super::{Command, InputEvent, Request, ScratchPad, Workbench};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
};
use gpui_kit as gpui;
use gpui_kit::{Entity, EntityInputHandler as _, Modifiers, TestAppContext, VisualTestContext};

fn open(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ScratchPad>,
    VisualTestContext,
) {
    let (dir, owner, mut view) = open_score(cx, SINE, true);
    assert!(view.debug_bounds("scratch-pad").is_none());
    view.dispatch_action(crate::ShowScratchPad);
    view.run_until_parked();
    assert!(view.debug_bounds("scratch-pad").is_some());
    let pad = cx.read(|cx| owner.read(cx).scratch_pad.clone().unwrap());
    (dir, owner, pad, view)
}

fn type_notes(view: &mut VisualTestContext, pad: &Entity<ScratchPad>, notes: &'static str) {
    view.update(|window, cx| {
        let input = pad.read(cx).buffer.as_ref().unwrap().input.clone();
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value(notes, window, cx);
            cx.emit(InputEvent::Change);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn scratch_pad_reopens_at_the_current_revision_after_a_floating_frame_closes(
    cx: &mut TestAppContext,
) {
    let (_dir, owner, pad, mut main) = open(cx);
    let id = cx.read(|cx| {
        owner
            .read(cx)
            .pane_for(crate::workbench::PanelKey::ScratchPad, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| owner.update(cx, |view, cx| view.float_panels(id, false, window, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| owner.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.refresh());
    child.run_until_parked();
    type_notes(&mut child, &pad, "floating");
    child.dispatch_action(crate::ApplyProject);
    child.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            pad.read(cx)
                .current(cx)
                .unwrap()
                .scratch_pad()
                .unwrap()
                .text,
            "floating"
        )
    });
    child.simulate_close();
    main.run_until_parked();
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    main.dispatch_action(crate::ShowScratchPad);
    main.run_until_parked();
    cx.read(|cx| {
        let view = pad.read(cx);
        let buffer = view.buffer.as_ref().unwrap();
        assert_eq!(buffer.input.read(cx).text().to_string(), "");
        assert_eq!(buffer.revision, view.current(cx).unwrap().revision());
    });
    type_notes(&mut main, &pad, "replacement");
    main.dispatch_action(crate::ApplyProject);
    main.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            pad.read(cx)
                .current(cx)
                .unwrap()
                .scratch_pad()
                .unwrap()
                .text,
            "replacement"
        )
    });
}

#[gpui::test]
fn scratch_pad_save_and_wrap_replay_restore_saved_state(cx: &mut TestAppContext) {
    let (dir, _, pad, mut view) = open(cx);
    let notes = "　🎵 comparison\n\t a & b ";
    type_notes(&mut view, &pad, notes);
    cx.read(|cx| {
        let pad = pad.read(cx);
        assert!(pad.dirty(cx));
        assert_eq!(pad.current(cx).unwrap().scratch_pad().unwrap().text, "");
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();

    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let disk = reopened
        .history()
        .unwrap()
        .document()
        .scratch_pad()
        .unwrap();
    assert_eq!(disk.text, notes);
    assert!(disk.word_wrap_enabled);

    let toggle = view.debug_bounds("scratch-pad-wrap").unwrap().center();
    view.simulate_click(toggle, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        let history = pad.project.read(cx).history().unwrap();
        assert!(!pad.buffer.as_ref().unwrap().wrap);
        assert_eq!(history.undo_label(), Some("Disable Scratch Pad Word Wrap"));
        assert!(history.dirty());
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        let history = pad.project.read(cx).history().unwrap();
        assert!(pad.buffer.as_ref().unwrap().wrap);
        assert!(!history.dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        let draft = pad.buffer.as_ref().unwrap();
        assert!(!draft.wrap);
        assert_eq!(draft.input.read(cx).text().to_string(), notes);
    });
}

#[gpui::test]
fn add_marker_captures_playhead_before_saving_pending_notes(cx: &mut TestAppContext) {
    let (_dir, owner, pad, mut view) = open(cx);
    type_notes(&mut view, &pad, "cue");
    let expected = view.update(|_, cx| {
        owner
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.set_test_elapsed(Some(0.5)));
        let transport = pad.read(cx).project.read(cx).transport().unwrap();
        transport.bounded_playhead(0.5).0
    });
    assert!(expected > 0.);
    view.dispatch_action(crate::AddMarker);
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        assert!(!pad.dirty(cx));
        let project = pad.project.read(cx);
        assert_eq!(
            project.marker_state().unwrap().markers[0].beat,
            Some(expected)
        );
        assert_eq!(project.history().unwrap().position().len, 2);
    });
}

#[gpui::test]
fn pending_project_text_protects_both_editors(cx: &mut TestAppContext) {
    let (_dir, owner, pad, mut view) = open(cx);
    let title = cx.read(|cx| {
        pad.read(cx)
            .project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .title
            .clone()
    });
    view.update(|window, cx| {
        title.update(cx, |title, cx| {
            title.set_value("New title", window, cx);
            cx.emit(InputEvent::Change);
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("scratch-pad-pending-project").is_some());
    let wrap = view.debug_bounds("scratch-pad-wrap").unwrap();
    view.simulate_click(wrap.center(), Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| assert!(pad.read(cx).buffer.as_ref().unwrap().wrap));
    // Simulate a change already queued before the pending flag was rendered.
    type_notes(&mut view, &pad, "retained");
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            assert!(!owner.apply_project_command(Command::Save, window, cx));
        })
    });
    cx.read(|cx| {
        let pad = pad.read(cx);
        assert_eq!(
            pad.buffer
                .as_ref()
                .unwrap()
                .input
                .read(cx)
                .text()
                .to_string(),
            "retained"
        );
        assert_eq!(title.read(cx).text().to_string(), "New title");
        assert!(!pad.project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn scratch_pad_ime_and_escape_keep_project_redo_available(cx: &mut TestAppContext) {
    let (_, owner, pad, mut view) = open(cx);
    type_notes(&mut view, &pad, "old");
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();

    view.update(|window, cx| {
        let input = pad.read(cx).buffer.as_ref().unwrap().input.clone();
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.replace_and_mark_text_in_range(None, "試", None, window, cx);
        });
        owner.update(cx, |owner, cx| {
            assert!(!owner.apply_project_command(Command::Save, window, cx));
            assert!(!owner.apply_project_command(Command::Redo, window, cx));
        });
        let pad = pad.read(cx);
        let history = pad.project.read(cx).history().unwrap();
        assert!(input.read(cx).is_composing());
        assert_eq!(history.redo_label(), Some("Edit Scratch Pad"));
        assert_eq!(history.document().scratch_pad().unwrap().text, "");
        input.update(cx, |input, cx| input.unmark_text(window, cx));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        assert!(!pad.dirty(cx));
        assert_eq!(
            pad.project.read(cx).history().unwrap().redo_label(),
            Some("Edit Scratch Pad")
        );
    });
}

#[gpui::test]
fn scratch_pad_rejects_queued_wrap_from_an_older_revision(cx: &mut TestAppContext) {
    let (_, _, pad, mut view) = open(cx);
    let scope = view.update(|window, cx| pad.read(cx).scope(window, cx).unwrap());
    type_notes(&mut view, &pad, "committed");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();

    view.update(|_, cx| {
        pad.update(cx, |_, cx| {
            cx.emit(Request {
                scope,
                wrap: Some(false),
            })
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let pad = pad.read(cx);
        let snapshot = pad.current(cx).unwrap().scratch_pad().unwrap();
        assert_eq!(snapshot.text, "committed");
        assert!(snapshot.word_wrap_enabled);
    });
}

#[gpui::test]
fn remote_commands_cannot_settle_scratch_pad_or_reset_history(cx: &mut TestAppContext) {
    use blue_host::mcp::edit::{Action, Change, Receipt};
    use blue_host::osc::Command as Osc;
    let (_dir, owner, pad, mut view) = open(cx);
    let project = cx.read(|cx| pad.read(cx).project.clone());
    view.update(|_, cx| project.update(cx, |p, _| p.set_test_history_limit(256)));
    type_notes(&mut view, &pad, "private notes");
    view.update(|window, cx| {
        owner.update(cx, |shell, cx| {
            for action in [
                Action::Play,
                Action::Render {
                    filename: "test.wav".into(),
                    choose: false,
                },
            ] {
                let h = project.read(cx).history().unwrap();
                let expected = Receipt {
                    document_id: h.document().document_id().into(),
                    revision: h.document().revision().into(),
                    state_id: crate::workbench::control_summary::state_id(h),
                };
                assert!(
                    shell
                        .control_check(&Change { expected, action }, window, cx)
                        .is_err()
                );
            }
            for cue in [Osc::ScorePlay, Osc::ScoreRewind, Osc::ScoreMarkerNext] {
                shell.osc_command(cue, window, cx);
            }
        })
    });
    view.run_until_parked();
    assert!(!view.has_pending_prompt());
    cx.read(|cx| {
        assert!(pad.read(cx).dirty(cx));
        assert_eq!(project.read(cx).history().unwrap().document().revision(), 0);
    });
}
