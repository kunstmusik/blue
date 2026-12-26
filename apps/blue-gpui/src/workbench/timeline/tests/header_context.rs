mod step_length;
use super::*;
use gpui_kit::MouseButton;

const TOP: &str = "timeline-layer-name-0-0";
const SECOND_ROW: &str = "timeline-layer-name-0-1";

pub(super) fn menu(view: &mut VisualTestContext, id: &'static str) {
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let at = view.debug_bounds(id).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
}

#[gpui::test]
fn block_push_and_outside_add_preserve_membership(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        "<soundLayer name=\"Layer 1\">",
        r#"<soundLayer name="Twin"/><soundLayer name="Twin"/><soundLayer name="Twin">"#,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups[0].layers.clone();
    let before = cx.read(state);
    click(&mut view, TOP);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    let keys = cx.read(|cx| timeline.read(cx).layer_selection.keys.clone());
    assert_eq!(keys.len(), 2);
    menu(&mut view, SECOND_ROW);
    click(&mut view, "score-header-Push Down");
    let mut moved = before.clone();
    moved.rotate_right(1);
    assert_eq!(cx.read(state), moved);
    menu(&mut view, TOP);
    click(&mut view, "score-header-Add Layer Above");
    assert_eq!(&cx.read(state)[1..], moved);
    assert_eq!(
        cx.read(|cx| timeline.read(cx).layer_selection.keys.clone()),
        keys
    );
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(state), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn removal_abandons_stale_selection_then_keeps_empty_group(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups.clone();
    let before = cx.read(state);
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    assert!(view.debug_bounds("score-manager-removal-confirm").is_some());
    timeline.update(cx, |s, cx| {
        s.select_layer(&before[0].layers[0].key, false);
        cx.notify()
    });
    view.run_until_parked();
    assert!(view.debug_bounds("score-manager-removal-confirm").is_none());
    assert_eq!(cx.read(state), before);
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("score-manager").is_none());
    assert_eq!(cx.read(state), before);
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    click(&mut view, "score-manager-removal-confirm");
    assert!(cx.read(state)[0].layers.is_empty());
    assert!(view.debug_bounds("score-manager").is_none());
    menu(&mut view, "timeline-add-layer-0");
    click(&mut view, "score-header-Add Layer");
    assert_eq!(cx.read(state)[0].layers.len(), 1);
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(state), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn nested_remove_and_append_cannot_replace_owner(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups[0].layers[0].objects[1].clone();
    let before = cx.read(state);
    open_group(&mut view, SECOND);
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    assert!(view.debug_bounds("score-manager-delete-empty").is_none());
    click(&mut view, "score-manager-removal-confirm");
    assert_eq!(cx.read(state).key, before.key);
    assert!(cx.read(state).layers.is_empty());
    menu(&mut view, "timeline-add-layer-0");
    assert!(view.debug_bounds("score-header-remove").is_none());
    click(&mut view, "score-header-Add Layer");
    assert_eq!(cx.read(state).layers.len(), 1);
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(state), before);
}

#[gpui::test]
fn pattern_source_menu_follows_its_identity_after_reorder(cx: &mut TestAppContext) {
    let xml = TARGETS.replace("  </score>",r#"
      <patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength>
        <patternLayers>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.GenericScore"><name>First</name><score>i1 0 1 550 0.2</score></soundObject>
          <patternData>11</patternData></patternLayer>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.GenericScore"><name>Second</name><score>i1 0 1 660 0.2</score></soundObject>
          <patternData>11</patternData></patternLayer>
        </patternLayers>
      </patternsLayerGroup>
    </score>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let name = |cx: &App| project.read(cx).selected_phrase().unwrap().1.name.clone();
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Edit Sound Object");
    assert_eq!(cx.read(name), "Second");
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Push Up");
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Properties");
    assert_eq!(cx.read(name), "First");
    menu(&mut view, "timeline-layer-name-1-0");
    let row = cx.read(|cx| {
        shell.read(cx).timeline.as_ref().unwrap().read(cx).groups[1].layers[0]
            .key
            .clone()
    });
    view.update(|w, cx| {
        let document = project.read(cx).history().unwrap().document();
        let patch = document.structure_patch(blue_data::project::StructureEdit::RemoveLayer {
            layer: row.to_opaque_id(),
        });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(
                blue_data::project::ProjectOperation::Structure(patch).into(),
                w,
                cx
            ))
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("score-header-Properties").is_none());
    assert_eq!(cx.read(name), "First");
}

#[gpui::test]
fn clicked_color_includes_frozen_wrapper_but_skips_descendants_and_other_selected_layers(
    cx: &mut TestAppContext,
) {
    let xml = TARGETS.replace("<name>Nested</name>", "<name>Nested</name><backgroundColor>-5</backgroundColor>")
        .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Adjacent"><soundObject type="GenericScore"/></soundLayer><soundLayer name="Layer 1"><backgroundColor>-42</backgroundColor>
            <soundObject type="FrozenSoundObject"><backgroundColor>-8</backgroundColor>
              <numChannels>2</numChannels><frozenWaveFileName>freeze.wav</frozenWaveFileName>
              <soundObject type="GenericScore"><backgroundColor>-9</backgroundColor></soundObject>
            </soundObject>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups[0].layers.clone();
    let before = cx.read(state);
    assert_eq!(before[1].objects[0].color, -8);
    click(&mut view, TOP);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    menu(&mut view, SECOND_ROW);
    click(&mut view, "score-header-Apply Layer Color to All Clips");
    let mut expected = before.clone();
    for object in &mut expected[1].objects {
        object.color = -42;
    }
    assert_eq!(cx.read(state), expected);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), expected);
}

#[gpui::test]
fn protected_descendant_prevents_removal_and_pending_text_stays_recoverable(
    cx: &mut TestAppContext,
) {
    let xml = TARGETS.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Inner"><parameterId>protected</parameterId>"#,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    menu(&mut view, TOP);
    assert!(view.debug_bounds("score-header-Add Layer Above").is_some());
    assert!(view.debug_bounds("score-header-remove").is_none());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    edit(&mut view, &project, "i1 0 2 660 0.2");
    menu(&mut view, TOP);
    assert!(view.debug_bounds("score-header-Add Layer Above").is_none());
    cx.read(|cx| {
        assert!(project.read(cx).pending(cx));
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn cross_group_removal_restores_original_keys_in_one_undo(cx: &mut TestAppContext) {
    let xml = TARGETS.replace("  </score>",r#"<soundObject type="blue.soundObject.PolyObject"><name>Other</name><startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior><soundLayer name="Layer 1"/></soundObject></score>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups.clone();
    let before = cx.read(state);
    click(&mut view, TOP);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    click(&mut view, "score-manager-delete-empty");
    click(&mut view, "score-manager-removal-confirm");
    assert!(cx.read(state).is_empty());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pattern_non_phrase_never_retargets_the_adjacent_editor(cx: &mut TestAppContext) {
    let xml = TARGETS.replace("  </score>",r#"
      <patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength>
        <patternLayers>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.Comment"><name>Unsupported</name><commentText>Text</commentText></soundObject>
          <patternData>11</patternData></patternLayer>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.PolyObject"><name>Nested</name><soundLayer name="Inside"/></soundObject>
          <patternData>11</patternData></patternLayer>
        </patternLayers>
      </patternsLayerGroup>
    </score>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let key = cx.read(|cx| timeline.read(cx).groups[1].layers[1].objects[0].key.clone());
    menu(&mut view, "timeline-layer-name-1-0");
    click(&mut view, "score-header-Properties");
    assert!(cx.pending_prompt().unwrap().1.contains("Comment"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Edit Sound Object");
    cx.read(|cx| {
        assert_eq!(timeline.read(cx).path, vec![key]);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    menu(&mut view, TOP);
    assert!(view.debug_bounds("score-header-remove").is_none());
    assert!(
        view.debug_bounds("score-header-Set Custom Height…")
            .is_some()
    );
    view.simulate_keystrokes("down down enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| timeline.read(cx).sections()[0].layers[0].height),
        44
    );
}

#[gpui::test]
fn empty_spacer_renames_moves_and_confirms_the_intended_group(cx: &mut TestAppContext) {
    let xml = TARGETS.replace("  </score>",r#"<soundObject type="blue.soundObject.PolyObject"><name>Other</name><startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior></soundObject></score>"#);
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups.clone();
    let before = cx.read(state);
    menu(&mut view, "timeline-add-layer-1");
    click(&mut view, "score-header-Rename Layer Group");
    replace_field(&mut view, "score-manager-name", "Renamed");
    view.simulate_keystrokes("enter escape");
    view.run_until_parked();
    assert_eq!(cx.read(state)[1].name, "Renamed");
    menu(&mut view, "timeline-add-layer-1");
    click(&mut view, "score-header-Move Group Up");
    assert_eq!(cx.read(state)[0].key, before[1].key);
    menu(&mut view, "timeline-add-layer-0");
    click(&mut view, "score-header-remove");
    click(&mut view, "score-manager-removal-confirm");
    assert_eq!(cx.read(state).as_slice(), &before[..1]);
    for _ in 0..3 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(state), before);
}

#[gpui::test]
fn escape_returns_to_header_navigation(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        "<soundLayer name=\"Layer 1\">",
        r#"<soundLayer name="Above"/><soundLayer name="Below">"#,
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, TOP);
    menu(&mut view, TOP);
    click(&mut view, "score-header-remove");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|w, cx| {
        let s = timeline.read(cx);
        assert!(s.layer_focus.is_focused(w), "header lost focus");
        assert!(s.structure_popup.is_none(), "popup retained");
    });
    view.simulate_keystrokes("down");
    view.run_until_parked();
    cx.read(|cx| {
        let s = timeline.read(cx);
        assert!(s.layer_selection.focused(&s.groups[0].layers[1].key));
    });
}

#[gpui::test]
fn automation_modes_retain_height_commands_without_structure(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    for (mode, keys, height) in [
        ("score-mode-single-line", "down down enter", 44),
        ("score-mode-multi-line", "down down down enter", 66),
    ] {
        click(&mut view, mode);
        menu(&mut view, TOP);
        assert!(view.debug_bounds("score-header-remove").is_none());
        assert!(
            view.debug_bounds("score-header-Set Custom Height…")
                .is_some()
        );
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| timeline.read(cx).groups[0].layers[0].height),
            height
        );
    }
}

#[gpui::test]
fn spacer_does_not_discard_blank_name_or_composition(cx: &mut TestAppContext) {
    use gpui_kit::EntityInputHandler as _;
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    double_click(&mut view, TOP);
    let field = cx.read(|cx| {
        let s = shell.read(cx).timeline.as_ref().unwrap().read(cx);
        s.draft_input(
            &s.groups[0].layers[0],
            super::super::layer_controls::DraftKind::Name,
        )
        .unwrap()
        .clone()
    });
    view.simulate_input(" ");
    menu(&mut view, "timeline-add-layer-0");
    assert!(view.debug_bounds("score-header-Add Layer").is_none());
    view.update(|w, cx| {
        assert!(field.focus_handle(cx).is_focused(w));
        field.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "試", None, w, cx)
        });
    });
    menu(&mut view, "timeline-add-layer-0");
    view.update(|w, cx| {
        assert!(field.focus_handle(cx).is_focused(w));
        assert!(field.read(cx).is_composing());
        assert!(!project.read(cx).history().unwrap().dirty());
        field.update(cx, |input, cx| input.unmark_text(w, cx));
    });
}

fn mixed_heights() -> String {
    TARGETS.replace("<soundLayer name=\"Layer 1\">",r#"<soundLayer name="Twin" heightIndex="1"/><soundLayer name="Twin" customHeight="53"/><soundLayer name="Twin" heightIndex="2">"#)
}

#[gpui::test]
fn height_selection_on_an_outside_row_keeps_both_targets_and_one_inverse(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &mixed_heights());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let heights = |cx: &App| {
        timeline.read(cx).groups[0]
            .layers
            .iter()
            .map(|row| row.height)
            .collect::<Vec<_>>()
    };
    assert_eq!(cx.read(heights), vec![44, 53, 66]);
    click(&mut view, TOP);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    let keys = cx.read(|cx| timeline.read(cx).layer_selection.keys.clone());
    assert_eq!(keys.len(), 2);
    menu(&mut view, "timeline-layer-name-0-2");
    view.simulate_keystrokes("up up right down right down down down enter");
    view.run_until_parked();
    assert_eq!(cx.read(heights), vec![88, 88, 66]);
    assert_eq!(
        cx.read(|cx| timeline.read(cx).layer_selection.keys.clone()),
        keys
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(heights), vec![44, 53, 66]);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    menu(&mut view, "timeline-layer-name-0-2");
    view.simulate_keystrokes("up up right down right up up enter");
    view.run_until_parked();
    view.simulate_input("55.5");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).layer_renaming()));
    assert_eq!(cx.read(heights), vec![44, 53, 66]);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("66");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(heights), vec![66, 66, 66]);
}

#[gpui::test]
fn change_default_only_updates_new_rows_until_applied(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &mixed_heights());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let heights = |cx: &App| {
        timeline.read(cx).groups[0]
            .layers
            .iter()
            .map(|row| row.height)
            .collect::<Vec<_>>()
    };
    menu(&mut view, TOP);
    view.simulate_keystrokes("up up right up right up up right down down down enter");
    view.run_until_parked();
    assert_eq!(cx.read(heights), vec![44, 53, 66]);
    assert_eq!(
        cx.read(|cx| timeline.read(cx).groups[0].layers[0].default_height),
        Some(88)
    );
    menu(&mut view, TOP);
    click(&mut view, "score-header-Add Layer Above");
    assert_eq!(cx.read(heights), vec![88, 44, 53, 66]);
    menu(&mut view, TOP);
    view.simulate_keystrokes("up up right up right up enter");
    view.run_until_parked();
    assert_eq!(cx.read(heights), vec![88; 4]);
    for _ in 0..3 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(heights), vec![44, 53, 66]);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn height_batch_input_survives_grip_save_and_ime(cx: &mut TestAppContext) {
    use gpui_kit::EntityInputHandler as _;
    let (_dir, shell, project, mut view) = setup(cx, &mixed_heights());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, TOP);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    menu(&mut view, TOP);
    view.simulate_keystrokes("up up right down right up up enter");
    view.run_until_parked();
    let field = cx.read(|cx| {
        let s = timeline.read(cx);
        s.draft_input(
            &s.groups[0].layers[0],
            super::super::layer_controls::DraftKind::Height,
        )
        .unwrap()
        .clone()
    });
    view.update(|w, cx| {
        field.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "55", None, w, cx)
        })
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    click(&mut view, "timeline-layer-resize-0-1");
    click(&mut view, SECOND_ROW);
    view.update(|w, cx| {
        assert!(field.read(cx).is_composing());
        assert!(field.focus_handle(cx).is_focused(w));
        field.update(cx, |input, cx| input.unmark_text(w, cx));
    });
    for value in ["+55", "55"] {
        view.update(|w, cx| field.update(cx, |input, cx| input.set_value(value, w, cx)));
        click(&mut view, "timeline-layer-resize-0-1");
        if value == "+55" {
            view.simulate_keystrokes("enter");
            view.run_until_parked();
        }
        cx.read(|cx| {
            assert!(timeline.read(cx).layer_renaming());
            assert_eq!(field.read(cx).value().as_ref(), value);
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    }
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| timeline.read(cx).groups[0]
            .layers
            .iter()
            .map(|r| r.height)
            .collect::<Vec<_>>()),
        vec![55, 55, 66]
    );
}
