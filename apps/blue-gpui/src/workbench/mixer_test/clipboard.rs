//! Exercise the real chain list in both frame types. No system clipboard
//! content participates in transfer of an effect.
mod move_choices;

use super::*;
use crate::workbench::PanelKey;
use gpui_kit::{component::input, px, size};

const BUS_PRE: &str = "mixer-chain-1-pre";
const SOURCE_POST: &str = "mixer-chain-0-post";

fn clipboard(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> serde_json::Value {
    cx.read(|cx| serde_json::to_value(project.read(cx).effect_clipboard()).unwrap())
}

#[gpui::test]
fn chain_transfer_moves_across_frames_and_keeps_a_detached_snapshot(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx);
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });
    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-copy");
    let copied = clipboard(cx, &project);
    assert!(copied["effectXml"].as_str().unwrap().contains("Master Pre"));
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-toggle-entry");
    assert!(run.load(Ordering::Acquire));
    assert!(!mixer(cx, &project).channels[2].pre[0].enabled);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, window, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();

    menu(&mut child, BUS_PRE);
    click(&mut child, "mixer-paste");
    let first = mixer(cx, &project);
    assert_eq!(first.channels[1].pre.len(), 1);
    assert!(first.channels[1].pre[0].enabled);
    assert_ne!(first.channels[1].pre[0].id, before.channels[2].pre[0].id);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut child, "v");
    let twice = mixer(cx, &project);
    assert_eq!(twice.channels[1].pre.len(), 2);
    assert_eq!(twice.channels[1].pre[0], first.channels[1].pre[0]);
    assert_ne!(twice.channels[1].pre[1].id, first.channels[1].pre[0].id);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-1").is_some());
    key(&mut child, "up");
    project_key(&mut child, "d");
    let third = mixer(cx, &project);
    assert_eq!(third.channels[1].pre.len(), 3);
    assert_eq!(third.channels[1].pre[2], twice.channels[1].pre[1]);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-1").is_some());
    assert_history(cx, &project, true, Some("Duplicate Project Effect"));
    project_key(&mut child, "z");
    assert_eq!(mixer(cx, &project), twice);
    project_key(&mut child, "shift-z");
    assert_eq!(mixer(cx, &project), third);

    click(&mut child, SOURCE_POST);
    child.dispatch_action(input::Paste);
    child.run_until_parked();
    assert!(
        child
            .debug_bounds("mixer-entry-selected-0-post-0")
            .is_some()
    );
    assert_eq!(mixer(cx, &project).channels[0].post.len(), 1);
    assert_eq!(clipboard(cx, &project), copied);
}

#[gpui::test]
fn cut_retires_only_the_removed_window_and_history_restores_the_entry(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let initial = mixer(cx, &project);
    let target = &initial.channels[2].pre[0].id;
    windows::double_click(&mut view, PRE_GAIN);
    let frame = cx.read(|cx| shell.read(cx).effect_handle(target)).unwrap();
    view.update(|window, _| window.activate_window());
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "x");
    let after = mixer(cx, &project);
    assert!(after.channels[2].pre.is_empty());
    assert_eq!(after.channels[2].post, initial.channels[2].post);
    assert_history(cx, &project, true, Some("Cut Project Effect"));
    cx.read(|cx| {
        assert!(shell.read(cx).effect_handle(target).is_none());
        assert!(!cx.windows().contains(&frame));
    });
    let cut = clipboard(cx, &project);
    assert!(cut["effectXml"].as_str().unwrap().contains("Master Pre"));
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Cut Project Effect"));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert!(reopened.effect_clipboard().is_none());
    assert!(
        reopened
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels[2]
            .pre
            .is_empty()
    );
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), initial);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    assert_history(cx, &project, true, None);
    assert!(cx.read(|cx| shell.read(cx).effect_handle(target).is_none()));
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), after);
    assert_history(cx, &project, false, Some("Cut Project Effect"));
    project_key(&mut view, "z");
    click(&mut view, POST_GAIN);
    project_key(&mut view, "v");
    let branched = mixer(cx, &project);
    assert_eq!(branched.channels[2].post.len(), 2);
    assert_ne!(&branched.channels[2].post[1].id, target);
    assert_eq!(clipboard(cx, &project), cut);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
}

#[gpui::test]
fn referenced_cut_preserves_previous_buffer_playback_and_redo(cx: &mut TestAppContext) {
    let xml = STUDY.replace(
        r#"uniqueId="master-pre-gain""#,
        r#"uniqueId="master-pre-gain" automationEnabled="true""#,
    );
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-duplicate");
    let twice = mixer(cx, &project);
    assert_eq!(twice.channels[2].post.len(), 2);
    project_key(&mut view, "z");
    click(&mut view, POST_GAIN);
    project_key(&mut view, "c");
    let saved = clipboard(cx, &project);
    assert!(saved["effectXml"].as_str().unwrap().contains("Master Post"));
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-cut");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(!run.load(Ordering::Acquire));
    assert_eq!(clipboard(cx, &project), saved);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), twice);
}

#[gpui::test]
fn transfer_actions_are_private_to_the_project_and_let_text_own_input(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut main) = setup(cx);
    click(&mut main, PRE_GAIN);
    main.dispatch_action(input::Copy);
    main.run_until_parked();
    let saved = clipboard(cx, &project);
    assert!(!saved.is_null());
    let (_other_dir, _other_shell, other, mut other_view) = setup(cx);
    click(&mut other_view, BUS_PRE);
    project_key(&mut other_view, "v");
    assert!(clipboard(cx, &other).is_null());
    assert_history(cx, &other, false, None);
    main.update(|window, _| window.activate_window());
    windows::double_click(&mut main, "mixer-level-value-1");
    main.simulate_input("3");
    project_key(&mut main, "a");
    main.dispatch_action(input::Cut);
    main.run_until_parked();
    main.dispatch_action(input::Paste);
    main.run_until_parked();
    assert!(main.debug_bounds("mixer-level-input-1").is_some());
    assert_eq!(clipboard(cx, &project), saved);
    assert_history(cx, &project, false, None);
    key(&mut main, "enter");
    assert_eq!(mixer(cx, &project).channels[1].level, 3.);
}
#[gpui::test]
fn blank_chain_menu_keeps_only_a_local_anchor(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "c");
    for (chain, expected) in [("mixer-chain-2-pre", true), (BUS_PRE, false)] {
        // Choose the blank area below the first (24 px high) row.
        let list = view.debug_bounds(chain).unwrap();
        let at = list.center() + gpui::point(px(0.), px(12.));
        view.simulate_mouse_move(at, None, Modifiers::default());
        view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        assert_eq!(
            view.debug_bounds("mixer-entry-selected-2-pre-0").is_some(),
            expected
        );
        if expected {
            click(&mut view, "mixer-duplicate");
            assert_eq!(mixer(cx, &project).channels[2].pre.len(), 2);
        } else {
            click(&mut view, "mixer-paste");
            assert_eq!(mixer(cx, &project).channels[1].pre.len(), 1);
        }
    }
}

#[gpui::test]
fn library_effect_paste_rejects_ineligible_and_stale_clipboards(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let effect = Transfer::detached(
        LibraryType::Effect,
        "Library Gain".into(),
        "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>".into(),
    );
    let incompatible = Transfer::detached(
        LibraryType::Udo,
        "Wrong resource type".into(),
        "<udo/>".into(),
    );
    view.update(|_, cx| library_transfer::copy(effect.clone(), cx));
    menu(&mut view, BUS_PRE);
    view.update(|_, cx| library_transfer::copy(incompatible, cx));
    click(&mut view, "mixer-paste");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    view.update(|_, cx| library_transfer::copy(effect, cx));
    menu(&mut view, BUS_PRE);
    click(&mut view, "mixer-paste");
    let after = mixer(cx, &project);
    assert_eq!(after.channels[2].pre, before.channels[2].pre);
    assert_eq!(after.channels[1].pre.len(), 1);
    assert_eq!(after.channels[1].pre[0].name, "Library Gain");
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), after);
}

fn open_library_gain(
    dir: &tempfile::TempDir,
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
) -> &'static str {
    use blue_host::libraries::{Client, LibraryType, Profile};

    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, std::sync::Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Effect).unwrap();
    let xml = "<effect><name>Library Gain</name><enabled>false</enabled><code>aout1 = ain1</code></effect>";
    let node = client
        .create_item(LibraryType::Effect, &root.id, "Gain", xml)
        .unwrap();
    client.close().unwrap();
    view.update(|_, cx| {
        let panel = shell.read(cx).library_panels().unwrap().user.clone();
        panel.update(cx, |panel, _| panel.use_disposable(profile));
    });
    // Restore the dock so both the library tree and chain list are visible.
    key(view, "shift-escape");
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    click(view, format!("library-row-{}", root.id).leak());
    format!("library-row-{}", node.id).leak()
}

#[gpui::test]
fn library_drop_addresses_both_edges_independently_of_selection(cx: &mut TestAppContext) {
    const LAST: &str = "mixer-entry-2-pre-1";
    let (dir, shell, project, mut view) = setup(cx);
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-duplicate");
    let before = mixer(cx, &project);
    let original = &before.channels[2].pre;
    assert_eq!(original.len(), 2);
    click(&mut view, LAST);
    let row = open_library_gain(&dir, &shell, &mut view);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-1").is_some());

    let first = view.debug_bounds(PRE_GAIN).unwrap();
    let above = first.center() - gpui::point(px(0.), first.size.height / 4.);
    start_drag(&mut view, row, above);
    view.run_until_parked();
    assert!(view.debug_bounds("library-drag-chip").unwrap().bottom() < above.y);
    release(&mut view, above);
    let inserted = mixer(cx, &project);
    let entries = &inserted.channels[2].pre;
    assert_eq!(&entries[1..], original);
    assert!(entries[0].enabled);
    assert_ne!(entries[0].id, original[0].id);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    key(&mut view, "down");
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-1").is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), inserted);
    project_key(&mut view, "z");

    click(&mut view, PRE_GAIN);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    let last = view.debug_bounds(LAST).unwrap();
    let below = last.center() + gpui::point(px(0.), last.size.height / 4.);
    start_drag(&mut view, row, below);
    release(&mut view, below);
    let appended = mixer(cx, &project);
    let entries = &appended.channels[2].pre;
    assert_eq!(entries.len(), 3);
    assert_eq!(&entries[..2], original);
    assert_ne!(entries[2].id, inserted.channels[2].pre[0].id);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-2").is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
}

#[gpui::test]
fn library_drop_before_a_scrolled_fourth_row_uses_the_visible_edge(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    click(&mut view, PRE_GAIN);
    for _ in 0..3 {
        project_key(&mut view, "d");
    }
    let before = mixer(cx, &project);
    assert_eq!(before.channels[2].pre.len(), 4);
    let row = open_library_gain(&dir, &shell, &mut view);
    let chain = view.debug_bounds("mixer-chain-2-pre").unwrap();
    click(&mut view, "mixer-chain-2-pre");
    for _ in 0..4 {
        key(&mut view, "down");
    }
    let fourth = view.debug_bounds("mixer-entry-2-pre-3").unwrap();
    assert!(view.debug_bounds(PRE_GAIN).unwrap().bottom() < chain.top());
    let to = fourth.center() - gpui::point(px(0.), fourth.size.height / 4.);
    assert!(chain.contains(&to));
    start_drag(&mut view, row, to);
    release(&mut view, to);
    let after = mixer(cx, &project);
    let mut entries = after.channels[2].pre.clone();
    let copy = entries.remove(3);
    assert!(
        !before.channels[2]
            .pre
            .iter()
            .any(|entry| entry.id == copy.id)
    );
    assert_eq!(entries, before.channels[2].pre);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-3").is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
}

#[gpui::test]
fn removing_the_hovered_row_does_not_retarget_a_library_drop_to_blank_space(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-duplicate");
    let duplicated = mixer(cx, &project);
    let row = open_library_gain(&dir, &shell, &mut view);
    let to = view.debug_bounds("mixer-entry-2-pre-1").unwrap().center();
    start_drag(&mut view, row, to);
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(crate::project::Command::Undo, window, cx));
        });
    });
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    release(&mut view, to);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), duplicated);
}

#[gpui::test]
fn before_menu_captures_the_library_clipboard_and_the_clicked_row(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let copy = |view: &mut VisualTestContext| {
        let effect = Transfer::detached(
            LibraryType::Effect,
            "Library Gain".into(),
            "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>".into(),
        );
        view.update(|_, cx| library_transfer::copy(effect, cx));
    };
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-duplicate");
    let duplicated = mixer(cx, &project);
    project_key(&mut view, "z");
    copy(&mut view);
    menu(&mut view, PRE_GAIN);
    // Same XML, different clipboard identity.
    copy(&mut view);
    click(&mut view, "mixer-paste-before");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), duplicated);

    click(&mut view, "mixer-entry-2-pre-1");
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-paste-before");
    let inserted = mixer(cx, &project);
    assert_eq!(inserted.channels[2].pre[0].name, "Library Gain");
    assert_eq!(inserted.channels[2].pre[1..], duplicated.channels[2].pre);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), duplicated);
}

#[gpui::test]
fn focused_library_paste_before_preserves_paste_after_and_stale_redo(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _shell, project, mut view) = setup(cx);
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    let before = mixer(cx, &project);
    let effect = Transfer::detached(
        LibraryType::Effect,
        "Library Gain".into(),
        "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>".into(),
    );
    view.update(|_, cx| library_transfer::copy(effect.clone(), cx));
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "shift-v");
    let inserted = mixer(cx, &project);
    assert_eq!(inserted.channels[2].pre[0].name, "Library Gain");
    assert_eq!(inserted.channels[2].pre[1], before.channels[2].pre[0]);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    let valid = std::rc::Rc::new(std::cell::Cell::new(true));
    let source = valid.clone();
    view.update(|_, cx| library_transfer::copy(effect.clone().guarded(move |_| source.get()), cx));
    valid.set(false);
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "shift-v");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), inserted);

    view.update(|_, cx| library_transfer::copy(effect, cx));
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "v");
    let after = mixer(cx, &project);
    assert_eq!(after.channels[2].pre[0], inserted.channels[2].pre[0]);
    assert_eq!(after.channels[2].pre[1].name, "Library Gain");
    assert_eq!(after.channels[2].pre[2], before.channels[2].pre[0]);
}

#[gpui::test]
fn dragging_a_library_effect_enables_it_like_paste(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let row = open_library_gain(&dir, &shell, &mut view);
    drag_to_bus(&mut view, row);
    let dropped = mixer(cx, &project);
    assert_eq!(dropped.channels[1].pre.len(), 1);
    let entry = &dropped.channels[1].pre[0];
    assert!(entry.enabled);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), dropped);

    menu(&mut view, row);
    click(&mut view, "library-copy");
    let copied = cx.read(super::super::library_transfer::current).unwrap();
    assert!(copied.xml.contains("<enabled>false</enabled>"));
    menu(&mut view, BUS_PRE);
    click(&mut view, "mixer-paste");
    let both = mixer(cx, &project);
    let inserts = &both.channels[1].pre;
    assert_eq!(inserts.len(), 2);
    assert!(inserts.iter().all(|e| e.enabled && e.name == entry.name));
    assert_ne!(inserts[0].id, inserts[1].id);
}

#[gpui::test]
fn dragging_a_project_effect_moves_to_the_hovered_chain(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-toggle-entry");
    let before = mixer(cx, &project);
    assert!(!before.channels[2].pre[0].enabled);
    drag_to_bus(&mut view, PRE_GAIN);
    let after = mixer(cx, &project);
    assert!(after.channels[2].pre.is_empty());
    assert_eq!(after.channels[1].pre, before.channels[2].pre);
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));
    assert!(view.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
    // Keyboard actions follow the moved entry without a click.
    key(&mut view, "alt-m");
    assert!(view.debug_bounds("mixer-send-chooser").is_some());
    key(&mut view, "escape");
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), after);
}

fn drag_to_bus(view: &mut VisualTestContext, source: &'static str) {
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(view, source, to);
    release(view, to);
}

pub(super) fn release(view: &mut VisualTestContext, to: gpui::Point<gpui::Pixels>) {
    view.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

pub(super) fn start_drag(
    view: &mut VisualTestContext,
    source: &'static str,
    to: gpui::Point<gpui::Pixels>,
) {
    let from = view.debug_bounds(source).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.run_until_parked();
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
}

#[gpui::test]
fn both_row_halves_move_a_delay_only_once_and_adjacent_slots_preserve_redo(
    cx: &mut TestAppContext,
) {
    const FIRST: &str = "mixer-entry-1-post-0";
    const SECOND: &str = "mixer-entry-1-post-1";
    let xml = include_str!("../../../../../rust/fixtures/live-delay.blue");
    let (_dir, _, project, mut view) = setup_with_xml_focus(cx, xml, FIRST);
    let before = mixer(cx, &project);
    let mut swapped = before.clone();
    swapped.channels[1].post.swap(0, 1);
    let above = view.debug_bounds(FIRST).unwrap().center() - gpui::point(px(0.), px(5.));
    let below = view.debug_bounds(SECOND).unwrap().center() + gpui::point(px(0.), px(5.));
    let adjacent = view.debug_bounds(SECOND).unwrap().center() - gpui::point(px(0.), px(5.));
    for (source, at) in [(FIRST, below), (SECOND, above)] {
        start_drag(&mut view, source, at);
        assert_eq!(mixer(cx, &project), before);
        release(&mut view, at);
        assert_eq!(mixer(cx, &project), swapped);
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), before);
        assert_history(cx, &project, false, None);
    }
    start_drag(&mut view, FIRST, adjacent);
    release(&mut view, adjacent);
    start_drag(&mut view, FIRST, below);
    key(&mut view, "escape");
    view.update(|_, cx| assert!(!cx.has_active_drag()));
    release(&mut view, below);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), swapped);
}

#[gpui::test]
fn drag_an_effect_before_a_send_then_move_the_send_across_it_and_refuse_feedback(
    cx: &mut TestAppContext,
) {
    let xml = STUDY.replacen(r#"<effectsChain bin="pre"/>"#,r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.4</level></send></effectsChain>"#,1);
    let (_dir, _, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    const SOURCE: &str = "mixer-entry-0-pre-0";
    const NEXT: &str = "mixer-entry-0-pre-1";
    let above = view.debug_bounds(SOURCE).unwrap().center() - gpui::point(px(0.), px(5.));
    start_drag(&mut view, PRE_GAIN, above);
    release(&mut view, above);
    let moved = mixer(cx, &project);
    assert_eq!(moved.channels[0].pre[0], before.channels[2].pre[0]);
    assert_eq!(moved.channels[0].pre[1], before.channels[0].pre[0]);
    start_drag(&mut view, NEXT, above);
    release(&mut view, above);
    let reordered = mixer(cx, &project);
    assert_eq!(reordered.channels[0].pre[0], before.channels[0].pre[0]);
    drag_to_bus(&mut view, SOURCE);
    assert_eq!(mixer(cx, &project), reordered);
    assert!(view.debug_bounds("mixer-status").is_some());
    project_key(&mut view, "z");
    assert!(view.debug_bounds("mixer-status").is_none());
    assert_eq!(mixer(cx, &project), moved);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn move_effect_menu_and_alt_m_choose_positions_for_same_name_effects(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-move-effect");
    // Four empty chains, Master Post append, then before its first row.
    click(&mut view, "mixer-send-choice-5");
    let moved = mixer(cx, &project);
    assert_eq!(moved.channels[2].post[0], before.channels[2].pre[0]);
    assert_eq!(moved.channels[2].post[1], before.channels[2].post[0]);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    click(&mut view, PRE_GAIN);
    key(&mut view, "alt-m");
    click(&mut view, "mixer-send-choice-4");
    let appended = mixer(cx, &project);
    assert_eq!(appended.channels[2].post[1], before.channels[2].pre[0]);
    project_key(&mut view, "z");
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn changing_the_project_during_an_effect_drag_rejects_the_drop(cx: &mut TestAppContext) {
    use blue_data::project::{MixerEdit, ProjectOperation};

    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let from = view.debug_bounds(PRE_GAIN).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.update(|window, cx| {
        let operation = project.read(cx).history().unwrap().document().mixer_patch(
            MixerEdit::SetEntryEnabled {
                target: before.channels[2].pre[0].id.clone(),
                enabled: false,
            },
        );
        assert!(shell.update(cx, |shell, cx| {
            shell.apply_project_command(ProjectOperation::Mixer(operation).into(), window, cx)
        }));
    });
    view.run_until_parked();
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();

    let after = mixer(cx, &project);
    assert!(!after.channels[2].pre[0].enabled);
    assert_eq!(after.channels[1].pre, before.channels[1].pre);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
}

#[gpui::test]
fn effect_files_dropped_on_a_chain_paste_a_copy_or_change_nothing(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let folder = tempfile::tempdir().unwrap();
    let effect = folder.path().join("gain.effect");
    std::fs::write(
        &effect,
        "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>",
    )
    .unwrap();
    let before = mixer(cx, &project);
    use crate::workbench::file_drop::{
        CHANGED,
        tests::{drop_files_then_edit, said},
    };
    for (name, content, message) in [
        ("broken.xml", "<effect>", ""),
        ("other.xml", "<udo/>", ""),
        ("empty.xml", "", "holds no effect"),
        ("gain.txt", "<effect/>", "Drop a .xml or .effect file"),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        crate::test_support::drop_files(&mut view, BUS_PRE, &[path]);
        assert_eq!(mixer(cx, &project), before, "{name}");
        assert_history(cx, &project, false, None);
        said(&mut view, cx, message);
    }
    drop_files_then_edit(&mut view, &_shell, BUS_PRE, std::slice::from_ref(&effect));
    said(&mut view, cx, CHANGED);
    assert_eq!(mixer(cx, &project).channels[1].pre.len(), 0);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    crate::test_support::drop_files(&mut view, BUS_PRE, std::slice::from_ref(&effect));
    assert_eq!(mixer(cx, &project).channels[1].pre.len(), 1);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    // A project prompt blocks the edit although nothing changed.
    let kept = mixer(cx, &project);
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            project.begin_prompt(cx).unwrap();
        })
    });
    crate::test_support::drop_files(&mut view, BUS_PRE, std::slice::from_ref(&effect));
    said(&mut view, cx, crate::workbench::file_drop::PENDING);
    assert_eq!(mixer(cx, &project), kept);
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_library_effect_saved_gain_only_changes_the_next_paste(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_data::project::{
        BsbKind, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
    };
    use blue_host::libraries::{Client, LibraryType, Profile, SupportStatus};
    use std::sync::Arc;

    // Keep the authored half-second note inside a one-second object.
    // The default Scale behavior would extend it to the full second.
    let study = STUDY
        .replace(
            "<name>Tone</name>",
            "<name>Tone</name><timeBehavior>2</timeBehavior>",
        )
        .replace(
            "<extraRenderTime>0</extraRenderTime>",
            "<extraRenderTime>0.5</extraRenderTime>",
        );
    let (dir, _shell, project, mut view) = setup_with_xml(cx, &study);
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = library.get_root(LibraryType::Effect).unwrap();
    let xml = &STUDY
        [STUDY.find("<effect>").unwrap()..STUDY.find("</effect>").unwrap() + "</effect>".len()];
    let node = library
        .create_item(LibraryType::Effect, &root.id, "Gain", xml)
        .unwrap();
    let paste = |view: &mut VisualTestContext, chain, payload| {
        let copy = Transfer::detached(node.library_type, node.display_name.clone(), payload);
        view.update(|_, cx| library_transfer::copy(copy, cx));
        menu(view, chain);
        click(view, "mixer-paste");
    };
    let csd = |cx: &TestAppContext| {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .to_disk_csd()
                .unwrap()
        })
    };
    let original = library.get_item_payload(&node.id).unwrap();
    assert_eq!(original.support_status, SupportStatus::Supported);
    paste(&mut view, "mixer-chain-0-pre", original.payload_xml.clone());
    let first = mixer(cx, &project);
    assert_eq!(first.channels[0].pre.len(), 1);
    let first_csd = csd(cx);
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Paste Project Effect"));

    let loaded = read_resource_xml(
        &original.payload_xml,
        &ResourceSource {
            kind: ResourceKind::Effect,
            origin: ResourceOrigin::Library,
            label: node.display_name.clone(),
            id_prefix: "library".into(),
        },
    );
    assert!(loaded.report.ok, "{:?}", loaded.report);
    let resource = loaded.value.unwrap();
    let edit = resource.bsb_knob_edit("pre-knob", 0.5).unwrap();
    let candidate = resource.edited_xml_with_bsb(&[], &[], &[edit]).unwrap();
    let saved = library
        .update_item(&node.id, node.revision, &node.display_name, &candidate)
        .unwrap();
    assert_eq!(saved.revision, node.revision + 1);
    library.close().unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let updated = library.get_item_payload(&node.id).unwrap();
    assert_eq!(updated.payload_xml, candidate);
    assert_eq!(updated.support_status, SupportStatus::Supported);
    assert_eq!(csd(cx), first_csd);
    assert_history(cx, &project, false, Some("Paste Project Effect"));

    paste(&mut view, SOURCE_POST, updated.payload_xml);
    let both = mixer(cx, &project);
    assert_eq!(both.channels[0].pre, first.channels[0].pre);
    assert_ne!(both.channels[0].post[0].id, first.channels[0].pre[0].id);
    assert_eq!(both.channels[2], first.channels[2]);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut view, "z");
    assert_history(cx, &project, false, Some("Paste Project Effect"));
    assert_eq!(csd(cx), first_csd);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), both);
    project_key(&mut view, "s");
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let source = &doc.mixer_snapshot().channels[0];
    let binding_id = |id: &str, expected| {
        let effect = doc.effect_snapshot(id).unwrap();
        let BsbKind::Knob { value, binding, .. } = &effect.interface.widgets[1].kind else {
            panic!("expected Gain knob");
        };
        assert_eq!(*value, expected);
        assert_eq!(binding.fixed_value, Some(expected));
        let parameter = binding.parameter_id.clone().unwrap();
        assert_ne!(parameter, "master-pre-gain");
        parameter
    };
    assert_ne!(
        binding_id(&source.pre[0].id, 0.25),
        binding_id(&source.post[0].id, 0.5)
    );
    let disk = doc.to_disk_csd().unwrap();
    assert_eq!(disk, csd(cx));
    assert_eq!(library.get_node(&node.id).unwrap().revision, saved.revision);
    assert_eq!(
        library.get_item_payload(&node.id).unwrap().payload_xml,
        candidate
    );
    library.close().unwrap();
    cx.update(library_transfer::clear);

    // A half-second 440 Hz sine at 0.16 passes through the unchanged Master
    // gains (0.25 × 0.75), the first copy (0.25), then the new copy (0.5).
    let peak = |score: &str| {
        let pcm = audio::render_pcm::<2>(score, 1.);
        assert!(pcm.iter().all(|[left, right]| left == right));
        assert!(
            pcm[22_100..]
                .iter()
                .flatten()
                .all(|s| s.unsigned_abs() <= 1)
        );
        let tone = &pcm[2205..19_845];
        let crossings = tone
            .windows(2)
            .filter(|p| p[0][0] <= 0 && p[1][0] > 0)
            .count();
        assert!(crossings.abs_diff(176) <= 1, "{crossings} crossings");
        tone.iter()
            .map(|frame| frame[0].unsigned_abs())
            .max()
            .unwrap()
    };
    let before = peak(&first_csd);
    let after = peak(&disk);
    eprintln!("First and combined stereo peaks {before}, {after}");
    assert!((244..=247).contains(&before), "first copy peak {before}");
    assert!(before.abs_diff(2 * after) <= 2, "peaks {before}, {after}");
}

#[gpui::test]
fn an_internal_effect_drop_cannot_paste_into_another_projects_mixer(cx: &mut TestAppContext) {
    let (_dir, _, source, mut main) = setup(cx);
    let (_dir2, _, target, mut other) = setup(cx);
    let before = mixer(cx, &source);
    let untouched = mixer(cx, &target);
    main.update(|window, _| window.activate_window());
    main.run_until_parked();
    let at = other.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut main, PRE_GAIN, at);
    other.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    release(&mut other, at);
    assert_eq!(mixer(cx, &source), before);
    assert_eq!(mixer(cx, &target), untouched);
    assert_history(cx, &source, false, None);
    assert_history(cx, &target, false, None);
}

#[gpui::test]
fn a_replaced_presentation_cannot_move_or_copy_an_armed_row(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let at = view.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut view, PRE_GAIN, at);
    view.update(|_, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |panel, cx| panel.test_invalidate_presentation(cx));
        shell.update(cx, |shell, cx| shell.mixer_layout_changed(cx));
    });
    view.run_until_parked();
    release(&mut view, at);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn moving_an_open_effect_between_strips_keeps_its_window_and_controls(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let target = &before.channels[2].pre[0].id;
    windows::double_click(&mut view, PRE_GAIN);
    let frame = cx.read(|cx| shell.read(cx).effect_handle(target)).unwrap();
    let snapshot = || {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .effect_snapshot(target)
                .unwrap()
        })
    };
    let original = snapshot();
    view.update(|window, _| window.activate_window());
    drag_to_bus(&mut view, PRE_GAIN);
    for (key_name, strip) in [(None, 1), (Some("z"), 2), (Some("shift-z"), 1)] {
        if let Some(name) = key_name {
            project_key(&mut view, name);
        }
        assert_eq!(&mixer(cx, &project).channels[strip].pre[0].id, target);
        assert_eq!(snapshot(), original);
        cx.read(|cx| {
            assert_eq!(shell.read(cx).effect_handle(target), Some(frame));
            assert!(cx.windows().contains(&frame));
        });
    }
}

#[gpui::test]
fn a_press_cannot_arm_a_move_on_a_new_presentation(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let from = view.debug_bounds(PRE_GAIN).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.update(|_, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |panel, cx| panel.test_invalidate_presentation(cx));
        shell.update(cx, |shell, cx| shell.mixer_layout_changed(cx));
    });
    view.run_until_parked();
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(!cx.has_active_drag()));
    release(&mut view, to);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn an_auxiliary_release_cancels_the_row_move(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut view, PRE_GAIN, to);
    view.simulate_mouse_up(to, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    release(&mut view, to);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn a_lost_press_outside_the_window_cannot_start_an_entry_drag(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let from = view.debug_bounds(PRE_GAIN).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = Modifiers::default();
    view.update(|window, _| window.activate_window());
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.run_until_parked();
    view.deactivate_window();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), None, mods);
    view.simulate_mouse_move(to, None, mods);
    view.update(|_, cx| assert!(!cx.has_active_drag()));
    release(&mut view, to);
    assert_history(cx, &project, false, None);
}
