use super::*;
use blue_data::project::PianoRollEdit;
use gpui::ClipboardItem;
use gpui_kit::component::input;

pub(super) fn press_note(
    view: &mut VisualTestContext,
    roll: &Entity<PianoRollEditor>,
    index: usize,
    mods: Modifiers,
) -> Point<Pixels> {
    let pos = view.read(|cx| roll.read(cx).note_hit_bounds(index).unwrap().center());
    assert!(view.debug_bounds(GRID).unwrap().contains(&pos));
    view.simulate_click(pos, mods);
    view.run_until_parked();
    pos
}

pub(super) fn shortcut(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

fn clipboard_edit(
    project: &Entity<ProjectEditor>,
    binding: &PianoRollBinding,
    cx: &App,
) -> PianoRollEdit {
    project
        .read(cx)
        .piano_note_clipboard()
        .unwrap()
        .paste_at(&binding.roll, 0., 8, 0)
        .unwrap()
}

#[gpui::test]
fn copying_across_placements_uses_default_and_recorded_targets(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));
    let bound = |cx: &App| binding(&project, cx);
    let source = cx.read(bound);
    press_note(&mut view, &roll, 2, Modifiers::default());
    press_note(&mut view, &roll, 0, shift_only());
    shortcut(&mut view, "c");

    assert!(Rc::ptr_eq(&cx.read(bound), &source));
    assert!(!token.load(Ordering::Acquire));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(cx.read(|cx| project.read(cx).score_clipboard().is_none()));
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [2, 0]
    );

    click(&mut view, SECOND);
    let original = cx.read(bound);
    assert_ne!(source.roll.id, original.roll.id);
    focus_roll(&mut view, &roll);
    assert!(!token.load(Ordering::Acquire));
    view.dispatch_action(input::Paste);
    view.run_until_parked();
    let default = cx.read(bound);
    let start = original.roll.notes.len();
    assert_eq!(&default.keys[..start], original.keys);
    assert_eq!(&default.roll.notes[..start], original.roll.notes);
    assert_eq!(default.keys.len(), start + 2);
    assert_eq!(default.revision, original.revision + 1);
    assert_eq!(
        default.roll.notes[start..]
            .iter()
            .map(|n| (n.start, n.octave, n.scale_degree))
            .collect::<Vec<_>>(),
        [(0., 8, 0), (0., 7, 11)],
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Paste Piano Roll Notes"),
    );
    assert!(token.load(Ordering::Acquire));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, original.keys);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, default.keys);
    assert_eq!(cx.read(bound).roll, default.roll);

    let selected = press_note(&mut view, &roll, start, Modifiers::default());
    let front = cx.read(|cx| roll.read(cx).note_hit_bounds(start).unwrap().left());
    let far = point(front + px(600.), selected.y);
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(grid.contains(&far), "{grid:?} {far:?}");
    view.simulate_click(
        far,
        Modifiers {
            platform: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    let quick = cx.read(bound);
    assert_eq!(quick.roll.notes[start + 2].start, 9.);
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [start]
    );

    let blank = point(front + px(528.), selected.y);
    view.simulate_click(blank, Modifiers::default());
    view.run_until_parked();
    shortcut(&mut view, "v");
    let targeted = cx.read(bound);
    assert_eq!(targeted.roll.notes[start + 4].start, 8.);
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .piano_roll(&source.roll.id)
            .unwrap()),
        source.roll,
    );

    let (_new_dir, other_shell, other_project, mut other) = setup_active(cx, &fixture());
    click(&mut other, FIRST);
    let other_roll = cx.read(|cx| editor(&other_shell, cx));
    let before = cx.read(|cx| binding(&other_project, cx));
    focus_roll(&mut other, &other_roll);
    shortcut(&mut other, "v");
    assert!(Rc::ptr_eq(
        &cx.read(|cx| binding(&other_project, cx)),
        &before
    ));
    assert!(cx.read(|cx| other_project.read(cx).piano_note_clipboard().is_none()));
}

#[gpui::test]
fn cut_publishes_only_after_removal_and_keeps_the_clipboard_across_history(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    press_note(&mut view, &roll, 0, Modifiers::default());
    view.dispatch_action(input::Copy);
    view.run_until_parked();
    let previous = cx.read(|cx| clipboard_edit(&project, &original, cx));

    press_note(&mut view, &roll, 2, shift_only());
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));
    view.update(|window, cx| {
        let queued = roll.update(cx, |roll, cx| roll.cut_request(window, cx).unwrap());
        roll.update(cx, |roll, cx| {
            roll.set_inspector_pending(true, cx);
            cx.emit(queued);
        });
    });
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(bound), &original));
    assert_eq!(
        cx.read(|cx| clipboard_edit(&project, &original, cx)),
        previous
    );
    assert!(!token.load(Ordering::Acquire));

    view.update(|_, cx| roll.update(cx, |roll, cx| roll.set_inspector_pending(false, cx)));
    shortcut(&mut view, "x");
    let removed = cx.read(bound);
    let cut = cx.read(|cx| clipboard_edit(&project, &original, cx));
    assert_ne!(cut, previous);
    assert_eq!(removed.keys.len(), original.keys.len() - 2);
    assert_eq!(removed.revision, original.revision + 1);
    assert!(cx.read(|cx| roll.read(cx).selected_notes().is_empty()));
    assert!(token.load(Ordering::Acquire));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Cut Piano Roll Notes"),
    );

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, original.keys);
    assert_eq!(cx.read(|cx| clipboard_edit(&project, &original, cx)), cut);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, removed.keys);
    assert_eq!(cx.read(|cx| clipboard_edit(&project, &original, cx)), cut);
}

#[gpui::test]
fn text_clipboard_actions_stay_with_the_focused_field(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let text = "Clipboard text for the roll name";
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.into())));
    press_note(&mut view, &roll, 0, Modifiers::default());
    view.dispatch_action(input::Copy);
    view.run_until_parked();
    let detached = cx.read(|cx| clipboard_edit(&project, &original, cx));
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        text
    );

    click(&mut view, "score-properties-name");
    view.dispatch_action(input::SelectAll);
    view.dispatch_action(input::Paste);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .object_properties(&original.roll.id)
                .unwrap()
                .name
        }),
        text
    );
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes,
        original.roll.notes
    );
    assert_eq!(
        cx.read(|cx| clipboard_edit(&project, &original, cx)),
        detached
    );
}

#[gpui::test]
fn incompatible_target_fields_reject_paste_without_dropping_redo(cx: &mut TestAppContext) {
    let xml = fixture()
        .replacen(
            "<pianoNote>",
            r#"<fieldDef name="AMP" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote>"#,
            1,
        )
        .replacen(
            "</pianoNote>",
            r#"<field name="AMP" val="0.25"/></pianoNote>"#,
            1,
        );
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let source = cx.read(|cx| binding(&project, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    press_note(&mut view, &roll, 0, Modifiers::default());

    // The current roll can remain readable while a draft blocks mutation.
    view.update(|_, cx| roll.update(cx, |roll, cx| roll.set_inspector_pending(true, cx)));
    shortcut(&mut view, "c");
    let copied = cx.read(|cx| clipboard_edit(&project, &source, cx));
    let PianoRollEdit::PasteNotes { notes } = &copied else {
        panic!("expected a phrase")
    };
    assert_eq!(notes[0].field_values, [0.25]);

    click(&mut view, SECOND);
    let point = empty_note_point(&mut view, &roll);
    view.simulate_click(point, shift_only());
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let before = cx.read(|cx| binding(&project, cx));
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));
    focus_roll(&mut view, &roll);
    view.dispatch_action(input::Paste);
    view.run_until_parked();

    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &before));
    assert!(!token.load(Ordering::Acquire));
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(
            project.message,
            "Piano roll note has more fields than the target roll"
        );
        assert_eq!(
            project.history().unwrap().redo_label(),
            Some("Add Piano Roll Note")
        );
        assert!(!project.history().unwrap().dirty());
    });
    assert_eq!(cx.read(|cx| clipboard_edit(&project, &source, cx)), copied);
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
}

#[gpui::test]
fn a_cancelled_project_prompt_revokes_note_copy_and_menu_even_with_a_pending_draft(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    // Stage an edit from a different input without moving local focus.
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |e, cx| {
            e.set_value("Pending title", window, cx);
            cx.emit(gpui_kit::component::input::InputEvent::Change);
        });
    });
    view.run_until_parked();
    let note = press_note(&mut view, &roll, 0, Modifiers::default());

    // Coalesce an open and cancel without letting either focus or projection change.
    view.update(|window, cx| {
        assert!(project.read(cx).pending(cx));
        assert!(!project.read(cx).can_set_range(cx));
        let copy = roll.update(cx, |editor, cx| editor.copy_request(window, cx).unwrap());
        assert!(roll.read(cx).request_is_current(&copy, window, cx));
        project.update(cx, |project, cx| {
            let prompt = project.begin_prompt(cx).unwrap();
            assert!(project.finish_prompt(prompt, cx));
        });
        assert!(roll.read(cx).focus_handle().is_focused(window));
        assert!(!roll.read(cx).request_is_current(&copy, window, cx));
        roll.update(cx, |_, cx| cx.emit(copy));
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).piano_note_clipboard().is_none()));
    assert!(cx.read(|cx| !roll.read(cx).has_pending()));

    let right = gpui::MouseButton::Right;
    let mods = Modifiers::default();
    view.simulate_mouse_move(note, None, mods);
    view.simulate_mouse_down(note, right, mods);
    view.simulate_mouse_up(note, right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("piano-note-menu").is_some());
    view.update(|window, cx| {
        let closing = shell.update(cx, |s, cx| s.should_close(window, cx));
        assert!(!closing);
    });
    view.run_until_parked();
    assert!(view.debug_bounds("piano-note-menu").is_none());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(view.debug_bounds("piano-note-menu").is_none());
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));

    focus_roll(&mut view, &roll);
    shortcut(&mut view, "c");
    assert!(cx.read(|cx| project.read(cx).piano_note_clipboard().is_some()));
}

#[gpui::test]
fn alt_press_records_the_local_paste_target_without_starting_an_edit(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    press_note(&mut view, &roll, 0, Modifiers::default());
    shortcut(&mut view, "c");

    let target = empty_note_point(&mut view, &roll);
    view.simulate_click(
        target,
        Modifiers {
            alt: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);

    shortcut(&mut view, "v");
    let pasted = cx.read(|cx| binding(&project, cx));
    assert_eq!(pasted.roll.notes.len(), original.roll.notes.len() + 1);
    assert_eq!(pasted.roll.notes.last().unwrap().start, 5.);
    assert_eq!(pasted.revision, original.revision + 1);
}
