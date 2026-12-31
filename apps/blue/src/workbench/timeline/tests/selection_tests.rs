use super::*;
use gpui::{Bounds, MouseButton::Left, Pixels, Point};

const BASS: &str = "timeline-block-0-1-0";
const KEYS: &str = "timeline-block-0-2-0";

fn score() -> String {
    let layers = [
        ("Upper", "A", 1, 440),
        ("Middle", "B", 3, 550),
        ("Lower", "C", 0, 660),
    ]
    .into_iter()
    .map(|(layer, name, start, pitch)| {
        format!(
            r#"<soundLayer name="{layer}">
                <soundObject type="blue.soundObject.GenericScore">
                  <name>{name}</name><startTime>{start}</startTime>
                  <subjectiveDuration>1</subjectiveDuration><score>i1 0 1 {pitch} 0.2</score>
                </soundObject>
            </soundLayer>"#
        )
    })
    .collect::<String>();
    let prefix = TARGETS.split("<score>").next().unwrap();
    format!(
        r#"{prefix}<score>
           <timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>
           <soundObject type="blue.soundObject.PolyObject">
             <name>SoundObject Layer Group</name>{layers}
           </soundObject>
         </score></blueData>"#
    )
}

fn bounds(view: &mut VisualTestContext, id: &'static str) -> Bounds<Pixels> {
    view.debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn shift_click(view: &mut VisualTestContext, id: &'static str) {
    let at = bounds(view, id).center();
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
}

fn start_drag(
    view: &mut VisualTestContext,
    from: Point<Pixels>,
    to: Point<Pixels>,
    modifiers: Modifiers,
) {
    view.simulate_mouse_move(from, None, modifiers);
    view.simulate_mouse_down(from, Left, modifiers);
    view.simulate_mouse_move(to, Left, modifiers);
    view.run_until_parked();
}

#[gpui::test]
fn shift_toggle_and_group_drag_commit_once_and_restore_keys(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, &score());
    let timeline = |cx: &App| {
        p.read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let selection = |cx: &App| p.read(cx).score_selection().to_vec();
    let history_state = |cx: &App| {
        let history = p.read(cx).history().unwrap();
        (
            history.document().revision(),
            history.dirty(),
            history.undo_label(),
        )
    };
    let initial = cx.read(timeline);
    let initial_history = cx.read(history_state);
    let layers = &initial[0].layers;
    let a = layers[0].objects[0].target.clone().unwrap();
    let b = layers[1].objects[0].target.clone().unwrap();

    click(&mut view, FIRST);
    let at = bounds(&mut view, BASS).center();
    view.simulate_mouse_down(at, Left, SHIFT);
    view.simulate_mouse_up(at, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(selection), [b.clone(), a.clone()]);
    shift_click(&mut view, BASS);
    assert_eq!(cx.read(selection), std::slice::from_ref(&a));
    shift_click(&mut view, BASS);
    assert_eq!(cx.read(history_state), initial_history);

    let first = bounds(&mut view, FIRST);
    let middle = bounds(&mut view, BASS);
    let last = bounds(&mut view, KEYS);
    let invalid = point(first.center().x, last.center().y);
    let mods = Modifiers::default();
    start_drag(&mut view, first.center(), invalid, mods);
    assert_eq!(bounds(&mut view, FIRST), first);
    view.simulate_mouse_up(invalid, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(history_state), initial_history);

    let to = point(
        first.center().x + first.size.width * 0.65,
        middle.center().y,
    );
    start_drag(&mut view, first.center(), to, mods);
    assert!(view.debug_bounds(FIRST).is_none());
    assert_eq!(bounds(&mut view, BASS).top(), middle.top());
    assert_eq!(cx.read(timeline), initial);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert_eq!(bounds(&mut view, FIRST), first);
    assert_eq!(cx.read(history_state), initial_history);

    start_drag(&mut view, first.center(), to, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let moved = cx.read(timeline);
    let layers = &moved[0].layers;
    assert!(layers[0].objects.is_empty());
    assert_eq!(
        layers[1].objects[0].key,
        initial[0].layers[0].objects[0].key
    );
    assert_eq!(
        layers[2].objects[1].key,
        initial[0].layers[1].objects[0].key
    );
    assert_eq!(layers[1].objects[0].start_beat, 2.);
    assert_eq!(layers[2].objects[1].start_beat, 4.);
    assert_eq!(
        cx.read(history_state),
        (initial_history.0 + 1, true, Some("Move Score Objects"))
    );
    assert_eq!(cx.read(selection), [b.clone(), a.clone()]);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(timeline), initial);
    assert_eq!(cx.read(selection), [b.clone(), a.clone()]);
    assert!(!cx.read(history_state).1);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(timeline), moved);
    assert_eq!(cx.read(selection), [b, a]);
}

#[gpui::test]
fn marquee_adds_or_replaces_and_blank_click_clears(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, &score());
    let first = bounds(&mut view, FIRST);
    let second = bounds(&mut view, BASS);
    let selected = |cx: &App| p.read(cx).score_selection().to_vec();
    let targets = cx.read(|cx| p.read(cx).history().unwrap().document().score_targets());
    let (a, b, c) = (&targets[0].id, &targets[1].id, &targets[2].id);

    let from = point(second.right() + px(10.), first.top() + px(2.));
    let to = point(first.left() - px(10.), second.bottom() - px(2.));
    click(&mut view, KEYS);
    start_drag(&mut view, from, to, SHIFT);
    assert_eq!(cx.read(selected), std::slice::from_ref(c));
    view.simulate_mouse_up(to, Left, SHIFT);
    view.run_until_parked();
    assert_eq!(cx.read(selected), [c.clone(), a.clone(), b.clone()]);

    let mods = Modifiers::default();
    start_drag(&mut view, from, to, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(selected), [a.clone(), b.clone()]);
    view.simulate_click(from, mods);
    view.run_until_parked();
    assert!(cx.read(selected).is_empty());
    assert!(cx.read(|cx| p.read(cx).history().unwrap().undo_label().is_none()));
}

#[gpui::test]
fn timeline_clipboard_uses_its_focused_keys_and_paste_destination(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, &score());
    let timeline = |cx: &App| {
        p.read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let initial = cx.read(timeline);
    click(&mut view, FIRST);
    shift_click(&mut view, BASS);
    let selection = |cx: &App| p.read(cx).score_selection().to_vec();
    let picked = cx.read(selection);

    marker_project_key(&mut view, "c");
    view.run_until_parked();
    assert!(cx.read(|cx| p.read(cx).has_score_clipboard()));
    assert_eq!(cx.read(timeline), initial);
    marker_project_key(&mut view, "x");
    view.run_until_parked();
    let cut = cx.read(timeline);
    assert!(cut[0].layers[0].objects.is_empty());
    assert!(cut[0].layers[1].objects.is_empty());
    assert!(cx.read(selection).is_empty());
    assert_eq!(
        cx.read(|cx| p.read(cx).history().unwrap().undo_label()),
        Some("Cut Score Objects")
    );

    let row = bounds(&mut view, "timeline-lane-0-1");
    let destination = point(row.left() + px(130.), row.center().y);
    view.simulate_click(destination, Modifiers::default());
    marker_project_key(&mut view, "v");
    view.run_until_parked();
    let pasted = cx.read(timeline);
    let copy_a = &pasted[0].layers[1].objects[0];
    let copy_b = &pasted[0].layers[2].objects[1];
    assert_eq!((copy_a.name.as_str(), copy_b.name.as_str()), ("A", "B"));
    assert_eq!((copy_a.start_beat, copy_b.start_beat), (1., 3.));
    assert_ne!(copy_a.key, initial[0].layers[0].objects[0].key);
    assert_ne!(copy_b.key, initial[0].layers[1].objects[0].key);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(timeline), cut);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(timeline), initial);
    assert_eq!(cx.read(selection), picked);
}

#[gpui::test]
fn code_editor_cut_keeps_the_score_clipboard_and_project_intact(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup(cx, &score());
    click(&mut view, FIRST);
    edit(&mut view, &p, "i1 0 1 770 0.2");
    marker_project_key(&mut view, "a");
    marker_project_key(&mut view, "x");
    cx.read(|cx| {
        let project = p.read(cx);
        assert!(
            project
                .draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .is_empty()
        );
        assert!(project.pending(cx));
        assert!(!project.has_score_clipboard());
        assert!(!project.history().unwrap().dirty());
        assert_eq!(project.score_selection().len(), 1);
    });
}

#[gpui::test]
fn editing_an_unselected_bar_retargets_the_next_delete(cx: &mut TestAppContext) {
    for resize in [false, true] {
        let (_dir, _, project, mut view) = setup(cx, &score());
        let targets = |cx: &App| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .score_targets()
                .into_iter()
                .map(|s| s.id)
                .collect::<Vec<_>>()
        };
        let initial = cx.read(targets);
        let selected = |cx: &App| project.read(cx).score_selection().to_vec();
        click(&mut view, FIRST);
        shift_click(&mut view, BASS);
        let group = cx.read(selected);
        assert_eq!(group.len(), 2);
        let last = bounds(&mut view, KEYS);
        let mut from = last.center();
        if resize {
            from.x = last.right() - px(2.);
        }
        let to = from + point(last.size.width * 0.8, px(0.));
        let mods = Modifiers::default();
        start_drag(&mut view, from, to, mods);
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
        assert_eq!(cx.read(selected), initial[2..]);
        view.simulate_keystrokes("backspace");
        view.run_until_parked();
        assert_eq!(cx.read(targets), initial[..2]);
        for _ in 0..2 {
            view.dispatch_action(crate::UndoProject);
            view.run_until_parked();
        }
        assert_eq!(cx.read(targets), initial);
        assert_eq!(cx.read(selected), group);
    }
}

#[gpui::test]
fn cancel_marquee_keeps_paste_anchor_and_undo_restores_the_open_editor(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &score());
    let original = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let initial = cx.read(original);
    let mods = Modifiers::default();
    shift_click(&mut view, BASS);
    let editor = |cx: &App| project.read(cx).selected_score().unwrap().to_string();
    let second = cx.read(editor);
    assert_eq!(
        Some(&second),
        initial[0].layers[1].objects[0].target.as_ref()
    );
    marker_project_key(&mut view, "c");
    view.run_until_parked();

    let blank = |view: &mut VisualTestContext, row: &'static str| {
        let b = bounds(view, row);
        point(b.left() + px(36.), b.center().y)
    };
    let a = blank(&mut view, "timeline-lane-0-0");
    let b = blank(&mut view, "timeline-lane-0-1");
    view.simulate_click(a, mods);
    view.run_until_parked();
    let end = b + point(px(64.), px(12.));
    start_drag(&mut view, b, end, mods);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    view.run_until_parked();
    assert_eq!(cx.read(original)[0].layers[0].objects.len(), 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(original), initial);
    assert_eq!(cx.read(editor), second);
    assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));

    let below_rows = blank(&mut view, "timeline-blank");
    view.simulate_click(below_rows, mods);
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    view.run_until_parked();
    assert_eq!(cx.read(original), initial);
}

#[gpui::test]
fn separating_a_stack_at_max_scroll_keeps_the_row_under_the_pointer(cx: &mut TestAppContext) {
    let item = r#"<soundObject type="blue.soundObject.GenericScore"><startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 440</score></soundObject>"#;
    let replacement = format!(
        r#"{}<soundLayer name="Stack">{}{}</soundLayer>"#,
        r#"<soundLayer name="Tall" heightIndex="8"/>"#.repeat(7),
        item,
        item
    );
    let mut xml = score();
    xml.replace_range(
        xml.find("<soundLayer ").unwrap()
            ..xml.rfind("</soundLayer>").unwrap() + "</soundLayer>".len(),
        &replacement,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.as_ref().unwrap().clone());
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.scroll.set_offset(point(px(0.), px(-10000.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    let top = bounds(&mut view, "timeline-block-0-7-0");
    let from = top.center();
    let to = from + point(top.size.width * 1.9, px(0.));
    let mods = Modifiers::default();
    let row = bounds(&mut view, "timeline-layer-0-7");
    start_drag(&mut view, from, to, mods);
    assert_eq!(bounds(&mut view, "timeline-layer-0-7"), row);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let groups = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    });
    assert_eq!(groups[0].layers[7].objects.len(), 2);
    assert_eq!(groups[0].layers[7].objects[0].start_beat, 2.);
}

#[gpui::test]
fn line_modes_suspend_a_populated_paste_anchor_until_score_returns(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &score());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let before = cx.read(revision);
    click(&mut view, FIRST);
    view.update(|window, cx| window.focus(&timeline.read(cx).surface_focus(), cx));
    marker_project_key(&mut view, "c");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
    let row = bounds(&mut view, "timeline-lane-0-1");
    view.simulate_click(
        point(row.left() + px(130.), row.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    click(&mut view, FIRST);
    assert!(cx.read(|cx| timeline.read(cx).paste_point.is_some()));
    for mode in ["score-mode-single-line", "score-mode-multi-line"] {
        click(&mut view, mode);
        view.update(|window, cx| window.focus(&timeline.read(cx).surface_focus(), cx));
        marker_project_key(&mut view, "v");
        view.run_until_parked();
        assert_eq!(cx.read(revision), before);
    }
    click(&mut view, "score-mode-score");
    marker_project_key(&mut view, "v");
    view.run_until_parked();
    assert_eq!(cx.read(revision), before + 1);
    cx.read(|cx| {
        let rows = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline();
        assert_eq!(rows[0].layers[1].objects.len(), 2);
        let pasted = &rows[0].layers[1].objects[1];
        assert_eq!((pasted.name.as_str(), pasted.start_beat), ("A", 1.));
    });
}

#[gpui::test]
fn user_library_paste_supersedes_the_local_score_copy(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _, project, mut view) = setup(cx, &score());
    shift_click(&mut view, FIRST);
    marker_project_key(&mut view, "c");
    assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));

    let xml = r#"<soundObject type="GenericScore"><name>Library phrase</name>
        <subjectiveDuration>1</subjectiveDuration><score>i1 0 1 777 0.2</score></soundObject>"#;
    view.update(|_, cx| {
        let original = library_transfer::current(cx).unwrap();
        assert_eq!(original.name, "A");
        assert!(original.xml.contains("440"));
        library_transfer::copy(
            Transfer::detached(
                LibraryType::SoundObject,
                "Library phrase".into(),
                xml.into(),
            ),
            cx,
        );
    });
    let blank = bounds(&mut view, "timeline-lane-0-1");
    view.simulate_click(
        point(blank.left() + px(36.), blank.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    let layer = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[1]
            .clone()
    };
    let pasted = cx.read(layer);
    assert_eq!(pasted.objects.len(), 2);
    assert!(
        pasted
            .objects
            .iter()
            .any(|object| object.name == "Library phrase")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer).objects.len(), 1);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer), pasted);
}

#[gpui::test]
fn shared_sound_object_drop_and_paste_confirm_the_current_choice(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer;
    use blue_data::project::{ProjectOperation, SelectionEdit};

    let xml = score().replacen(
        "<score>",
        r#"<soundObjectLibrary>
            <soundObject type="GenericScore" objRefId="study"><name>Study</name>
              <subjectiveDuration>1</subjectiveDuration><score>i1 0 1 613 0.2</score>
            </soundObject>
           </soundObjectLibrary><score>"#,
        1,
    );
    let (dir, shell, project, mut view) = setup(cx, &xml);
    view.dispatch_action(crate::ShowProjectSounds);
    view.run_until_parked();
    let group = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let before = cx.read(group);

    let from = bounds(&mut view, "project-sound-object-0").center();
    // The existing object occludes the empty-lane hitbox.
    let drop_at = bounds(&mut view, FIRST).center();
    let modifiers = Modifiers::default();
    start_drag(&mut view, from, drop_at, modifiers);
    view.simulate_mouse_up(drop_at, Left, modifiers);
    view.run_until_parked();
    click(&mut view, "score-library-paste-cancel");
    assert_eq!(cx.read(group), before);

    let from = bounds(&mut view, "project-sound-object-0").center();
    view.simulate_click(from, modifiers);
    view.run_until_parked();
    marker_project_key(&mut view, "c");
    let value = cx.read(|cx| library_transfer::current(cx).unwrap());
    assert_eq!(value.project.as_ref().unwrap().1, "study");
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    let blank = bounds(&mut view, "timeline-lane-0-2");
    let occupied = bounds(&mut view, "timeline-block-0-2-0");
    let paste_at = point(occupied.right() + px(24.), blank.center().y);
    view.simulate_click(paste_at, modifiers);
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    assert!(
        view.debug_bounds("score-library-paste-instance").is_some(),
        "pasting the current project definition must offer a linked Instance"
    );
    view.update(|_, cx| library_transfer::clear(cx));
    click(&mut view, "score-library-paste-instance");
    assert_eq!(cx.read(group), before);

    view.update(|_, cx| library_transfer::copy(value, cx));
    view.simulate_click(paste_at, modifiers);
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    assert!(
        view.debug_bounds("score-library-paste-instance").is_some(),
        "a fresh paste must be available after a cancelled choice"
    );
    click(&mut view, "score-library-paste-instance");
    let linked = cx.read(group);
    assert!(
        linked[0].layers[2]
            .objects
            .iter()
            .any(|o| o.kind.ends_with(".Instance"))
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Paste Library SoundObject"),
    );
    let save_and_reopen = |view: &mut VisualTestContext| {
        view.dispatch_action(crate::SaveProject);
        view.run_until_parked();
        let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
        reopened
            .history()
            .unwrap()
            .document()
            .project_sound_objects()[0]
            .linked_instance_count
    };
    assert_eq!(save_and_reopen(&mut view), 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(group), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(group), linked);

    assert_eq!(save_and_reopen(&mut view), 1);

    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let xml = doc
            .project_sound_object_xml("study")
            .unwrap()
            .replace("613", "811");
        let patch = doc.selection_patch(SelectionEdit::ReplaceShared {
            id: "study".into(),
            xml,
        });
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(
                ProjectOperation::Selection(patch).into(),
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    let blank = bounds(&mut view, "timeline-lane-0-2");
    let instance = bounds(&mut view, "timeline-block-0-2-1");
    view.simulate_click(
        point(instance.right() + px(24.), blank.center().y),
        modifiers,
    );
    view.run_until_parked();
    marker_project_key(&mut view, "v");
    assert!(view.debug_bounds("score-library-paste-instance").is_none());
    click(&mut view, "score-library-paste-independent");
    let after = cx.read(group);
    assert_eq!(after[0].layers[2].objects.len(), 3);
    assert!(
        after[0].layers[2]
            .objects
            .iter()
            .any(|o| o.name == "Study" && o.kind.ends_with(".GenericScore"))
    );
    let copy = after[0].layers[2]
        .objects
        .iter()
        .find(|o| o.name == "Study" && o.kind.ends_with(".GenericScore"))
        .unwrap();
    assert!(cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .placed_sound_object_xml(&copy.key.to_opaque_id())
            .unwrap()
            .contains("613")
    }));
}

#[gpui::test]
fn phase_237_audition_stop_preserves_the_same_press_and_its_gesture(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, &score());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let start = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let transport = p.read(cx).transport().unwrap().clone();
            player.update(cx, |player, cx| {
                player.set_test_audition(transport);
                cx.notify();
            });
        });
        view.run_until_parked();
    };
    let stopped = |cx: &App| !player.read(cx).active();
    let mods = Modifiers::default();
    let first = bounds(&mut view, FIRST);
    let second = bounds(&mut view, BASS);
    start(&mut view);
    click(&mut view, BASS);
    assert!(cx.read(stopped));
    assert_eq!(cx.read(|cx| p.read(cx).score_selection().len()), 1);

    start(&mut view);
    let from = point(second.right() + px(10.), first.top() + px(2.));
    let to = point(first.left() - px(10.), second.bottom() - px(2.));
    start_drag(&mut view, from, to, mods);
    assert!(cx.read(stopped));
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| p.read(cx).score_selection().len()), 2);
    view.simulate_click(from, mods);
    view.run_until_parked();
    let geometry = |cx: &App| {
        let groups = p.read(cx).history().unwrap().document().score_timeline();
        let item = &groups[0].layers[0].objects[0];
        (item.start_beat, item.duration_beats)
    };
    for (resize, expected) in [(false, (2., 1.)), (true, (1., 2.))] {
        start(&mut view);
        let from = if resize {
            point(first.right() - px(2.), first.center().y)
        } else {
            first.center()
        };
        let to = from + point(first.size.width, px(0.));
        start_drag(&mut view, from, to, mods);
        assert!(cx.read(stopped));
        assert_eq!(cx.read(geometry), (1., 1.));
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
        assert_eq!(cx.read(geometry), expected);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(geometry), (1., 1.));
        assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    }
}

#[gpui::test]
fn phase_237_canvas_ignores_preparation_replacement_and_shared_playback(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, &score());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let transport = cx.read(|cx| p.read(cx).transport().unwrap().clone());
    let old = view.update(|_, cx| {
        player.update(cx, |run, cx| {
            run.set_test_audition(transport.clone());
            let token = run.standalone_audition().unwrap();
            run.set_test_elapsed(None);
            cx.notify();
            token
        })
    });
    view.run_until_parked();
    click(&mut view, FIRST);
    assert!(cx.read(|cx| player.read(cx).active()));
    view.update(|window, cx| {
        player.update(cx, |run, cx| {
            run.set_test_audition(transport);
            cx.notify();
        });
        let timeline = shell.read(cx).timeline.clone().unwrap();
        timeline.update(cx, |timeline, cx| {
            timeline.interrupt_audition(&old, window, cx)
        });
    });
    view.run_until_parked();
    click(&mut view, "timeline-layer-resize-0-0");
    assert!(cx.read(|cx| player.read(cx).standalone_audition().is_some()));
    let ruler = bounds(&mut view, "timeline-ruler");
    view.simulate_click(
        point(ruler.left() + px(20.), ruler.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    assert!(cx.read(|cx| player.read(cx).standalone_audition().is_some()));
    view.update(|_, cx| {
        player.update(cx, |run, cx| {
            run.set_test_pass(0.);
            cx.notify();
        });
    });
    view.run_until_parked();
    click(&mut view, FIRST);
    assert!(cx.read(|cx| player.read(cx).active()));
    let (commands, _status) = view.update(|_, cx| {
        let doc = p.read(cx).history().unwrap().document().clone();
        player.update(cx, |run, cx| {
            cx.notify();
            run.install_test_clips_launcher(&doc, true, true, 48_000., 64, vec![])
        })
    });
    view.run_until_parked();
    click(&mut view, BASS);
    assert!(cx.read(|cx| player.read(cx).clips_status().unwrap().audition_active));
    assert!(commands.try_recv().is_err());
}
