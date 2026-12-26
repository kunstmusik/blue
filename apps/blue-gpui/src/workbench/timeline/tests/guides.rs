use super::{SECOND, TARGETS, click, open_group, setup, zoom_score};
use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, point, px};

#[gpui::test]
fn scrolled_tempo_and_placement_guides_agree_with_pointer_and_history(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<score>",
        r#"<score>
        <timeState><snapEnabled>true</snapEnabled><snapValue>SIXTEENTH</snapValue></timeState>
        <timeContext><tempoMap><enabled>true</enabled><visible>true</visible>
        <tempoPoint beat="0" tempo="120" curve="CONSTANT"/>
        <tempoPoint beat="2" tempo="60" curve="CONSTANT"/>
        </tempoMap></timeContext>"#,
        1,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let probe = super::super::guides::Probe::default();
    let patch = |cx: &gpui::App| project.read(cx).transport().unwrap().patch.clone();
    let before = cx.read(patch);
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.guide_probe = Some(probe.clone());
            t.scroll.set_offset(point(px(-3575.), px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    let graph = view.debug_bounds("timeline-tempo-graph").unwrap();
    let viewport = cx.read(|cx| timeline.read(cx).scroll.bounds());
    assert!(graph.left() < viewport.left() - px(3500.));
    // Beat 37.25, deliberately away from an axis tick.
    let x = graph.left() + px(3725.);
    let position = point(x, graph.center().y);
    assert!(probe.borrow().iter().any(|q| q.contains(&position)));
    assert!(
        probe
            .borrow()
            .iter()
            .any(|q| q.left() == x && q.top() >= viewport.top())
    );
    assert_eq!(cx.read(patch), before);
    view.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(patch), before);
    view.simulate_click(position, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(patch).revision, before.revision + 1);
    cx.read(|cx| {
        let points = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing()
            .unwrap()
            .tempo_points;
        assert_eq!(points.last().unwrap().beat, 37.25);
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    click(&mut view, "timeline-snap-toggle");
    probe.borrow_mut().clear();
    view.update(|_, cx| timeline.update(cx, |_, cx| cx.notify()));
    view.run_until_parked();
    assert!(probe.borrow().is_empty());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!probe.borrow().is_empty());
}

#[gpui::test]
fn nested_placements_keep_their_local_snap_scale(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>SIXTEENTH</snapValue></timeState>",
        1,
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    open_group(&mut view, SECOND);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let probe = super::super::guides::Probe::default();
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.guide_probe = Some(probe.clone());
            cx.notify();
        })
    });
    view.run_until_parked();
    let gap = || probe.borrow()[1].left() - probe.borrow()[0].left();
    let original = gap();
    assert!(original >= px(8.));
    probe.borrow_mut().clear();
    zoom_score(&mut view, true);
    assert_eq!(gap(), original * 2.);
}

#[gpui::test]
fn creation_and_paste_hit_projected_guides_but_floor_before_them(cx: &mut TestAppContext) {
    for (step, tempo, scroll, pixel, expected, previous) in [
        ("ONE_SECOND", 96, 240., 480., 4.8, 3.2),
        ("HUNDRED_MS", 60, 15.75, 30., 0.3, 0.2),
        ("QUARTER_TRIPLET", 60, 0., 100. / 3., 1. / 3., 0.),
    ] {
        let xml = TARGETS.replacen(
            "<score>",
            &format!(
                r#"<score><timeState><snapEnabled>true</snapEnabled><snapValue>{step}</snapValue></timeState>
                <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="{tempo}" curve="CONSTANT"/></tempoMap></timeContext>"#
            ),
            1,
        );
        let (_dir, shell, project, mut view) = setup(cx, &xml);
        let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
        let probe = super::super::guides::Probe::default();
        view.update(|_, cx| {
            timeline.update(cx, |t, cx| {
                t.guide_probe = Some(probe.clone());
                t.scroll.set_offset(point(px(-scroll), px(0.)));
                cx.notify();
            })
        });
        view.run_until_parked();
        view.update(|window, cx| {
            let t = timeline.read(cx);
            let transport = project.read(cx).transport().unwrap();
            let axis = super::Axis::new(std::iter::empty(), 0, Some(transport));
            assert_eq!(axis.pixels_per_beat(), 100.);
            let x = window.pixel_snap(
                t.scroll.bounds().left() + window.pixel_snap(t.scroll.offset().x) + px(pixel),
            );
            assert!(probe.borrow().iter().any(|line| line.left() == x));
            for (pointer, target) in [(x, expected), (x - px(1.), previous)] {
                let start = t.creation_beat(axis, transport, pointer, window);
                assert!((start - target).abs() < 1e-12, "{step}: {start}");
                let paste = t
                    .paste_point(axis, "layer".into(), pointer, window, cx)
                    .unwrap();
                assert_eq!(paste.start, start);
            }
        });
    }
}

#[gpui::test]
fn fractional_app_zoom_keeps_a_guide_on_the_left_edge(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>",
        1,
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    for _ in 0..3 {
        view.dispatch_action(crate::zoom::ZoomIn);
        view.run_until_parked();
    }
    assert_eq!(cx.read(crate::zoom::percent), 130);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let probe = super::super::guides::Probe::default();
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.guide_probe = Some(probe.clone());
            t.scroll.set_offset(point(px(-650.), px(0.)));
            cx.notify();
        })
    });
    view.run_until_parked();
    let edge = cx.read(|cx| timeline.read(cx).scroll.bounds().left());
    assert!(probe.borrow().iter().any(|line| line.left() == edge));
    assert!(
        probe
            .borrow()
            .iter()
            .any(|line| line.left() == edge + px(130.))
    );
}
