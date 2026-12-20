//! Pending fields in different project windows must survive blocked publication.
use super::*;

const NAME: &str = "score-properties-name";
const FIELD: &str = "bsb-inline-field";
const ORIGINAL: &str = "Original";
const PRE_TEXT: &str = "Retained Pre text";
const POST_TEXT: &str = "Retained Post text";

fn study_with_text_fields() -> String {
    add_text_fields(STUDY)
}

fn add_text_fields(xml: &str) -> String {
    let mut source = xml.to_owned();
    for tap in ["pre", "post"] {
        let knob = format!(
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="{tap}-knob""#
        );
        let field = format!(
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="{tap}-description">
              <objectName>description</objectName><x>12</x><y>144</y>
              <value>{ORIGINAL}</value><textFieldWidth>102</textFieldWidth>
            </bsbObject>"#
        );
        assert!(source.contains(&knob));
        source = source.replacen(&knob, &format!("{field}{knob}"), 1);
    }
    source
}

fn field_study(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    field_study_with_xml(cx, &study_with_text_fields())
}

fn field_study_with_xml(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, mut main) = open_score(cx, xml, true);
    main.update(|window, _| window.activate_window());
    key(&mut main, "shift-f5");
    click(&mut main, PRE_GAIN);
    key(&mut main, "shift-escape");
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    });
    (dir, shell, project, main)
}

fn replace_selection(view: &mut VisualTestContext, value: &str) {
    project_key(view, "a");
    view.simulate_input(value);
    view.run_until_parked();
}

fn edit_effect_field(child: &mut VisualTestContext, value: &str) {
    child.update(|window, _| window.activate_window());
    let area = child.debug_bounds("bsb-performance").unwrap();
    // The added text fields start at (12, 144) and span 102 px.
    let at = area.origin + point(px(50.), px(155.));
    child.simulate_click(at, Modifiers::default());
    child.run_until_parked();
    assert!(child.debug_bounds(FIELD).is_some());
    replace_selection(child, value);
}

fn effect_text(snapshot: &EffectSnapshot) -> &str {
    let BsbKind::TextField { value, .. } = &snapshot
        .interface
        .widgets
        .iter()
        .find(|widget| widget.name == "description")
        .unwrap()
        .kind
    else {
        panic!("expected the added effect field");
    };
    value
}

fn score_name(project: &ProjectEditor) -> String {
    let document = project.history().unwrap().document();
    let target = document.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    document.object_properties(&target).unwrap().name
}

fn dismiss_alert(cx: &mut TestAppContext) {
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
}

fn assert_saved_effect_text(path: &std::path::Path) {
    let saved = ProjectEditor::open(path.join("score.blue"), true);
    let document = saved.history().unwrap().document();
    let mixer = document.mixer_snapshot();
    let master = &mixer.channels[2];
    assert_eq!(
        effect_text(&document.effect_snapshot(&master.pre[0].id).unwrap()),
        PRE_TEXT
    );
    assert_eq!(
        effect_text(&document.effect_snapshot(&master.post[0].id).unwrap()),
        ORIGINAL
    );
    assert_eq!(score_name(&saved), "Tone");
}

#[gpui::test]
fn close_and_property_enter_preserve_both_pending_fields(cx: &mut TestAppContext) {
    let (dir, shell, project, mut main) = field_study(cx);
    let initial = mixer(cx, &project);
    let pre = &initial.channels[2].pre[0].id;
    double_click(&mut main, PRE_GAIN);
    let child_handle = handle(cx, &shell, pre);
    let mut child = effect_window(cx, child_handle);

    main.update(|window, _| window.activate_window());
    click(&mut main, PRE_GAIN);
    key(&mut main, "shift-escape");
    main.dispatch_action(crate::ShowScore);
    main.run_until_parked();
    click(&mut main, "timeline-block-0-0-0");
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();

    edit_effect_field(&mut child, PRE_TEXT);
    main.update(|window, _| window.activate_window());
    click(&mut main, NAME);
    replace_selection(&mut main, "Pending score object name");

    let assert_both_drafts = |cx: &TestAppContext| {
        assert_eq!(handle(cx, &shell, pre), child_handle);
        cx.read(|cx| {
            let shell = shell.read(cx);
            assert!(shell.property_draft(cx));
            assert!(shell.effect_dirty(cx));
            assert_eq!(score_name(project.read(cx)), "Tone");
        });
        assert_eq!(effect_text(&snapshot(cx, &project, pre)), ORIGINAL);
        assert_history(cx, &project, false, None);
    };
    assert_both_drafts(cx);

    child.update(|window, _| window.activate_window());
    child.simulate_close();
    cx.run_until_parked();
    dismiss_alert(cx);
    assert_both_drafts(cx);
    assert!(child.debug_bounds(FIELD).is_some());

    main.update(|window, _| window.activate_window());
    click(&mut main, NAME);
    key(&mut main, "enter");
    dismiss_alert(cx);
    assert_both_drafts(cx);

    click(&mut main, NAME);
    key(&mut main, "escape");
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    assert!(child.debug_bounds(FIELD).is_none());
    assert_history(cx, &project, false, Some("Edit Project Effect"));
    assert_saved_effect_text(dir.path());
}

#[gpui::test]
fn two_dirty_effects_block_close_and_save_until_one_field_is_cancelled(cx: &mut TestAppContext) {
    let (dir, shell, project, mut main) = field_study(cx);
    let initial = mixer(cx, &project);
    let pre = &initial.channels[2].pre[0].id;
    let post = &initial.channels[2].post[0].id;
    double_click(&mut main, PRE_GAIN);
    let pre_handle = handle(cx, &shell, pre);
    let mut pre_window = effect_window(cx, pre_handle);
    main.update(|window, _| window.activate_window());
    double_click(&mut main, POST_GAIN);
    let post_handle = handle(cx, &shell, post);
    let mut post_window = effect_window(cx, post_handle);
    edit_effect_field(&mut pre_window, PRE_TEXT);
    edit_effect_field(&mut post_window, POST_TEXT);

    for closing in [true, false] {
        if closing {
            pre_window.update(|window, _| window.activate_window());
            pre_window.simulate_close();
        } else {
            pre_window.dispatch_action(crate::SaveProject);
        }
        cx.run_until_parked();
        dismiss_alert(cx);
        assert_eq!(handle(cx, &shell, pre), pre_handle);
        assert_eq!(handle(cx, &shell, post), post_handle);
        assert!(pre_window.debug_bounds(FIELD).is_some());
        assert!(post_window.debug_bounds(FIELD).is_some());
        assert_eq!(effect_text(&snapshot(cx, &project, pre)), ORIGINAL);
        assert_eq!(effect_text(&snapshot(cx, &project, post)), ORIGINAL);
        assert_history(cx, &project, false, None);
    }

    post_window.update(|window, _| window.activate_window());
    key(&mut post_window, "escape");
    assert!(post_window.debug_bounds(FIELD).is_none());
    pre_window.dispatch_action(crate::SaveProject);
    pre_window.run_until_parked();
    assert!(pre_window.debug_bounds(FIELD).is_none());
    assert_history(cx, &project, false, Some("Edit Project Effect"));
    assert_saved_effect_text(dir.path());
}

#[gpui::test]
fn effect_enter_leaves_an_open_mixer_dialog_and_the_effect_input_recoverable(
    cx: &mut TestAppContext,
) {
    let xml = add_text_fields(&linked_study_xml());
    let (_dir, shell, project, mut main) = setup_with_xml_focus(cx, &xml, "mixer-entry-4-pre-0");
    let pre = mixer(cx, &project).channels[4].pre[0].id.clone();
    double_click(&mut main, "mixer-entry-4-pre-0");
    let mut child = effect_window(cx, handle(cx, &shell, &pre));
    main.update(|window, _| window.activate_window());
    double_click(&mut main, "mixer-group-header-0");
    main.simulate_input("Unpublished");
    main.run_until_parked();
    edit_effect_field(&mut child, PRE_TEXT);
    key(&mut child, "enter");
    dismiss_alert(cx);
    assert!(main.debug_bounds("mixer-group-rename-dialog").is_some());
    assert!(child.debug_bounds(FIELD).is_some());
    assert_history(cx, &project, false, None);
    assert_eq!(effect_text(&snapshot(cx, &project, &pre)), ORIGINAL);
    main.update(|window, _| window.activate_window());
    key(&mut main, "escape");
    child.update(|window, _| window.activate_window());
    key(&mut child, "enter");
    assert_eq!(effect_text(&snapshot(cx, &project, &pre)), PRE_TEXT);
    assert_eq!(mixer(cx, &project).channels[0].group, "Old Mixer");
}

#[gpui::test]
fn pending_effect_blocks_level_validation_and_tab_replacement(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = field_study(cx);
    let original = mixer(cx, &project);
    let pre = &original.channels[2].pre[0].id;
    double_click(&mut main, PRE_GAIN);
    let mut child = effect_window(cx, handle(cx, &shell, pre));
    edit_effect_field(&mut child, PRE_TEXT);
    main.update(|window, _| window.activate_window());
    double_click(&mut main, "mixer-level-value-1");
    main.simulate_input("1.2junk");
    main.run_until_parked();
    for action in 0..3 {
        match action {
            0 => key(&mut main, "enter"),
            1 => child.dispatch_action(crate::SaveProject),
            _ => main.dispatch_action(crate::ShowOutput),
        }
        main.run_until_parked();
        dismiss_alert(cx);
        assert!(main.debug_bounds("mixer-level-input-1").is_some());
        assert!(child.debug_bounds(FIELD).is_some());
        assert_eq!(mixer(cx, &project), original);
        assert_history(cx, &project, false, None);
    }
    key(&mut main, "escape");
    child.update(|window, _| window.activate_window());
    key(&mut child, "enter");
    assert_eq!(effect_text(&snapshot(cx, &project, pre)), PRE_TEXT);
}
#[gpui::test]
fn cut_preserves_two_dirty_effects_and_the_existing_project_clipboard(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = field_study(cx);
    let initial = mixer(cx, &project);
    let pre = &initial.channels[2].pre[0].id;
    let post = &initial.channels[2].post[0].id;
    click(&mut main, POST_GAIN);
    project_key(&mut main, "c");
    let clipboard = |cx: &TestAppContext| {
        cx.read(|cx| serde_json::to_value(project.read(cx).effect_clipboard()).unwrap())
    };
    let saved = clipboard(cx);
    assert!(saved["effectXml"].as_str().unwrap().contains("Master Post"));
    double_click(&mut main, PRE_GAIN);
    let mut first = effect_window(cx, handle(cx, &shell, pre));
    main.update(|window, _| window.activate_window());
    double_click(&mut main, POST_GAIN);
    let mut second = effect_window(cx, handle(cx, &shell, post));
    edit_effect_field(&mut first, PRE_TEXT);
    edit_effect_field(&mut second, POST_TEXT);
    main.update(|window, _| window.activate_window());
    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-cut");
    dismiss_alert(cx);
    assert!(first.debug_bounds(FIELD).is_some());
    assert!(second.debug_bounds(FIELD).is_some());
    assert_eq!(clipboard(cx), saved);
    assert_eq!(mixer(cx, &project), initial);
    assert_history(cx, &project, false, None);
    second.update(|window, _| window.activate_window());
    key(&mut second, "escape");
    first.dispatch_action(crate::SaveProject);
    first.run_until_parked();
    assert_eq!(effect_text(&snapshot(cx, &project, pre)), PRE_TEXT);
    assert_eq!(effect_text(&snapshot(cx, &project, post)), ORIGINAL);
}

#[gpui::test]
fn timeline_rename_and_detached_effect_field_cannot_start_over_each_other(cx: &mut TestAppContext) {
    const LAYER: &str = "timeline-layer-name-0-0";
    let xml = study_with_text_fields().replacen(
        "<score>",
        r#"<markersList><marker name="Opening" time="1"/></markersList><score>"#,
        1,
    );
    let (_dir, shell, project, mut main) = field_study_with_xml(cx, &xml);
    let initial = mixer(cx, &project);
    let target = &initial.channels[2].pre[0].id;
    double_click(&mut main, PRE_GAIN);
    let mut child = effect_window(cx, handle(cx, &shell, target));

    main.update(|window, _| window.activate_window());
    click(&mut main, PRE_GAIN);
    key(&mut main, "shift-escape");
    main.dispatch_action(crate::ShowScore);
    main.run_until_parked();

    edit_effect_field(&mut child, PRE_TEXT);
    main.update(|window, _| window.activate_window());
    for editor in [LAYER, "timeline-marker-0"] {
        double_click(&mut main, editor);
        assert!(!cx.read(|cx| shell.read(cx).timeline_renaming(cx)));
    }
    assert!(child.debug_bounds(FIELD).is_some());
    child.update(|window, _| window.activate_window());
    key(&mut child, "escape");

    main.update(|window, _| window.activate_window());
    double_click(&mut main, LAYER);
    assert!(cx.read(|cx| shell.read(cx).timeline_renaming(cx)));
    replace_selection(&mut main, "Renamed layer");
    // Deliver the child press while the main field still owns focus.
    assert!(cx.read(|cx| shell.read(cx).timeline_renaming(cx)));
    let area = child.debug_bounds("bsb-performance").unwrap();
    child.simulate_click(area.origin + point(px(50.), px(155.)), Modifiers::default());
    child.run_until_parked();
    assert!(child.debug_bounds(FIELD).is_none());
    assert!(cx.read(|cx| shell.read(cx).timeline_renaming(cx)));

    main.update(|window, _| window.activate_window());
    key(&mut main, "enter");
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(
            history.document().keyed_score_timeline()[0].layers[0].name,
            "Renamed layer"
        );
        assert_eq!(history.undo_label(), Some("Rename Layer"));
    });
    assert_eq!(effect_text(&snapshot(cx, &project, target)), ORIGINAL);
    edit_effect_field(&mut child, PRE_TEXT);
    key(&mut child, "enter");
    assert_eq!(effect_text(&snapshot(cx, &project, target)), PRE_TEXT);
}
