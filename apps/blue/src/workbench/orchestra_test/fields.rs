use super::{click, setup};
use crate::project::ProjectEditor;
use crate::workbench::{orchestra::FinishField, registry::PanelKey};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use std::{fs, sync::atomic::Ordering};

#[gpui::test]
fn inline_fields_cancel_and_commit_without_selecting_the_edited_row(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    // GPUI only dispatches focus and blur for the active window.
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let (instruments, revision, orchestra) = cx.read(|cx| {
        let p = project.read(cx);
        let revision = p.history().unwrap().document().revision();
        let orchestra = shell.read(cx).orchestra.as_ref().unwrap().clone();
        (p.instruments().to_vec(), revision, orchestra)
    });

    click(&mut view, "instrument-id-1");
    view.simulate_input("9");
    view.run_until_parked();
    view.update(|window, cx| {
        let table = orchestra.read(cx);
        assert!(table.field_focused(window, cx));
        assert!(table.field_dirty(cx));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    click(&mut view, "instrument-id-1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let history = p.history().unwrap();
        assert_eq!(p.instruments(), instruments);
        assert_eq!(history.document().revision(), revision);
        assert!(history.undo_label().is_none());
        assert!(orchestra.read(cx).current_field().is_none());
        assert_eq!(p.selected_instrument(), Some(instruments[0].id.as_str()));
    });

    click(&mut view, "instrument-name-1");
    view.simulate_input("  Second voice  ");
    view.run_until_parked();
    click(&mut view, "orchestra-tab-comments");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let history = p.history().unwrap();
        assert_eq!(p.instruments()[1].name, "Second voice");
        assert_eq!(p.instruments()[1].id, instruments[1].id);
        assert_eq!(history.document().revision(), revision + 1);
        assert_eq!(history.undo_label(), Some("Rename Instrument"));
        assert!(orchestra.read(cx).current_field().is_none());
    });

    click(&mut view, "instrument-id-1");
    view.simulate_input("4");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let history = p.history().unwrap();
        let edited = p
            .instruments()
            .iter()
            .find(|row| row.id == instruments[1].id)
            .unwrap();
        assert_eq!(edited.arrangement_id, "4");
        assert_eq!(edited.name, "Second voice");
        assert_eq!(p.selected_instrument(), Some(instruments[0].id.as_str()));
        assert_eq!(history.document().revision(), revision + 2);
        assert_eq!(history.undo_label(), Some("Renumber Instrument"));
        assert!(orchestra.read(cx).current_field().is_none());
    });
}

#[gpui::test]
fn one_line_controls_do_not_indent_or_replace_an_ime_composition(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    use gpui_kit::component::WindowExt as _;
    let (dir, shell, p, mut view) = setup(cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let path = dir.path().join("voices.blue");
    let old = fs::read(&path).unwrap();
    click(&mut view, "instrument-name-0");
    let input = view.update(|w, cx| w.focused_input(cx).unwrap().as_textarea().unwrap().clone());
    view.update(|w, cx| {
        input.update(cx, |s, cx| {
            s.replace_and_mark_text_in_range(None, "五", None, w, cx)
        })
    });
    view.run_until_parked();
    let marked = cx.read(|cx| input.read(cx).text().clone());
    for keys in ["tab", "shift-tab", "shift-enter"] {
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        cx.read(|cx| {
            assert!(input.read(cx).is_composing());
            assert_eq!(input.read(cx).text(), &marked);
        });
    }
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(fs::read(&path).unwrap(), old);
    view.update(|w, cx| input.update(cx, |s, cx| s.unmark_text(w, cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).arrangement_editing(cx)));
    click(&mut view, "instrument-name-0");
    view.simulate_input("Tab leaves here");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!shell.read(cx).arrangement_editing(cx));
        assert_eq!(p.read(cx).instruments()[0].name, "Tab leaves here");
    });
}

#[gpui::test]
fn a_duplicate_id_preserves_the_project_and_prepared_playback(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let path = dir.path().join("voices.blue");
    let disk = fs::read_to_string(&path).unwrap();
    let (instruments, revision, csd) = cx.read(|cx| {
        let p = project.read(cx);
        (
            p.instruments().to_vec(),
            p.history().unwrap().document().revision(),
            p.csd(),
        )
    });
    let token = view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |s, _| s.watch_edits())
    });
    click(&mut view, "instrument-id-1");
    view.simulate_input("1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("already assigned"));
    assert!(!token.load(Ordering::Acquire));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();

    cx.read(|cx| {
        let p = project.read(cx);
        let history = p.history().unwrap();
        assert_eq!(p.instruments(), instruments);
        assert_eq!(p.csd(), csd);
        assert_eq!(p.selected_instrument(), Some(instruments[0].id.as_str()));
        assert_eq!(history.document().revision(), revision);
        assert!(history.undo_label().is_none());
        assert!(!shell.read(cx).arrangement_editing(cx));
    });
    assert_eq!(fs::read_to_string(path).unwrap(), disk);
}

#[gpui::test]
fn a_stale_finish_cannot_settle_the_next_inline_field(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let orchestra = cx.read(|cx| shell.read(cx).orchestra.as_ref().unwrap().clone());
    click(&mut view, "instrument-id-1");
    let old = cx.read(|cx| orchestra.read(cx).current_field().unwrap());
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    click(&mut view, "instrument-name-1");
    let next = cx.read(|cx| orchestra.read(cx).current_field().unwrap());
    assert_ne!(old, next);
    view.simulate_input("Still editing");
    view.update(|_, cx| orchestra.update(cx, |_, cx| cx.emit(FinishField(old))));
    view.run_until_parked();
    view.update(|window, cx| {
        let table = orchestra.read(cx);
        assert_eq!(table.current_field(), Some(next));
        assert!(table.field_dirty(cx));
        assert!(table.field_focused(window, cx));
        let p = project.read(cx);
        assert_eq!(p.instruments()[1].name, "Soft Sine");
        assert!(p.history().unwrap().undo_label().is_none());
    });

    view.simulate_keystrokes("enter");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).instruments()[1].name, "Still editing");
        assert!(orchestra.read(cx).current_field().is_none());
    });
}

#[gpui::test]
fn saving_from_a_focused_floating_field_publishes_the_edit(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let id = view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let id = s
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            s.float_panels(id, false, window, cx);
            id
        })
    });
    view.run_until_parked();
    let (host, orchestra) = cx.read(|cx| {
        let owner = shell.read(cx);
        (
            owner.frames.host(id).unwrap().0,
            owner.orchestra.as_ref().unwrap().clone(),
        )
    });
    let mut frame = VisualTestContext::from_window(host, cx);
    click(&mut frame, "instrument-name-1");
    frame.simulate_input("Saved from Orchestra");
    frame.run_until_parked();
    frame.update(|window, cx| {
        let table = orchestra.read(cx);
        assert!(table.field_focused(window, cx));
        assert!(table.field_dirty(cx));
    });
    frame.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    });
    frame.run_until_parked();

    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[1].name, "Saved from Orchestra");
        assert!(orchestra.read(cx).current_field().is_none());
        let history = p.history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.undo_label(), Some("Rename Instrument"));
    });
    let reopened = ProjectEditor::open(dir.path().join("voices.blue"), true);
    assert_eq!(reopened.instruments()[1].name, "Saved from Orchestra");
}
