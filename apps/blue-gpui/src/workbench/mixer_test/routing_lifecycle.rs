//! Exercise the return lifecycle at the Workbench boundary, including a live
//! effect window, deferred confirmation, file conflicts and the next render.
use super::*;

const BUS: &str = "mixer-strip-name-1";
const BUS_PRE: &str = "mixer-chain-1-pre";
const BUS_GAIN: &str = "mixer-entry-1-pre-0";

#[gpui::test]
fn rejected_rename_survives_a_kit_tab_switch_without_accepting_the_old_input(
    cx: &mut TestAppContext,
) {
    use crate::workbench::PanelKey;
    use gpui_kit::component::WindowExt as _;
    let (_dir, shell, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    click(&mut view, BUS);
    key(&mut view, "f2");
    view.simulate_input("Master");
    let old = view.update(|window, cx| {
        window
            .focused_input(cx)
            .unwrap()
            .as_textarea()
            .unwrap()
            .entity_id()
    });
    key(&mut view, "enter");
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    for tab in [PanelKey::Output, PanelKey::Mixer] {
        view.update(|window, cx| {
            let wb = shell.read(cx);
            let id = wb.pane_for(tab, cx).unwrap().entity_id().into();
            wb.area
                .clone()
                .update(cx, |area, cx| area.select_panel(id, window, cx));
        });
        view.run_until_parked();
    }
    view.update(|window, cx| {
        let field = window.focused_input(cx).unwrap();
        assert_eq!(field.value(cx).as_ref(), "Master");
        assert_ne!(field.as_textarea().unwrap().entity_id(), old);
        assert!(!shell.update(cx, |wb, cx| wb.settle_mixer(Some(old), window, cx)));
    });
    assert_eq!(mixer(cx, &project), original);
    view.simulate_input("Reverb");
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project).channels[1].name, "Reverb");
    assert_history(cx, &project, true, Some("Rename Subchannel"));
}

#[gpui::test]
fn an_unchanged_legacy_return_name_keeps_the_original_tabs_on_submit_and_save(
    cx: &mut TestAppContext,
) {
    let xml = STUDY
        .replace("<name>Bus</name>", "<name>A\tB</name>")
        .replacen(
            "<outChannel>Master</outChannel>",
            "<outChannel>A\tB</outChannel>",
            1,
        );
    let (_dir, _, project, mut view) = setup_with_xml(cx, &xml);
    let original = mixer(cx, &project);
    assert_eq!(original.channels[1].name, "A\tB");
    click(&mut view, BUS);
    key(&mut view, "f2");
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    key(&mut view, "f2");
    key(&mut view, "right");
    view.simulate_input("!");
    project_key(&mut view, "s");
    assert_eq!(mixer(cx, &project).channels[0].output, "A\tB!");
    assert_history(cx, &project, false, Some("Rename Subchannel"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), original);
}

fn copy_gain(view: &mut VisualTestContext) {
    click(view, PRE_GAIN);
    project_key(view, "c");
    click(view, BUS_PRE);
    project_key(view, "v");
    assert!(view.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
}

fn request_remove(cx: &TestAppContext, view: &mut VisualTestContext) {
    menu(view, BUS);
    click(view, "mixer-remove-subchannel");
    assert!(cx.has_pending_prompt());
}

fn remove(cx: &mut TestAppContext, view: &mut VisualTestContext) {
    request_remove(cx, view);
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
}

#[gpui::test]
fn removing_a_return_retires_its_frame_only_on_publication_and_undo_keeps_the_saved_keys(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup(cx);
    copy_gain(&mut view);
    project_key(&mut view, "s");
    let before = mixer(cx, &project);
    let target = &before.channels[1].pre[0].id;
    assert_history(cx, &project, false, Some("Paste Project Effect"));
    windows::double_click(&mut view, BUS_GAIN);
    let frame = cx.read(|cx| shell.read(cx).effect_handle(target)).unwrap();
    view.update(|window, _| window.activate_window());
    let player = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });
    request_remove(cx, &mut view);
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!player.load(Ordering::Acquire));
    assert_eq!(
        cx.read(|cx| shell.read(cx).effect_handle(target)),
        Some(frame)
    );
    assert_eq!(mixer(cx, &project), before);

    remove(cx, &mut view);
    let removed = mixer(cx, &project);
    assert_eq!(removed.channels.len(), 2);
    assert_eq!(removed.channels[0].id, before.channels[0].id);
    assert_eq!(removed.channels[1].id, before.channels[2].id);
    assert_eq!(removed.channels[1].pre, before.channels[2].pre);
    assert!(player.load(Ordering::Acquire));
    cx.read(|cx| {
        assert!(shell.read(cx).effect_handle(target).is_none());
        assert!(!cx.windows().contains(&frame));
    });
    assert_history(cx, &project, true, Some("Remove Subchannel"));

    let file = dir.path().join("score.blue");
    std::fs::write(&file, b"another edit").unwrap();
    project_key(&mut view, "s");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(std::fs::read(&file).unwrap(), b"another edit");
    assert_eq!(mixer(cx, &project), removed);
    assert_history(cx, &project, true, Some("Remove Subchannel"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, Some("Paste Project Effect"));
    assert!(cx.read(|cx| shell.read(cx).effect_handle(target).is_none()));
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), removed);

    click(&mut view, "mixer-add-subchannel");
    windows::double_click(&mut view, BUS);
    view.simulate_input("Bus");
    key(&mut view, "enter");
    let new = &mixer(cx, &project).channels[1];
    assert_eq!(new.name, "Bus");
    assert_ne!(new.id, before.channels[1].id);
    assert!(new.pre.is_empty());
    assert!(cx.read(|cx| shell.read(cx).effect_handle(target).is_none()));
}

#[gpui::test]
fn delayed_confirmation_rejects_a_competing_project_draft_without_settling_it(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    request_remove(cx, &mut view);
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |title, cx| {
            title.set_value("Unpublished", window, cx);
            cx.emit(gpui::component::input::InputEvent::Change);
        });
    });
    view.run_until_parked();
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.pending(cx));
        assert_eq!(
            p.draft.as_ref().unwrap().title.read(cx).value().as_ref(),
            "Unpublished"
        );
    });
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    remove(cx, &mut view);
    assert_history(cx, &project, true, Some("Remove Subchannel"));
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_mixer_route_through_a_quarter_gain_survives_rename_and_replays_after_removal(
    cx: &mut TestAppContext,
) {
    let (dir, _shell, project, mut view) = setup(cx);
    let render = |project: &ProjectEditor| {
        let csd = project.history().unwrap().document().to_disk_csd().unwrap();
        audio::render_pcm::<2>(&csd, 1.)
    };
    let current = |cx: &TestAppContext| cx.read(|cx| render(project.read(cx)));
    let dry = current(cx);
    copy_gain(&mut view);
    assert_eq!(current(cx), dry);
    click(&mut view, "mixer-output-0");
    click(&mut view, "mixer-output-choice-0");
    assert_eq!(mixer(cx, &project).channels[0].output, "Bus");
    let wet = current(cx);
    let peak = |pcm: &[[i16; 2]]| {
        i32::from(
            pcm.iter()
                .flatten()
                .map(|x| x.unsigned_abs())
                .max()
                .unwrap(),
        )
    };
    assert!(peak(&wet) > 0);
    assert!((4 * peak(&wet) - peak(&dry)).abs() <= 4);
    windows::double_click(&mut view, BUS);
    view.simulate_input("Room");
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project).channels[0].output, "Room");
    assert_eq!(current(cx), wet);
    project_key(&mut view, "s");
    assert_eq!(
        render(&ProjectEditor::open(dir.path().join("score.blue"), true)),
        wet
    );
    remove(cx, &mut view);
    assert_eq!(current(cx), dry);
    project_key(&mut view, "alt-z");
    assert_history(cx, &project, false, Some("Rename Subchannel"));
    assert_eq!(current(cx), wet);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(current(cx), dry);
}
