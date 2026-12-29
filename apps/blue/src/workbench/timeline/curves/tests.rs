use super::{ScoreMode, geometry::CurveSpace, readout};
use crate::workbench::timeline::Axis;
use blue_data::project::AutomationParameter;
use blue_data::project::ProjectDocument;
use gpui_kit as gpui;
use gpui_kit::{App, Bounds, Modifiers, Point, TestAppContext, VisualTestContext, point, px, size};

const STUDY: &str = include_str!("../../../../../../rust/fixtures/mixer-insert-study.blue");
const ID: &str = "master-pre-gain";

pub(in crate::workbench::timeline) fn automation_xml(curve: &str, resolution: &str) -> String {
    STUDY.replace(
        r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1"/>"#,
        &format!(r#"<parameter name="gain" label="dB" uniqueId="{ID}" min="0" max="1" value="0.25" bdresolution="{resolution}" curve="{curve}" automationEnabled="true">
        <line version="2" min="0" max="1" color="2153728"><points>0,0.25 2,1 2,0.25 4,0.5</points></line></parameter>"#),
    ).replace(
        r#"<soundLayer name="Layer 1">"#,
        &format!(r#"<soundLayer name="Layer 1" customHeight="140" automationSelectedIndex="0"><parameterId>{ID}</parameterId>"#),
    )
}

fn line(curve: &str, resolution: &str) -> AutomationParameter {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&automation_xml(curve, resolution), "study.blue", "geometry");
    assert!(report.ok, "{report:?}");
    doc.automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == ID)
        .unwrap()
}

fn space(left: f32, right: f32) -> CurveSpace {
    let axis = Axis {
        first: 0.,
        interval: 1.,
        spacing: 4.,
        ticks: 100,
        header: 10.,
        max_zoom_factor: 1.,
        ruler_horizon: 100.,
    };
    let row = Bounds::new(Point::default(), size(px(6400.), px(110.)));
    let visible = Bounds::new(point(px(left), px(0.)), size(px(right - left), px(110.)));
    CurveSpace::new(axis, row, visible, px(16.))
}

#[test]
fn disabled_authored_assignment_still_has_a_visible_curve() {
    let xml = automation_xml("LINEAR", "-1")
        .replace("automationEnabled=\"true\"", "automationEnabled=\"false\"");
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "study.blue", "disabled");
    assert!(report.ok, "{report:?}");
    let catalog = super::Catalog::new(doc.automation_snapshot(), &doc.keyed_score_timeline());
    let lines = catalog.curve_rows().next().unwrap().1;
    assert_eq!(lines.len(), 1);
    assert!(lines[0].selected);
    assert!(!lines[0].parameter.enabled);
    let visible = space(0., 300.).geometry(&lines[0].parameter, true);
    assert_eq!(visible.handles.len(), 4);
    assert!(!visible.stroke.is_empty());
}

#[test]
fn handles_retain_original_point_identity_at_both_sides_of_clip() {
    let line = line("LINEAR", "-1");
    let full = space(0., 300.).geometry(&line, true);
    let visible = space(128., 178.).geometry(&line, true);
    assert_eq!(
        visible
            .handles
            .iter()
            .map(|point| point.index)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(visible.handles[0].center, full.handles[1].center);
    assert_eq!(visible.handles[1].center, full.handles[2].center);
    let at_edge = |geometry: super::geometry::Geometry| {
        geometry
            .stroke
            .into_iter()
            .filter(|p| p.x == px(128.))
            .collect::<Vec<_>>()
    };
    let jump = [point(px(128.), px(5.)), point(px(128.), px(80.))];
    assert_eq!(at_edge(visible), jump);
    assert_eq!(at_edge(space(96., 128.).geometry(&line, true)), jump);
    assert_eq!(at_edge(space(129., 175.).geometry(&line, true)), jump);
    let tail = space(300., 320.).geometry(&line, false);
    assert_eq!(
        tail.stroke,
        [point(px(298.), px(55.)), point(px(322.), px(55.))]
    );
}

#[test]
fn nonlinear_segments_follow_portable_curve_at_pixel_boundaries() {
    let step = line("STEP", "-1");
    let visible = space(64., 128.).geometry(&step, false);
    assert_eq!(
        visible
            .stroke
            .iter()
            .copied()
            .filter(|p| p.x == px(128.))
            .collect::<Vec<_>>(),
        [
            point(px(128.), px(80.)),
            point(px(128.), px(5.)),
            point(px(128.), px(80.)),
        ]
    );
    for (curve, resolution) in [
        ("EXPONENTIAL", "-1"),
        ("LINEAR", "0.125"),
        ("EXPONENTIAL", "0.125"),
    ] {
        let line = line(curve, resolution);
        let visible = space(20., 100.).geometry(&line, false);
        for x in 20..=100 {
            let expected = 5.
                + (1.
                    - line.evaluation_curve().between(
                        line.points[0],
                        line.points[1],
                        f64::from(x) / 64.,
                    ))
                    * 100.;
            let x = px(x as f32);
            let path = &visible.stroke;
            let end = path.partition_point(|p| p.x <= x);
            let p = path[end - 1];
            let value = if p.x == x {
                p.y
            } else {
                let q = path[end];
                p.y + (q.y - p.y) * ((x - p.x) / (q.x - p.x))
            };
            assert!(
                (f64::from(f32::from(value)) - expected).abs() < 0.002,
                "{curve}/{resolution}: {x:?} {value:?} != {expected}"
            );
        }
        assert!(visible.stroke.len() <= 81 * 3);
    }
}

#[test]
fn quantized_jump_keeps_both_sides_when_it_lies_at_a_clip_edge() {
    let line = line("LINEAR", "0.125");
    let edge = |left, right| {
        space(left, right)
            .geometry(&line, false)
            .stroke
            .into_iter()
            .filter(|p| (px(63.75)..=px(64.25)).contains(&p.x))
            .collect::<Vec<_>>()
    };
    let full = edge(0., 100.);
    assert_eq!(full, [point(px(64.), px(55.)), point(px(64.), px(42.5))]);
    assert_eq!(edge(64., 100.), full);
    assert_eq!(edge(20., 64.), full);
}

#[test]
fn sizing_work_uses_visible_interval_even_for_a_large_line_and_fine_resolution() {
    let mut line = line("LINEAR", "0.000000000000001");
    line.points = (0..100_000)
        .map(|index| (f64::from(index), f64::from(index % 2)))
        .collect();
    let visible = space(10., 85.).geometry(&line, true);
    assert_eq!(
        visible.handles.iter().map(|p| p.index).collect::<Vec<_>>(),
        [1]
    );
    assert!(visible.stroke.len() <= 3 * 80 + 4);
}

#[test]
fn readout_flips_at_bottom_right_and_clamps_at_both_left_edges() {
    let viewport = size(px(200.), px(200.));
    let label = size(px(65.), px(32.));
    let gap = px(7.);
    assert_eq!(
        readout::readout_origin(point(px(197.), px(194.)), label, viewport, gap),
        point(px(125.), px(162.))
    );
    assert_eq!(
        readout::readout_origin(point(px(0.), px(0.)), label, viewport, gap),
        point(px(7.), px(0.))
    );
    assert_eq!(readout::coordinate(-6.496062992134), "-6.4960629921");
    assert_eq!(readout::coordinate(-0.), "0");
    assert_eq!(readout::value_text(1.25, ""), "y: 1.25");
    assert_eq!(
        readout::value_text(1.25, "dB\r\nFS\rA\nB"),
        "y: 1.25 dB FS A B"
    );
}

#[gpui::test]
fn timeline_line_modes_suspend_placement_in_docked_and_floating_score(cx: &mut TestAppContext) {
    use crate::workbench::PanelKey;
    use crate::workbench::timeline::tests::{click, setup};
    use gpui_kit::MouseButton::{Left, Right};

    let (_dir, shell, project, mut main) = setup(cx, STUDY);
    let (panel, timeline) = cx.read(|cx| {
        let shell = shell.read(cx);
        (
            shell
                .pane_for(PanelKey::Score, cx)
                .unwrap()
                .entity_id()
                .into(),
            shell.timeline.clone().unwrap(),
        )
    });
    let first = "timeline-block-0-0-0";
    let row = "timeline-lane-0-0";
    let mods = Modifiers::default();
    let primary = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    click(&mut main, first);
    main.update(|window, cx| window.focus(&timeline.read(cx).surface_focus(), cx));
    main.simulate_keystrokes(&format!("{primary}-c"));
    main.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
    let before = cx.read(revision);
    let selected = cx.read(|cx| project.read(cx).score_selection().to_vec());
    assert_eq!(selected.len(), 1);

    click(&mut main, "score-mode-single-line");
    for floating in [false, true] {
        let mut child;
        let view = if floating {
            main.update(|window, cx| {
                shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
            });
            main.run_until_parked();
            let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
            child = VisualTestContext::from_window(host, cx);
            child.run_until_parked();
            &mut child
        } else {
            &mut main
        };
        for (selector, mode) in [
            ("score-mode-single-line", ScoreMode::SingleLine),
            ("score-mode-multi-line", ScoreMode::MultiLine),
        ] {
            click(view, selector);
            assert_eq!(cx.read(|cx| timeline.read(cx).curves.mode), mode);
            view.update(|window, cx| window.focus(&timeline.read(cx).surface_focus(), cx));
            let block = view.debug_bounds(first).unwrap();
            let lane = view.debug_bounds(row).unwrap();
            let from = block.center();
            let to = from + point(px(100.), px(0.));
            view.simulate_mouse_down(from, Left, mods);
            view.simulate_mouse_move(to, Left, mods);
            view.simulate_mouse_up(to, Left, mods);
            for position in [from, to] {
                view.simulate_mouse_down(position, Right, mods);
                view.simulate_mouse_up(position, Right, mods);
                view.run_until_parked();
                assert!(cx.read(|cx| timeline.read(cx).structure_popup.is_none()));
            }
            view.simulate_click(lane.origin + point(px(145.), px(18.)), mods);
            view.simulate_keystrokes(&format!("{primary}-c {primary}-x {primary}-v backspace"));
            view.run_until_parked();
            assert_eq!(cx.read(revision), before);
            assert_eq!(
                cx.read(|cx| project.read(cx).score_selection().to_vec()),
                selected
            );
            assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
            assert_eq!(view.debug_bounds(first).unwrap(), block);
        }
        click(view, "score-mode-score");
        click(view, first);
        view.update(|window, cx| window.focus(&timeline.read(cx).surface_focus(), cx));
        view.simulate_keystrokes(&format!("{primary}-c"));
        view.run_until_parked();
        assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
        if !floating {
            click(view, "score-mode-single-line");
        } else {
            view.simulate_keystrokes("backspace");
            view.run_until_parked();
            assert_eq!(cx.read(revision), before + 1);
            assert!(view.debug_bounds(first).is_none());
        }
    }
}

#[gpui::test]
fn hovering_a_visible_handle_reads_its_original_point_and_clears_when_removed(
    cx: &mut TestAppContext,
) {
    use crate::workbench::timeline::tests::{click, setup};
    use blue_data::project::{AutomationEdit, ProjectOperation};

    let xml = automation_xml("LINEAR", "-1").replace("label=\"dB\"", "label=\"dB&#10;FS\"");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|window, _| window.activate_window());
    click(&mut view, "score-mode-single-line");
    let handle = cx.read(|cx| {
        let timeline = timeline.read(cx);
        let cache = timeline.curves.cache.borrow();
        let drawing = cache.rows.values().next().unwrap();
        let handle = drawing.paths[0]
            .geometry
            .handles
            .iter()
            .find(|p| p.index == 2)
            .unwrap();
        drawing.origin + handle.center
    });
    let hovered = |cx: &App| timeline.read(cx).curves.hovered.get();
    view.simulate_mouse_move(handle, None, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(hovered), Some(2));
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let snapshot = doc.automation_snapshot();
        let parameter = snapshot.parameters.iter().find(|p| p.id == ID).unwrap();
        let patch = doc.automation_patch(
            snapshot.layers[0].id.clone(),
            AutomationEdit::Remove {
                owner: parameter.owner.clone(),
                id: parameter.id.clone(),
            },
        );
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(
                ProjectOperation::Automation(patch).into(),
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    assert_eq!(cx.read(hovered), None);
    assert!(cx.read(|cx| timeline.read(cx).curves.cache.borrow().rows.is_empty()));
}
