use super::{Playback, ProjectEditor, click, show};
use crate::test_support::open_score;
use blue_data::project::BsbInterface;
use gpui_kit::{self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext, point, px};

const STUDY: &str = include_str!("../../../../../rust/fixtures/bsb-controls.blue");
const NAME: &str = "bsb-preset-name";
const CANCEL: &str = "bsb-preset-cancel";
const ADD: &str = "Add BlueSynthBuilder preset";
const UPDATE: &str = "Update BlueSynthBuilder preset";
const RECALL: &str = "Recall BlueSynthBuilder preset";
const RENAME: &str = "Rename BlueSynthBuilder preset entry";

fn setup(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<ProjectEditor>, VisualTestContext) {
    let (dir, shell, mut view) = open_score(cx, STUDY, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        project.clone()
    });
    (dir, project, view)
}

fn interface(project: &ProjectEditor) -> BsbInterface {
    project
        .history()
        .unwrap()
        .document()
        .bsb_interface(&project.instruments()[0].id)
        .unwrap()
}

fn assert_history(
    project: &ProjectEditor,
    expected: &BsbInterface,
    undo: Option<&str>,
    dirty: bool,
) {
    assert_eq!(&interface(project), expected);
    let history = project.history().unwrap();
    assert_eq!(history.undo_label(), undo);
    assert_eq!(history.dirty(), dirty);
}

fn preset_menu(view: &mut VisualTestContext, action: &'static str) {
    click(view, "bsb-presets");
    click(view, action);
}

fn name_entry(view: &mut VisualTestContext, name: &str) {
    assert!(view.debug_bounds(NAME).is_some());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(name);
    view.run_until_parked();
}

fn soft_settings(project: &ProjectEditor) -> String {
    project
        .history()
        .unwrap()
        .document()
        .export_bsb_preset(&project.instruments()[0].id, &[0, 0])
        .unwrap()
}

#[gpui::test]
fn add_preset_cancels_or_captures_the_current_interface_in_one_history_entry(
    cx: &mut TestAppContext,
) {
    let (_dir, project, mut view) = setup(cx);
    let before = cx.read(|cx| interface(project.read(cx)));
    assert_eq!(before.selected_preset_id.as_deref(), Some("soft"));
    preset_menu(&mut view, "bsb-preset-add");
    name_entry(&mut view, "Cancelled");
    click(&mut view, CANCEL);
    assert!(view.debug_bounds(NAME).is_none());
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));

    preset_menu(&mut view, "bsb-preset-add");
    name_entry(&mut view, "Sound Check");
    click(&mut view, "bsb-preset-ok");
    assert!(view.debug_bounds(NAME).is_none());
    let created = cx.read(|cx| {
        let project = project.read(cx);
        let created = interface(project);
        let history = project.history().unwrap();
        assert_eq!(history.undo_label(), Some(ADD));
        assert!(history.dirty());
        assert!(!created.preset_modified);
        assert_eq!(created.widgets, before.widgets);
        let id = created.selected_preset_id.as_deref().unwrap();
        assert!(!before.presets.iter().any(|preset| preset.id == id));
        let tree = created.preset_tree.as_ref().unwrap();
        let [dynamics, entry] = tree.children.as_slice() else {
            panic!("expected Dynamics and the new root preset");
        };
        assert_eq!(dynamics, &before.preset_tree.as_ref().unwrap().children[0]);
        assert_eq!(entry.name, "Sound Check");
        assert_eq!(entry.preset_id.as_deref(), Some(id));
        let capture = history
            .document()
            .export_bsb_preset(&project.instruments()[0].id, &[1])
            .unwrap();
        assert!(capture.contains(r#"<setting name="gain">ver2:0.25</setting>"#));
        created
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &created, Some(ADD), true));
}

#[gpui::test]
fn updating_modified_soft_saves_new_gain_and_undo_restores_its_old_capture(
    cx: &mut TestAppContext,
) {
    let (dir, project, mut view) = setup(cx);
    let old_capture = cx.read(|cx| soft_settings(project.read(cx)));
    assert!(old_capture.contains(r#"<setting name="gain">ver2:0.25</setting>"#));

    let canvas = view.debug_bounds("bsb-performance").unwrap();
    let knob_top = canvas.origin + point(px(53.), px(66.));
    view.simulate_click(knob_top, Modifiers::none());
    view.run_until_parked();
    let modified = cx.read(|cx| {
        let project = project.read(cx);
        let value = interface(project);
        assert_eq!(value.selected_preset_id.as_deref(), Some("soft"));
        assert!(value.preset_modified);
        assert!(project.csd().unwrap().contains("gk_blue_auto0 init 0.5"));
        assert_eq!(soft_settings(project), old_capture);
        value
    });

    click(&mut view, "bsb-preset-update");
    let mut updated = modified.clone();
    updated.preset_modified = false;
    let new_capture = cx.read(|cx| {
        let project = project.read(cx);
        assert_history(project, &updated, Some(UPDATE), true);
        let capture = soft_settings(project);
        assert!(capture.contains(r#"<setting name="gain">ver2:0.5</setting>"#));
        capture
    });

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &updated, Some(UPDATE), false));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(interface(&reopened), updated);
    assert_eq!(soft_settings(&reopened), new_capture);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_history(
            project,
            &modified,
            Some("Change BlueSynthBuilder control"),
            true,
        );
        assert_eq!(soft_settings(project), old_capture);
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_history(project, &updated, Some(UPDATE), false);
        assert_eq!(soft_settings(project), new_capture);
    });
}

#[gpui::test]
fn recalling_nested_preset_updates_realtime_and_disk_values_through_save_and_history(
    cx: &mut TestAppContext,
) {
    let (dir, project, mut view) = setup(cx);
    let generated = |project: &ProjectEditor| {
        let realtime = project.csd().unwrap();
        let disk = project.history().unwrap().document().to_disk_csd().unwrap();
        (realtime, disk)
    };
    let assert_gain = |csd: &str, initializer: &str| {
        assert!(csd.lines().any(|line| line.trim() == initializer));
        assert!(
            csd.lines()
                .any(|line| line.trim() == "aTone poscil 0.16 * gk_blue_auto0, 440")
        );
    };
    let (before, original) = cx.read(|cx| {
        let project = project.read(cx);
        (interface(project), generated(project))
    });
    for csd in [original.0.as_ref(), original.1.as_str()] {
        assert_gain(csd, "gk_blue_auto0 init 0.25");
    }

    preset_menu(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "bsb-presets-manager-close");
    let (recalled, after) = cx.read(|cx| {
        let project = project.read(cx);
        let recalled = interface(project);
        assert_eq!(recalled.selected_preset_id.as_deref(), Some("loud"));
        assert!(!recalled.preset_modified);
        assert_history(project, &recalled, Some(RECALL), true);
        (recalled, generated(project))
    });
    for csd in [after.0.as_ref(), after.1.as_str()] {
        assert_gain(csd, "gk_blue_auto0 init 0.5");
        assert!(csd.contains("; other controls 0.75 0.75 0.75 0.25 2 "));
    }

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(interface(&reopened), recalled);
    assert_eq!(generated(&reopened), after);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_history(project, &before, None, true);
        assert_eq!(generated(project), original);
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_history(project, &recalled, Some(RECALL), false);
        assert_eq!(generated(project), after);
    });
}

#[gpui::test]
fn manager_renames_the_confirmed_nested_preset_and_preserves_its_id(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = setup(cx);
    let before = cx.read(|cx| interface(project.read(cx)));
    preset_menu(&mut view, "bsb-preset-manage");
    assert!(view.debug_bounds("bsb-presets-manager").is_some());
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Presets Manager");

    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes("f2");
    view.run_until_parked();
    name_entry(&mut view, "Cancelled");
    click(&mut view, CANCEL);
    assert!(view.debug_bounds(NAME).is_none());
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));

    view.simulate_keystrokes("f2");
    view.run_until_parked();
    name_entry(&mut view, "Bright");
    click(&mut view, "bsb-preset-confirm");
    assert!(view.debug_bounds(NAME).is_none());
    assert!(view.debug_bounds("bsb-preset-row-0-1").is_some());

    let mut renamed = before.clone();
    let loud = &mut renamed.preset_tree.as_mut().unwrap().children[0].children[1];
    assert_eq!(loud.preset_id.as_deref(), Some("loud"));
    loud.name = "Bright".into();
    let flat = renamed.presets.iter_mut().find(|p| p.id == "loud").unwrap();
    flat.name = "Bright".into();
    assert_eq!(flat.path.last().map(String::as_str), Some("Loud"));
    *flat.path.last_mut().unwrap() = "Bright".into();
    cx.read(|cx| assert_history(project.read(cx), &renamed, Some(RENAME), true));

    click(&mut view, "bsb-presets-manager-close");
    assert!(view.debug_bounds("bsb-presets-manager").is_none());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &renamed, Some(RENAME), true));
}
#[gpui::test]
fn add_folder_rejects_blank_names_and_dismisses_on_leaving_orchestra(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    view.update(|window, _| window.activate_window());
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    });
    let before = cx.read(|cx| interface(project.read(cx)));
    preset_menu(&mut view, "bsb-preset-folder");
    name_entry(&mut view, "   ");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(NAME).is_some());
    name_entry(&mut view, "Stale");
    view.update(|window, cx| {
        let score = shell.read(cx).groups[0].1[0].entity_id().into();
        shell.update(cx, |s, cx| s.show_panel(score, window, cx));
    });
    view.run_until_parked();
    show(&mut view, &shell);
    assert!(view.debug_bounds(NAME).is_none());
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));

    preset_menu(&mut view, "bsb-preset-folder");
    name_entry(&mut view, "  Factory  ");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(NAME).is_none());
    cx.read(|cx| {
        let project = project.read(cx);
        let tree = interface(project).preset_tree.unwrap();
        assert_eq!(tree.children[1].name, "Factory");
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Add BlueSynthBuilder preset folder")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
}

#[gpui::test]
fn manager_preserves_the_root_name_and_pastes_a_detached_copy(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = setup(cx);
    let before = cx.read(|cx| interface(project.read(cx)));
    preset_menu(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-root");
    view.simulate_keystrokes("f2");
    view.run_until_parked();
    name_entry(&mut view, "Library");
    click(&mut view, "bsb-preset-confirm");
    let renamed = cx.read(|cx| interface(project.read(cx)));
    assert_eq!(renamed.preset_tree.as_ref().unwrap().name, "Library");

    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-x"
    } else {
        "ctrl-x"
    });
    view.run_until_parked();
    click(&mut view, "bsb-preset-cancel");
    cx.read(|cx| assert_history(project.read(cx), &renamed, Some(RENAME), true));
    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-x"
    } else {
        "ctrl-x"
    });
    view.run_until_parked();
    click(&mut view, "bsb-preset-confirm");
    assert_eq!(cx.read(|cx| interface(project.read(cx)).presets.len()), 1);
    click(&mut view, "bsb-preset-row-root");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    });
    view.run_until_parked();
    let after = cx.read(|cx| interface(project.read(cx)));
    let root = after.preset_tree.unwrap();
    assert_eq!(root.children[1].name, "Loud");
    assert_ne!(root.children[1].preset_id.as_deref(), Some("loud"));
    assert_eq!(after.selected_preset_id, before.selected_preset_id);

    click(&mut view, "bsb-presets-manager-close");
    for _ in 0..3 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
}
#[gpui::test]
fn refused_preset_cut_keeps_the_previously_copied_entry(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = setup(cx);
    let before = cx.read(|cx| interface(project.read(cx)));
    preset_menu(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-0-0");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    view.run_until_parked();
    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-x"
    } else {
        "ctrl-x"
    });
    view.run_until_parked();
    // Another frame changes its score draft after the confirmation opens.
    view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |e, cx| e.set_value("i1 0 1 320", window, cx));
    });
    view.run_until_parked();
    click(&mut view, "bsb-preset-confirm");
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Finish editing the project text")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    click(&mut view, "bsb-presets-manager-close");
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    preset_menu(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-root");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    });
    view.run_until_parked();
    let tree = cx.read(|cx| interface(project.read(cx)).preset_tree.unwrap());
    assert_eq!(tree.children[1].name, "Soft");
}

#[gpui::test]
fn manager_drag_moves_one_preset_to_the_root_and_undo_restores_selection(cx: &mut TestAppContext) {
    use gpui_kit::MouseButton;
    let (_dir, project, mut view) = setup(cx);
    let before = cx.read(|cx| interface(project.read(cx)));
    preset_menu(&mut view, "bsb-preset-manage");
    let from = view.debug_bounds("bsb-preset-row-0-0").unwrap().center();
    let to = view.debug_bounds("bsb-preset-row-root").unwrap().center();
    view.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(
        from + point(px(9.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    view.run_until_parked();
    view.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    view.run_until_parked();
    view.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        let after = interface(project);
        let tree = after.preset_tree.unwrap();
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.children[1].preset_id.as_deref(), Some("soft"));
        assert_eq!(after.selected_preset_id, before.selected_preset_id);
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Move BlueSynthBuilder preset entry")
        );
    });
    click(&mut view, "bsb-presets-manager-close");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
}
