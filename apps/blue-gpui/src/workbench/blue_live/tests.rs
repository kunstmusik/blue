use super::{document, repeat_interval, space::Grid};
use crate::{
    project::Command,
    test_support::open_score,
    workbench::{PanelKey, Playback},
};
use gpui_kit::{self as gpui, App, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use std::time::Duration;

const PROJECT: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[test]
fn repeat_period_uses_quarter_note_beats_and_virtual_grid_limits_work() {
    assert_eq!(repeat_interval(60, 4), Some(Duration::from_secs(4)));
    assert_eq!(repeat_interval(120, 1), Some(Duration::from_millis(500)));
    assert_eq!(repeat_interval(0, 1), None);
    assert_eq!(repeat_interval(301, 1), None);
    assert_eq!(repeat_interval(120, 257), None);

    let snapshot = blue_data::project::BlueLiveSnapshot {
        document: "grid".into(),
        revision: 0,
        columns: 500,
        rows: 700,
        cells: Vec::new(),
        sets: Vec::new(),
        tempo: 60,
        repeat: 4,
        repeat_enabled: false,
        live_code_text: String::new(),
    };
    let grid = Grid::new(
        &snapshot,
        size(px(680.), px(400.)),
        point(px(-731.), px(-2000.)),
        px(16.),
    );
    assert!(grid.columns.start > 0 && grid.columns.len() < 15);
    assert!(grid.rows.start > 0 && grid.rows.len() < 22);
}

#[gpui::test]
fn blue_live_authors_score_and_code_through_project_history(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            project
        })
    });
    view.run_until_parked();
    let state = |cx: &App| document(&project, cx).unwrap().blue_live().unwrap();
    assert!(cx.read(state).cells.is_empty());
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let id = cx.read(state).cells[0].id.clone();

    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("blue-live-score-editor").is_some());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 0.25 440 0.1");
    click(&mut view, "blue-live-cell-0-1");
    assert!(view.debug_bounds("blue-live-score-editor").is_some());
    click(&mut view, "blue-live-apply-text");
    assert_eq!(
        cx.read(state).cells[0].score_text.as_deref(),
        Some("i1 0 0.25 440 0.1")
    );
    click(&mut view, "blue-live-revert-text");

    click(&mut view, "blue-live-set-add");
    assert_eq!(cx.read(state).sets[0].name, "Set 1");

    click(&mut view, "blue-live-tab-Live Code");
    assert!(view.debug_bounds("blue-live-code-editor").is_some());
    view.simulate_input("; Live code survives a tab switch");
    view.run_until_parked();
    let port = crate::engine::input::Port::default();
    let _worker = crate::engine::input::Performer::new(port.clone());
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, _| {
            player.set_test_input_port(Some(port.clone()))
        })
    });
    view.simulate_keystrokes("ctrl-enter");
    view.run_until_parked();
    assert_eq!(
        port.take_test_evaluation(),
        Some((
            blue_host::engine::EvaluationLanguage::Orchestra,
            "; Live code survives a tab switch".into()
        ))
    );
    view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.set_test_input_port(None))
    });
    click(&mut view, "blue-live-tab-Live Space");
    assert!(cx.read(state).live_code_text.is_empty());
    click(&mut view, "blue-live-tab-Live Code");
    click(&mut view, "blue-live-apply-text");
    assert_eq!(
        cx.read(state).live_code_text,
        "; Live code survives a tab switch"
    );

    let command = |view: &mut VisualTestContext, command| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(command, window, cx));
            })
        });
        view.run_until_parked();
    };
    command(&mut view, Command::Undo);
    assert!(cx.read(state).live_code_text.is_empty());
    command(&mut view, Command::Redo);
    let committed = cx.read(state);
    assert_eq!(
        committed.live_code_text,
        "; Live code survives a tab switch"
    );
    assert_eq!(committed.cells[0].id, id);
    command(&mut view, Command::Save);
    let path = cx.read(|cx| project.read(cx).path().unwrap().to_path_buf());
    let reopened = crate::project::ProjectEditor::open(path, true);
    let reopened = reopened.history().unwrap().document().blue_live().unwrap();
    assert_eq!(reopened.live_code_text, committed.live_code_text);
    assert_eq!(reopened.cells[0].score_text, committed.cells[0].score_text);
    assert_eq!(reopened.sets[0].name, "Set 1");
}

#[gpui::test]
fn live_code_completion_tracks_unrelated_project_undo(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-set-add");
    click(&mut view, "blue-live-tab-Live Code");
    let input = cx.read(|cx| panel.read(cx).code.as_ref().unwrap().input.clone());
    view.simulate_keystrokes("ctrl-space");
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).completion_menu_state().open));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(panel.read(cx).code.as_ref().unwrap().input, input);
        assert!(!input.read(cx).completion_menu_state().open);
    });
}

#[gpui::test]
fn tempo_blur_after_undo_preserves_the_redo_branch(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    let value = |cx: &App| panel.read(cx).controls.values(cx)[0].to_string();
    let original = cx.read(value);
    click(&mut view, "blue-live-tempo");
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("83");
    view.run_until_parked();
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    click(&mut view, "blue-live-cell-0-0");
    assert_eq!(cx.read(value), "83");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(value), original);
    click(&mut view, "blue-live-tempo");
    click(&mut view, "blue-live-cell-0-0");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Redo, window, cx));
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(value), "83");
}
