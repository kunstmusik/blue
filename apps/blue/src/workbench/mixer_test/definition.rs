//! Exercise staged effect definitions through the Mixer and shared BSB surface.
mod opcodes;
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

fn check_short_dialog(view: &mut VisualTestContext, title: &str) {
    use crate::style::{palette, probe::Probe};

    let initial = view.update(|window, _| window.viewport_size());
    let short = gpui::size(px(900.), px(420.));
    let metrics = Probe::start();
    view.simulate_resize(short);
    view.run_until_parked();
    Probe::assert_named_dialog(view, title);
    metrics.assert_dialog_button(view, CANCEL, "Cancel", palette::DIALOG_LABEL);
    metrics.assert_dialog_button(view, OK, "OK", palette::DIALOG_LABEL);
    let dialog = view.debug_bounds("dialog-0").unwrap();
    let fields = view.debug_bounds(FIELDS).unwrap();
    assert!((fields.top() - dialog.top() - px(12. + 20. + 8.)).abs() <= px(2.));
    for control in [CANCEL, OK] {
        let button = view.debug_bounds(control).unwrap();
        assert!(!button.is_empty());
        assert!(button.top() >= fields.top() && button.bottom() <= fields.bottom());
        assert!(button.bottom() < dialog.bottom() && button.bottom() <= short.height);
        assert!(button.left() >= dialog.left() && button.right() <= dialog.right());
    }
    view.simulate_resize(initial);
    view.run_until_parked();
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
            .update(cx, |player, _| player.watch_edits())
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

    project_key(&mut view, "z");
    assert_history(cx, &project, true, None);
    assert_eq!(mixer(cx, &project), mixer_before);
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(effect(cx, &project, post), other);
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(original_csd));
    project_key(&mut view, "shift-z");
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
    // Kit reserves the top 34 pixels for the title bar.
    let outside = point(px(20.), view.debug_bounds(FIELDS).unwrap().center().y);
    assert!(outside.y > px(34.));
    assert!(!view.debug_bounds("dialog-0").unwrap().contains(&outside));
    view.simulate_click(outside, Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds(FIELDS).is_some());
    assert!(view.debug_bounds("draft-discard").is_none());
    click(&mut view, CANCEL);
    view.simulate_click(outside, Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds("draft-keep-editing").is_some());
    key(&mut view, "escape");
    assert!(view.debug_bounds("draft-discard").is_none());
    click(&mut view, NAME);
    project_key(&mut view, "a");
    project_key(&mut view, "c");
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "Discard me"
    );
    set_gain_midpoint(&mut view);
    click(&mut view, CANCEL);
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_eq!(effect(cx, &project, pre), original);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Retained pending name");
    replace(&mut view, INPUTS, "2.5");
    click(&mut view, OK);
    assert!(view.debug_bounds(ERROR).is_some());
    check_short_dialog(&mut view, "Edit Effect Definition");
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
    project_key(&mut view, "z");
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
    assert!(view.debug_bounds("draft-keep-editing").is_some());
    activate_control(&mut view, "enter");
    assert!(view.debug_bounds("draft-discard").is_none());
    assert!(view.debug_bounds(FIELDS).is_some());
    click(&mut view, CANCEL);
    click(&mut view, "draft-discard");
    assert_eq!(mixer(cx, &project), before);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_history(cx, &project, false, None);

    open_definition(&mut view, PRE_GAIN);
    replace(&mut view, NAME, "Discard with Escape");
    key(&mut view, "escape");
    click(&mut view, "draft-discard");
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

    project_key(&mut view, "z");
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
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

    project_key(&mut view, "z");
    assert_eq!(effect(cx, &project, pre), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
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
    click(&mut view, "draft-discard");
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
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds(FIELDS).is_none());
}

fn open_new_effect(view: &mut VisualTestContext, chain: &'static str) {
    menu(view, chain);
    click(view, "mixer-add-effect");
    assert!(view.debug_bounds(FIELDS).is_some());
    assert!(view.debug_bounds("bsb-design-canvas").is_some());
}

fn add_draft_knob(view: &mut VisualTestContext) {
    let canvas = view.debug_bounds("bsb-design-canvas").unwrap();
    let at = canvas.origin + point(px(30.), px(30.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
    click(view, "bsb-widget-Add Knob");
}

#[gpui::test]
fn new_effect_is_detached_until_valid_ok_and_replays_at_the_same_entry(cx: &mut TestAppContext) {
    const BUS_PRE: &str = "mixer-chain-1-pre";
    const ADD: &str = "Add Project Effect";
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    assert!(before.channels[1].pre.is_empty());
    let run = cx.update(|cx| {
        let player = shell.read(cx).player.clone();
        player.update(cx, |player, _| player.watch_edits())
    });

    open_new_effect(&mut view, BUS_PRE);
    add_draft_knob(&mut view);
    replace(&mut view, NAME, "Discard this draft");
    click(&mut view, CANCEL);
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds(FIELDS).is_none());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    open_new_effect(&mut view, BUS_PRE);
    add_draft_knob(&mut view);
    replace(&mut view, NAME, "Bus Gain");
    click(&mut view, "effect-definition-tab-code");
    let code = "aout1 = ain1\naout2 = ain2";
    replace(&mut view, "effect-definition-code", code);
    replace(&mut view, INPUTS, "257");
    click(&mut view, OK);
    assert!(view.debug_bounds(ERROR).is_some());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    replace(&mut view, INPUTS, "2");
    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    assert!(view.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(run.load(Ordering::Acquire));
    let after = mixer(cx, &project);
    let [entry] = after.channels[1].pre.as_slice() else {
        panic!("expected one inserted effect");
    };
    assert!(entry.enabled);
    let mut expected = before.clone();
    expected.channels[1].pre.push(entry.clone());
    assert_eq!(after, expected);
    let added = effect(cx, &project, &entry.id);
    assert_eq!(added.name, "Bus Gain");
    assert_eq!((added.inputs, added.outputs), (2, 2));
    assert!(added.modern);
    assert_eq!(added.code, code);
    assert!(added.comments.is_empty());
    assert!(added.udo_code.is_empty());
    let [widget] = added.interface.widgets.as_slice() else {
        panic!("expected the staged knob");
    };
    assert!(matches!(widget.kind, BsbKind::Knob { .. }));
    assert_history(cx, &project, true, Some(ADD));

    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some(ADD));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = saved.history().unwrap().document();
    let mix = doc.mixer_snapshot();
    assert_eq!(
        doc.effect_snapshot(&mix.channels[1].pre[0].id).unwrap(),
        added
    );

    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, true, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), after);
    assert_eq!(effect(cx, &project, &entry.id), added);
    assert_history(cx, &project, false, Some(ADD));
}

#[gpui::test]
fn new_effect_in_floating_mixer_rejects_a_stale_destination_and_can_reopen(
    cx: &mut TestAppContext,
) {
    use crate::workbench::PanelKey;
    use blue_data::project::{MixerEdit, ProjectOperation};
    use gpui_kit::size;

    const BUS_POST: &str = "mixer-chain-1-post";
    let (_dir, shell, project, mut main) = setup(cx);
    let before = mixer(cx, &project);
    let pane = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|w, cx| shell.update(cx, |wb, cx| wb.float_panels(pane, false, w, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(pane).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|w, _| w.activate_window());
    child.run_until_parked();

    open_new_effect(&mut child, BUS_POST);
    check_short_dialog(&mut child, "New Effect");
    let dialog = child.debug_bounds("dialog-0").unwrap();
    for control in [CANCEL, OK] {
        assert!(
            child.debug_bounds(control).unwrap().bottom() < dialog.bottom(),
            "{control} must fit inside the effect dialog"
        );
    }
    replace(&mut child, NAME, "Do not append this");
    assert!(main.debug_bounds(FIELDS).is_none());
    main.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: before.channels[0].id.clone(),
            level: -3.,
        });
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(ProjectOperation::Mixer(patch).into(), window, cx));
        });
    });
    child.run_until_parked();
    let changed = mixer(cx, &project);
    let revision = definition_project_revision(cx, &project);

    click(&mut child, OK);
    assert!(child.debug_bounds(FIELDS).is_some());
    assert!(child.debug_bounds(ERROR).is_some());
    assert_eq!(definition_project_revision(cx, &project), revision);
    assert_eq!(mixer(cx, &project), changed);
    assert!(changed.channels[1].post.is_empty());
    assert_history(cx, &project, true, Some("Set Channel Level"));
    click(&mut child, CANCEL);
    click(&mut child, "draft-discard");
    assert!(child.debug_bounds(FIELDS).is_none());

    open_new_effect(&mut child, BUS_POST);
    click(&mut child, OK);
    assert!(child.debug_bounds(FIELDS).is_none());
    assert!(
        child
            .debug_bounds("mixer-entry-selected-1-post-0")
            .is_some()
    );
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    let current = mixer(cx, &project);
    let [entry] = current.channels[1].post.as_slice() else {
        panic!("expected one effect in Bus Post");
    };
    let added = effect(cx, &project, &entry.id);
    assert_eq!(added.name, "New Effect");
    assert_eq!((added.inputs, added.outputs), (2, 2));
    assert!(added.modern);
    assert!(added.code.is_empty());
    assert!(added.interface.widgets.is_empty());
    assert_history(cx, &project, true, Some("Add Project Effect"));
}

#[gpui::test]
fn definition_window_stages_dropdown_items(cx: &mut TestAppContext) {
    // A dropdown beside the pre effect's controls.
    let source = STUDY.replacen(
        "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBLabel\" uniqueId=\"pre-label\"",
        "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBDropdown\" uniqueId=\"menu\" version=\"2\"><objectName>menu</objectName><x>150</x><y>10</y></bsbObject><bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBLabel\" uniqueId=\"pre-label\"",
        1,
    );
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &source);
    let pre = &mixer(cx, &project).channels[2].pre[0].id.clone();
    open_definition(&mut view, PRE_GAIN);
    click(&mut view, "bsb-edit-mode");
    let canvas = view.debug_bounds("bsb-design-canvas").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    view.simulate_click(
        canvas.origin + point(px(170. * zoom), px(17. * zoom)),
        Modifiers::default(),
    );
    view.run_until_parked();
    click(&mut view, "bsb-item-add");
    replace(&mut view, "bsb-item-0-name", "Soft");
    key(&mut view, "enter");
    assert_history(cx, &project, false, None);
    click(&mut view, OK);
    let effect = effect(cx, &project, pre);
    let menu = effect
        .interface
        .widgets
        .iter()
        .find(|w| w.id == "menu")
        .unwrap();
    let BsbKind::Dropdown { items, .. } = &menu.kind else {
        panic!("dropdown");
    };
    assert_eq!((items.len(), items[0].name.as_str()), (1, "Soft"));
    assert_history(cx, &project, true, Some(EDIT));
}

#[gpui::test]
fn definition_window_stages_line_edits(cx: &mut TestAppContext) {
    let source = STUDY.replacen(
        "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBLabel\" uniqueId=\"pre-label\"",
        "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBLineObject\" uniqueId=\"shape\"><objectName>shape</objectName><x>150</x><y>10</y></bsbObject><bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBLabel\" uniqueId=\"pre-label\"",
        1,
    );
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &source);
    let pre = &mixer(cx, &project).channels[2].pre[0].id.clone();
    open_definition(&mut view, PRE_GAIN);
    click(&mut view, "bsb-edit-mode");
    let canvas = view.debug_bounds("bsb-design-canvas").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    view.simulate_click(
        canvas.origin + point(px(170. * zoom), px(17. * zoom)),
        Modifiers::default(),
    );
    view.run_until_parked();
    click(&mut view, "bsb-line-add");
    replace(&mut view, "bsb-line-0-name", "Bright");
    key(&mut view, "enter");
    click(&mut view, "bsb-line-0-color");
    click(&mut view, "color-picker-preset-0");
    // A swatch press that only commits a draft leaves the canvas with the keys.
    replace(&mut view, "bsb-line-0-name", "Dim");
    click(&mut view, "bsb-line-0-color");
    key(&mut view, "right");
    assert_history(cx, &project, false, None);
    click(&mut view, OK);
    let effect = effect(cx, &project, pre);
    let shape = effect
        .interface
        .widgets
        .iter()
        .find(|w| w.id == "shape")
        .unwrap();
    let BsbKind::LineObject { lines, .. } = &shape.kind else {
        panic!("line object");
    };
    assert_eq!(
        (lines.len(), lines[0].name.as_str(), lines[0].color as u32),
        (1, "Dim", 0xffef4444)
    );
    assert_eq!(shape.x, 151);
    assert_history(cx, &project, true, Some(EDIT));
}

#[gpui::test]
fn a_blue_menu_row_stages_in_the_effect_code_until_ok(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let pre = mixer(cx, &project).channels[2].pre[0].id.clone();
    let original = effect(cx, &project, &pre);
    open_definition(&mut view, PRE_GAIN);
    click(&mut view, "effect-definition-tab-code");
    click(&mut view, "effect-definition-code");
    crate::workbench::code_repository::tests::blue_row_round_trip(&mut view);
    assert_eq!(effect(cx, &project, &pre), original);
    click(&mut view, OK);
    assert_eq!(
        effect(cx, &project, &pre).code,
        format!("<INSTR_ID>{}", original.code)
    );
}

#[gpui::test]
fn new_effect_respects_default_udo_style(cx: &mut TestAppContext) {
    const BUS_POST: &str = "mixer-chain-1-post";
    let (_dir, _shell, project, mut view) = setup(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let write_style = |style: &str| {
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"defaults":{{"author":"","mixer":true,"follow":true,"realtime":{{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"}},"disk":{{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"}},"project":{{"udo_style":"{style}"}}}}}}"#
            ),
        )
        .unwrap();
    };

    write_style("CLASSIC");
    cx.update(|cx| crate::settings::install_at(path.clone(), cx));
    open_new_effect(&mut view, BUS_POST);
    click(&mut view, "effect-definition-tab-code");
    assert!(view.debug_bounds("effect-definition-classic").is_none());
    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    let first_id = mixer(cx, &project).channels[1].post[0].id.clone();
    assert!(!effect(cx, &project, &first_id).modern);

    write_style("MODERN");
    cx.update(|cx| crate::settings::install_at(path, cx));
    open_new_effect(&mut view, BUS_POST);
    click(&mut view, OK);
    assert!(view.debug_bounds(FIELDS).is_none());
    let second_id = mixer(cx, &project).channels[1].post[1].id.clone();
    assert!(effect(cx, &project, &second_id).modern);
}
