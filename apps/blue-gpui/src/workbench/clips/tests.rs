use super::{ClipsCellContent, ClipsSlot, PanelKey};
use crate::{
    project::Command,
    test_support::{SINE, open_score},
    workbench::Playback,
};
use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext};

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn clips_grid_authors_stops_and_score_text_through_history(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    let snapshot = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_snapshot()
            .unwrap()
    };
    assert!(cx.read(snapshot).tracks.is_empty());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    click(&mut view, "clips-add-track");
    click(&mut view, "clips-create-scene");
    click(&mut view, "clips-create-scene");
    let initial = cx.read(snapshot);
    assert_eq!(initial.tracks.len(), 1);
    assert_eq!(initial.scenes.len(), 2);

    click(&mut view, "clips-stop-0-0");
    assert!(matches!(
        cx.read(snapshot).scenes[0].cells[0].content,
        ClipsCellContent::Stop
    ));
    click(&mut view, "clips-slot-0-0");
    assert!(matches!(
        cx.read(snapshot).scenes[0].cells[0].content,
        ClipsCellContent::Stop
    ));

    let at = view.debug_bounds("clips-slot-1-0").unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-GenericScore");
    let populated = cx.read(snapshot);
    let ClipsCellContent::Clip { id, .. } = &populated.scenes[1].cells[0].content else {
        panic!()
    };
    let slot = ClipsSlot {
        scene_id: initial.scenes[1].id.clone(),
        group_id: initial.tracks[0].group_id.clone(),
        track_id: initial.tracks[0].track_id.clone(),
    };
    click(&mut view, "clips-slot-1-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("clips-edit-dialog").is_some());
    let original = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_clip_text(&slot, id)
            .unwrap()
            .to_owned()
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 1 550 0.2\n; clip text");
    click(&mut view, "clips-edit-save");
    let command = |view: &mut VisualTestContext, value| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(value, window, cx))
            })
        });
        view.run_until_parked();
    };
    let read_text = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_clip_text(&slot, id)
            .unwrap()
            .to_owned()
    };
    assert_eq!(cx.read(read_text), "i1 0 1 550 0.2\n; clip text");
    command(&mut view, Command::Undo);
    assert_eq!(cx.read(read_text), original);
    command(&mut view, Command::Redo);
    assert_eq!(cx.read(read_text), "i1 0 1 550 0.2\n; clip text");
    command(&mut view, Command::Save);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn clips_color_only_edit_preserves_legacy_whitespace_and_blocks_close_while_open(
    cx: &mut TestAppContext,
) {
    let xml = SINE.replace(
        "</blueData>",
        r##"<clips version="1"><scene id="historic" name="A&#9;B&#10;C" color="#404040"/></clips></blueData>"##,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-scene-body-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("clips-edit-dialog").is_some());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(!shell.should_close(window, cx));
            assert!(!shell.settle_frame_change(window, cx));
        });
    });
    click(&mut view, "clips-edit-color");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("#123456");
    click(&mut view, "clips-edit-save");
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        let clips = history.document().clips_snapshot().unwrap();
        assert_eq!(clips.scenes[0].name, "A\tB\nC");
        assert_eq!(clips.scenes[0].color, "#123456");
        assert!(!shell.read(cx).clips_modal.active());
    });
}
