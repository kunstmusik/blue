use super::{Field, MarkersPanel, ObjectTimeBase};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::PanelKey,
};
use gpui_kit as gpui;
use gpui_kit::{
    Entity, Modifiers, TestAppContext, VisualTestContext, component::input::InputEvent,
};

const CUES: &str = r#"<marker name="Cue" time="2"/><marker name="Cue" time="4"/>"#;

fn open(
    cx: &mut TestAppContext,
    editable: bool,
) -> (
    tempfile::TempDir,
    Entity<MarkersPanel>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let xml = SINE.replacen(
        "<score>",
        &format!("<markersList>{CUES}</markersList><score>"),
        1,
    );
    assert_ne!(xml, SINE, "fixture must contain the authored marker list");
    let (dir, shell, mut window) = open_score(cx, &xml, editable);
    window.simulate_keystrokes(PanelKey::Markers.shortcut().unwrap());
    window.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let panel = owner
                .pane_for(PanelKey::Markers, cx)
                .unwrap()
                .entity_id()
                .into();
            owner.resize_group(panel, Some(480.), window, cx);
        });
    });
    window.run_until_parked();
    assert!(window.debug_bounds("markers-panel").is_some());
    let (panel, project) = cx.read(|cx| {
        let panel = shell.read(cx).markers.clone().unwrap();
        let project = panel.read(cx).project.clone();
        (panel, project)
    });
    (dir, panel, project, window)
}

fn click(window: &mut VisualTestContext, selector: &'static str) {
    let point = window
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    window.simulate_click(point, Modifiers::default());
    window.run_until_parked();
}

fn field(
    window: &mut VisualTestContext,
    panel: &Entity<MarkersPanel>,
    selector: &'static str,
    text: &str,
) {
    click(window, selector);
    window.update(|window, cx| {
        let input = panel.read(cx).draft.as_ref().unwrap().input.clone();
        input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
            cx.emit(InputEvent::Change);
        });
    });
    window.run_until_parked();
}

#[gpui::test]
fn markers_rename_set_start_delete_and_replay_by_authored_row(cx: &mut TestAppContext) {
    let (dir, panel, project, mut window) = open(cx, true);
    field(&mut window, &panel, "markers-label-1", "  Arrival  ");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    click(&mut window, "markers-Start-1");
    click(&mut window, "markers-Del-0");
    cx.read(|cx| {
        let p = project.read(cx);
        let state = p.marker_state().unwrap();
        assert_eq!(state.markers.len(), 1);
        assert_eq!(state.markers[0].name, "Arrival");
        assert_eq!(p.transport().unwrap().patch.range.start, 4.);
        assert_eq!(p.transport().unwrap().patch.range.end, -1.);
        assert_eq!(p.history().unwrap().undo_label(), Some("Remove Marker"));
    });
    for _ in 0..3 {
        window.dispatch_action(crate::UndoProject);
        window.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        let state = p.marker_state().unwrap();
        assert_eq!(state.markers.len(), 2);
        assert_eq!(state.markers[1].name, "Cue");
        assert_eq!(p.transport().unwrap().patch.range.start, 0.);
        assert!(!p.history().unwrap().dirty());
    });
    for _ in 0..3 {
        window.dispatch_action(crate::RedoProject);
        window.run_until_parked();
    }
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    let path = dir.path().join("score.blue");
    let reopened = ProjectEditor::open(path, true);
    assert_eq!(reopened.marker_state().unwrap().markers[0].name, "Arrival");
    assert_eq!(reopened.transport().unwrap().patch.range.start, 4.);
}

#[gpui::test]
fn markers_invalid_time_stays_local_and_escape_preserves_redo(cx: &mut TestAppContext) {
    let (_dir, panel, project, mut window) = open(cx, true);
    field(&mut window, &panel, "markers-time-0", "2.5");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    field(&mut window, &panel, "markers-time-0", "two");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    assert!(window.debug_bounds("markers-error-0").is_some());
    cx.read(|cx| {
        assert!(panel.read(cx).dirty(cx));
        let project = project.read(cx);
        assert_eq!(project.marker_state().unwrap().markers[0].beat, Some(2.));
        assert_eq!(
            project.history().unwrap().redo_label(),
            Some("Set Marker Time")
        );
    });
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    assert!(window.debug_bounds("markers-error-0").is_none());
    window.dispatch_action(crate::RedoProject);
    window.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.marker_state().unwrap().markers[0].beat, Some(2.5));
        assert!(!panel.read(cx).dirty(cx));
    });
}

#[gpui::test]
fn reselecting_the_same_base_validates_pending_time(cx: &mut TestAppContext) {
    let (_dir, panel, project, mut window) = open(cx, true);
    for (text, expected, invalid) in [("2.5", 2.5, false), ("unfinished", 2.5, true)] {
        field(&mut window, &panel, "markers-time-0", text);
        click(&mut window, "markers-base-0");
        window.simulate_keystrokes("down enter");
        window.run_until_parked();
        cx.read(|cx| {
            let p = project.read(cx);
            let marker = &p.marker_state().unwrap().markers[0];
            assert_eq!(marker.beat, Some(expected));
            assert_eq!(marker.time_base, ObjectTimeBase::Beats);
            assert_eq!(panel.read(cx).dirty(cx), invalid);
        });
        assert_eq!(window.debug_bounds("markers-error-0").is_some(), invalid);
    }
}

#[gpui::test]
fn markers_combined_format_change_validates_old_field_and_ignores_a_stale_request(
    cx: &mut TestAppContext,
) {
    let (_dir, panel, project, mut window) = open(cx, true);
    field(&mut window, &panel, "markers-time-0", "2.5");
    let target = window.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.draft.as_ref().unwrap().field == Field::Time);
        panel.draft.as_ref().unwrap().target.clone()
    });
    click(&mut window, "markers-base-0");
    window.simulate_keystrokes("down down enter");
    window.run_until_parked();
    window.update(|_, cx| {
        panel.update(cx, |_, cx| cx.emit(super::Intent::Delete(target)));
    });
    window.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let state = p.marker_state().unwrap();
        assert_eq!(state.markers.len(), 2);
        assert_eq!(state.markers[0].beat, Some(2.5));
        assert_eq!(state.markers[0].time_base, ObjectTimeBase::Bbt);
        assert_eq!(p.history().unwrap().undo_label(), Some("Set Marker Time"));
    });
    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.marker_state().unwrap().markers[0].beat, Some(2.));
        assert_eq!(
            p.marker_state().unwrap().markers[0].time_base,
            ObjectTimeBase::Beats
        );
    });
}

#[gpui::test]
fn markers_smpte_display_edits_frames_without_persisting_the_format(cx: &mut TestAppContext) {
    let (_dir, panel, project, mut window) = open(cx, true);
    // First select SMPTE on a BEATS marker. Its serialized base becomes TIME.
    click(&mut window, "markers-base-0");
    window.simulate_keystrokes("down down down down down down down enter");
    window.run_until_parked();
    let time_revision = cx.read(|cx| {
        let p = project.read(cx);
        let state = p.marker_state().unwrap();
        assert_eq!(state.markers[0].time_base, ObjectTimeBase::Time);
        assert_eq!(panel.read(cx).rows[0].display_base, ObjectTimeBase::Smpte);
        state.revision
    });

    // Switching between the two presentations on a TIME marker is local.
    for (keys, base) in [
        ("down down down down down enter", ObjectTimeBase::Time),
        (
            "down down down down down down down enter",
            ObjectTimeBase::Smpte,
        ),
    ] {
        click(&mut window, "markers-base-0");
        window.simulate_keystrokes(keys);
        window.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                project.read(cx).marker_state().unwrap().revision,
                time_revision
            );
            assert_eq!(panel.read(cx).rows[0].display_base, base);
        });
    }

    field(&mut window, &panel, "markers-time-0", "00:00:00:02");
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let marker = &p.marker_state().unwrap().markers[0];
        assert_eq!(marker.time_base, ObjectTimeBase::Time);
        assert_eq!(marker.beat, Some(0.083));
        let row = &panel.read(cx).rows[0];
        assert_eq!(row.display_base, ObjectTimeBase::Smpte);
        assert_eq!(row.time, "00:00:00:02");
    });

    click(&mut window, "markers-Del-1");
    cx.read(|cx| {
        let row = &panel.read(cx).rows[0];
        assert_eq!(row.display_base, ObjectTimeBase::Time);
        assert_eq!(row.time, "0:00:00.083");
    });
}

#[gpui::test]
fn markers_lists_read_only_projects_and_supports_empty_projects(cx: &mut TestAppContext) {
    let (_dir, panel, project, mut window) = open(cx, false);
    assert!(window.debug_bounds("markers-row-0").is_some());
    click(&mut window, "markers-label-0");
    click(&mut window, "markers-Del-0");
    cx.read(|cx| {
        assert!(panel.read(cx).draft.is_none());
        assert_eq!(project.read(cx).marker_state().unwrap().markers.len(), 2);
    });

    let (_dir, _, mut empty) = open_score(cx, SINE, true);
    empty.simulate_keystrokes(PanelKey::Markers.shortcut().unwrap());
    empty.run_until_parked();
    assert!(empty.debug_bounds("markers-panel").is_some());
    assert!(empty.debug_bounds("markers-empty").is_some());
}
