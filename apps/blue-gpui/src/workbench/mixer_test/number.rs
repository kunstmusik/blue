//! Exercise exact level drafts through the workbench, including a second frame.
use super::{
    ProjectEditor, STUDY, assert_history, click, key, mixer, project_key, setup, setup_with_xml,
    windows::double_click,
};
use crate::workbench::PanelKey;
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext, px, size};
use std::sync::atomic::Ordering;

const BUS: &str = "mixer-level-value-1";
const FIELD: &str = "mixer-level-input-1";

fn enter_text(view: &mut VisualTestContext, value: &str) {
    double_click(view, BUS);
    assert!(view.debug_bounds(FIELD).is_some());
    view.simulate_input(value);
    view.run_until_parked();
}

#[gpui::test]
fn precise_level_commit_cancel_invalid_and_undo_keep_the_correct_owner(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    enter_text(&mut view, "4");
    key(&mut view, "escape");
    enter_text(&mut view, "1.2junk");
    key(&mut view, "enter");
    assert!(view.debug_bounds("mixer-status").is_some());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    double_click(&mut view, BUS);
    view.update(|w, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |p, cx| p.test_set_composing("-12", w, cx));
    });
    key(&mut view, "enter");
    assert_history(cx, &project, false, None);
    key(&mut view, "escape");
    assert!(!run.load(Ordering::Acquire));
    enter_text(&mut view, "-12.3456789");
    key(&mut view, "enter");
    assert!(run.load(Ordering::Acquire));
    let changed = mixer(cx, &project);
    assert_eq!(changed.channels[1].level, -12.3456789);
    assert_eq!(changed.channels[1].id, before.channels[1].id);
    assert_eq!(changed.channels[0], before.channels[0]);
    assert_history(cx, &project, true, Some("Set Channel Level"));
    // The two-decimal readout never rounds the number in the document.
    double_click(&mut view, BUS);
    key(&mut view, "enter");
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), changed);
    click(&mut view, "mixer-enabled");
    enter_text(&mut view, "99");
    click(&mut view, "mixer-entry-2-pre-0");
    assert_eq!(mixer(cx, &project).channels[1].level, 12.);
    project_key(&mut view, "alt-z");
    assert_history(cx, &project, true, Some("Disable Mixer"));
    enter_text(&mut view, "-120");
    key(&mut view, "enter");
    let clamped = mixer(cx, &project);
    assert!(!clamped.enabled);
    assert!(!clamped.channels[1].muted);
    assert_eq!(clamped.channels[1].level, -96.);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
}

#[gpui::test]
fn opening_a_legacy_level_does_not_rewrite_it_on_blur(cx: &mut TestAppContext) {
    let xml = STUDY.replacen("<level>0</level>", "<level>17</level>", 1);
    let (_dir, _, project, mut view) = setup_with_xml(cx, &xml);
    double_click(&mut view, "mixer-level-value-0");
    click(&mut view, "mixer-entry-2-pre-0");
    assert_eq!(mixer(cx, &project).channels[0].level, 17.);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn detached_level_field_saves_and_failed_publish_preserves_the_saved_undo_point(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut main) = setup(cx);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|w, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, w, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|w, _| w.activate_window());
    child.run_until_parked();
    enter_text(&mut child, "-12");
    project_key(&mut child, "s");
    let path = dir.path().join("score.blue");
    let saved = ProjectEditor::open(path.clone(), true);
    assert_eq!(
        saved
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels[1]
            .level,
        -12.
    );
    assert_history(cx, &project, false, Some("Set Channel Level"));
    let authored = mixer(cx, &project);
    std::fs::write(&path, b"External").unwrap();
    enter_text(&mut child, "-1.25");
    project_key(&mut child, "s");
    assert_eq!(std::fs::read(&path).unwrap(), b"External");
    assert_eq!(mixer(cx, &project).channels[1].level, -1.25);
    assert_history(cx, &project, true, Some("Set Channel Level"));
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    child.run_until_parked();
    project_key(&mut child, "alt-z");
    assert_eq!(mixer(cx, &project), authored);
    assert_history(cx, &project, false, Some("Set Channel Level"));
}

#[gpui::test]
fn automation_prevents_manual_level_drafts_and_bypass_does_not_grant_control(
    cx: &mut TestAppContext,
) {
    let xml=STUDY.replacen(r#"<effectsChain bin="pre"/>"#,r#"
        <parameter name="Volume" uniqueId="automatic" label="dB" min="-96" max="12" automationEnabled="true" value="-12" curve="STEP">
          <points><point time="0" value="-12"/><point time="1" value="-6"/></points>
        </parameter><effectsChain bin="pre"/>"#,1);
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    assert!(mixer(cx, &project).channels[0].level_automated);
    for enabled in [true, false] {
        if !enabled {
            click(&mut view, "mixer-enabled");
        }
        let original = mixer(cx, &project);
        double_click(&mut view, "mixer-level-value-0");
        assert!(view.debug_bounds("mixer-level-input-0").is_none());
        assert_eq!(mixer(cx, &project), original);
    }
    assert_history(cx, &project, true, Some("Disable Mixer"));
}

#[gpui::test]
fn numeric_level_and_pending_title_do_not_overwrite_each_other(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let title = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().title.clone());
    enter_text(&mut view, "-12");
    view.update(|w, cx| title.update(cx, |state, cx| state.set_value("Pending title", w, cx)));
    view.run_until_parked();
    key(&mut view, "enter");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_history(cx, &project, false, None);
    assert!(view.debug_bounds(FIELD).is_some());
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    assert_history(cx, &project, true, Some("Set Channel Level"));
}

#[gpui::test]
fn showing_output_settles_the_visible_level_before_replacing_its_tab(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    enter_text(&mut view, "-12");
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    assert_history(cx, &project, true, Some("Set Channel Level"));
    assert!(!cx.read(|cx| shell.read(cx).mixer_editing(cx)));
    view.dispatch_action(crate::ShowMixer);
    view.run_until_parked();
    assert!(view.debug_bounds(BUS).is_some());
    project_key(&mut view, "alt-z");
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn failed_playback_keeps_the_pending_mixer_input_until_explicit_reveal(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    enter_text(&mut view, "-12");
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, cx| {
            let token = player.prepare();
            assert!(player.finish_preparation(&token, &Err::<(), _>("Preparation failed".into())));
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_some());
    assert_history(cx, &project, false, None);
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    assert!(view.debug_bounds("output-status").is_some());
    assert_eq!(mixer(cx, &project).channels[1].level, -12.);
    assert_history(cx, &project, true, Some("Set Channel Level"));
}
