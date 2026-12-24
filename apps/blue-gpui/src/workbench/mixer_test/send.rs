use super::*;
use blue_data::project::{MixerEdit, MixerEntry, ProjectOperation};
use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, MouseExitEvent, Pixels, Point, point, px};

const SOURCE_PRE: &str = "mixer-chain-0-pre";
const SOURCE_SEND: &str = "mixer-entry-0-pre-0";
const EDITOR: &str = "mixer-send-editor";
const CHOOSER: &str = "mixer-send-chooser";
const AMOUNT: &str = "mixer-send-amount";
const CLOSE: &str = "mixer-send-close";
const DESTINATION: &str = "mixer-send-destination";
const TARGETS: &str = "mixer-send-target-list";
const LABEL: &str = "Set Send Amount";

fn xml(destination: &str, amount: f64) -> String {
    STUDY.replacen(
        r#"<effectsChain bin="pre"/>"#,
        &format!(r#"<effectsChain bin="pre"><send><sendChannel>{destination}</sendChannel><level>{amount}</level><parameter name="Send Amount" uniqueId="test-send"/></send></effectsChain>"#),
        1,
    )
}

fn open(view: &mut VisualTestContext) {
    windows::double_click(view, SOURCE_SEND);
    assert!(view.debug_bounds(EDITOR).is_some());
}

fn entry(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> MixerEntry {
    mixer(cx, project).channels[0].pre[0].clone()
}

fn amount(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> f64 {
    entry(cx, project).send.unwrap().amount
}

fn down(view: &mut VisualTestContext, name: &'static str, is_held: bool) {
    view.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(name).unwrap(),
        is_held,
        prefer_character_input: false,
    });
    view.run_until_parked();
}

fn up(view: &mut VisualTestContext, name: &'static str) {
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(name).unwrap(),
    });
    view.run_until_parked();
}

fn step(view: &mut VisualTestContext, name: &'static str) {
    down(view, name, false);
    up(view, name);
}

fn press(view: &mut VisualTestContext) -> Point<Pixels> {
    let bounds = view.debug_bounds(AMOUNT).unwrap();
    let start = point(bounds.left() + px(32.), bounds.center().y);
    view.simulate_mouse_move(start, None, Modifiers::default());
    view.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    start
}

fn drag(view: &mut VisualTestContext) -> Point<Pixels> {
    let start = press(view);
    let outside = start + point(px(95.), px(42.));
    view.simulate_mouse_move(outside, Some(MouseButton::Left), Modifiers::default());
    view.run_until_parked();
    outside
}

fn release(view: &mut VisualTestContext, at: Point<Pixels>) {
    view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn add_send_waits_for_a_target_and_close_keeps_accepted_edits(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let before = mixer(cx, &project);

    menu(&mut view, SOURCE_PRE);
    click(&mut view, "mixer-add-send");
    assert!(view.debug_bounds(CHOOSER).is_some());
    click(&mut view, "mixer-send-cancel");
    assert!(view.debug_bounds(CHOOSER).is_none());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    menu(&mut view, SOURCE_PRE);
    click(&mut view, "mixer-add-send");
    click(&mut view, "mixer-send-choice-0");
    assert!(view.debug_bounds(CHOOSER).is_none());
    let created = entry(cx, &project);
    assert_eq!(created.name, "Bus");
    assert!(created.enabled);
    assert_eq!(amount(cx, &project), 1.);
    assert_history(cx, &project, true, Some("Add Send"));

    open(&mut view);
    step(&mut view, "left");
    assert_eq!(amount(cx, &project), 0.99);
    click(&mut view, CLOSE);
    assert!(view.debug_bounds(EDITOR).is_none());
    assert_eq!(amount(cx, &project), 0.99);
    project_key(&mut view, "alt-z");
    assert_eq!(entry(cx, &project), created);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn repeated_send_keys_publish_once_and_editor_can_apply_again_after_retarget(
    cx: &mut TestAppContext,
) {
    let (dir, _, project, mut view) = setup_with_xml(cx, &xml("Bus", 0.73));
    let original = entry(cx, &project);
    open(&mut view);
    down(&mut view, "left", false);
    down(&mut view, "left", true);
    down(&mut view, "left", true);
    assert_eq!(amount(cx, &project), 0.73);
    assert_history(cx, &project, false, None);
    up(&mut view, "left");
    assert_eq!(amount(cx, &project), 0.70);
    assert_history(cx, &project, true, Some(LABEL));
    assert!(view.debug_bounds(EDITOR).is_some());

    click(&mut view, DESTINATION);
    let popup = view.debug_bounds(TARGETS).unwrap();
    let trigger = view.debug_bounds(DESTINATION).unwrap();
    assert!(popup.top() >= trigger.bottom());
    key(&mut view, "end");
    key(&mut view, "enter");
    assert!(view.debug_bounds(TARGETS).is_none());
    assert_eq!(entry(cx, &project).name, "Master");
    assert_history(cx, &project, true, Some("Set Send Destination"));
    key(&mut view, "tab");
    step(&mut view, "right");
    let changed = entry(cx, &project);
    assert_eq!(changed.id, original.id);
    let send = changed.send.unwrap();
    assert_eq!(send.amount, 0.71);
    assert_eq!(
        send.parameter_id,
        original.send.as_ref().unwrap().parameter_id
    );
    click(&mut view, CLOSE);
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some(LABEL));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let snapshot = saved.history().unwrap().document().mixer_snapshot();
    assert_eq!(snapshot.channels[0].pre[0].name, "Master");
    assert_eq!(
        snapshot.channels[0].pre[0].send.as_ref().unwrap().amount,
        0.71
    );

    project_key(&mut view, "alt-z");
    assert_eq!(amount(cx, &project), 0.70);
    project_key(&mut view, "alt-z");
    assert_eq!(entry(cx, &project).name, "Bus");
    project_key(&mut view, "alt-z");
    assert_eq!(entry(cx, &project), original);
    for _ in 0..3 {
        project_key(&mut view, "alt-shift-z");
    }
    assert_history(cx, &project, false, Some(LABEL));
}

#[gpui::test]
fn live_send_preview_follows_the_held_keys_and_clears_on_escape(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml("Bus", 0.73));
    let player = start_live_preview_test(cx, &shell, &project);
    let original = entry(cx, &project);
    let parameter = original.send.as_ref().unwrap().parameter_id.clone();
    open(&mut view);

    down(&mut view, "left", false);
    down(&mut view, "left", true);
    assert_eq!(
        cx.read(|cx| player.read(cx).preview_values()),
        [(original.id.clone(), parameter, 0.71)]
    );
    assert_eq!(entry(cx, &project), original);
    key(&mut view, "escape");
    assert!(cx.read(|cx| player.read(cx).preview_values().is_empty()));
    up(&mut view, "left");
    assert!(view.debug_bounds(EDITOR).is_some());
    assert_eq!(entry(cx, &project), original);
    assert_history(cx, &project, false, None);

    let moved = drag(&mut view);
    assert_eq!(cx.read(|cx| player.read(cx).preview_values().len()), 1);
    release(&mut view, moved);
    release(&mut view, moved);
    assert!(cx.read(|cx| player.read(cx).preview_values().is_empty()));
    assert_ne!(entry(cx, &project), original);
    assert_history(cx, &project, true, Some(LABEL));
    click(&mut view, CLOSE);
    project_key(&mut view, "alt-z");
    assert_eq!(entry(cx, &project), original);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn send_keys_step_the_displayed_integer_percent(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup_with_xml(cx, &xml("Bus", 0.145));
    open(&mut view);
    step(&mut view, "right");
    assert_eq!(amount(cx, &project), 0.15);
    assert_history(cx, &project, true, Some(LABEL));
}

#[gpui::test]
fn send_pointer_preview_survives_no_durable_change_until_one_release(cx: &mut TestAppContext) {
    let original = 0.27357;
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml("Bus", original));
    let player = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    open(&mut view);
    let moved = drag(&mut view);
    assert_eq!(amount(cx, &project), original);
    assert!(!player.load(Ordering::Acquire));
    release(&mut view, moved);
    let final_amount = amount(cx, &project);
    assert_ne!(final_amount, original);
    assert!((0. ..=1.).contains(&final_amount));
    assert_eq!(final_amount, (final_amount * 100.).round() / 100.);
    assert!(player.load(Ordering::Acquire));
    assert_history(cx, &project, true, Some(LABEL));
    release(&mut view, moved);
    click(&mut view, CLOSE);
    project_key(&mut view, "alt-z");
    assert_eq!(amount(cx, &project), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(amount(cx, &project), final_amount);
}

#[gpui::test]
fn send_amount_cancels_on_escape_capture_loss_blur_zoom_and_save_as(cx: &mut TestAppContext) {
    let original = 0.27357;
    let original_xml = xml("Bus", original);
    let (dir, shell, project, mut view) = setup_with_xml(cx, &original_xml);
    open(&mut view);

    let moved = drag(&mut view);
    key(&mut view, "escape");
    assert!(view.debug_bounds(EDITOR).is_some());
    release(&mut view, moved);
    assert_eq!(amount(cx, &project), original);

    let moved = drag(&mut view);
    view.simulate_event(MouseExitEvent {
        modifiers: Modifiers::default(),
        position: moved,
        pressed_button: Some(MouseButton::Left),
    });
    release(&mut view, moved);
    assert_eq!(amount(cx, &project), original);

    let moved = drag(&mut view);
    view.update(|window, cx| {
        window.focus(&shell.read(cx).focus.clone(), cx);
        window.dispatch_event(
            gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                position: moved,
                button: MouseButton::Left,
                modifiers: Modifiers::default(),
                click_count: 1,
            }),
            cx,
        );
    });
    view.run_until_parked();
    assert_eq!(amount(cx, &project), original);

    // The previous test deliberately took focus out of the modal. Restore
    // the initial keyboard focus before starting the repeated-key gesture.
    click(&mut view, CLOSE);
    open(&mut view);
    down(&mut view, "right", false);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    up(&mut view, "right");
    assert_eq!(amount(cx, &project), original);

    let moved = drag(&mut view);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    release(&mut view, moved);
    assert_eq!(amount(cx, &project), original);

    let moved = drag(&mut view);
    view.update(|window, cx| shell.update(cx, |shell, cx| shell.save_as(window, cx)));
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    let copy = dir.path().join("send-copy.blue");
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    view.run_until_parked();
    release(&mut view, moved);
    assert_eq!(amount(cx, &project), original);
    assert_history(cx, &project, false, None);
    let saved = ProjectEditor::open(copy, true);
    let snapshot = saved.history().unwrap().document().mixer_snapshot();
    assert_eq!(
        snapshot.channels[0].pre[0].send.as_ref().unwrap().amount,
        original
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        original_xml
    );
}

#[gpui::test]
fn orphan_is_repairable_and_an_external_revision_retires_the_editor(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml("MissingBus", 0.4));
    let orphan = entry(cx, &project);
    open(&mut view);
    assert!(
        view.debug_bounds("mixer-send-destination-warning")
            .is_some()
    );
    click(&mut view, DESTINATION);
    assert!(view.debug_bounds(TARGETS).is_some());
    click(&mut view, "mixer-send-target-0");
    assert_eq!(entry(cx, &project), orphan);
    click(&mut view, "mixer-send-target-1");
    let repaired = entry(cx, &project);
    assert_eq!(repaired.id, orphan.id);
    assert_eq!(repaired.name, "Bus");
    assert!(
        view.debug_bounds("mixer-send-destination-warning")
            .is_none()
    );

    let moved = drag(&mut view);
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op =
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 4. }));
        assert!(shell.update(cx, |shell, cx| shell.apply_project_command(
            op.into(),
            window,
            cx
        )));
    });
    view.run_until_parked();
    assert!(view.debug_bounds(EDITOR).is_none());
    release(&mut view, moved);
    assert_eq!(entry(cx, &project), repaired);
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    project_key(&mut view, "alt-z");
    project_key(&mut view, "alt-z");
    assert_eq!(entry(cx, &project), orphan);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn automated_send_amount_cannot_be_changed_with_pointer_or_keys(cx: &mut TestAppContext) {
    let xml = xml("Bus", 0.27).replace(
        r#"uniqueId="test-send"/>"#,
        r#"uniqueId="test-send" automationEnabled="true" value="0.51" curve="STEP">
            <points><point time="0" value="0.83"/></points>
          </parameter>"#,
    );
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let player = start_live_preview_test(cx, &shell, &project);
    let original = entry(cx, &project);
    assert!(original.send.as_ref().unwrap().amount_automated);
    open(&mut view);
    assert!(view.debug_bounds("mixer-send-amount-automated").is_some());
    let moved = drag(&mut view);
    assert!(cx.read(|cx| player.read(cx).preview_values().is_empty()));
    release(&mut view, moved);
    step(&mut view, "left");
    click(&mut view, CLOSE);
    assert_eq!(entry(cx, &project), original);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn a_project_prompt_retires_the_add_send_chooser(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    menu(&mut view, SOURCE_PRE);
    click(&mut view, "mixer-add-send");
    let at = view.debug_bounds("mixer-send-choice-0").unwrap().center();

    let prompt =
        cx.update(|cx| project.update(cx, |project, cx| project.begin_prompt(cx).unwrap()));
    view.run_until_parked();
    assert!(view.debug_bounds(CHOOSER).is_none());
    cx.update(|cx| project.update(cx, |project, cx| assert!(project.finish_prompt(prompt, cx))));
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
}
