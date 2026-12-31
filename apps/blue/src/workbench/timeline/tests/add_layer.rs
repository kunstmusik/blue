use super::*;

#[gpui::test]
fn header_spacer_appends_once_and_restores_the_layer_key(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history.document().keyed_score_timeline(),
            history.undo_label(),
            history.dirty(),
        )
    };
    let before = cx.read(state);
    click(&mut view, FIRST);
    assert!(!cx.read(|cx| project.read(cx).score_selection().is_empty()));
    let gap = view.debug_bounds("timeline-group-gap-0").unwrap();
    double_click_at(&mut view, point(gap.left() + px(32.), gap.center().y));
    assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));
    click(&mut view, "timeline-add-layer-0");
    assert_eq!(cx.read(state), before);
    double_click(&mut view, "timeline-add-layer-0");
    let after = cx.read(state);
    assert_eq!(after.1, Some("Add Layer"));
    assert!(after.2);
    assert_eq!(after.0[0].layers.len(), 2);
    assert_eq!(after.0[0].layers[0], before.0[0].layers[0]);
    assert!(after.0[0].layers[1].objects.is_empty());

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), after);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened.history().unwrap().document().score_timeline()[0]
            .layers
            .len(),
        2
    );
}

#[gpui::test]
fn empty_group_spacer_targets_only_that_group_and_keeps_rows_aligned(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        "\n  </score>",
        r#"<soundObject type="blue.soundObject.PolyObject"><name>Empty</name><startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior></soundObject></score>"#,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let groups = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let before = cx.read(groups);
    assert!(before[1].layers.is_empty());
    double_click(&mut view, "timeline-add-layer-1");
    let after = cx.read(groups);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].layers.len(), 1);
    assert_eq!(after[1].key, before[1].key);
    assert_eq!(
        view.debug_bounds("timeline-layer-1-0").unwrap().top(),
        view.debug_bounds("timeline-lane-1-0").unwrap().top(),
    );
}

#[gpui::test]
fn default_group_processor_opens_without_inserting_a_layer(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let id = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .key
            .to_opaque_id()
    });
    assert!(view.debug_bounds("timeline-group-banner-0").is_none());
    let button = Box::leak(format!("group-note-processors-{id}").into_boxed_str());
    assert!(view.debug_bounds(button).is_none());
    click(&mut view, "score-root-processors");
    click(&mut view, "score-edit-group-processors");
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    click(&mut view, "processors-cancel");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    double_click(&mut view, SECOND);
    assert!(view.debug_bounds(button).is_none());
    assert!(view.debug_bounds("timeline-group-name-0").is_none());
    double_click(&mut view, "timeline-add-layer-0");
    let groups = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    });
    assert_eq!(groups[0].layers.len(), 1);
    let nested = &groups[0].layers[0].objects[1].layers;
    assert_eq!(nested.len(), 2);
    assert_eq!(nested[0].name, "Inner");
    assert!(nested[1].objects.is_empty());
}

#[gpui::test]
fn spacer_does_not_edit_read_only_scores_or_automation_modes(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = crate::test_support::open_score(cx, TARGETS, false);
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-add-layer-0").is_none());
    assert!(cx.read(|cx| shell.read(cx).score_panel().is_none()));

    let (_dir, _, project, mut view) =
        setup(cx, &TARGETS.replace("SoundObject Layer Group", "Protected"));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    for mode in ["score-mode-single-line", "score-mode-multi-line"] {
        click(&mut view, mode);
        double_click(&mut view, "timeline-group-name-0");
        assert!(view.debug_bounds("score-manager-name").is_none());
        assert!(view.debug_bounds("score-manager-close").is_none());
        double_click(&mut view, "timeline-add-layer-0");
        assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    }
}

fn with_sound_groups(names: &[&str]) -> String {
    let mut extra = String::new();
    for name in names {
        extra.push_str(&format!(r#"<soundObject type="blue.soundObject.PolyObject"><name>{name}</name><startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior><soundLayer name="Below"/></soundObject>"#));
    }
    TARGETS.replace("  </score>", &format!("{extra}</score>"))
}

#[gpui::test]
fn scrolled_repeated_group_name_edits_exact_key_or_cancels(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &with_sound_groups(&["Twin"; 24]));
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history.document().keyed_score_timeline(),
            history.undo_label(),
            history.dirty(),
        )
    };
    let original = cx.read(state);
    view.update(|w, cx| {
        w.activate_window();
        timeline.update(cx, |timeline, cx| {
            timeline.scroll.set_offset(point(px(0.), px(-10000.)));
            cx.notify();
        });
    });
    view.run_until_parked();
    let name = "timeline-group-name-24";
    let at = view.debug_bounds(name).unwrap().center();
    assert!(cx.read(|cx| timeline.read(cx).left_scroll.bounds().contains(&at)));
    click(&mut view, name);
    assert!(view.debug_bounds("score-manager-name").is_none());
    double_click(&mut view, name);
    let list = view.debug_bounds("score-manager-groups").unwrap();
    let input = view.debug_bounds("score-manager-name").unwrap();
    assert!(
        input.top() >= list.top() && input.bottom() <= list.bottom(),
        "{input:?} outside {list:?}"
    );
    replace_field(&mut view, "score-manager-name", "Cancelled");
    view.simulate_keystrokes("escape escape");
    view.run_until_parked();
    assert_eq!(cx.read(state), original);

    double_click(&mut view, name);
    replace_field(&mut view, "score-manager-name", "Finale");
    view.simulate_keystrokes("enter escape");
    view.run_until_parked();
    let after = cx.read(state);
    let mut expected = original.0.clone();
    expected[24].name = "Finale".into();
    assert_eq!(after.0, expected);
    assert_eq!(after.1, Some("Rename Layer Group"));
    assert!(after.2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), after);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let groups = saved.history().unwrap().document().keyed_score_timeline();
    assert_eq!(groups[23].name, "Twin");
    assert_eq!(groups[24].name, "Finale");
}

#[gpui::test]
fn compact_group_rows_align_and_leave_the_next_resize_handle_live(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    use gpui::MouseButton::Left;
    let probe = Probe::start();
    let long = "Long title repeated ".repeat(10);
    let (_dir, _, project, mut view) = setup(cx, &with_sound_groups(&["", &long]));
    probe.assert_label(
        "Sound layers",
        TextRole::Callout,
        gpui::rgb(palette::MUTED).into(),
    );
    probe.assert_label(&long, TextRole::Callout, gpui::rgb(palette::MUTED).into());
    let groups = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let before = cx.read(groups);
    let button: &'static str = Box::leak(
        format!("group-note-processors-{}", before[2].key.to_opaque_id()).into_boxed_str(),
    );
    for scale in [1., 1.1] {
        if scale > 1. {
            view.dispatch_action(zoom::ZoomIn);
            view.run_until_parked();
        }
        let gap = view.debug_bounds("timeline-group-gap-1").unwrap();
        let add = view.debug_bounds("timeline-add-layer-1").unwrap();
        assert_eq!(add.top(), gap.top());
        assert!((gap.size.height - px(20. * scale)).abs() <= px(1.));
        let heading = view.debug_bounds("timeline-group-banner-2").unwrap();
        let band = view.debug_bounds("timeline-group-band-2").unwrap();
        assert_eq!(heading.top(), gap.bottom());
        assert_eq!(heading.top(), band.top());
        assert_eq!(heading.bottom(), band.bottom());
        let name = view.debug_bounds("timeline-group-name-2").unwrap();
        let control = view.debug_bounds(button).unwrap();
        assert!(heading.contains(&control.center()));
        assert!(name.right() <= control.left());
        assert_eq!(
            view.debug_bounds("timeline-layer-2-0").unwrap().top(),
            band.bottom()
        );
        assert_eq!(
            view.debug_bounds("timeline-lane-2-0").unwrap().top(),
            band.bottom()
        );
    }
    let from = view
        .debug_bounds("timeline-layer-resize-2-0")
        .unwrap()
        .center();
    let to = from + point(px(0.), px(22.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let after = cx.read(groups);
    assert_eq!(after[..2], before[..2]);
    assert_eq!(after[2].layers[0].height, before[2].layers[0].height + 20);
}

#[gpui::test]
fn pattern_processor_button_stays_in_its_heading(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &pattern_layers::fixture());
    let id = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[1]
            .key
            .to_opaque_id()
    });
    let button: &'static str = Box::leak(format!("group-note-processors-{id}").into_boxed_str());
    let heading = view.debug_bounds("timeline-group-banner-1").unwrap();
    assert!(heading.contains(&view.debug_bounds(button).unwrap().center()));
    click(&mut view, button);
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    click(&mut view, "processors-cancel");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
