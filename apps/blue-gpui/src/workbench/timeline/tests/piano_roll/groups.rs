use super::*;

pub(super) fn select(
    view: &mut VisualTestContext,
    roll: &Entity<PianoRollEditor>,
    index: usize,
    extend: bool,
) {
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(index).unwrap().center());
    let mods = if extend {
        shift_only()
    } else {
        Modifiers::default()
    };
    assert!(view.debug_bounds(GRID).unwrap().contains(&note), "{note:?}");
    view.simulate_click(note, mods);
    view.run_until_parked();
}

fn marquee_start(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> Point<Pixels> {
    view.read(|cx| {
        let bounds = roll.read(cx).note_hit_bounds(2).unwrap();
        point(bounds.left() + px(160.), bounds.center().y - px(15.))
    })
}

#[gpui::test]
fn marquee_and_select_all_are_local_and_preserve_the_document(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();
    let mods = Modifiers::default();
    let from = marquee_start(&mut view, &roll);
    let bottom = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center().y);
    let to = point(from.x - px(96.), bottom);
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(
        grid.contains(&from) && grid.contains(&to),
        "{grid:?} {from:?} {to:?}"
    );

    // The preview stops after the first row. The release crosses the second row.
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(point(to.x, to.y - px(15.)), Left, mods);
    view.run_until_parked();
    let preview = cx.read(|cx| roll.read(cx).marquee().unwrap());
    assert_eq!(preview.origin, point(to.x, from.y));
    assert!(cx.read(selected).is_empty());
    release(&mut view, to);
    assert_eq!(cx.read(selected), [0, 2]);
    assert!(cx.read(|cx| roll.read(cx).marquee()).is_none());

    select(&mut view, &roll, 0, true);
    assert_eq!(cx.read(selected), [2]);
    select(&mut view, &roll, 0, true);
    assert_eq!(cx.read(selected), [2, 0]);
    select(&mut view, &roll, 0, false);
    assert_eq!(cx.read(selected), [2, 0]);
    view.simulate_click(from, mods);
    view.run_until_parked();
    assert!(cx.read(selected).is_empty());

    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.run_until_parked();
    assert_eq!(
        cx.read(selected),
        (0..original.roll.notes.len()).collect::<Vec<_>>()
    );
    assert!(!token.load(Ordering::Acquire));
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn menu_select_all_applies_to_the_focused_note_grid_or_text_field(cx: &mut TestAppContext) {
    use gpui_kit::component::input::SelectAll;

    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();

    select(&mut view, &roll, 0, false);
    view.dispatch_action(SelectAll);
    view.run_until_parked();
    assert_eq!(
        cx.read(selected),
        (0..original.roll.notes.len()).collect::<Vec<_>>()
    );
    assert!(Rc::ptr_eq(&cx.read(bound), &original));

    select(&mut view, &roll, 0, true);
    click(&mut view, "score-properties-name");
    view.dispatch_action(SelectAll);
    view.simulate_input("Renamed chord");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(selected),
        (1..original.roll.notes.len()).collect::<Vec<_>>()
    );
    assert_eq!(
        cx.read(|cx| {
            let id = &original.roll.id;
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .object_properties(id)
                .unwrap()
                .name
        }),
        "Renamed chord"
    );
}

#[gpui::test]
fn moving_trimming_and_removing_selected_notes_each_publish_once(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let prepare = |view: &mut VisualTestContext| {
        view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()))
    };
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();
    let bound = |cx: &App| binding(&project, cx);
    let undo_label = |cx: &App| project.read(cx).history().unwrap().undo_label();

    select(&mut view, &roll, 2, false);
    select(&mut view, &roll, 0, true);
    assert_eq!(cx.read(selected), [2, 0]);
    let token = prepare(&mut view);
    let to = drag(&mut view, &roll);
    let previews = cx.read(|cx| {
        let roll = roll.read(cx);
        (
            roll.preview_note(0),
            roll.preview_note(2),
            roll.paint_order().unwrap(),
        )
    });
    assert_eq!((previews.0, previews.1), (Some((1., 4.)), Some((1., 4.))));
    assert!(previews.2.ends_with(&[0, 2]));
    assert!(!token.load(Ordering::Acquire));
    assert!(Rc::ptr_eq(&cx.read(bound), &original));
    release(&mut view, to);

    let moved = cx.read(bound);
    let mut expected = original.roll.clone();
    for index in [0, 2] {
        expected.notes[index].start += 1.;
        expected.notes[index].scale_degree += 1;
    }
    assert_eq!(moved.roll, expected);
    assert_eq!(moved.keys, original.keys);
    assert_eq!(moved.revision, original.revision + 1);
    assert_eq!(cx.read(selected), [2, 0]);
    assert_eq!(cx.read(undo_label), Some("Move Piano Roll Notes"));
    assert!(token.load(Ordering::Acquire));

    let token = prepare(&mut view);
    let end = edge_drag(&mut view, &roll, 0, true, 64.);
    for index in [0, 2] {
        assert_eq!(
            cx.read(|cx| roll.read(cx).preview_note(index)),
            Some((2., 3.))
        );
        expected.notes[index].start += 1.;
        expected.notes[index].duration -= 1.;
    }
    assert!(!token.load(Ordering::Acquire));
    release(&mut view, end);
    let trimmed = cx.read(bound);
    assert_eq!(trimmed.roll, expected);
    assert_eq!(trimmed.revision, moved.revision + 1);
    assert_eq!(cx.read(undo_label), Some("Resize Piano Roll Notes"));
    assert!(token.load(Ordering::Acquire));

    let token = prepare(&mut view);
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    let removed = cx.read(bound);
    for index in [2, 0] {
        expected.notes.remove(index);
        expected.note_details.remove(index);
    }
    assert_eq!(removed.roll, expected);
    assert_eq!(removed.revision, trimmed.revision + 1);
    assert!(cx.read(selected).is_empty());
    assert_eq!(cx.read(undo_label), Some("Remove Piano Roll Notes"));
    assert!(token.load(Ordering::Acquire));

    let token = prepare(&mut view);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, trimmed.roll);
    assert_eq!(cx.read(bound).keys, trimmed.keys);
    assert!(cx.read(selected).is_empty());
    assert!(token.load(Ordering::Acquire));

    let token = prepare(&mut view);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, removed.roll);
    assert_eq!(cx.read(bound).keys, removed.keys);
    assert!(token.load(Ordering::Acquire));
}

#[gpui::test]
fn changed_selection_cancels_a_queued_group_and_escape_cancels_marquee(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let initial = cx.read(|cx| binding(&project, cx));
    select(&mut view, &roll, 0, false);
    select(&mut view, &roll, 2, true);
    let end = drag(&mut view, &roll);
    release(&mut view, end);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(|cx| binding(&project, cx));
    assert_eq!(undone.roll, initial.roll);
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [0, 2]
    );
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));

    let end = edge_drag(&mut view, &roll, 0, false, 64.);
    for index in [0, 2] {
        assert_eq!(
            cx.read(|cx| roll.read(cx).preview_note(index)),
            Some((0., 5.))
        );
    }
    view.simulate_keystrokes("escape");
    release(&mut view, end);
    drag(&mut view, &roll);
    let queued = defer_edit(&mut view, &roll);
    select(&mut view, &roll, 2, true);
    emit_edit(&mut view, &roll, queued);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);

    let from = marquee_start(&mut view, &roll);
    let to = from + point(px(-45.), px(27.));
    let mods = Modifiers::default();
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    assert!(cx.read(|cx| roll.read(cx).marquee()).is_some());
    view.simulate_keystrokes("escape");
    release(&mut view, to);
    assert!(cx.read(|cx| roll.read(cx).selected_notes().is_empty()));
    assert!(cx.read(|cx| roll.read(cx).marquee()).is_none());
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &undone));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Move Piano Roll Notes"),
    );
    assert!(!token.load(Ordering::Acquire));
}

#[gpui::test]
fn group_move_ignores_outside_grid_samples_and_selects_only_notes_with_rows(
    cx: &mut TestAppContext,
) {
    let mut xml = fixture().replacen(
        "<pchGenerationMethod>0</pchGenerationMethod>",
        "<pchGenerationMethod>2</pchGenerationMethod>",
        1,
    );
    let notes_start = xml.find("<pianoNote>").unwrap();
    let notes_end = notes_start + xml[notes_start..].find("</soundObject>").unwrap();
    xml.replace_range(
        notes_start..notes_end,
        "
        <pianoNote>
          <octave>5</octave><scaleDegree>0</scaleDegree>
          <start>0</start><duration>4</duration>
        </pianoNote>
        <pianoNote>
          <octave>10</octave><scaleDegree>7</scaleDegree>
          <start>0</start><duration>4</duration>
        </pianoNote>
        <pianoNote>
          <octave>10</octave><scaleDegree>10</scaleDegree>
          <start>0</start><duration>4</duration>
        </pianoNote>
        ",
    );
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    assert!(original.roll.midi);
    assert_eq!(original.roll.notes.len(), 3);
    let grid = view.debug_bounds(GRID).unwrap();
    let visible = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let offscreen = cx.read(|cx| roll.read(cx).note_hit_bounds(1).unwrap());
    assert!(!grid.contains(&offscreen.center()));
    assert!(cx.read(|cx| roll.read(cx).note_hit_bounds(2)).is_none());
    select(&mut view, &roll, 0, false);
    view.dispatch_action(gpui_kit::component::input::SelectAll);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [0, 1]
    );

    let press = point(visible.left() + px(16.), visible.center().y);
    let preview = press + point(px(64.), px(0.));
    let invalid = point(grid.left() - px(4.), press.y);
    let release_at = press + point(px(128.), px(0.));
    assert!(grid.contains(&press) && grid.contains(&preview) && grid.contains(&release_at));
    let mods = Modifiers::default();
    view.simulate_mouse_down(press, Left, mods);
    view.simulate_mouse_move(preview, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(1)), Some((1., 4.)));
    view.simulate_mouse_move(invalid, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(1)), Some((1., 4.)));
    assert!(cx.read(|cx| roll.read(cx).preview_note(2)).is_none());
    assert!(Rc::ptr_eq(&cx.read(bound), &original));

    release(&mut view, release_at);
    let moved = cx.read(bound);
    let mut expected = original.roll.clone();
    expected.notes[0].start = 2.;
    expected.notes[1].start = 2.;
    assert_eq!(moved.roll, expected);
    assert_eq!(moved.keys, original.keys);
    assert_eq!(moved.revision, original.revision + 1);
}

#[gpui::test]
fn same_turn_dock_resize_blocks_queued_group_removal_and_keeps_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let area = cx.read(|cx| shell.read(cx).area.clone());
    select(&mut view, &roll, 2, false);
    select(&mut view, &roll, 0, true);
    let end = drag(&mut view, &roll);
    release(&mut view, end);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(|cx| binding(&project, cx));
    focus_roll(&mut view, &roll);

    view.update(|window, cx| {
        let queued = roll.update(cx, |roll, cx| roll.removal_request(window, cx).unwrap());
        assert!(roll.read(cx).request_is_current(&queued, window, cx));
        let old_bounds = roll.read(cx).note_bounds(0);
        area.update(cx, |area, cx| {
            let old_height = area.dock_size(DockPlacement::Bottom).unwrap();
            area.set_dock_size(DockPlacement::Bottom, old_height + px(40.), window, cx);
        });
        assert!(shell.read(cx).score_panel_visible(cx));
        assert_eq!(roll.read(cx).note_bounds(0), old_bounds);
        assert!(!roll.read(cx).request_is_current(&queued, window, cx));
        roll.update(cx, |_, cx| cx.emit(queued));
    });
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &undone));
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [2, 0]
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Move Piano Roll Notes"),
    );
}
