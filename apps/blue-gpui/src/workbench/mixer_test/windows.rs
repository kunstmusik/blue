//! Exercise the native effect windows through Mixer and their shared BSB controls.
mod drafts;
use super::*;
use blue_data::project::{BsbKind, EffectSnapshot};
use gpui_kit::{AnyWindowHandle, Pixels, Point, point, px};

pub(super) fn handle(
    cx: &TestAppContext,
    shell: &Entity<Workbench>,
    target: &str,
) -> AnyWindowHandle {
    cx.read(|cx| shell.read(cx).effect_handle(target))
        .unwrap_or_else(|| panic!("missing effect window for {target}"))
}

pub(super) fn effect_window(cx: &TestAppContext, handle: AnyWindowHandle) -> VisualTestContext {
    let mut child = VisualTestContext::from_window(handle, cx);
    child.run_until_parked();
    assert!(child.debug_bounds("effect-interface").is_some());
    assert!(child.debug_bounds("bsb-performance").is_some());
    child
}

pub(super) fn snapshot(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    target: &str,
) -> EffectSnapshot {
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

fn assert_gain(snapshot: &EffectSnapshot, parameter: &str, expected: f64) {
    let BsbKind::Knob { value, binding, .. } = &snapshot.interface.widgets[1].kind else {
        panic!("expected a Gain knob");
    };
    assert_eq!(binding.parameter_id.as_deref(), Some(parameter));
    assert_eq!(binding.fixed_value, Some(*value));
    assert!(
        (*value - expected).abs() < 1e-6,
        "expected {expected}, got {value}"
    );
}

pub(super) fn dial_top(child: &mut VisualTestContext) -> Point<Pixels> {
    let bounds = child.debug_bounds("bsb-performance").unwrap();
    let zoom = child.update(|window, _| f32::from(window.rem_size()) / 16.);
    // The fixture's 60 px knob starts at x=12 and y=36 with a caption above
    // the dial. A press straight above the center picks the midpoint.
    let at = bounds.origin + point(px(42. * zoom), px(68. * zoom));
    assert!(bounds.contains(&at), "{at:?} outside {bounds:?}");
    at
}

pub(super) fn double_click(view: &mut VisualTestContext, selector: &'static str) {
    let position = view.debug_bounds(selector).unwrap().center();
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    view.simulate_event(gpui::MouseDownEvent {
        position,
        button,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        position,
        button,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
}

#[gpui::test]
fn focusing_another_projects_effect_moves_control_to_it(cx: &mut TestAppContext) {
    use crate::controls::{Service, start, status, targets_window};
    let (_dir, shell, project, mut main) = setup(cx);
    let pre = mixer(cx, &project).channels[2].pre[0].id.clone();
    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-open-effect");
    let mut child = effect_window(cx, handle(cx, &shell, &pre));
    let (_dir2, other, mut second) = open_score(cx, crate::test_support::SINE, true);
    second.update(|window, cx| {
        window.activate_window();
        other.update(cx, |wb, cx| {
            wb.select_for_control(window.window_handle(), cx)
        });
        start(Service::Osc, 0, cx);
        assert!(status(Service::Osc, cx).port.is_some());
    });
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    let first = main.update(|window, _| window.window_handle());
    cx.read(|cx| {
        assert!(status(Service::Osc, cx).port.is_some());
        assert!(targets_window(first, cx));
    });
}

#[gpui::test]
fn same_name_effect_frames_share_history_and_keep_independent_values(cx: &mut TestAppContext) {
    let (dir, shell, project, mut main) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let pre_before = snapshot(cx, &project, pre);
    let post_before = snapshot(cx, &project, post);
    assert_eq!(pre_before.name, "Gain");
    assert_eq!(pre_before.name, post_before.name);
    assert_gain(&pre_before, "master-pre-gain", 0.25);
    assert_gain(&post_before, "master-post-gain", 0.75);

    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-open-effect");
    let pre_handle = handle(cx, &shell, pre);
    let mut pre_window = effect_window(cx, pre_handle);

    main.update(|window, _| window.activate_window());
    click(&mut main, POST_GAIN);
    key(&mut main, "enter");
    let post_handle = handle(cx, &shell, post);
    assert_ne!(pre_handle, post_handle);
    effect_window(cx, post_handle);

    main.update(|window, _| window.activate_window());
    click(&mut main, PRE_GAIN);
    key(&mut main, "enter");
    assert_eq!(handle(cx, &shell, pre), pre_handle);
    assert_eq!(handle(cx, &shell, post), post_handle);
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);

    let at = dial_top(&mut pre_window);
    let mods = Modifiers::default();
    pre_window.simulate_mouse_down(at, MouseButton::Left, mods);
    pre_window.run_until_parked();
    assert_history(cx, &project, false, None);
    key(&mut pre_window, "escape");
    pre_window.simulate_mouse_up(at, MouseButton::Left, mods);
    pre_window.run_until_parked();
    assert_eq!(snapshot(cx, &project, pre), pre_before);
    assert_history(cx, &project, false, None);

    // A main-window zoom invalidates the child preview and changes its hit area.
    pre_window.simulate_mouse_down(at, MouseButton::Left, mods);
    main.dispatch_action(crate::zoom::ZoomIn);
    main.dispatch_action(crate::zoom::ZoomIn);
    main.run_until_parked();
    pre_window.simulate_mouse_up(at, MouseButton::Left, mods);
    pre_window.run_until_parked();
    assert_history(cx, &project, false, None);
    let zoomed_at = dial_top(&mut pre_window);
    assert_ne!(at, zoomed_at);
    pre_window.simulate_click(zoomed_at, mods);
    pre_window.run_until_parked();

    let changed = snapshot(cx, &project, pre);
    assert_gain(&changed, "master-pre-gain", 0.5);
    assert_eq!(snapshot(cx, &project, post), post_before);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, true, Some("Edit Project Effect"));

    pre_window.dispatch_action(crate::SaveProject);
    pre_window.run_until_parked();
    assert_history(cx, &project, false, Some("Edit Project Effect"));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let document = saved.history().unwrap().document();
    let mixer = document.mixer_snapshot();
    assert_eq!(
        document
            .effect_snapshot(&mixer.channels[2].pre[0].id)
            .unwrap(),
        changed
    );
    assert_eq!(
        document
            .effect_snapshot(&mixer.channels[2].post[0].id)
            .unwrap(),
        post_before
    );

    pre_window.dispatch_action(crate::UndoProject);
    pre_window.run_until_parked();
    assert_eq!(snapshot(cx, &project, pre), pre_before);
    assert_eq!(snapshot(cx, &project, post), post_before);
    assert_history(cx, &project, true, None);
    pre_window.dispatch_action(crate::RedoProject);
    pre_window.run_until_parked();
    assert_eq!(snapshot(cx, &project, pre), changed);
    assert_history(cx, &project, false, Some("Edit Project Effect"));
}

#[gpui::test]
fn effect_frame_follows_moved_entry_and_retires_on_removal_and_parent_close(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let post_before = snapshot(cx, &project, post);

    double_click(&mut main, PRE_GAIN);
    let first = handle(cx, &shell, pre);
    let mut child = effect_window(cx, first);

    main.update(|window, _| window.activate_window());
    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-move-to-other-tap");
    let moved = mixer(cx, &project);
    assert!(moved.channels[2].pre.is_empty());
    assert_eq!(&moved.channels[2].post[1].id, pre);
    assert_eq!(handle(cx, &shell, pre), first);

    child.update(|window, _| window.activate_window());
    let at = dial_top(&mut child);
    child.simulate_click(at, Modifiers::default());
    child.run_until_parked();
    let edited = snapshot(cx, &project, pre);
    assert_gain(&edited, "master-pre-gain", 0.5);
    assert_eq!(snapshot(cx, &project, post), post_before);

    main.update(|window, _| window.activate_window());
    click(&mut main, "mixer-entry-2-post-1");
    key(&mut main, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    main.run_until_parked();
    cx.read(|cx| {
        assert!(shell.read(cx).effect_handle(pre).is_none());
        assert!(!cx.windows().contains(&first));
    });
    assert_eq!(
        mixer(cx, &project).channels[2].post,
        before.channels[2].post
    );
    assert_eq!(snapshot(cx, &project, post), post_before);

    project_key(&mut main, "z");
    assert_eq!(mixer(cx, &project), moved);
    assert_eq!(snapshot(cx, &project, pre), edited);
    assert_history(cx, &project, true, Some("Edit Project Effect"));

    click(&mut main, "mixer-entry-2-post-1");
    key(&mut main, "enter");
    let reopened = handle(cx, &shell, pre);
    assert_ne!(reopened, first);
    let mut child = effect_window(cx, reopened);
    child.simulate_close();
    main.run_until_parked();
    cx.read(|cx| {
        assert!(shell.read(cx).effect_handle(pre).is_none());
        assert_eq!(cx.windows().len(), 1);
    });

    main.update(|window, _| window.activate_window());
    double_click(&mut main, "mixer-entry-2-post-1");
    assert_ne!(handle(cx, &shell, pre), reopened);
    main.update(|window, _| window.activate_window());
    main.dispatch_action(crate::CloseWindow);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);

    main.dispatch_action(crate::CloseWindow);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
}
#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_mixer_effect_copy_retains_independent_gain_after_save_and_replay(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut main) = setup(cx);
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
    let render = |score: &str| audio::render_pcm::<2>(score, 1.);
    let peak = |pcm: &[[i16; 2]]| {
        pcm.iter()
            .flatten()
            .map(|x| x.unsigned_abs())
            .max()
            .unwrap()
    };
    let before = render(&csd(cx));
    let source = &mixer(cx, &project).channels[2].pre[0].id;
    click(&mut main, PRE_GAIN);
    project_key(&mut main, "c");
    click(&mut main, "mixer-chain-0-post");
    project_key(&mut main, "v");
    let clone = &mixer(cx, &project).channels[0].post[0].id;
    let copied = render(&csd(cx));
    assert!((4 * i32::from(peak(&copied)) - i32::from(peak(&before))).abs() <= 4);
    double_click(&mut main, "mixer-entry-0-post-0");
    let mut child = effect_window(cx, handle(cx, &shell, clone));
    let at = dial_top(&mut child);
    child.simulate_click(at, Modifiers::default());
    child.run_until_parked();
    assert_gain(&snapshot(cx, &project, source), "master-pre-gain", 0.25);
    let changed = render(&csd(cx));
    assert!(peak(&changed) > 0);
    assert!((2 * i32::from(peak(&changed)) - i32::from(peak(&before))).abs() <= 2);
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let file_csd = saved.history().unwrap().document().to_disk_csd().unwrap();
    assert_eq!(render(&file_csd), changed);
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    assert_eq!(render(&csd(cx)), copied);
    child.dispatch_action(crate::RedoProject);
    child.run_until_parked();
    assert_eq!(render(&csd(cx)), changed);
}
