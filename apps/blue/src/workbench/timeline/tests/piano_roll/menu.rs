//! Drive the deferred popup as a user would, including focus and dismissal.
use super::*;
use gpui::MouseButton::Right;

const MENU: &str = "piano-note-menu";
const COPY: &str = "piano-note-menu-0";
const CUT: &str = "piano-note-menu-1";
const PASTE: &str = "piano-note-menu-2";
const REMOVE: &str = "piano-note-menu-3";
const ALL: &str = "piano-note-menu-4";

fn open_menu(view: &mut VisualTestContext, at: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, Right, mods);
    view.simulate_mouse_up(at, Right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds(MENU).is_some(), "no menu at {at:?}");
}

fn select_first(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> Point<Pixels> {
    let first = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(first, Modifiers::default());
    view.run_until_parked();
    first
}

#[gpui::test]
fn menu_copies_at_one_pointer_and_pastes_at_another_then_saves_and_replays(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let original = cx.read(bound);
    let first = select_first(&mut view, &roll);
    let other = cx.read(|cx| roll.read(cx).note_hit_bounds(2).unwrap().center());
    view.simulate_click(other, shift_only());
    view.run_until_parked();
    let blank = empty_note_point(&mut view, &roll);
    open_menu(&mut view, first);
    let menu = view.debug_bounds(MENU).unwrap();
    assert_eq!(menu.size, size(px(176.), px(163.)));
    let bounds = [COPY, CUT, PASTE, REMOVE, ALL].map(|id| view.debug_bounds(id).unwrap());
    for (i, row) in bounds.iter().enumerate() {
        assert_eq!(row.size, size(px(174.), px(32.)));
        assert_eq!(
            row.top() - menu.top(),
            px(1. + (32 * i) as f32 + if i >= 3 { 1. } else { 0. })
        );
    }
    click(&mut view, COPY);
    assert!(view.debug_bounds(MENU).is_none());
    assert_eq!(cx.read(selected), [0, 2]);
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(bound).revision, original.revision);
    open_menu(&mut view, blank);
    assert_eq!(cx.read(selected), [0, 2]);
    click(&mut view, PASTE);
    let pasted = cx.read(bound);
    assert_eq!(pasted.revision, original.revision + 1);
    assert_eq!(cx.read(selected), [0, 2]);
    assert_eq!(&pasted.keys[..original.keys.len()], original.keys);
    let extra = &pasted.roll.notes[original.keys.len()..];
    assert_eq!(extra.len(), 2);
    for (n, pitch) in extra.iter().zip([0, 2]) {
        assert_eq!(
            (n.start, n.duration, n.octave, n.scale_degree),
            (5., 4., 8, pitch)
        );
    }
    assert!(cx.read(dirty));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(
        doc.piano_roll(&doc.piano_roll_targets()[0].id)
            .unwrap()
            .notes,
        pasted.roll.notes
    );
    assert_eq!(reopened.csd(), cx.read(|cx| project.read(cx).csd()));
    assert!(!cx.read(dirty));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(dirty));
    assert_eq!(cx.read(bound).keys, original.keys);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(bound).keys, pasted.keys);
}

#[gpui::test]
fn keyboard_menu_choice_and_mouse_cut_and_remove_restore_grid_focus(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let first = select_first(&mut view, &roll);
    open_menu(&mut view, first);
    click(&mut view, CUT);
    assert_eq!(cx.read(bound).keys, &original.keys[1..]);
    assert!(cx.read(|cx| roll.read(cx).selected_notes().is_empty()));
    open_menu(&mut view, first);
    view.simulate_keystrokes("down down down enter");
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys.len(), original.keys.len());
    assert_eq!(cx.read(bound).revision, original.revision + 2);
    assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));
    open_menu(&mut view, first);
    click(&mut view, ALL);
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().len()),
        original.keys.len()
    );
    open_menu(&mut view, first);
    click(&mut view, REMOVE);
    assert!(cx.read(bound).keys.is_empty());
    assert_eq!(cx.read(bound).revision, original.revision + 3);
}

#[gpui::test]
fn modified_enter_and_leaving_a_menu_row_cannot_cut_or_remove_notes(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let first = select_first(&mut view, &roll);
    for keys in [
        "down down cmd-enter",
        "down down ctrl-enter",
        "down down shift-space",
    ] {
        open_menu(&mut view, first);
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| binding(&project, cx)), original, "{keys}");
        if view.debug_bounds(MENU).is_some() {
            view.simulate_keystrokes("escape");
            view.run_until_parked();
        }
    }
    open_menu(&mut view, first);
    view.simulate_keystrokes("r space");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);
    assert!(view.debug_bounds(MENU).is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    open_menu(&mut view, first);
    let remove = view.debug_bounds(REMOVE).unwrap();
    view.simulate_mouse_move(remove.center(), None, Modifiers::default());
    view.run_until_parked();
    let separator = point(remove.center().x, remove.top() - px(0.5));
    view.simulate_mouse_move(separator, None, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);
    assert!(view.debug_bounds(MENU).is_some());
}

#[gpui::test]
fn menu_filters_navigation_and_matches_item_prefixes(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let first = select_first(&mut view, &roll);
    let original = cx.read(|cx| binding(&project, cx));
    open_menu(&mut view, first);
    view.simulate_keystrokes("down tab pagedown enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).selected_notes().len()),
        original.keys.len()
    );
    open_menu(&mut view, first);
    view.simulate_keystrokes("c u enter");
    view.run_until_parked();
    assert!(cx.read(|cx| binding(&project, cx)).keys.is_empty());
    assert!(cx.read(|cx| project.read(cx).piano_note_clipboard().is_some()));
}

#[gpui::test]
fn dismissal_and_geometry_changes_revoke_a_menu_without_touching_notes(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let first = select_first(&mut view, &roll);
    let blank = empty_note_point(&mut view, &roll);
    open_menu(&mut view, blank);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(MENU).is_none());
    assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));

    open_menu(&mut view, blank);
    assert!(!view.debug_bounds(MENU).unwrap().contains(&first));
    view.simulate_click(first, shift_only());
    view.run_until_parked();
    assert!(view.debug_bounds(MENU).is_none());
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);

    open_menu(&mut view, first);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!(view.debug_bounds(MENU).is_none());
    let at = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    open_menu(&mut view, at);
    let zoomed = view.debug_bounds(MENU).unwrap();
    assert!(
        (zoomed.size.width - px(176. * f32::from(cx.read(zoom::percent)) / 100.)).abs() < px(1.)
    );
    view.update(|window, cx| {
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(370.), window, cx);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds(MENU).is_none());
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
