use super::{Kind, MultiLine, Span};
use crate::{
    Input,
    project::{Command, ProjectEditor},
    test_support,
    workbench::{
        PanelKey, Playback, Workbench,
        mixer_test::pan_audio::media_study,
        timeline::{Timeline, tests::click},
    },
};
use blue_data::project::KeyedTimelineGroup;
use gpui_kit::{
    self as gpui, App, Bounds, Entity, Modifiers, MouseButton::Left, Pixels, Point, TestAppContext,
    VisualTestContext, point, px, size,
};

const CLIP: &str = "timeline-clip-0-0-0";
const CLIP_TWO: &str = "timeline-clip-0-0-1";
const STEREO: &str = "timeline-clip-0-1-0";
const FIRST: &str = "timeline-block-0-0-0";
const SECOND: &str = "timeline-block-0-0-1";

fn mixed(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let directory = media_study();
    let file = directory.path().join("score.blue");
    let xml = std::fs::read_to_string(&file).unwrap()
        .replacen("<arrangement/>", r#"<arrangement><instrumentAssignment arrangementId="1" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument">
            <name>Test tone</name><instrumentText>aTone poscil 0.01, 440
outs aTone, aTone</instrumentText></instrument></instrumentAssignment></arrangement>"#, 1)
        .replacen(r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#, r#"
            <parameter name="Volume" uniqueId="mono-level" label="dB" min="-96" max="12"
              automationEnabled="true" value="-12" bdresolution="-1">
                <line version="2" min="-96" max="12" color="2153728"><points>0,-12 2,-12 4,-12 8,-12</points></line>
            </parameter><effectsChain bin="pre"/><effectsChain bin="post"/>"#, 1)
        .replace(r#"<track name="Mono" uniqueId="mono-track">"#,
            r#"<track name="Mono" uniqueId="mono-track" customHeight="100" automationSelectedIndex="0"><parameterId>mono-level</parameterId>"#)
        .replace(r#"<track name="Stereo" uniqueId="stereo-track">"#, r#"<track name="Stereo" uniqueId="stereo-track" customHeight="96">"#)
        .replacen("<startTime>0</startTime><duration>1</duration>", "<startTime>2</startTime><duration>1</duration>", 1)
        .replacen("</audioClip>", r#"</audioClip>
            <soundObject type="blue.soundObject.GenericScore"><name>First</name><startTime>4</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 0.1</score></soundObject>
            <audioClip><name>Second Mono clip</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>6</startTime><duration>1</duration><looping>false</looping></audioClip>
            <soundObject type="blue.soundObject.GenericScore"><name>Second</name><startTime>8</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 0.1</score></soundObject>"#, 1);
    std::fs::write(&file, xml).unwrap();
    test_support::init(cx);
    let (shell, view) = test_support::open(cx, Input::from(ProjectEditor::open(file, true)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("mixed Track not editable")
        };
        project.clone()
    });
    assert_eq!(
        cx.read(|cx| score(&project, cx)[0].layers[0].clips.len()),
        2
    );
    (directory, shell, project, view)
}

fn score(project: &Entity<ProjectEditor>, cx: &App) -> Vec<KeyedTimelineGroup> {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()
}

fn history(shell: &Entity<Workbench>, view: &mut VisualTestContext, command: Command<'_>) {
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(command, window, cx))
        });
    });
    view.run_until_parked();
}

fn bounds(view: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    view.debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
}

fn at(view: &mut VisualTestContext, beat: f32, row: usize) -> Point<Pixels> {
    let lane = bounds(
        view,
        if row == 0 {
            "timeline-lane-0-0"
        } else {
            "timeline-lane-0-1"
        },
    );
    point(lane.left() + px(beat * 100.), lane.center().y)
}

fn start(view: &mut VisualTestContext, from: Point<Pixels>, mods: Modifiers) {
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.run_until_parked();
}

fn end(view: &mut VisualTestContext, to: Point<Pixels>, mods: Modifiers) {
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
}

fn select(view: &mut VisualTestContext, left: f32, right: f32, shift: bool) {
    let from = at(view, left, 0);
    let to = at(view, right, 1);
    let mods = Modifiers {
        shift,
        ..Modifiers::default()
    };
    start(view, from, mods);
    view.simulate_mouse_move(to, Left, mods);
    end(view, to, mods);
}

fn selection<'a>(timeline: &Entity<Timeline>, cx: &'a App) -> &'a MultiLine {
    &timeline.read(cx).multi
}

#[gpui::test]
fn multi_line_moves_a_curve_and_shift_selected_mixed_placements_in_one_history_step(
    cx: &mut TestAppContext,
) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    let original = cx.read(|cx| score(&project, cx));
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let before = cx.read(revision);
    let points = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .automation_snapshot()
            .parameters
            .into_iter()
            .find(|p| p.id == "mono-level")
            .unwrap()
            .points
    };
    let old_points = cx.read(points);
    click(&mut view, "score-mode-multi-line");
    select(&mut view, 1., 6., false);
    cx.read(|cx| {
        let range = selection(&timeline, cx).selection.as_ref().unwrap();
        assert_eq!(range.rows.len(), 2);
        assert_eq!(range.rows[0].lines.len(), 1);
        assert!(range.rows[1].lines.is_empty());
        assert!(range.placements.is_empty());
    });

    // Create a new range by pressing outside the previous one.
    select(&mut view, 0.8, 6., true);
    assert_eq!(
        cx.read(|cx| selection(&timeline, cx)
            .selection
            .as_ref()
            .unwrap()
            .placements
            .len()),
        3
    );
    let mono = bounds(&mut view, CLIP);
    let stereo = bounds(&mut view, STEREO);
    let first = bounds(&mut view, FIRST);
    let edge_only = bounds(&mut view, CLIP_TWO);
    let excluded = bounds(&mut view, SECOND);
    let origin = at(&mut view, 3.5, 0);
    let preview = at(&mut view, 4.25, 0);
    let release = at(&mut view, 4.5, 0);
    let mods = Modifiers::default();
    start(&mut view, origin, mods);
    view.simulate_mouse_move(preview, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(revision), before);
    assert_eq!(cx.read(points), old_points);
    assert_eq!(bounds(&mut view, CLIP).left(), mono.left() + px(75.));
    assert_eq!(bounds(&mut view, STEREO).left(), stereo.left() + px(75.));
    assert_eq!(bounds(&mut view, FIRST).left(), first.left() + px(75.));
    assert_eq!(bounds(&mut view, CLIP_TWO), edge_only);
    assert_eq!(bounds(&mut view, SECOND), excluded);
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(0.5));
            cx.notify();
        })
    });
    end(&mut view, release, mods);
    assert_eq!(cx.read(revision), before + 1);
    let committed = cx.read(|cx| score(&project, cx));
    let new_points = cx.read(points);
    assert_ne!(new_points, old_points);
    assert_eq!(cx.read(|cx| player.read(cx).elapsed()), Some(0.5));
    assert_eq!(bounds(&mut view, CLIP).left(), mono.left() + px(100.));
    assert_eq!(bounds(&mut view, STEREO).left(), stereo.left() + px(100.));
    assert_eq!(bounds(&mut view, FIRST).left(), first.left() + px(100.));
    assert_eq!(bounds(&mut view, CLIP_TWO), edge_only);
    assert_eq!(
        committed[0].layers[0].clips[0].key,
        original[0].layers[0].clips[0].key
    );
    assert_eq!(
        committed[0].layers[0].clips[1].slot,
        original[0].layers[0].clips[1].slot
    );
    assert!(cx.read(|cx| {
        selection(&timeline, cx)
            .selection
            .as_ref()
            .is_some_and(|s| s.span.end == 7.)
    }));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Move Automation and Placements")
    );
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(|cx| score(&project, cx)), original);
    assert_eq!(cx.read(points), old_points);
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(|cx| score(&project, cx)), committed);
    assert_eq!(cx.read(points), new_points);
}

#[gpui::test]
fn multi_line_rejects_partial_scale_without_replacing_the_marquee(cx: &mut TestAppContext) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-multi-line");
    let original = cx.read(|cx| score(&project, cx));
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    select(&mut view, 2.5, 5.5, true);
    let from = at(&mut view, 5.5, 0);
    let to = at(&mut view, 6.5, 0);
    let mods = Modifiers::default();
    start(&mut view, from, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        let drag = selection(&timeline, cx).gesture.as_ref().unwrap();
        assert!(matches!(drag.kind, Kind::Scale(_)));
        assert!(drag.candidate.is_none());
    });
    end(&mut view, to, mods);
    assert_eq!(cx.read(|cx| score(&project, cx)), original);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
    assert_eq!(
        cx.read(|cx| selection(&timeline, cx).selection.as_ref().unwrap().span),
        Span::new(2.5, 5.5)
    );
}

#[gpui::test]
fn multi_line_floating_edge_scroll_reprojects_and_cancel_revokes_the_callback(
    cx: &mut TestAppContext,
) {
    let (_directory, shell, project, mut main) = mixed(cx);
    let (panel, timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        let panel = shell
            .pane_for(PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into();
        (panel, shell.timeline.clone().unwrap(), shell.player.clone())
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let child = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut view = VisualTestContext::from_window(child, cx);
    view.simulate_resize(size(px(850.), px(720.)));
    view.run_until_parked();
    click(&mut view, "score-mode-multi-line");
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let from = at(&mut view, 1., 0);
    let right = cx.read(|cx| timeline.read(cx).scroll.bounds().right()) - px(2.);
    start(&mut view, from, Modifiers::default());
    let edge = point(right, from.y);
    view.simulate_mouse_move(edge, Left, Modifiers::default());
    let (serial, first_span, before_scroll) = cx.read(|cx| {
        let view = timeline.read(cx);
        let drag = view.multi.gesture.as_ref().unwrap();
        (
            drag.serial,
            drag.selection.as_ref().unwrap().span,
            view.scroll.offset(),
        )
    });
    view.update(|window, cx| {
        timeline.update(cx, |view, cx| view.tick_multi_scroll(serial, window, cx));
    });
    let (offset, end_beat) = cx.read(|cx| {
        let view = timeline.read(cx);
        (
            view.scroll.offset(),
            view.multi
                .gesture
                .as_ref()
                .unwrap()
                .selection
                .as_ref()
                .unwrap()
                .span
                .end,
        )
    });
    assert!(offset.x < before_scroll.x);
    assert!(end_beat > first_span.end);
    main.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(0.5));
            cx.notify();
        })
    });
    view.simulate_keystrokes("escape");
    view.update(|window, cx| {
        timeline.update(cx, |view, cx| view.tick_multi_scroll(serial, window, cx));
    });
    end(&mut view, edge, Modifiers::default());
    assert!(!cx.read(|cx| selection(&timeline, cx).active()));
    assert_eq!(cx.read(|cx| timeline.read(cx).scroll.offset()), offset);
    assert_eq!(cx.read(|cx| player.read(cx).elapsed()), Some(0.5));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
}

#[gpui::test]
fn multi_line_exact_clip_edge_contact_at_120_percent_does_not_select_it(cx: &mut TestAppContext) {
    let (_directory, shell, _project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 120);
    click(&mut view, "score-mode-multi-line");

    // Actual laid-out edges can land on a half logical pixel at 2x.
    let clip_left = bounds(&mut view, CLIP).left();
    let last = bounds(&mut view, "timeline-lane-0-1").center().y;
    let first = bounds(&mut view, "timeline-lane-0-0").center().y;
    let mods = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    for (start_offset, end_offset, count) in [(40., 0., 0), (50., 1., 2)] {
        let from = point(clip_left - px(start_offset), first);
        let to = point(clip_left + px(end_offset), last);
        start(&mut view, from, mods);
        view.simulate_mouse_move(to, Left, mods);
        end(&mut view, to, mods);
        assert_eq!(
            cx.read(|cx| selection(&timeline, cx)
                .selection
                .as_ref()
                .unwrap()
                .placements
                .len()),
            count
        );
    }
}

#[gpui::test]
fn multi_line_stationary_mouse_up_after_snap_bypass_does_not_move_or_create_a_range(
    cx: &mut TestAppContext,
) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "timeline-snap-toggle");
    click(&mut view, "score-mode-multi-line");
    select(&mut view, 1., 5., true);
    let bypass = Modifiers {
        platform: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Modifiers::default()
    };
    let at_inside = at(&mut view, 3.35, 0);
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    start(&mut view, at_inside, bypass);
    end(&mut view, at_inside, Modifiers::default());
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
    assert_eq!(
        cx.read(|cx| selection(&timeline, cx).selection.as_ref().unwrap().span),
        Span::new(1., 5.)
    );

    let at_outside = at(&mut view, 0.35, 0);
    let to = point(at_outside.x, at(&mut view, 0.35, 1).y);
    start(&mut view, at_outside, bypass);
    end(&mut view, to, Modifiers::default());
    assert!(cx.read(|cx| selection(&timeline, cx).selection.is_none()));
}

#[gpui::test]
fn multi_line_edge_scale_clamps_to_five_unzoomed_pixels_at_100_and_120(cx: &mut TestAppContext) {
    let (_directory, shell, _project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-multi-line");
    let mods = Modifiers::default();
    for zoom in [100, 120] {
        if zoom == 120 {
            view.dispatch_action(crate::zoom::ZoomIn);
            view.dispatch_action(crate::zoom::ZoomIn);
            view.run_until_parked();
        }
        let beat_width = zoom as f32;
        let row0 = bounds(&mut view, "timeline-lane-0-0");
        let row1 = bounds(&mut view, "timeline-lane-0-1");
        let at = |beat, y| point(row0.left() + px(beat * beat_width), y);
        // Clear the prior selection with a blank click before drawing a new one.
        let far = at(0.25, row0.center().y);
        start(&mut view, far, mods);
        end(&mut view, far, mods);
        let from = at(1., row0.center().y);
        let to = at(4.5, row1.center().y);
        start(&mut view, from, mods);
        end(&mut view, to, mods);
        let right = at(4.5, row0.center().y);
        start(&mut view, right, mods);
        view.simulate_mouse_move(from, Left, mods);
        view.run_until_parked();
        let width = cx.read(|cx| {
            let drag = selection(&timeline, cx).gesture.as_ref().unwrap();
            let span = drag.candidate.as_ref().unwrap().destination;
            drag.frame.x(span.end) - drag.frame.x(span.start)
        });
        assert!((f32::from(width) - 5. * zoom as f32 / 100.).abs() < 0.001);
        view.simulate_keystrokes("escape");
        end(&mut view, from, mods);
    }
}

#[gpui::test]
fn multi_line_height_only_resize_cancels_the_captured_marquee(cx: &mut TestAppContext) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-multi-line");
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let from = at(&mut view, 1., 0);
    let to = at(&mut view, 5., 1);
    let mods = Modifiers::default();
    start(&mut view, from, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    assert!(cx.read(|cx| selection(&timeline, cx).active()));
    view.simulate_resize(size(px(1300.), px(850.)));
    view.run_until_parked();
    assert!(!cx.read(|cx| selection(&timeline, cx).active()));
    end(&mut view, to, mods);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
}

#[gpui::test]
fn multi_line_commits_both_scale_edges_and_keeps_the_same_mixed_targets(cx: &mut TestAppContext) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-multi-line");
    select(&mut view, 1., 5., true);
    let original = cx.read(|cx| score(&project, cx));
    let selected = cx.read(|cx| {
        selection(&timeline, cx)
            .selection
            .as_ref()
            .unwrap()
            .placements
            .clone()
    });
    let mods = Modifiers::default();
    for (from, to, expected_span, start_beat, duration) in [
        (5., 6., Span::new(1., 6.), 2.25, 1.25),
        (1., 0.5, Span::new(0.5, 6.), 1.875, 1.375),
    ] {
        let from = at(&mut view, from, 0);
        let to = at(&mut view, to, 0);
        start(&mut view, from, mods);
        view.simulate_mouse_move(to, Left, mods);
        end(&mut view, to, mods);
        cx.read(|cx| {
            let range = selection(&timeline, cx).selection.as_ref().unwrap();
            assert_eq!(range.span, expected_span);
            assert_eq!(range.placements, selected);
            let committed = score(&project, cx);
            let mono = &committed[0].layers[0].clips[0];
            assert_eq!(mono.start_beat, Some(start_beat));
            assert_eq!(mono.duration_beats, Some(duration));
            assert_eq!(mono.key, original[0].layers[0].clips[0].key);
            assert_eq!(
                committed[0].layers[0].clips[1],
                original[0].layers[0].clips[1]
            );
            assert_eq!(
                project.read(cx).history().unwrap().undo_label(),
                Some("Scale Automation and Placements")
            );
        });
    }
    let scaled = cx.read(|cx| score(&project, cx));
    history(&shell, &mut view, Command::Undo);
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(|cx| score(&project, cx)), original);
    history(&shell, &mut view, Command::Redo);
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(|cx| score(&project, cx)), scaled);
}

#[gpui::test]
fn multi_line_navigation_revokes_an_already_prepared_request_at_the_same_revision(
    cx: &mut TestAppContext,
) {
    let (_directory, shell, project, mut view) = mixed(cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-multi-line");
    select(&mut view, 1., 5., true);
    let from = at(&mut view, 3.5, 0);
    let to = at(&mut view, 4.5, 0);
    start(&mut view, from, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    let original = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    view.update(|window, cx| {
        timeline.update(cx, |timeline, cx| {
            let drag = timeline.multi.gesture.take().unwrap();
            let request = super::RangeRequest {
                patch: drag.candidate.unwrap().patch,
                selection: drag.selection.unwrap(),
                host: drag.frame.scope.host,
                frame: drag.frame,
                offset: drag.position,
                serial: drag.serial,
            };
            assert!(timeline.range_request_current(&request, window, cx));
            timeline.navigate(&super::super::Navigate::Ancestor(0), cx);
            assert!(!timeline.range_request_current(&request, window, cx));
        });
    });
    end(&mut view, to, Modifiers::default());
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        original
    );
}
