//! Use one app-zoom-scaled plot for drawing, hit testing and captured gestures.
use super::*;
use crate::style::{TextRole, palette, unit};
use gpui_kit::component::ActiveTheme;

#[derive(Clone, Copy, PartialEq)]
struct Plot {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
}

impl Plot {
    fn new(bounds: Bounds<Pixels>, window: &Window) -> Option<Self> {
        let rem = window.rem_size();
        let inset = |value| unit(value).to_pixels(rem);
        let size = size(
            bounds.size.width - inset(60.),
            bounds.size.height - inset(34.),
        );
        (size.width > px(0.) && size.height > px(0.)).then_some(Self {
            bounds: Bounds::new(bounds.origin + point(inset(44.), inset(10.)), size),
            rem,
            viewport: window.viewport_size(),
        })
    }

    fn value(self, curve: &ScoreLine, position: Point<Pixels>) -> ScoreLinePoint {
        let x = ((position.x - self.bounds.left()) / self.bounds.size.width).clamp(0., 1.);
        let top = ((position.y - self.bounds.top()) / self.bounds.size.height).clamp(0., 1.);
        ScoreLinePoint {
            x: f64::from(x),
            y: mix(curve.min, curve.max, 1. - f64::from(top)),
        }
    }

    fn position(self, curve: &ScoreLine, point_value: &ScoreLinePoint) -> Point<Pixels> {
        let span = curve.max - curve.min;
        let from_bottom = if span > 0. && span.is_finite() {
            (point_value.y - curve.min) / span
        } else if span.is_infinite() {
            (point_value.y * 0.5 - curve.min * 0.5) / (curve.max * 0.5 - curve.min * 0.5)
        } else {
            0.
        };
        self.bounds.origin
            + point(
                self.bounds.size.width * point_value.x.clamp(0., 1.) as f32,
                self.bounds.size.height * (1. - from_bottom.clamp(0., 1.) as f32),
            )
    }

    fn hit(self, curve: &ScoreLine, origin: Point<Pixels>) -> Option<usize> {
        let radius = f32::from(unit(7.).to_pixels(self.rem));
        curve
            .points
            .iter()
            .enumerate()
            .filter_map(|(index, point)| {
                let delta = self.position(curve, point) - origin;
                let distance = f32::from(delta.x).hypot(f32::from(delta.y));
                (distance <= radius).then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }
}

fn mix(min: f64, max: f64, t: f64) -> f64 {
    if (max - min).is_finite() {
        min + (max - min) * t
    } else {
        min * (1. - t) + max * t
    }
}

fn value_at(points: &[ScoreLinePoint], min: f64, max: f64, x: f64) -> f64 {
    let i = points.partition_point(|point| point.x < x);
    match (i.checked_sub(1).and_then(|i| points.get(i)), points.get(i)) {
        (Some(a), Some(b)) => mix(a.y, b.y, (x - a.x) / (b.x - a.x)),
        (None, Some(p)) | (Some(p), None) => p.y,
        (None, None) => min.midpoint(max),
    }
}

fn insert(
    curve: &ScoreLine,
    points: &mut Vec<ScoreLinePoint>,
    mut value: ScoreLinePoint,
    alt: bool,
) -> usize {
    if alt {
        value.y = value_at(points, curve.min, curve.max, value.x).clamp(curve.min, curve.max);
    }
    if points.is_empty() {
        if value.x > 0. {
            points.push(ScoreLinePoint { x: 0., y: value.y });
        }
        if curve.right_bound && value.x < 1. {
            points.push(ScoreLinePoint { x: 1., y: value.y });
        }
    }
    let at = points.partition_point(|p| p.x < value.x);
    let at = if at == 0 && points.first().is_some_and(|p| p.x == value.x) {
        1
    } else {
        at
    };
    points.insert(at, value);
    if curve.end_points_linked && at > 0 && at + 1 == points.len() {
        points[at].y = points[0].y;
    }
    at
}

fn move_point(
    curve: &ScoreLine,
    points: &mut [ScoreLinePoint],
    index: usize,
    mut value: ScoreLinePoint,
) {
    let last = points.len() - 1;
    value.x = if index == 0 {
        0.
    } else if index == last && curve.right_bound {
        1.
    } else {
        let min = points[index - 1].x.max(0.);
        let max = points.get(index + 1).map_or(1., |point| point.x.min(1.));
        if min > max {
            return;
        }
        value.x.clamp(min, max)
    };
    let y = value.y;
    points[index] = value;
    if curve.end_points_linked {
        if index == 0 {
            points[last].y = y;
        } else if index == last {
            points[0].y = y;
        }
    }
}

pub(super) struct Drag {
    scope: Scope,
    owner: Rc<()>,
    plot: Plot,
    active: usize,
    index: usize,
    press: Point<Pixels>,
    base: Vec<ScoreLinePoint>,
    points: Vec<ScoreLinePoint>,
    _activation: Subscription,
    _blur: Subscription,
}

impl SoundObjectEditor {
    fn press_graph(
        &mut self,
        scope: &Scope,
        plot: Plot,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) || !window.is_window_active() {
            return;
        }
        let Some(view) = &self.lines else { return };
        let active = view.active;
        let Some((curve, _)) = line(&view.binding.content, active) else {
            return;
        };
        let hit = plot.hit(curve, event.position);
        if curve.min > curve.max || (hit.is_none() && !plot.bounds.contains(&event.position)) {
            return;
        }
        if event.button == MouseButton::Right {
            if let Some(index) = hit.filter(|i| *i > 0 && *i + 1 < curve.points.len()) {
                self.change_lines(scope, window, cx, |content, active| {
                    let curve = curve_mut(content, active).ok_or("The line no longer exists.")?;
                    curve.points.remove(index);
                    Ok(active)
                });
                cx.stop_propagation();
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        // Clicking without modifiers edits; Alt starts insertion on the curve.
        if event.modifiers != Modifiers::default() && !event.modifiers.alt {
            return;
        }
        let mut base = curve.points.clone();
        let index = hit.unwrap_or_else(|| {
            insert(
                curve,
                &mut base,
                plot.value(curve, event.position),
                event.modifiers.alt,
            )
        });
        let focus = view.graph_focus.clone();
        window.focus(&focus, cx);
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() && editor.cancel_line_drag() {
                cx.notify();
            }
        });
        let blur = cx.on_blur(&focus, window, |editor, _, cx| {
            if editor.cancel_line_drag() {
                cx.notify();
            }
        });
        if let Some(view) = &mut self.lines {
            view.drag = Some(Drag {
                scope: scope.clone(),
                owner: Rc::new(()),
                plot,
                active,
                index,
                press: event.position,
                points: base.clone(),
                base,
                _activation: activation,
                _blur: blur,
            });
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn update_graph(
        &mut self,
        plot: Option<Plot>,
        position: Point<Pixels>,
        released: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.lines.as_mut().and_then(|view| view.drag.take()) else {
            return;
        };
        let Some(view) = &self.lines else { return };
        if plot != Some(drag.plot)
            || !window.is_window_active()
            || !view.graph_focus.is_focused(window)
            || !self.current(&drag.scope, window, cx)
            || view.active != drag.active
        {
            cx.notify();
            return;
        }
        let Some((curve, _)) = line(&view.binding.content, drag.active) else {
            return;
        };
        let mut points = drag.base.clone();
        if position != drag.press {
            move_point(
                curve,
                &mut points,
                drag.index,
                drag.plot.value(curve, position),
            );
        }
        if released {
            self.change_lines(&drag.scope, window, cx, |content, active| {
                let curve = curve_mut(content, active).ok_or("The line no longer exists.")?;
                curve.points = points;
                Ok(active)
            });
            cx.stop_propagation();
        } else {
            drag.points = points;
            self.lines.as_mut().expect("active curve editor").drag = Some(drag);
        }
        cx.notify();
    }

    pub(super) fn line_graph(
        &self,
        scope: Option<Scope>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let measure = view.clone();
        let focus = self
            .lines
            .as_ref()
            .expect("curve editor")
            .graph_focus
            .clone();
        div()
            .id("score-line-graph")
            .debug_selector(|| "score-line-graph".into())
            .aria_label("Score line graph")
            .role(Role::Group)
            .track_focus(&focus)
            .size_full()
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let plot = Plot::new(bounds, window);
                        if let Some(editor) = measure.upgrade()
                            && let Some(drag) = editor
                                .read(cx)
                                .lines
                                .as_ref()
                                .and_then(|state| state.drag.as_ref())
                            && Some(drag.plot) != plot
                        {
                            let owner = drag.owner.clone();
                            let editor = editor.downgrade();
                            cx.defer(move |cx| {
                                _ = editor.update(cx, |editor, cx| {
                                    if editor
                                        .lines
                                        .as_ref()
                                        .and_then(|state| state.drag.as_ref())
                                        .is_some_and(|latest| Rc::ptr_eq(&owner, &latest.owner))
                                        && editor.cancel_line_drag()
                                    {
                                        cx.notify();
                                    }
                                });
                            });
                        }
                        let hit = window.insert_hitbox(
                            bounds.intersect(&window.content_mask().bounds),
                            HitboxBehavior::Normal,
                        );
                        (plot, hit)
                    },
                    move |_, (plot, hit), window, cx| {
                        let Some(entity) = view.upgrade() else { return };
                        let editor = entity.read(cx);
                        let Some(state) = &editor.lines else { return };
                        let binding = state.binding.clone();
                        if let Some(plot) = plot
                            && let Some((curve, _)) = line(&binding.content, state.active)
                        {
                            let points = state
                                .drag
                                .as_ref()
                                .filter(|drag| drag.plot == plot)
                                .map(|drag| drag.points.clone());
                            paint(
                                plot,
                                curve,
                                points.as_deref().unwrap_or(&curve.points),
                                &binding.content,
                                window,
                                cx,
                            );
                        }
                        let weak = entity.downgrade();
                        if let (Some(scope), Some(plot)) = (scope.clone(), plot) {
                            let weak = weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if phase == DispatchPhase::Bubble && hit.is_hovered(window) {
                                        _ = weak.update(cx, |editor, cx| {
                                            editor.press_graph(&scope, plot, event, window, cx)
                                        });
                                    }
                                },
                            );
                        }
                        let pointer = weak.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            if let Some(entity) = pointer.upgrade()
                                && entity
                                    .read(cx)
                                    .lines
                                    .as_ref()
                                    .is_some_and(|state| state.drag.is_some())
                            {
                                entity.update(cx, |editor, cx| {
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        editor.update_graph(
                                            plot,
                                            event.position,
                                            false,
                                            window,
                                            cx,
                                        );
                                    } else if editor.cancel_line_drag() {
                                        cx.notify();
                                    }
                                });
                            }
                        });
                        let pointer = weak.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && event.button == MouseButton::Left
                                && let Some(entity) = pointer.upgrade()
                                && entity
                                    .read(cx)
                                    .lines
                                    .as_ref()
                                    .is_some_and(|state| state.drag.is_some())
                            {
                                entity.update(cx, |editor, cx| {
                                    editor.update_graph(plot, event.position, true, window, cx)
                                });
                            }
                        });
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture
                                && let Some(entity) = weak.upgrade()
                                && entity
                                    .read(cx)
                                    .lines
                                    .as_ref()
                                    .is_some_and(|state| state.drag.is_some())
                            {
                                entity.update(cx, |editor, cx| {
                                    editor.cancel_line_drag();
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

fn paint(
    plot: Plot,
    curve: &ScoreLine,
    points: &[ScoreLinePoint],
    content: &SoundObjectContent,
    window: &mut Window,
    cx: &mut App,
) {
    let bounds = plot.bounds;
    window.paint_quad(quad(
        bounds,
        px(0.),
        rgb(palette::CURVE_POINT),
        px(1.),
        rgb(palette::SURFACE_EDGE),
        BorderStyle::Solid,
    ));
    let grid = rgb(palette::BORDER).opacity(0.65);
    for i in 0..=4 {
        let t = i as f32 * 0.25;
        let x = bounds.left() + bounds.size.width * t;
        let y = bounds.top() + bounds.size.height * t;
        window.paint_quad(fill(
            Bounds::new(point(x, bounds.top()), size(px(1.), bounds.size.height)),
            grid,
        ));
        window.paint_quad(fill(
            Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.))),
            grid,
        ));
        for (text, at, align) in [
            (
                format!("{t}"),
                point(
                    x - unit(20.).to_pixels(plot.rem),
                    bounds.bottom() + unit(6.).to_pixels(plot.rem),
                ),
                TextAlign::Center,
            ),
            (
                format!("{:.3}", mix(curve.min, curve.max, 1. - f64::from(t)))
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned(),
                point(
                    bounds.left() - unit(43.).to_pixels(plot.rem),
                    y - unit(TextRole::Subheadline.line_height() / 2.).to_pixels(plot.rem),
                ),
                TextAlign::Right,
            ),
        ] {
            let run = TextRun {
                len: text.len(),
                font: font(cx.theme().mono_font_family.clone()),
                color: rgb(palette::MUTED).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let label = window.text_system().shape_line(
                text.into(),
                unit(TextRole::Subheadline.size()).to_pixels(plot.rem),
                &[run],
                None,
            );
            let _ = label.paint(
                at,
                unit(TextRole::Subheadline.line_height()).to_pixels(plot.rem),
                align,
                Some(unit(40.).to_pixels(plot.rem)),
                window,
                cx,
            );
        }
    }

    for index in 0..length(content) {
        if let Some((other, _)) = line(content, index)
            && !std::ptr::eq(other, curve)
        {
            paint_curve(plot, other, &other.points, false, window);
        }
    }
    paint_curve(plot, curve, points, true, window);
}

fn paint_curve(
    plot: Plot,
    curve: &ScoreLine,
    points: &[ScoreLinePoint],
    active: bool,
    window: &mut Window,
) {
    let color = rgb(curve.color as u32 & 0xffffff).opacity(if active { 1. } else { 0.4 });
    // The loader and gesture constraints preserve authored order, including vertical steps.
    let mut path = PathBuilder::stroke(unit(1.4).to_pixels(plot.rem));
    let radius = unit(3.).to_pixels(plot.rem);
    for (index, point_value) in points.iter().enumerate() {
        let at = plot.position(curve, point_value);
        if index == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
        }
        if !active {
            continue;
        }
        window.paint_quad(
            fill(
                Bounds::new(at - point(radius, radius), size(radius * 2., radius * 2.)),
                color,
            )
            .corner_radii(radius),
        );
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{ScoreLine, ScoreLinePoint, insert, move_point};

    #[test]
    fn gesture_math_keeps_pinned_and_linked_endpoints_and_order() {
        let mut curve = ScoreLine::authored(0);
        curve.end_points_linked = true;
        let mut points = curve.points.clone();
        let added = insert(&curve, &mut points, ScoreLinePoint { x: 0.25, y: 1. }, true);
        assert_eq!(points[added], ScoreLinePoint { x: 0.25, y: 0.5 });
        move_point(&curve, &mut points, 0, ScoreLinePoint { x: 0.5, y: 0.3 });
        assert_eq!(points[0], ScoreLinePoint { x: 0., y: 0.3 });
        assert_eq!(points[2], ScoreLinePoint { x: 1., y: 0.3 });
        move_point(
            &curve,
            &mut points,
            added,
            ScoreLinePoint { x: 0.99, y: 0.9 },
        );
        assert_eq!(points[added], ScoreLinePoint { x: 0.99, y: 0.9 });
        assert_eq!(
            curve.points,
            [
                ScoreLinePoint { x: 0., y: 0.5 },
                ScoreLinePoint { x: 1., y: 0.5 }
            ]
        );
    }
}
