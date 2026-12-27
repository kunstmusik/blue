use super::{Item, ResourcePianoRoll};
use crate::{test_support, workbench::Workbench};
use gpui_kit::{self as gpui, MouseButton::Left};
use gpui_kit::{
    App, Entity, EntityInputHandler, Focusable, Modifiers, TestAppContext, VisualTestContext,
    Window, point, px,
};

const PROJECT: &str = include_str!("../../../../../../rust/fixtures/resource-piano-roll.blue");

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let center = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(center, Modifiers::default());
    view.run_until_parked();
}

fn shortcut(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

fn open(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<Item>,
    VisualTestContext,
) {
    let (dir, shell, mut view) = test_support::open_score(cx, PROJECT, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
    assert!(view.debug_bounds("library-editor-piano-roll").is_some());
    assert!(view.debug_bounds("piano-roll-score-test").is_none());
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    (dir, shell, item, view)
}

fn draft(item: &Entity<Item>, cx: &App) -> blue_data::project::PianoRollProjection {
    item.read(cx)
        .draft
        .as_ref()
        .unwrap()
        .roll
        .as_ref()
        .unwrap()
        .projection()
}

#[gpui::test]
fn library_roll_drag_escape_local_history_and_one_definition_save(cx: &mut TestAppContext) {
    let (_dir, _shell, item, mut view) = open(cx);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    assert!(view.update(|window, cx| editor.read(cx).focus_handle().is_focused(window)));
    let project = cx.read(|cx| item.read(cx).project.clone());
    let original = cx.read(|cx| draft(&item, cx));
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let start_drag = |view: &mut VisualTestContext| {
        let from = view.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
        let to = from + point(px(64.), px(0.));
        assert!(view.debug_bounds("piano-roll-grid").unwrap().contains(&to));
        view.simulate_mouse_move(from, None, Modifiers::default());
        view.simulate_mouse_down(from, Left, Modifiers::default());
        view.simulate_mouse_move(to, Left, Modifiers::default());
        view.run_until_parked();
        assert!(view.read(|cx| editor.read(cx).preview_note(0).is_some()));
        to
    };
    let to = start_drag(&mut view);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| draft(&item, cx)), original);
    assert!(!cx.read(|cx| item.read(cx).holds_roll_history(cx)));

    let to = start_drag(&mut view);
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    let moved = cx.read(|cx| draft(&item, cx));
    assert!(moved.notes[0].start > original.notes[0].start);
    assert_eq!(moved.notes[0].duration, original.notes[0].duration);
    shortcut(&mut view, "z");
    assert_eq!(cx.read(|cx| draft(&item, cx)), original);
    shortcut(&mut view, "shift-z");
    assert_eq!(cx.read(|cx| draft(&item, cx)), moved);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    shortcut(&mut view, "s");
    assert!(view.update(|window, cx| {
        item.read(cx)
            .roll_focus(window, cx)
            .unwrap()
            .is_focused(window)
    }));
    cx.read(|cx| {
        assert!(!item.read(cx).dirty(cx));
        let history = project.read(cx).history().unwrap();
        assert!(history.dirty());
        let doc = history.document();
        assert_eq!(doc.revision(), revision + 1);
        let saved = doc
            .project_sound_object_resource("two")
            .unwrap()
            .piano_roll_draft("saved".into())
            .unwrap()
            .projection();
        assert_eq!(saved.notes, moved.notes);
        assert_eq!(
            doc.piano_roll(&doc.piano_roll_targets()[0].id)
                .unwrap()
                .notes,
            original.notes
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert_eq!(cx.read(|cx| draft(&item, cx).notes), original.notes);
}

#[gpui::test]
fn library_roll_remount_rejects_a_delayed_cut_and_preserves_local_history(cx: &mut TestAppContext) {
    let (_dir, shell, item, mut view) = open(cx);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    let at = cx.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    shortcut(&mut view, "=");
    let before = cx.read(|cx| draft(&item, cx));
    let queued =
        view.update(|window, cx| editor.update(cx, |e, cx| e.cut_request(window, cx).unwrap()));
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    detached.update(|window, _| window.activate_window());
    detached.run_until_parked();
    let next = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    assert_ne!(editor.entity_id(), next.entity_id());
    assert_eq!(
        cx.read(|cx| next.read(cx).selected_notes().to_vec()),
        vec![0]
    );
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            assert!(!editor.request_is_current(&queued, window, cx));
            assert!(editor.take_request(&queued, true, window, cx).is_none());
        })
    });
    assert_eq!(cx.read(|cx| draft(&item, cx)), before);
    assert!(cx.read(|cx| {
        item.read(cx)
            .project
            .read(cx)
            .piano_note_clipboard()
            .is_none()
    }));
    let at = cx.read(|cx| next.read(cx).note_hit_bounds(0).unwrap().center());
    detached.simulate_click(at, Modifiers::default());
    detached.run_until_parked();
    assert!(
        detached
            .debug_bounds("piano-roll-grid")
            .unwrap()
            .contains(&at)
    );
    assert!(detached.update(|window, cx| next.read(cx).focus_handle().is_focused(window)));
    shortcut(&mut detached, "x");
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    shortcut(&mut detached, "v");
    assert_eq!(cx.read(|cx| draft(&item, cx).notes.len()), 1);
    shortcut(&mut detached, "z");
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    shortcut(&mut detached, "z");
    assert_eq!(cx.read(|cx| draft(&item, cx)), before);
    shortcut(&mut detached, "z");
    assert!(cx.read(|cx| draft(&item, cx).pixel_second < before.pixel_second));
    assert!(!cx.read(|cx| item.read(cx).dirty(cx)));
}

#[gpui::test]
fn library_roll_rejects_busy_release_and_creates_from_an_empty_grid(cx: &mut TestAppContext) {
    let (_dir, _shell, item, mut view) = open(cx);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    shortcut(&mut view, "a");
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    let at = cx.read(|cx| editor.read(cx).grid_point(1., 8, 0).unwrap());
    view.simulate_mouse_down(at, Left, shift);
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).preview_note(0).is_some()));
    view.update(|_, cx| item.update(cx, |item, _| item.busy = true));
    view.simulate_mouse_up(at, Left, shift);
    view.run_until_parked();
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    view.update(|_, cx| item.update(cx, |item, _| item.busy = false));
    view.simulate_click(at, shift);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| draft(&item, cx).notes.len()), 1);
    shortcut(&mut view, "z");
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    shortcut(&mut view, "z");
    assert!(!cx.read(|cx| item.read(cx).dirty(cx)));
}

#[gpui::test]
fn active_and_parked_rolls_follow_the_project_ruler_and_undo(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::{ProjectOperation, ScoreTimingEdit};

    let xml = PROJECT.replace(
        "<instrumentId>1</instrumentId>",
        "<instrumentId>1</instrumentId><useGlobalRuler>true</useGlobalRuler>",
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let project = cx.read(|cx| item.read(cx).project.clone());

    let edit = |view: &mut VisualTestContext, selector| {
        click(view, selector);
        let editor = view.read(|cx| item.read(cx).roll_editor().unwrap());
        let at = view.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
        shortcut(view, "=");
        view.read(|cx| {
            let roll = item.read(cx).draft.as_ref().unwrap().roll.as_ref().unwrap();
            assert!(roll.projection().use_global_ruler);
            roll.clone()
        })
    };
    let first = edit(&mut view, "project-sound-object-0");
    let second = edit(&mut view, "project-sound-object-1");
    for undo in [false, true] {
        view.update(|window, cx| {
            project.update(cx, |project, cx| {
                let command = if undo {
                    Command::Undo
                } else {
                    let doc = project.history().unwrap().document();
                    ProjectOperation::ScoreTiming(doc.score_timing_patch(
                        ScoreTimingEdit::SetRuler {
                            primary: "TIME".into(),
                            secondary: "BBT".into(),
                            secondary_enabled: true,
                            frame_rate: 30.,
                            drop_frame: false,
                        },
                    ))
                    .into()
                };
                assert!(project.command(command, |_| {}, window, cx));
            });
        });
        view.run_until_parked();
        let check = |expected: &ResourcePianoRoll| {
            cx.read(|cx| {
                let item = item.read(cx);
                let roll = item.draft.as_ref().unwrap().roll.as_ref().unwrap();
                let mut projection = expected.projection();
                if !undo {
                    projection.effective_primary_time_display = "TIME".into();
                    projection.effective_secondary_time_display = Some("BBT".into());
                }
                assert_eq!(roll.projection(), projection);
                assert_eq!(roll.note_keys(), expected.note_keys());
                assert_eq!(roll.generation(), expected.generation());
                assert!(roll.can_undo() && item.dirty(cx));
                assert_eq!(item.roll_editor().unwrap().read(cx).selected_notes(), &[0]);
            });
        };
        check(&second);
        click(&mut view, "project-sound-object-0");
        check(&first);
        click(&mut view, "project-sound-object-1");
    }
}

#[gpui::test]
fn switching_center_tabs_before_paint_cancels_library_drag_and_cut(cx: &mut TestAppContext) {
    let (_dir, shell, item, mut view) = open(cx);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    let original = cx.read(|cx| draft(&item, cx));
    let switch_tabs = |window: &mut Window, cx: &mut App| {
        shell.update(cx, |owner, cx| {
            let panel = owner.library_panels().unwrap().item_id;
            let score = owner
                .pane_for(crate::workbench::PanelKey::Score, cx)
                .unwrap()
                .entity_id()
                .into();
            owner.show_panel(score, window, cx);
            assert!(!owner.active_panel(panel, cx));
            owner.show_panel(panel, window, cx);
            assert!(owner.active_panel(panel, cx));
        });
    };

    let from = cx.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
    let to = from + point(px(64.), px(0.));
    view.simulate_mouse_move(from, None, Modifiers::default());
    view.simulate_mouse_down(from, Left, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.score_panel_layout_changed(cx));
        assert!(editor.read(cx).preview_note(0).is_some());
        switch_tabs(window, cx);
        assert!(editor.read(cx).preview_note(0).is_none());
    });
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| draft(&item, cx)), original);

    view.simulate_click(from, Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        let cut = editor.update(cx, |e, cx| e.cut_request(window, cx).unwrap());
        assert!(editor.read(cx).request_is_current(&cut, window, cx));
        switch_tabs(window, cx);
        assert!(editor.read(cx).focus_handle().is_focused(window));
        assert!(!editor.read(cx).has_pending());
        editor.update(cx, |editor, cx| {
            assert!(editor.take_request(&cut, true, window, cx).is_none());
        });
    });
    assert_eq!(cx.read(|cx| draft(&item, cx)), original);
    assert!(!cx.read(|cx| item.read(cx).holds_roll_history(cx)));
}

#[gpui::test]
fn library_roll_refused_row_click_keeps_the_definition_and_field(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey as Key;
    let (_dir, shell, item, mut view) = open(cx);
    click(&mut view, "project-sound-object-0");
    let (tree, request) = cx.read(|cx| {
        (
            shell.read(cx).library_panels().unwrap().project.clone(),
            item.read(cx).request,
        )
    });
    let field = |key: Key, cx: &App| {
        item.read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap()
            .1
            .clone()
    };
    let refused = |view: &mut VisualTestContext, key: Key| {
        click(view, "project-sound-object-1");
        view.update(|window, cx| {
            assert_eq!(tree.read(cx).selected_id(), Some("one"));
            let current = item.read(cx);
            assert_eq!(current.request, request);
            assert!(current.parked.is_empty());
            assert!(current.notice.is_some());
            assert!(field(key, cx).focus_handle(cx).is_focused(window));
        });
    };
    view.update(|window, cx| {
        field(Key::SoundDuration, cx).update(cx, |input, cx| input.set_value("0", window, cx));
        window.focus(&field(Key::Name, cx).focus_handle(cx), cx);
    });
    refused(&mut view, Key::SoundDuration);
    view.update(|window, cx| {
        let duration = field(Key::SoundDuration, cx);
        assert_eq!(duration.read(cx).value().as_ref(), "0");
        duration.update(cx, |input, cx| input.set_value("4", window, cx));
        let name = field(Key::Name, cx);
        window.focus(&name.focus_handle(cx), cx);
        name.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx)
        });
    });
    refused(&mut view, Key::Name);
    view.update(|window, cx| {
        let name = field(Key::Name, cx);
        assert!(name.read(cx).is_composing());
        name.update(cx, |input, cx| input.unmark_text(window, cx));
    });
    click(&mut view, "project-sound-object-1");
    cx.read(|cx| {
        assert_eq!(tree.read(cx).selected_id(), Some("two"));
        assert_ne!(item.read(cx).request, request);
        assert_eq!(item.read(cx).parked.len(), 1);
    });
}

#[gpui::test]
fn library_roll_refused_click_focuses_the_detached_invalid_start(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey as Key;
    let (_dir, shell, item, mut view) = open(cx);
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    let start = detached.update(|window, cx| {
        let start = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(key, _)| *key == Key::SoundStart)
            .unwrap()
            .1
            .clone();
        start.update(cx, |input, cx| input.set_value("-1", window, cx));
        start
    });
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "project-sound-object-0");
    detached.run_until_parked();
    detached.update(|window, cx| {
        let tree = &shell.read(cx).library_panels().unwrap().project;
        assert_eq!(tree.read(cx).selected_id(), Some("two"));
        assert!(start.focus_handle(cx).is_focused(window));
        assert_eq!(start.read(cx).value().as_ref(), "-1");
    });
}

#[gpui::test]
fn competing_definition_preserves_copyable_notes_until_revert(cx: &mut TestAppContext) {
    use blue_data::project::{PianoRollEdit, ProjectOperation, ResourceFieldKey, SelectionEdit};

    let (_dir, shell, item, mut view) = open(cx);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    let project = cx.read(|cx| item.read(cx).project.clone());
    let original = cx.read(|cx| draft(&item, cx));
    let at = cx.read(|cx| editor.read(cx).grid_point(1.5, 8, 0).unwrap());
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    let edited = cx.read(|cx| draft(&item, cx));
    assert_eq!(edited.notes.len(), 2);
    let replacement = view.update(|window, cx| {
        let input = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(key, _)| *key == ResourceFieldKey::Name)
            .unwrap()
            .1
            .clone();
        input.update(cx, |input, cx| input.set_value("Local name", window, cx));
        let doc = project.read(cx).history().unwrap().document();
        let xml = doc
            .project_sound_object_xml("two")
            .unwrap()
            .replace("Phrase", "Concurrent name");
        let op = ProjectOperation::Selection(doc.selection_patch(SelectionEdit::ReplaceShared {
            id: "two".into(),
            xml: xml.clone(),
        }));
        shell.update(cx, |owner, cx| {
            assert!(owner.run_project_command(op.into(), window, cx))
        });
        xml
    });
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).notice.is_some()));
    click(&mut view, "library-save");
    // Reacquire grid focus after the conflict, including when a field had focus.
    let at = cx.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    shortcut(&mut view, "a");
    assert_eq!(cx.read(|cx| editor.read(cx).selected_notes().len()), 2);
    shortcut(&mut view, "x");
    assert!(cx.read(|cx| project.read(cx).piano_note_clipboard().is_none()));
    shortcut(&mut view, "c");
    shortcut(&mut view, "v");
    cx.read(|cx| {
        assert_eq!(draft(&item, cx), edited);
        assert!(
            item.read(cx)
                .draft
                .as_ref()
                .unwrap()
                .values(cx)
                .contains(&(ResourceFieldKey::Name, "Local name".into()))
        );
        assert!(project.read(cx).piano_note_clipboard().is_some());
    });
    click(&mut view, "library-revert");
    cx.read(|cx| {
        assert!(!item.read(cx).dirty(cx));
        let restored = draft(&item, cx);
        assert_eq!(restored.notes, original.notes);
        let project = project.read(cx);
        assert_eq!(
            project
                .history()
                .unwrap()
                .document()
                .project_sound_object_xml("two")
                .unwrap(),
            replacement
        );
        let PianoRollEdit::PasteNotes { notes } = project
            .piano_note_clipboard()
            .unwrap()
            .paste_at(&restored, 0., 8, 0)
            .unwrap()
        else {
            panic!("expected recovered phrase")
        };
        assert_eq!(notes.len(), 2);
        assert_eq!(
            notes[1].start - notes[0].start,
            edited.notes[1].start - edited.notes[0].start
        );
    });
}

#[gpui::test]
fn library_roll_remount_keeps_the_field_lane_local_to_the_definition(cx: &mut TestAppContext) {
    let xml = PROJECT.replace(
        "<pianoNote>",
        r#"<fieldDef name="PAN" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote>"#,
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    click(&mut view, "project-sound-object-1");
    click(&mut view, "piano-roll-field-selector");
    click(&mut view, "piano-roll-lane-field-1");
    click(&mut view, "library-item-tab-xml");
    assert!(cx.read(|cx| item.read(cx).roll_editor().is_none()));
    click(&mut view, "library-item-tab-piano-roll");

    let drag = |view: &mut VisualTestContext| {
        let from = view.read(|cx| {
            let editor = item.read(cx).roll_editor().unwrap();
            editor.read(cx).note_hit_bounds(0).unwrap().center()
        });
        let to = from - point(px(0.), px(20.));
        let mods = Modifiers {
            platform: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        };
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, Left, mods);
        view.run_until_parked();
        view.simulate_mouse_move(to, Left, mods);
        view.run_until_parked();
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
        view.read(|cx| draft(&item, cx).note_details[0].field_values.clone())
    };
    let values = drag(&mut view);
    assert_eq!(values[0], 0.125);
    assert!(values[1] > 0.5);

    click(&mut view, "project-sound-object-0");
    let values = drag(&mut view);
    assert!(values[0] > 0.125);
    assert_eq!(values[1], 0.5);
}

#[gpui::test]
fn linked_roll_tracks_project_replay_without_replacing_a_sounding_score(cx: &mut TestAppContext) {
    use crate::engine::TestPerformance;
    use blue_data::project::{ProjectOperation, SelectionEdit};

    let (dir, shell, mut view) = test_support::open_score(cx, PROJECT, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    // An Instance is selectable but cannot own a placed Piano Roll inspector.
    click(&mut view, "timeline-block-0-0-0");
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
    let (item, player) = cx.read(|cx| {
        let owner = shell.read(cx);
        (
            owner.library_panels().unwrap().item.clone(),
            owner.player.clone(),
        )
    });
    let project = cx.read(|cx| item.read(cx).project.clone());
    let kind = TestPerformance::Scheduled;
    let (linked, base) = view.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document().clone();
        let linked = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert!(doc.object_properties(&linked).is_err());
        player.update(cx, |player, _| {
            let _ = player.install_test_performance(kind, &doc, dir.path());
        });
        (linked, doc.revision())
    });
    let check = |step: u32, published: bool, second_note: bool| {
        cx.read(|cx| {
            let editor = project.read(cx);
            let history = editor.history().unwrap();
            assert_eq!(history.document().revision(), base + step);
            assert_eq!(history.dirty(), published);
            assert_eq!(editor.score_selection(), std::slice::from_ref(&linked));
            assert!(editor.inspected_piano_roll().is_none());
            let grid = item.read(cx).roll_editor().unwrap();
            assert_eq!(grid.read(cx).note_bounds(1).is_some(), second_note);
            assert_eq!(item.read(cx).dirty(cx), second_note != published);
            let pass = player.read(cx);
            assert!(pass.test_sounds(kind));
            // A shared Score definition is neither a clip-only refresh nor
            // one addressable scheduled note. It must wait for the next Play.
            assert_eq!(pass.test_pending_edits(), 0);
            assert_eq!(pass.out_of_date(None), published);
        });
    };
    check(0, false, false);
    let at = cx.read(|cx| {
        let grid = item.read(cx).roll_editor().unwrap();
        grid.read(cx).grid_point(1.5, 8, 0).unwrap()
    });
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    check(0, false, true);
    click(&mut view, "library-save");
    check(1, true, true);
    view.update(|_, cx| {
        player.update(cx, |player, _| {
            assert!(player.test_log().contains("heard on the next Play"));
        });
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    check(2, false, false);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    check(3, true, true);

    // Even an already-issued command that bypasses the disabled menu item
    // cannot remove a referenced definition or consume a pending redo.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op = ProjectOperation::Selection(
            doc.selection_patch(SelectionEdit::RemoveShared { id: "two".into() }),
        );
        shell.update(cx, |owner, cx| {
            assert!(!owner.run_project_command(op.into(), window, cx));
        });
        let editor = project.read(cx);
        assert!(editor.message.contains("Remove linked instances"));
        let history = editor.history().unwrap();
        assert_eq!(history.redo_label(), Some("Edit Project SoundObject"));
        assert_eq!(
            history.document().project_sound_objects()[1].linked_instance_count,
            2
        );
    });
    view.run_until_parked();
    check(4, false, false);
}

#[gpui::test]
fn library_roll_can_reveal_and_edit_notes_at_maximum_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, PROJECT, true);
    view.update(|window, _| window.activate_window());
    view.simulate_resize(gpui::size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 300);
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let viewport = view.debug_bounds("library-editor-viewport").unwrap();
    let grid = "piano-roll-grid";
    let bounds = view.debug_bounds(grid).unwrap();
    assert!(
        bounds.size.width >= px(160.) && bounds.size.height >= px(100.),
        "{viewport:?} {bounds:?}"
    );
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    let note = |cx: &App| editor.read(cx).note_hit_bounds(0).unwrap().center();
    for vertical in [true, false] {
        let at = cx.read(note);
        let delta = if vertical {
            point(px(0.), viewport.center().y - at.y)
        } else {
            point(viewport.center().x - at.x, px(0.))
        };
        view.simulate_mouse_move(viewport.center(), None, Modifiers::default());
        view.simulate_event(gpui::ScrollEvent {
            position: viewport.center(),
            delta: gpui::ScrollDelta::Pixels(delta),
            touch_phase: gpui::TouchPhase::Started,
            ..Default::default()
        });
        view.run_until_parked();
    }
    let at = cx.read(note);
    assert!(
        viewport.contains(&at) && view.debug_bounds(grid).unwrap().contains(&at),
        "{viewport:?} {at:?} {:?}",
        view.debug_bounds(grid)
    );
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| editor.read(cx).selected_notes().to_vec()),
        vec![0]
    );
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    shortcut(&mut view, "z");
    assert!(!cx.read(|cx| item.read(cx).dirty(cx)));
}

fn preview_phrase(view: &mut VisualTestContext, item: &Entity<Item>, id: &str) {
    use super::super::Preview;
    use blue_host::libraries::{ItemPayload, LibraryType, SupportStatus};

    view.update(|_, cx| {
        let owner = item.read(cx);
        let user = owner.user.clone();
        let xml = owner
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .project_sound_object_resource(id)
            .unwrap()
            .save_xml();
        let mut node = super::super::tests::user_node();
        node.id = id.to_owned();
        node.library_type = LibraryType::SoundObject;
        node.display_name = "Phrase".into();
        user.update(cx, |user, cx| {
            user.prime_preview_for_test(&node, true);
            cx.emit(Preview {
                payload: ItemPayload {
                    node_id: node.id.clone(),
                    embedded_name: Some("Phrase".into()),
                    object_type: "blue.soundObject.PianoRoll".into(),
                    support_status: SupportStatus::Supported,
                    support_reason_code: None,
                    support_message: None,
                    payload_xml: xml,
                    raw_hash: String::new(),
                    canonical_content_hash: String::new(),
                    serializer_revision: None,
                    preview: Default::default(),
                    dependencies: Default::default(),
                    metadata_revision: 1,
                },
                node,
                breadcrumb: vec!["SoundObjects".into(), "Phrase".into()],
            });
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn user_roll_parks_beside_same_id_definition_and_rejects_retired_cut(cx: &mut TestAppContext) {
    let (_dir, _shell, item, mut view) = open(cx);
    shortcut(&mut view, "=");
    let shared = cx.read(|cx| draft(&item, cx));
    assert!(cx.read(|cx| item.read(cx).dirty(cx)));
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    preview_phrase(&mut view, &item, "two");
    let before = cx.read(|cx| draft(&item, cx));
    assert_ne!(before.id, shared.id);
    assert_eq!(before.notes, shared.notes);
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    let at = cx.read(|cx| editor.read(cx).grid_point(1.5, 8, 3).unwrap());
    view.simulate_click(at, shift);
    view.run_until_parked();
    let added = cx.read(|cx| draft(&item, cx));
    assert_eq!(added.notes.len(), 2);
    let from = cx.read(|cx| editor.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(from, Modifiers::default());
    view.run_until_parked();
    let cut =
        view.update(|window, cx| editor.update(cx, |e, cx| e.cut_request(window, cx).unwrap()));

    preview_phrase(&mut view, &item, "one");
    assert_eq!(cx.read(|cx| draft(&item, cx).notes[0].start), 0.);
    preview_phrase(&mut view, &item, "two");
    let next = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    assert_ne!(next.entity_id(), editor.entity_id());
    view.update(|window, cx| {
        assert_eq!(next.read(cx).selected_notes(), &[0]);
        editor.update(cx, |e, cx| {
            assert!(!e.request_is_current(&cut, window, cx));
            assert!(e.take_request(&cut, true, window, cx).is_none());
        });
    });
    assert_eq!(cx.read(|cx| draft(&item, cx)), added);
    // Preview keeps tree focus. Activate the editor before routing shortcuts.
    view.dispatch_action(crate::ShowLibraryItem);
    view.run_until_parked();
    shortcut(&mut view, "z");
    assert_eq!(cx.read(|cx| draft(&item, cx)), before);
    shortcut(&mut view, "shift-z");
    assert_eq!(cx.read(|cx| draft(&item, cx)), added);
    click(&mut view, "library-next-draft");
    assert_eq!(cx.read(|cx| draft(&item, cx)), shared);
    click(&mut view, "library-next-draft");
    assert_eq!(cx.read(|cx| draft(&item, cx)), added);
    cx.read(|cx| {
        let owner = item.read(cx);
        let project = owner.project.read(cx);
        assert!(!project.history().unwrap().dirty());
        assert!(project.piano_note_clipboard().is_none());
        assert_eq!(owner.content.as_ref().unwrap().user_id(), Some("two"));
    });
}

#[gpui::test]
fn user_roll_keeps_invalid_and_marked_input_until_navigation_is_safe(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey as Key;
    let (_dir, _shell, item, mut view) = open(cx);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    preview_phrase(&mut view, &item, "one");
    let start = cx.read(|cx| {
        let current = item.read(cx);
        assert_eq!(current.content.as_ref().unwrap().user_id(), Some("one"));
        current
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(k, _)| *k == Key::SoundStart)
            .unwrap()
            .1
            .clone()
    });
    let editor = cx.read(|cx| item.read(cx).roll_editor().unwrap());
    view.update(|window, cx| {
        start.update(cx, |input, cx| input.set_value("invalid", window, cx));
    });
    preview_phrase(&mut view, &item, "two");
    view.update(|window, cx| {
        assert_eq!(item.read(cx).roll_editor().unwrap(), editor);
        assert!(start.focus_handle(cx).is_focused(window));
        assert_eq!(start.read(cx).value().as_ref(), "invalid");
        start.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.replace_and_mark_text_in_range(None, "1", None, window, cx);
        });
    });
    preview_phrase(&mut view, &item, "two");
    view.update(|window, cx| {
        assert_eq!(item.read(cx).roll_editor().unwrap(), editor);
        assert!(start.read(cx).is_composing());
        start.update(cx, |input, cx| {
            input.unmark_text(window, cx);
            input.set_value("1", window, cx);
        });
    });
    preview_phrase(&mut view, &item, "two");
    cx.read(|cx| {
        let current = item.read(cx);
        assert_eq!(current.content.as_ref().unwrap().user_id(), Some("two"));
        assert_eq!(current.parked.len(), 1);
        assert!(!current.project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn clean_user_roll_consumes_menu_and_keyboard_history_in_both_frames(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::ProjectOperation;
    let (_dir, shell, item, mut view) = open(cx);
    let project = cx.read(|cx| item.read(cx).project.clone());
    view.update(|window, cx| {
        project.update(cx, |project, cx| {
            for start in [1., 2.] {
                let mut patch = project.transport().unwrap().patch.clone();
                patch.range.start = start;
                patch.range.end = -1.;
                assert!(project.command(
                    ProjectOperation::Transport(patch).into(),
                    |_| {},
                    window,
                    cx
                ));
            }
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    view.run_until_parked();
    let revision = cx.read(|cx| {
        let h = project.read(cx).history().unwrap();
        assert!(h.undo_label().is_some() && h.redo_label().is_some());
        h.document().revision()
    });
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    preview_phrase(&mut view, &item, "two");

    let check = |view: &mut VisualTestContext, stage| {
        view.update(|window, cx| {
            let current = item.read(cx);
            assert!(
                current.roll_focus(window, cx).unwrap().is_focused(window),
                "lost focus at {stage}"
            );
            assert!(!current.dirty(cx));
        });
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        shortcut(view, "z");
        shortcut(view, "shift-z");
        view.read(|cx| {
            assert_eq!(
                project.read(cx).history().unwrap().document().revision(),
                revision
            )
        });
    };
    // Preview keeps tree focus. Activate the editor before routing shortcuts.
    view.dispatch_action(crate::ShowLibraryItem);
    view.run_until_parked();
    check(&mut view, "activated preview");
    shortcut(&mut view, "=");
    view.update(|window, cx| item.update(cx, |item, cx| item.revert(window, cx)));
    view.run_until_parked();
    check(&mut view, "revert");
    view.update(|window, cx| {
        item.update(cx, |item, cx| item.rebind_fields(Vec::new(), window, cx))
    });
    view.run_until_parked();
    check(&mut view, "rebind");
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    detached.update(|window, _| window.activate_window());
    detached.run_until_parked();
    // This case has no note selection. Focus the grid itself, including
    // when the smaller frame has scrolled past the previous note.
    click(&mut detached, "piano-roll-grid");
    check(&mut detached, "detached");
}

#[gpui::test]
fn user_roll_discard_rejects_newer_notes_after_a_failed_reload(cx: &mut TestAppContext) {
    let (_dir, _shell, item, mut view) = open(cx);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    preview_phrase(&mut view, &item, "two");
    // Preview keeps tree focus. Activate the editor before routing shortcuts.
    view.dispatch_action(crate::ShowLibraryItem);
    view.run_until_parked();
    shortcut(&mut view, "=");
    let (request, generation) = view.update(|_, cx| {
        item.update(cx, |item, cx| {
            item.reload_failed = true;
            cx.notify();
            (
                item.request,
                item.draft
                    .as_ref()
                    .unwrap()
                    .roll
                    .as_ref()
                    .unwrap()
                    .generation(),
            )
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-discard").is_some());
    shortcut(&mut view, "a");
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    view.update(|window, cx| {
        item.update(cx, |item, cx| {
            item.discard_failed_reload(request, Some(generation), window, cx)
        })
    });
    assert!(cx.read(|cx| draft(&item, cx).notes.is_empty()));
    shortcut(&mut view, "z");
    assert_eq!(cx.read(|cx| draft(&item, cx).notes.len()), 1);
}

#[gpui::test]
fn standalone_roll_ticks_and_edits_use_the_default_clock(cx: &mut TestAppContext) {
    use crate::workbench::timeline::marks::piano_marks;
    let xml = PROJECT.replacen(
        "  <score>\n",
        r#"  <score><timeContext>
        <tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap>
        <meterMap><measureMeterPair><measureNumber>1</measureNumber>
        <meter><numBeats>3</numBeats><beatLength>4</beatLength></meter>
        </measureMeterPair></meterMap></timeContext>"#,
        1,
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let marks = |cx: &App| {
        let editor = item.read(cx).roll_editor().unwrap();
        let transport = editor.read(cx).ruler_transport(cx).unwrap();
        let beat = |unit, label: &str| {
            piano_marks(transport, unit, 0.0..=8.0, 8., 80.)
                .into_iter()
                .find(|m| m.label.as_deref() == Some(label))
                .unwrap()
                .beat
        };
        (beat("TIME", "0:02"), beat("BBT", "2"))
    };
    assert_eq!(cx.read(marks), (4., 3.));
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    preview_phrase(&mut view, &item, "two");
    assert_eq!(cx.read(marks), (2., 4.));
    let at = view.read(|cx| {
        item.read(cx)
            .roll_editor()
            .unwrap()
            .read(cx)
            .grid_point(2., 8, 1)
            .unwrap()
    });
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert!(cx.read(|cx| draft(&item, cx).notes.iter().any(|note| note.start == 2.)));
}
