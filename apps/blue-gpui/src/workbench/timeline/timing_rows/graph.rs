use super::{
    Axis, ScoreTimingView, TEMPO_GRAPH_HEIGHT, TempoPoint, Timeline, Transport, TransportPatch,
    timing_track,
};
use crate::style::{palette, unit};
use crate::workbench::timeline::drag::{DragGuard, DragSpace};
use blue_data::{project::ScoreTimingEdit, time::Curve};
use gpui_kit::{prelude::FluentBuilder, *};
use std::rc::Rc;

const BPM_MIN: f64 = 30.;
const BPM_MAX: f64 = 240.;
const PAD: f32 = 2.5;
const POINT_GAP: f64 = 0.001;

pub(super) struct TempoDrag {
    base: TransportPatch,
    pub(super) space: DragSpace,
    bounds: Bounds<Pixels>,
    host: AnyWindowHandle,
    root: EntityId,
    anchor: Point<Pixels>,
    original: TempoPoint,
    preview: TempoPoint,
    index: Option<usize>,
    moved: bool,
    _guard: DragGuard,
}

impl Timeline {
    pub(super) fn tempo_graph_label() -> Div {
        div()
            .flex_none()
            .w_full()
            .h(rems(TEMPO_GRAPH_HEIGHT))
            .bg(rgb(palette::SURFACE))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
    }

    pub(super) fn tempo_graph_track(
        &self,
        axis: Axis,
        transport: &Transport,
        view: &Rc<ScoreTimingView>,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = view.tempo_enabled;
        let map = view.clone();
        let measured = self.timing_rows.graph_bounds.clone();
        let preview = self
            .timing_rows
            .drag
            .as_ref()
            .map(|drag| (drag.index, drag.preview));
        let rem = self.timing_rows.drag.as_ref().map(|drag| drag.space.rem);
        let base = transport.patch.clone();
        let graph = timing_track(axis)
            .debug_selector(|| "timeline-tempo-graph".into())
            .bg(rgb(palette::CANVAS))
            .child(
                canvas(
                    move |bounds, _, _| {
                        measured.set(bounds);
                    },
                    move |bounds, (), window, _| {
                        let rem = rem.unwrap_or_else(|| window.rem_size());
                        paint_graph(
                            &map.tempo_points,
                            preview,
                            axis,
                            rem,
                            bounds,
                            enabled,
                            window,
                        );
                    },
                )
                .size_full(),
            )
            .when(editable && enabled, |graph| {
                graph
                    .track_focus(&self.timing_rows.focus)
                    .cursor_crosshair()
                    .on_key_down(cx.listener(|timeline, event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape" && timeline.timing_rows.drag.is_some() {
                            timeline.cancel_tempo_drag(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |timeline, event, window, cx| {
                            timeline.begin_tempo_drag(axis, &base, event, window, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|timeline, event: &MouseMoveEvent, window, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            timeline.preview_tempo_drag(
                                event.position,
                                event.modifiers,
                                window,
                                cx,
                            );
                        } else {
                            timeline.cancel_tempo_drag(cx);
                        }
                    }))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|timeline, _, _, cx| {
                            timeline.cancel_tempo_drag(cx);
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|timeline, event: &MouseUpEvent, window, cx| {
                            timeline.preview_tempo_drag(
                                event.position,
                                event.modifiers,
                                window,
                                cx,
                            );
                            timeline.release_tempo_drag(window, cx);
                        }),
                    )
            });
        div()
            .flex()
            .flex_none()
            .w(rems(axis.width()))
            .h(rems(TEMPO_GRAPH_HEIGHT))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .child(graph)
    }

    fn begin_tempo_drag(
        &mut self,
        axis: Axis,
        base: &TransportPatch,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.timing_rows.graph_bounds.get();
        let Some(root) = crate::window_content_id(window, cx) else {
            return;
        };
        if !bounds.contains(&event.position)
            || !self.current_timing(base, cx)
            || self.inline_draft_blocked(cx)
        {
            return;
        }
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        if !view.tempo_enabled || !view.tempo_row_visible || !view.tempo_visible {
            return;
        }
        let rem = window.rem_size();
        let index = hit(&view.tempo_points, event.position, bounds, axis, rem);
        let original = index.map_or_else(
            || {
                let t = self.project.read(cx).transport().unwrap();
                TempoPoint {
                    beat: snapped_beat(
                        raw_beat(bounds, axis, rem, event.position.x),
                        t,
                        axis,
                        event.modifiers.shift,
                    ),
                    bpm: bpm_at(bounds, rem, event.position.y),
                    curve: Curve::Constant,
                }
            },
            |index| view.tempo_points[index],
        );
        window.focus(&self.timing_rows.focus, cx);
        self.timing_rows.drag = Some(TempoDrag {
            base: base.clone(),
            space: DragSpace { axis, rem },
            bounds,
            host: window.window_handle(),
            root,
            anchor: event.position,
            original,
            preview: original,
            index,
            moved: false,
            _guard: DragGuard::new(&self.timing_rows.focus, window, cx, Self::cancel_tempo_drag),
        });
        cx.notify();
    }

    fn preview_tempo_drag(
        &mut self,
        pointer: Point<Pixels>,
        modifiers: Modifiers,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = &self.timing_rows.drag else {
            return;
        };
        if !self.timing_drag_current(drag, window, cx) || !drag.bounds.contains(&pointer) {
            self.cancel_tempo_drag(cx);
            return;
        }
        let Some(t) = self.project.read(cx).transport() else {
            return;
        };
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let delta = pointer - drag.anchor;
        let moved =
            drag.moved || drag.space.past_threshold(delta.x) || drag.space.past_threshold(delta.y);
        if !moved {
            return;
        }
        let lock_axis = modifiers.control || modifiers.platform;
        let freeze_beat = lock_axis && delta.x.abs() < delta.y.abs();
        let freeze_bpm = lock_axis && !freeze_beat;
        let raw = raw_beat(drag.bounds, drag.space.axis, drag.space.rem, pointer.x);
        let beat = if freeze_beat {
            drag.original.beat
        } else {
            snapped_beat(raw, t, drag.space.axis, modifiers.shift)
        };
        let bpm = if freeze_bpm {
            drag.original.bpm
        } else {
            bpm_at(drag.bounds, drag.space.rem, pointer.y)
        };
        let preview = adjusted_point(&view.tempo_points, drag.index, drag.original, beat, bpm);
        let drag = self.timing_rows.drag.as_mut().unwrap();
        drag.moved = moved;
        if drag.preview != preview {
            drag.preview = preview;
            cx.notify();
        }
    }

    fn release_tempo_drag(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(drag) = self.timing_rows.drag.take() else {
            return;
        };
        cx.notify();
        if !self.timing_drag_current(&drag, window, cx) {
            return;
        }
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let mut points = view.tempo_points.clone();
        match drag.index {
            Some(index) if drag.moved && drag.preview != drag.original => {
                points[index] = drag.preview;
            }
            None if can_insert(&points, drag.preview.beat) => {
                points.insert(
                    points.partition_point(|p| p.beat < drag.preview.beat),
                    drag.preview,
                );
            }
            _ => return,
        }
        self.publish_timing(
            &drag.base,
            ScoreTimingEdit::ReplaceTempo { points },
            window,
            cx,
        );
    }

    fn timing_drag_current(&self, drag: &TempoDrag, window: &Window, cx: &App) -> bool {
        drag.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(drag.root)
            && self.current_timing(&drag.base, cx)
            && self
                .timing_rows
                .view
                .as_ref()
                .is_some_and(|v| v.tempo_enabled && v.tempo_visible && v.tempo_row_visible)
            && drag.bounds == self.timing_rows.graph_bounds.get()
            && drag
                .space
                .matches(window.rem_size(), self.header_width(window))
    }

    pub(in crate::workbench::timeline) fn invalidate_tempo_drag(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .timing_rows
            .drag
            .as_ref()
            .is_some_and(|drag| !self.timing_drag_current(drag, window, cx))
        {
            self.cancel_tempo_drag(cx);
        }
    }

    pub(in crate::workbench) fn cancel_tempo_drag(&mut self, cx: &mut Context<Self>) {
        if self.timing_rows.drag.take().is_some() {
            cx.notify();
        }
    }
}

pub(super) fn snapped_beat(raw: f64, transport: &Transport, axis: Axis, bypass: bool) -> f64 {
    let beat = if bypass {
        raw
    } else {
        transport.snap_beat_at_scale(raw, axis.pixels_per_beat())
    };
    beat.clamp(0., axis.beat(axis.width()).max(0.))
}

fn can_insert(points: &[TempoPoint], beat: f64) -> bool {
    points.iter().all(|p| (p.beat - beat).abs() >= POINT_GAP)
}

fn adjusted_point(
    points: &[TempoPoint],
    index: Option<usize>,
    original: TempoPoint,
    beat: f64,
    bpm: f64,
) -> TempoPoint {
    let beat = match index {
        Some(0) => original.beat,
        Some(index) => {
            let left = points[index - 1].beat + POINT_GAP;
            let right = points
                .get(index + 1)
                .map_or(f64::MAX, |p| p.beat - POINT_GAP);
            if left <= right {
                beat.clamp(left, right)
            } else {
                original.beat
            }
        }
        None => beat,
    };
    TempoPoint {
        beat,
        bpm,
        curve: original.curve,
    }
}

fn raw_beat(bounds: Bounds<Pixels>, axis: Axis, rem: Pixels, x: Pixels) -> f64 {
    axis.beat((x - bounds.left()) / rem).max(0.)
}

fn y_for_bpm(bpm: f64) -> f32 {
    let height = 80. - 2. * PAD;
    let fraction = ((BPM_MAX - bpm) / (BPM_MAX - BPM_MIN)).clamp(0., 1.);
    PAD + fraction as f32 * height
}

fn bpm_at(bounds: Bounds<Pixels>, rem: Pixels, y: Pixels) -> f64 {
    let height = 80. - 2. * PAD;
    let offset = f64::from((y - bounds.top()) / rem) * f64::from(crate::style::BASE_REM);
    let fraction = ((offset - f64::from(PAD)) / f64::from(height)).clamp(0., 1.);
    BPM_MAX - fraction * (BPM_MAX - BPM_MIN)
}

fn center(point: TempoPoint, bounds: Bounds<Pixels>, axis: Axis, rem: Pixels) -> Point<Pixels> {
    gpui_kit::point(
        bounds.left() + rem * axis.x(point.beat),
        bounds.top() + unit(y_for_bpm(point.bpm)).to_pixels(rem),
    )
}

fn hit(
    points: &[TempoPoint],
    pointer: Point<Pixels>,
    bounds: Bounds<Pixels>,
    axis: Axis,
    rem: Pixels,
) -> Option<usize> {
    let radius = f32::from(unit(7.).to_pixels(rem));
    points
        .iter()
        .enumerate()
        .filter_map(|(index, &point)| {
            let delta = center(point, bounds, axis, rem) - pointer;
            let dist = f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2);
            (dist <= radius.powi(2)).then_some((dist, index))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, index)| index)
}

fn paint_graph(
    points: &[TempoPoint],
    preview: Option<(Option<usize>, TempoPoint)>,
    axis: Axis,
    rem: Pixels,
    bounds: Bounds<Pixels>,
    enabled: bool,
    window: &mut Window,
) {
    let clip = bounds.intersect(&window.content_mask().bounds);
    if clip.size.width <= px(0.) || clip.size.height <= px(0.) {
        return;
    }
    // TempoLineView uses a fixed green independent of selection colors.
    let color = rgb(if enabled {
        palette::TEMPO_CURVE
    } else {
        palette::TEMPO_CURVE_DISABLED
    });
    let points = points.iter().copied().enumerate().map(|(index, point)| {
        preview
            .filter(|(target, _)| *target == Some(index))
            .map_or(point, |(_, point)| point)
    });
    let mut path = PathBuilder::stroke(unit(2.).to_pixels(rem));
    let mut previous: Option<(TempoPoint, Point<Pixels>)> = None;
    let step = rem * axis.spacing;
    let first_grid = ((clip.left() - bounds.left()) / step).floor().max(0.) as usize;
    let last_grid = (((clip.right() - bounds.left()) / step).ceil() as usize).min(axis.ticks);
    for tick in first_grid..=last_grid {
        let x = bounds.left() + step * tick as f32;
        window.paint_quad(fill(
            Bounds::new(point(x, clip.top()), size(px(1.), clip.size.height)),
            rgb(palette::GRID_LINE),
        ));
    }
    for value in points.clone() {
        let at = center(value, bounds, axis, rem);
        if let Some((last, position)) = previous {
            if last.curve == Curve::Constant {
                path.line_to(point(at.x, position.y));
            }
            path.line_to(at);
        } else {
            path.move_to(point(bounds.left(), at.y));
            path.line_to(at);
        }
        previous = Some((value, at));
    }
    if let Some((_, tail)) = previous {
        path.line_to(point(bounds.right(), tail.y));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
    let radius = unit(3.5).to_pixels(rem);
    for (index, value) in points.enumerate() {
        let at = center(value, bounds, axis, rem);
        if !clip.contains(&at) {
            continue;
        }
        let active = preview.is_some_and(|(target, _)| target == Some(index));
        paint_handle(at, radius, active, color, window);
    }
    if let Some((None, value)) = preview {
        let at = center(value, bounds, axis, rem);
        if clip.contains(&at) {
            paint_handle(at, radius, true, color, window);
        }
    }
}

fn paint_handle(
    center: Point<Pixels>,
    radius: Pixels,
    active: bool,
    color: Rgba,
    window: &mut Window,
) {
    let edge = if active {
        rgb(palette::TEMPO_POINT_ACTIVE_EDGE)
    } else {
        color
    };
    let bounds = Bounds::new(
        center - point(radius, radius),
        size(radius * 2., radius * 2.),
    );
    window.paint_quad(fill(bounds, edge).corner_radii(radius));
    let inner = radius * 0.65;
    let bounds = Bounds::new(center - point(inner, inner), size(inner * 2., inner * 2.));
    window.paint_quad(fill(bounds, rgb(palette::TEMPO_POINT_FILL)).corner_radii(inner));
}

#[cfg(test)]
mod tests {
    use super::{BPM_MAX, BPM_MIN, adjusted_point, can_insert, center, y_for_bpm};
    use crate::{test_support::SINE, workbench::timeline::tests::setup};
    use blue_data::{
        project::ScoreTimingEdit,
        time::{Curve, MeterChange, TempoPoint},
    };
    use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, point, px};

    #[test]
    fn tempo_drag_pins_anchor_and_never_crosses_adjacent_points() {
        let points = [0., 2., 4.].map(|beat| TempoPoint {
            beat,
            bpm: 60.,
            curve: Curve::Linear,
        });
        assert_eq!(
            adjusted_point(&points, Some(0), points[0], 2., 90.).beat,
            0.
        );
        let low = adjusted_point(&points, Some(1), points[1], 0., 90.);
        let high = adjusted_point(&points, Some(1), points[1], 8., 90.);
        assert_eq!((low.beat, high.beat), (0.001, 3.999));
        assert!(!can_insert(&points, 2.0005));
        let close = [0., 0.0004, 0.0008].map(|beat| TempoPoint { beat, ..points[0] });
        assert_eq!(
            adjusted_point(&close, Some(1), close[1], 1., 90.).beat,
            close[1].beat
        );
        assert_eq!(high.curve, Curve::Linear);
        assert_eq!(high.bpm, 90.);
    }

    #[test]
    fn tempo_graph_clips_outside_bpm_without_changing_authored_value() {
        assert_eq!(y_for_bpm(1.), y_for_bpm(BPM_MIN));
        assert_eq!(y_for_bpm(1000.), y_for_bpm(BPM_MAX));
        assert!(y_for_bpm(BPM_MIN) > y_for_bpm(BPM_MAX));
    }

    #[gpui::test]
    fn score_tempo_drag_previews_then_publishes_once_and_undo_restores(cx: &mut TestAppContext) {
        let xml = SINE.replacen(
            "<score>",
            r#"<score>
            <timeContext><tempoMap><enabled>true</enabled><visible>true</visible>
            <tempoPoint beat="0" tempo="90" curve="LINEAR"/>
            <tempoPoint beat="2" tempo="120" curve="CONSTANT"/>
            </tempoMap></timeContext>"#,
            1,
        );
        let (_, shell, project, mut view) = setup(cx, &xml);
        let graph = view.debug_bounds("timeline-tempo-graph").unwrap();
        assert!(view.debug_bounds("timeline-meter-row").is_some());
        let parse = |cx: &gpui::App| {
            let p = project.read(cx);
            let map = p.history().unwrap().document().score_timing().unwrap();
            (p.transport().unwrap().patch.revision, map.tempo_points)
        };
        let before = cx.read(parse);
        let start = view.update(|window, cx| {
            let owner = shell.read(cx);
            let timeline = owner.timeline.as_ref().unwrap().read(cx);
            let transport = project.read(cx).transport().unwrap();
            let rem = window.rem_size();
            let axis = timeline.axis(
                timeline
                    .sections()
                    .iter()
                    .flat_map(|section| section.layers),
                Some(transport),
                None,
                timeline.scroll.bounds().size.width / rem,
                timeline.header_width(window),
            );
            center(before.1[1], graph, axis, rem)
        });
        let end = start + point(px(16.), px(-10.));
        let mods = Modifiers {
            shift: true,
            ..Default::default()
        };
        for cancel in [true, false] {
            view.simulate_mouse_move(start, None, mods);
            view.simulate_mouse_down(start, MouseButton::Left, mods);
            view.simulate_mouse_move(end, MouseButton::Left, mods);
            view.run_until_parked();
            cx.read(|cx| {
                let timeline = shell.read(cx).timeline.as_ref().unwrap().read(cx);
                assert!(timeline.timing_rows.drag.as_ref().unwrap().preview.bpm > 120.);
            });
            assert_eq!(cx.read(parse), before);
            if cancel {
                view.simulate_keystrokes("escape");
            }
            view.simulate_mouse_up(end, MouseButton::Left, mods);
            view.run_until_parked();
            if cancel {
                assert_eq!(cx.read(parse), before);
            }
        }
        let after = cx.read(parse);
        assert_eq!(after.0, before.0 + 1);
        assert!(after.1[1].bpm > 120.);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(parse).1, before.1);
    }

    #[gpui::test]
    fn meter_edit_moves_bar_snap_and_ruler_together_without_moving_a_note(cx: &mut TestAppContext) {
        let xml = SINE.replacen(
            "<score>",
            r#"<score><timeState><snapEnabled>true</snapEnabled><snapValue>BAR</snapValue>
            <timeDisplay>BBT</timeDisplay></timeState>"#,
            1,
        );
        let (_, shell, project, mut view) = setup(cx, &xml);
        let beat = |cx: &gpui::App| {
            project
                .read(cx)
                .transport()
                .unwrap()
                .snap_beat_at_scale(3.2, 100.)
        };
        let score_position = |cx: &gpui::App| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .keyed_score_timeline()[0]
                .layers[0]
                .objects[0]
                .start_beat
        };
        let before = cx.read(score_position);
        assert_eq!(cx.read(beat), 4.);
        view.update(|window, cx| {
            let timeline = shell.read(cx).timeline.as_ref().unwrap().clone();
            let base = project.read(cx).transport().unwrap().patch.clone();
            timeline.update(cx, |timeline, cx| {
                timeline.publish_timing(
                    &base,
                    ScoreTimingEdit::ReplaceMeters {
                        entries: vec![
                            MeterChange {
                                bar: 1,
                                numerator: 3,
                                denominator: 4,
                            },
                            MeterChange {
                                bar: 2,
                                numerator: 7,
                                denominator: 8,
                            },
                        ],
                    },
                    window,
                    cx,
                );
            });
        });
        view.run_until_parked();
        assert_eq!(cx.read(beat), 3.);
        assert_eq!(cx.read(score_position), before);
        cx.read(|cx| {
            assert_eq!(
                project.read(cx).transport().unwrap().ruler_meters()[1].1,
                3.
            )
        });
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(beat), 4.);
    }
}
