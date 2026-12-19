//! Exercise mixer commands through the workbench, including history and publication.
mod definition;
mod windows;
use super::{Playback, ProjectEditor, Workbench};
use crate::test_support::open_score;
use blue_data::project::MixerSnapshot;
use gpui_kit::{self as gpui, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::sync::atomic::Ordering;

const STUDY: &str = include_str!("../../../../rust/crates/blue-data/tests/mixer-insert-study.blue");
const PRE_GAIN: &str = "mixer-entry-2-pre-0";
const POST_GAIN: &str = "mixer-entry-2-post-0";

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    setup_with_xml(cx, STUDY)
}

fn setup_with_xml(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, mut view) = open_score(cx, xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-panel").is_none());
    key(&mut view, "shift-f5");
    assert!(view.debug_bounds("mixer-panel").is_some());
    // Maximize the bottom group so both chain rows and their menus fit.
    click(&mut view, PRE_GAIN);
    key(&mut view, "shift-escape");
    assert!(view.debug_bounds("mixer-master").is_some());
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    });
    (dir, shell, project, view)
}

fn key(view: &mut VisualTestContext, shortcut: &str) {
    view.simulate_keystrokes(shortcut);
    view.run_until_parked();
}

fn project_key(view: &mut VisualTestContext, shortcut: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    key(view, &format!("{modifier}-{shortcut}"));
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn menu(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let at = bounds.center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
}

fn mixer(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> MixerSnapshot {
    cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
    })
}

fn assert_history(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    dirty: bool,
    label: Option<&str>,
) {
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.dirty(), dirty);
        assert_eq!(history.undo_label(), label);
    });
}

#[gpui::test]
fn send_shortcuts_and_short_dock_follow_the_real_destination(cx: &mut TestAppContext) {
    let xml=STUDY.replacen(r#"<effectsChain bin="pre"/>"#,r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.4</level></send></effectsChain>"#,1);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    assert!(view.debug_bounds("blue-rail-Mixer").is_some());
    key(&mut view, "shift-f5");
    let before = mixer(cx, &project);
    let send = "mixer-entry-0-pre-0";
    click(&mut view, send);
    key(&mut view, "alt-m");
    assert_eq!(mixer(cx, &project), before);
    key(&mut view, "space");
    assert!(!mixer(cx, &project).channels[0].pre[0].enabled);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    menu(&mut view, send);
    click(&mut view, "mixer-move-to-other-tap");
    let destination = view.debug_bounds("mixer-entry-0-post-0").unwrap();
    let viewport = view.debug_bounds("mixer-main").unwrap();
    assert!(
        destination.top() >= viewport.top() && destination.bottom() <= viewport.bottom(),
        "{destination:?} in {viewport:?}"
    );
    project_key(&mut view, "alt-z");
    key(&mut view, "space");
    assert!(!mixer(cx, &project).channels[0].pre[0].enabled);
}

#[gpui::test]
fn switching_tabs_invalidates_a_pending_removal(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    click(&mut view, PRE_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    for key in [super::PanelKey::Output, super::PanelKey::Mixer] {
        view.update(|window, cx| {
            let wb = shell.read(cx);
            let id = wb.pane_for(key, cx).unwrap().entity_id().into();
            wb.area
                .clone()
                .update(cx, |area, cx| area.select_panel(id, window, cx));
        });
        view.run_until_parked();
    }
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!cx.read(|cx| project.read(cx).prompt_active()));
}

#[gpui::test]
fn mixer_activation_and_bypass_replay_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    assert!(before.enabled);
    let original_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.prepare())
    });
    assert!(!run.load(Ordering::Acquire));
    click(&mut view, "mixer-enabled");
    assert!(run.load(Ordering::Acquire));
    let disabled = mixer(cx, &project);
    assert!(!disabled.enabled);
    assert_eq!(disabled.channels, before.channels);
    assert_history(cx, &project, true, Some("Disable Mixer"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), disabled);
    project_key(&mut view, "alt-z");

    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-toggle-entry");
    let bypassed = mixer(cx, &project);
    assert_eq!(bypassed.channels[2].pre, before.channels[2].pre);
    let mut expected = before.channels[2].post[0].clone();
    expected.enabled = false;
    assert_eq!(bypassed.channels[2].post, [expected]);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
    let changed_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    assert_ne!(changed_csd, original_csd);
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Bypass Mixer Entry"));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let reopened = saved.history().unwrap().document().mixer_snapshot();
    assert!(reopened.enabled);
    assert!(reopened.channels[2].pre[0].enabled);
    assert!(!reopened.channels[2].post[0].enabled);
    assert_eq!(saved.csd(), Some(changed_csd.clone()));

    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, true, None);
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(original_csd));
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), bypassed);
    assert_history(cx, &project, false, Some("Bypass Mixer Entry"));
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(changed_csd));
}

#[gpui::test]
fn mixer_selection_tracks_same_name_entry_across_move_and_replay(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0];
    let post = &before.channels[2].post[0];
    assert_eq!(pre.name, post.name);
    assert_ne!(pre.id, post.id);

    menu(&mut view, PRE_GAIN);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    click(&mut view, "mixer-move-to-other-tap");
    let moved = mixer(cx, &project);
    assert!(moved.channels[2].pre.is_empty());
    assert_eq!(moved.channels[2].post, [post.clone(), pre.clone()]);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));

    key(&mut view, "shift-up");
    key(&mut view, "alt-shift-up");
    assert_eq!(mixer(cx, &project), moved);
    key(&mut view, "alt-up");
    let reordered = mixer(cx, &project);
    assert_eq!(reordered.channels[2].post, [pre.clone(), post.clone()]);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-0").is_some());
    key(&mut view, "alt-up"); // At the boundary, this adds no history entry.
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), moved);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), moved);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    key(&mut view, "alt-up");
    assert_eq!(mixer(cx, &project), reordered);
}

#[gpui::test]
fn mixer_remove_requires_confirmation_and_preserves_a_new_draft(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);

    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-remove");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    click(&mut view, POST_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |title, cx| {
            title.set_value("Pending title", window, cx);
            cx.emit(gpui::component::input::InputEvent::Change);
        });
    });
    view.run_until_parked();
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(
            project
                .draft
                .as_ref()
                .unwrap()
                .title
                .read(cx)
                .value()
                .as_ref(),
            "Pending title"
        );
    });
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();

    click(&mut view, POST_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    let removed = mixer(cx, &project);
    assert_eq!(removed.channels[2].pre, before.channels[2].pre);
    assert!(removed.channels[2].post.is_empty());
    assert_history(cx, &project, true, Some("Remove Mixer Chain Entry"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}
