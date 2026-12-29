use super::{
    App, Entity, Modifiers, Playback, ProjectEditor, SHIFT, TestAppContext, VisualTestContext,
    Workbench,
};
use crate::{Input, test_support};
use blue_data::project::KeyedTimelineClip;
use gpui_kit::{self as gpui, Bounds, MouseButton::Left, Pixels, Point, point, px, size};

const CLIP: &str = "timeline-clip-0-0-0";

fn open_track(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    open_track_with_rows(cx, "", "")
}

fn open_track_with_rows(
    cx: &mut TestAppContext,
    extra_tracks: &str,
    extra_groups: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    open_snapped_track(cx, extra_tracks, extra_groups, "BEAT")
}

fn open_snapped_track(
    cx: &mut TestAppContext,
    extra_tracks: &str,
    extra_groups: &str,
    snap: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let xml = test_support::TRACK_MEDIA
        .replace("</tracks>", &format!("{extra_tracks}</tracks>"))
        .replace("</score>", &format!("{extra_groups}</score>"))
        .replace("<fileStart>", "<audioDuration>1</audioDuration><fileStart>")
        .replace("<renderStartTime>1.25</renderStartTime><renderEndTime>1.625</renderEndTime>", "")
        .replacen(
            "<score trackLayerMuteSoloMode=\"audio\">",
            &format!(
                r#"<score trackLayerMuteSoloMode="audio"><timeState><snapEnabled>true</snapEnabled><snapValue>{snap}</snapValue></timeState>"#
            ),
            1,
        );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("score.blue");
    std::fs::write(&file, xml).unwrap();
    test_support::write_track_wave(&dir.path().join("source.wav"), 4096, -4096);
    test_support::init(cx);
    let (shell, view) = test_support::open(cx, Input::from(ProjectEditor::open(file, true)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("Track project should open as an editable project");
        };
        project.clone()
    });
    (dir, shell, project, view)
}

fn clip(project: &Entity<ProjectEditor>, cx: &App) -> KeyedTimelineClip {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()[0]
        .layers[0]
        .clips[0]
        .clone()
}

fn bar(view: &mut VisualTestContext) -> Bounds<Pixels> {
    view.debug_bounds(CLIP).expect("visible Track clip")
}

fn drag(
    view: &mut VisualTestContext,
    from: Point<Pixels>,
    dx: f32,
    modifiers: Modifiers,
) -> Point<Pixels> {
    let to = from + point(px(dx), px(0.));
    view.simulate_mouse_move(from, None, modifiers);
    view.simulate_mouse_down(from, Left, modifiers);
    view.simulate_mouse_move(to, Left, modifiers);
    view.run_until_parked();
    to
}

fn release(view: &mut VisualTestContext, at: Point<Pixels>, modifiers: Modifiers) {
    view.simulate_mouse_up(at, Left, modifiers);
    view.run_until_parked();
}

fn close_to(actual: Pixels, expected: Pixels) {
    assert!(
        (actual - expected).abs() <= px(1.),
        "{actual:?} vs {expected:?}"
    );
}

#[gpui::test]
fn selecting_track_clip_routes_audition_and_reveals_editor_without_editing(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = open_track(cx);
    let key = cx.read(|cx| clip(&project, cx).key.to_opaque_id());
    let pos = bar(&mut view).center();
    view.simulate_click(pos, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.selected_track_clip(), Some(key.as_str()));
        assert!(editor.inspected_object().is_none() && editor.score_selection().is_empty());
        assert!(!editor.history().unwrap().dirty());
        // This session has no audio root.
        assert!(!shell.read(cx).can_audition(cx));
        assert!(shell.read(cx).score_panel_visible(cx));
    });
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    view.simulate_click(
        point(lane.left() + px(260.), lane.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).selected_track_clip().is_none());
        assert!(!shell.read(cx).can_audition(cx));
    });
}

#[gpui::test]
fn audio_clip_drag_previews_then_commits_release_once_and_undoes(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = open_track(cx);
    let state = |cx: &App| clip(&project, cx);
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let original = cx.read(state);
    let initial_revision = cx.read(revision);
    let before = bar(&mut view);
    let from = before.center();
    let modifiers = Modifiers::default();

    drag(&mut view, from, 57., modifiers);
    let preview = bar(&mut view);
    close_to(preview.left(), before.left() + px(100.));
    assert_eq!(preview.size.width, before.size.width);
    assert_eq!(cx.read(state), original);
    assert_eq!(cx.read(revision), initial_revision);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    // Mouse up can arrive at a different coordinate than the last mouse move.
    let end = from + point(px(160.), px(0.));
    release(&mut view, end, modifiers);
    release(&mut view, end, modifiers);
    close_to(bar(&mut view).left(), before.left() + px(200.));
    let moved = cx.read(state);
    assert_eq!(moved.key, original.key);
    assert_eq!(moved.slot, original.slot);
    assert_eq!(moved.start_beat, Some(3.));
    assert_eq!(moved.duration_beats, original.duration_beats);
    assert_eq!(moved.media, original.media);
    assert_eq!(cx.read(revision), initial_revision + 1);
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Move Audio Clip"));
        assert!(history.dirty());
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), original);
    assert_eq!(bar(&mut view), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), moved);
    assert_eq!(cx.read(revision), initial_revision + 3);
}

#[gpui::test]
fn selected_audio_clip_trim_and_fade_handles_preview_and_undo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = open_track(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| clip(&project, cx);
    let original = cx.read(state);
    let key = original.key.to_opaque_id();
    let before = bar(&mut view);

    super::click(&mut view, CLIP);
    let left_handle = point(before.left() + px(2.), before.center().y);
    let end = drag(&mut view, left_handle, 25., SHIFT);
    let trimmed = bar(&mut view);
    close_to(trimmed.left(), before.left() + px(25.));
    close_to(trimmed.right(), before.right());
    assert_eq!(cx.read(state), original);
    release(&mut view, end, SHIFT);

    let after_trim = cx.read(state);
    assert_eq!(after_trim.key, original.key);
    assert!((after_trim.start_beat.unwrap() - 1.25).abs() < 1e-6);
    assert!((after_trim.duration_beats.unwrap() - 0.5).abs() < 1e-6);
    assert!(after_trim.media.source_start_seconds > original.media.source_start_seconds);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Trim Audio Clip")
    );

    super::click(&mut view, CLIP);
    // The zero-length fade starts just inside the full-height trim handle.
    let fade_handle = point(trimmed.left() + px(8.), trimmed.top() + px(4.));
    let end = drag(&mut view, fade_handle, 12.5, SHIFT);
    let fade = cx.read(|cx| {
        let (bounds, media) = timeline.read(cx).audio_preview(&key).expect("fade preview");
        assert_eq!(Some(bounds.0), after_trim.start_beat);
        assert_eq!(Some(bounds.1), after_trim.duration_beats);
        media.fade_in_seconds
    });
    assert!(fade > 0.);
    assert_eq!(cx.read(state), after_trim);
    assert_eq!(bar(&mut view), trimmed);
    release(&mut view, end, SHIFT);
    let faded = cx.read(state);
    assert_eq!(faded.media.fade_in_seconds, fade);
    assert_eq!(
        faded.media.fade_out_seconds,
        after_trim.media.fade_out_seconds
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Edit Audio Clip Fade In")
    );

    view.dispatch_action(crate::UndoProject);
    assert_eq!(cx.read(state), after_trim);
    view.dispatch_action(crate::UndoProject);
    assert_eq!(cx.read(state), original);
    view.dispatch_action(crate::RedoProject);
    view.dispatch_action(crate::RedoProject);
    assert_eq!(cx.read(state), faded);
}

#[gpui::test]
fn interrupted_audio_clip_drag_leaves_canonical_state_and_redo_intact(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = open_track(cx);
    let state = |cx: &App| clip(&project, cx);
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let original = cx.read(state);
    let before = bar(&mut view);

    let end = drag(&mut view, before.center(), 50., SHIFT);
    release(&mut view, end, SHIFT);
    let moved = cx.read(state);
    assert_ne!(moved, original);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(revision);
    for reason in ["escape", "blur", "outside"] {
        let end = drag(&mut view, before.center(), 50., SHIFT);
        assert_ne!(bar(&mut view), before, "{reason}");
        let end = match reason {
            "escape" => {
                view.simulate_keystrokes("escape");
                end
            }
            "blur" => {
                view.update(|window, cx| window.blur(cx));
                end
            }
            _ => point(px(2.), px(2.)),
        };
        release(&mut view, end, SHIFT);
        assert_eq!(bar(&mut view), before, "{reason}");
        assert_eq!(cx.read(state), original, "{reason}");
        assert_eq!(cx.read(revision), undone, "{reason}");
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(history.redo_label(), Some("Move Audio Clip"));
        });
    }
    view.dispatch_action(crate::RedoProject);
    assert_eq!(cx.read(state), moved);
}

#[gpui::test]
fn playback_follow_waits_for_audio_clip_drag_to_end(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = open_track(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let (player, scroll, seconds) = cx.read(|cx| {
        let timeline = timeline.read(cx);
        (
            timeline.player.clone(),
            timeline.scroll.clone(),
            project.read(cx).transport().unwrap().seconds_at(24.),
        )
    });
    let original = cx.read(|cx| clip(&project, cx));
    let before = bar(&mut view);
    let end = drag(&mut view, before.center(), 50., SHIFT);
    let preview = bar(&mut view);
    assert_ne!(preview, before);
    let offset = scroll.offset();

    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(seconds));
            cx.notify();
        });
    });
    view.run_until_parked();
    assert_eq!(scroll.offset(), offset);
    assert_eq!(bar(&mut view), preview);

    view.simulate_keystrokes("escape");
    release(&mut view, end, SHIFT);
    assert!(scroll.offset().x < offset.x);
    assert_eq!(cx.read(|cx| clip(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn audio_clip_body_drag_between_tracks_previews_and_replays_without_retargeting(
    cx: &mut TestAppContext,
) {
    const OTHER: &str = "timeline-clip-0-1-0";
    let (_dir, _, project, mut view) = open_track_with_rows(
        cx,
        r#"<track name="Destination" uniqueId="destination-track"/>"#,
        r#"<soundObject type="blue.soundObject.PolyObject">
            <name>Ordinary score</name><startTime>0</startTime><subjectiveDuration>8</subjectiveDuration>
            <soundLayer name="Phrases"/>
        </soundObject>"#,
    );
    let committed = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
            .remove(0)
    };
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let original = cx.read(committed);
    let first_revision = cx.read(revision);
    let key = original.layers[0].clips[0].key.to_opaque_id();
    let origin = bar(&mut view).center();
    let destination_row = view.debug_bounds("timeline-lane-0-1").unwrap();
    let destination = point(origin.x, destination_row.center().y);
    let modifiers = Modifiers::default();
    let begin = |view: &mut VisualTestContext| {
        view.simulate_mouse_move(origin, None, modifiers);
        view.simulate_mouse_down(origin, Left, modifiers);
        view.simulate_mouse_move(destination, Left, modifiers);
        view.run_until_parked();
        let preview = view
            .debug_bounds(OTHER)
            .expect("visible destination preview");
        assert!(destination_row.contains(&preview.center()));
        assert!(view.debug_bounds(CLIP).is_none());
    };

    begin(&mut view);
    assert_eq!(cx.read(committed), original);
    assert_eq!(cx.read(revision), first_revision);
    release(&mut view, destination, modifiers);
    let moved = cx.read(committed);
    assert!(moved.layers[0].clips.is_empty());
    let mut expected = original.layers[0].clips[0].clone();
    expected.slot = 0;
    assert_eq!(moved.layers[1].clips, [expected]);
    assert_eq!(cx.read(revision), first_revision + 1);
    cx.read(|cx| {
        assert_eq!(project.read(cx).selected_track_clip(), Some(key.as_str()));
        assert_eq!(
            project.read(cx).history().unwrap().undo_label(),
            Some("Move Audio Clip")
        );
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(committed), original);
    let undone_revision = cx.read(revision);
    assert_eq!(
        cx.read(|cx| project.read(cx).selected_track_clip().map(str::to_owned)),
        Some(key.clone())
    );
    begin(&mut view);
    view.simulate_keystrokes("escape");
    release(&mut view, destination, modifiers);
    assert!(view.debug_bounds(OTHER).is_none());
    assert_eq!(cx.read(committed), original);
    assert_eq!(cx.read(revision), undone_revision);

    begin(&mut view);
    let invalid = point(
        origin.x,
        view.debug_bounds("timeline-lane-1-0").unwrap().center().y,
    );
    view.simulate_mouse_move(invalid, Left, modifiers);
    view.run_until_parked();
    assert!(view.debug_bounds(OTHER).is_none());
    release(&mut view, invalid, modifiers);
    assert_eq!(cx.read(committed), original);
    assert_eq!(cx.read(revision), undone_revision);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(committed), moved);
    assert_eq!(
        cx.read(|cx| project.read(cx).selected_track_clip().map(str::to_owned)),
        Some(key)
    );
}

#[gpui::test]
fn sample_snap_moves_a_track_clip_on_the_project_clock(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = open_snapped_track(cx, "", "", "SAMPLE");
    let original = cx.read(|cx| clip(&project, cx));
    let before = bar(&mut view);
    // At 100 px/beat the pointer lands at sample 75460.8. Nearest
    // sample, floor and nearest millisecond all give different answers.
    let modifiers = Modifiers::default();
    let to = drag(&mut view, before.center(), 57.21, modifiers);
    close_to(bar(&mut view).left(), before.left() + px(57.21));
    assert_eq!(cx.read(|cx| clip(&project, cx)), original);
    release(&mut view, to, modifiers);
    let moved = cx.read(|cx| clip(&project, cx));
    let start = moved.start_beat.unwrap();
    assert!((start - 75461. / 48000.).abs() < 1e-10, "{start}");
    assert_eq!(moved.key, original.key);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| clip(&project, cx)), original);
}
