//! Exercise staged effect definitions through the Mixer and shared BSB surface.
use super::*;
use blue_data::project::{BsbKind, EffectSnapshot};
use gpui_kit::{ClipboardItem, component::input::Paste, point, px};

const FIELDS: &str = "effect-definition-fields";
const NAME: &str = "effect-definition-name";
const INPUTS: &str = "effect-definition-inputs";
const OK: &str = "effect-definition-ok";
const CANCEL: &str = "effect-definition-cancel";
const ERROR: &str = "effect-definition-error";
const EDIT: &str = "Edit Project Effect";

fn open_definition(view: &mut VisualTestContext, selector: &'static str) {
    menu(view, selector);
    click(view, "mixer-edit-effect");
    assert!(view.debug_bounds(FIELDS).is_some());
    assert!(view.debug_bounds("bsb-performance").is_some());
}

fn effect(cx: &TestAppContext, project: &Entity<ProjectEditor>, target: &str) -> EffectSnapshot {
    cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .effect_snapshot(target)
            .unwrap()
    })
}

fn replace(view: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(view, selector);
    project_key(view, "a");
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(value.into())));
    view.dispatch_action(Paste);
    view.run_until_parked();
}

fn set_gain_midpoint(view: &mut VisualTestContext) {
    let bounds = view.debug_bounds("bsb-performance").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    // The study's 60 px Gain dial starts at (12, 36) with a caption.
    // Clicking straight above the center chooses the midpoint.
    let at = bounds.origin + point(px(42. * zoom), px(68. * zoom));
    assert!(bounds.contains(&at), "{at:?} outside {bounds:?}");
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn definition_ok_commits_text_and_gain_together_and_saves_only_the_target(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let mixer_before = mixer(cx, &project);
    let master = &mixer_before.channels[2];
    let pre = &master.pre[0].id;
    let post = &master.post[0].id;
    let original = effect(cx, &project, pre);
    let other = effect(cx, &project, post);
    assert_eq!(original.name, "Gain");
    assert_eq!(original.name, other.name);
    assert_ne!(pre, post);
    assert!(!original.udo_code.is_empty());

    let original_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.prepare())
    });

    open_definition(&mut view, PRE_GAIN);
    set_gain_midpoint(&mut view);
    let name = "Stage Gain";
    let code = "; Edited stage gain\naout1 = ain1 * <gain>\naout2 = ain2 * <gain>";
    let comments = "First pass\nRetain both outputs. ";
    replace(&mut view, NAME, name);
    click(&mut view, "effect-definition-tab-code");
    assert!(view.debug_bounds("effect-definition-xin").is_some());
    assert!(view.debug_bounds("effect-definition-xout").is_some());
    replace(&mut view, "effect-definition-code", code);
    click(&mut view, "effect-definition-tab-udo");
    assert!(view.debug_bounds("effect-definition-udo").is_some());
    click(&mut view, "effect-definition-tab-comments");
    replace(&mut view, "effect-definition-comments", comments);
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(effect(cx, &project, post), other);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert!(run.load(Ordering::Acquire));
    let changed = effect(cx, &project, pre);
    assert_eq!(changed.name, name);
    assert_eq!(changed.code, code);
    assert_eq!(changed.comments, comments);
    assert_eq!(changed.udo_code, original.udo_code);
    let BsbKind::Knob { value, binding, .. } = &changed.interface.widgets[1].kind else {
        panic!("expected the pre-insert Gain knob");
    };
    assert!((*value - 0.5).abs() < 1e-6, "expected 0.5, got {value}");
    assert_eq!(binding.parameter_id.as_deref(), Some("master-pre-gain"));
    assert_eq!(binding.fixed_value, Some(*value));
    assert_eq!(effect(cx, &project, post), other);
    let mut mixer_expected = mixer_before.clone();
    mixer_expected.channels[2].pre[0].name = name.into();
    assert_eq!(mixer(cx, &project), mixer_expected);
    assert_history(cx, &project, true, Some(EDIT));
    let changed_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    assert_ne!(changed_csd, original_csd);

    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some(EDIT));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let document = saved.history().unwrap().document();
    let reloaded = document.mixer_snapshot();
    let master = &reloaded.channels[2];
    assert_eq!(
        document.effect_snapshot(&master.pre[0].id).unwrap(),
        changed
    );
    assert_eq!(document.effect_snapshot(&master.post[0].id).unwrap(), other);
    assert_eq!(saved.csd(), Some(changed_csd.clone()));

    project_key(&mut view, "alt-z");
    assert_history(cx, &project, true, None);
    assert_eq!(mixer(cx, &project), mixer_before);
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(effect(cx, &project, post), other);
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(original_csd));
    project_key(&mut view, "alt-shift-z");
    assert_history(cx, &project, false, Some(EDIT));
    assert_eq!(mixer(cx, &project), mixer_expected);
    assert_eq!(effect(cx, &project, pre), changed);
    assert_eq!(effect(cx, &project, post), other);
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(changed_csd));
}

#[gpui::test]
fn definition_cancel_and_invalid_ports_leave_the_project_untouched(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let original = effect(cx, &project, pre);
    let other = effect(cx, &project, post);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Discard me");
    set_gain_midpoint(&mut view);
    click(&mut view, CANCEL);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Retained pending name");
    replace(&mut view, INPUTS, "2.5");
    click(&mut view, OK);
    assert!(view.debug_bounds(ERROR).is_some());
    assert!(view.debug_bounds(FIELDS).is_some());
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(effect(cx, &project, post), other);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    replace(&mut view, INPUTS, "3");
    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    let mut expected = original.clone();
    expected.name = "Retained pending name".into();
    expected.inputs = 3;
    assert_eq!(effect(cx, &project, pre), expected);
    assert_eq!(effect(cx, &project, post), other);
    assert_history(cx, &project, true, Some(EDIT));
    project_key(&mut view, "alt-z");
    assert_history(cx, &project, false, None);
    assert_eq!(effect(cx, &project, pre), original);
}

#[gpui::test]
fn definition_keyboard_cancel_discards_the_draft_and_noop_ok_leaves_history_clean(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Do not publish");
    // Tab backwards from the first header input, past OK, to Cancel.
    key(&mut view, "shift-tab shift-tab enter");
    assert_eq!(mixer(cx, &project), before);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_history(cx, &project, false, None);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Discard with Escape");
    key(&mut view, "escape");
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_eq!(mixer(cx, &project), before);
    open_definition(&mut view, PRE_GAIN);
    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn definition_designer_stages_widget_position_until_ok(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let original = effect(cx, &project, pre);
    let other = effect(cx, &project, post);

    open_definition(&mut view, PRE_GAIN);
    click(&mut view, "bsb-edit-mode");
    let canvas = view.debug_bounds("bsb-design-canvas").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    // Move the label from inside its bounds by two grid cells.
    let from = canvas.origin + point(px(30. * zoom), px(17. * zoom));
    let to = from + point(px(20. * zoom), px(20. * zoom));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(to, Some(MouseButton::Left), mods);
    view.run_until_parked();
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);

    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    let mut expected = original.clone();
    let label = &mut expected.interface.widgets[0];
    assert_eq!(label.id, "pre-label");
    label.x += 20;
    label.y += 20;
    assert_eq!(effect(cx, &project, pre), expected);
    assert_eq!(effect(cx, &project, post), other);
    assert_history(cx, &project, true, Some(EDIT));

    project_key(&mut view, "alt-z");
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(effect(cx, &project, pre), expected);
}

#[gpui::test]
fn definition_can_restore_an_original_legacy_port_after_editing_gain(cx: &mut TestAppContext) {
    let xml = STUDY.replacen("<numIns>2</numIns>", "<numIns>1000</numIns>", 1);
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let original = effect(cx, &project, pre);
    let other = effect(cx, &project, post);
    assert_eq!(original.inputs, 1000);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, INPUTS, "2");
    set_gain_midpoint(&mut view);
    replace(&mut view, INPUTS, "1000");
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);

    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    let changed = effect(cx, &project, pre);
    let BsbKind::Knob { value, binding, .. } = &changed.interface.widgets[1].kind else {
        panic!("expected the pre-insert Gain knob");
    };
    assert!((*value - 0.5).abs() < 1e-6, "expected 0.5, got {value}");
    assert_eq!(binding.parameter_id.as_deref(), Some("master-pre-gain"));
    assert_eq!(binding.fixed_value, Some(*value));
    assert_eq!(changed.inputs, 1000);
    assert_eq!(effect(cx, &project, post), other);
    assert_history(cx, &project, true, Some(EDIT));

    project_key(&mut view, "alt-z");
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(effect(cx, &project, pre), changed);
    assert_history(cx, &project, true, Some(EDIT));
}

#[gpui::test]
fn definition_enter_on_control_reaches_only_that_control(cx: &mut TestAppContext) {
    let xml = STUDY.replacen(
        r#"BSBLabel" uniqueId="pre-label" version="2">
                <x>12</x><y>10</y><label>Master Pre</label>"#,
        r#"BSBCheckBox" uniqueId="pre-label">
                <objectName>toggle</objectName>
                <x>12</x><y>10</y><label>On</label><selected>false</selected>"#,
        1,
    );
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let original = effect(cx, &project, pre);
    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Only on OK");

    let origin = view.debug_bounds("bsb-performance").unwrap().origin;
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    view.simulate_click(
        origin + point(px(18. * zoom), px(17. * zoom)),
        Modifiers::default(),
    );
    view.run_until_parked();
    key(&mut view, "enter");
    assert!(view.debug_bounds(FIELDS).is_some());
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);

    click(&mut view, NAME);
    key(&mut view, "shift-tab enter");
    assert!(view.debug_bounds(FIELDS).is_none());
    let mut expected = original;
    expected.name = "Only on OK".into();
    assert!(matches!(
        expected.interface.widgets[0].kind,
        BsbKind::CheckBox {
            selected: false,
            ..
        }
    ));
    assert_eq!(effect(cx, &project, pre), expected);
    assert_history(cx, &project, true, Some(EDIT));
}

#[gpui::test]
fn definition_designer_inline_error_clears_on_escape_and_correction(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let mut expected = effect(cx, &project, pre);
    open_definition(&mut view, PRE_GAIN);
    click(&mut view, "bsb-edit-mode");
    let canvas = view.debug_bounds("bsb-design-canvas").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    view.simulate_click(
        canvas.origin + point(px(30. * zoom), px(17. * zoom)),
        Modifiers::default(),
    );
    view.run_until_parked();
    for fix in [false, true] {
        click(&mut view, "bsb-property-x");
        view.simulate_input("invalid");
        key(&mut view, "enter");
        assert!(view.debug_bounds(ERROR).is_some());
        if fix {
            project_key(&mut view, "a");
            view.simulate_input("23");
            key(&mut view, "enter");
        } else {
            key(&mut view, "escape");
        }
        assert!(view.debug_bounds(FIELDS).is_some());
        assert!(view.debug_bounds(ERROR).is_none());
        assert_history(cx, &project, false, None);
    }
    click(&mut view, OK);
    expected.interface.widgets[0].x = 23;
    assert_eq!(effect(cx, &project, pre), expected);
    assert_history(cx, &project, true, Some(EDIT));
}

fn definition_project_revision(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> u32 {
    cx.read(|cx| project.read(cx).history().unwrap().document().revision())
}

#[gpui::test]
fn definition_rejects_ok_after_an_external_project_revision(cx: &mut TestAppContext) {
    use blue_data::project::{MixerEdit, ProjectOperation};

    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let original = effect(cx, &project, pre);
    let revision = definition_project_revision(cx, &project);
    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Conflicting draft");
    set_gain_midpoint(&mut view);

    view.update(|window, cx| {
        let document = project.read(cx).history().unwrap().document();
        let patch = document.mixer_patch(MixerEdit::SetEnabled { enabled: false });
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(ProjectOperation::Mixer(patch).into(), window, cx));
        });
    });
    view.run_until_parked();
    let current = definition_project_revision(cx, &project);
    assert!(current > revision);
    assert!(!mixer(cx, &project).enabled);
    assert_history(cx, &project, true, Some("Disable Mixer"));

    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_some());
    assert!(view.debug_bounds(ERROR).is_some());
    assert_eq!(definition_project_revision(cx, &project), current);
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, true, Some("Disable Mixer"));

    click(&mut view, CANCEL);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_eq!(definition_project_revision(cx, &project), current);
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, true, Some("Disable Mixer"));
}

#[gpui::test]
fn definition_rejects_ok_after_save_as_retargets_the_same_revision(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let source = dir.path().join("score.blue");
    let copy = dir.path().join("retargeted.blue");
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let original = effect(cx, &project, pre);
    let revision = definition_project_revision(cx, &project);
    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Draft before Save As");

    // Use the normal Save As handler while the dialog owns focus.
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.save_as(window, cx));
    });
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).path(), Some(copy.as_path()));
        assert!(!project.read(cx).prompt_active());
    });
    assert_eq!(definition_project_revision(cx, &project), revision);
    assert_eq!(std::fs::read_to_string(source).unwrap(), STUDY);
    let saved = ProjectEditor::open(copy, true);
    let document = saved.history().unwrap().document();
    let mixer_copy = document.mixer_snapshot();
    assert_eq!(
        document
            .effect_snapshot(&mixer_copy.channels[2].pre[0].id)
            .unwrap(),
        original
    );
    assert_history(cx, &project, false, None);

    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_some());
    assert!(view.debug_bounds(ERROR).is_some());
    assert_eq!(definition_project_revision(cx, &project), revision);
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);
    click(&mut view, CANCEL);
    assert!(view.debug_bounds(FIELDS).is_none());
}
