//! Preview an envelope point locally. A release or arrow key publishes one
//! revision-bound rate/level operation through the Orchestra.
use super::{Orchestra, Section, Target, View, heading, inset, label, row_with_gap};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, scale, unit};
use blue_data::project::BlueX7Edit;
use gpui_kit::{prelude::FluentBuilder, *};

const WIDTH: f32 = 640.;
const HEIGHT: f32 = 160.;
const LEFT: f32 = 32.;
const TOP: f32 = 28.;
const BOTTOM: f32 = 132.;
const STAGE: f32 = (WIDTH - 2. * LEFT) / 4.;
const BLUE: u32 = 0x5a85c3;
const GRID: u32 = 0x1f2c42;

type PointValue = (i64, i64);
type Values = [PointValue; 4];

pub(super) struct Gesture {
    focus: [FocusHandle; 4],
    pub(super) active: Option<Press>,
}

impl Gesture {
    pub(super) fn new(cx: &mut Context<Orchestra>) -> Self {
        Self {
            focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            active: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    width: f32,
    height: f32,
    rem: Pixels,
}

impl Geometry {
    fn new(orchestra: &Orchestra, window: &Window) -> Self {
        let width = orchestra.split.editor_width(window);
        Self {
            width,
            height: if width >= 620. { 176. } else { 144. },
            rem: window.rem_size(),
        }
    }

    fn fit(self) -> f32 {
        (self.height / HEIGHT).min((self.width - 86.).max(40.) / WIDTH)
    }

    fn delta(self, origin: Point<Pixels>, position: Point<Pixels>) -> Point<f32> {
        (position - origin).map(|length| f32::from(length) / (self.fit() * scale(self.rem)))
    }
}

pub(super) struct Press {
    target: Target,
    operator: Option<u8>,
    stage: usize,
    geometry: Geometry,
    origin: Point<Pixels>,
    original: PointValue,
    value: PointValue,
    guards: [Subscription; 3],
}

impl Press {
    fn matches(&self, orchestra: &Orchestra, window: &Window, cx: &App) -> bool {
        self.target.current(orchestra, window, cx)
            && self.geometry == Geometry::new(orchestra, window)
            && match self.operator {
                Some(op) => {
                    orchestra.blue_x7.section == Section::Operators
                        && orchestra.blue_x7.operator == op
                }
                None => orchestra.blue_x7.section == Section::Pitch,
            }
    }
}

impl Orchestra {
    pub(in crate::workbench) fn cancel_blue_x7_gesture(&mut self, cx: &mut Context<Self>) {
        if self.blue_x7.envelope.active.take().is_some() {
            cx.notify();
        }
    }

    fn move_envelope(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(gesture) = &self.blue_x7.envelope.active else {
            return false;
        };
        if !gesture.matches(self, window, cx) {
            self.cancel_blue_x7_gesture(cx);
            return false;
        }
        let gesture = self.blue_x7.envelope.active.as_mut().unwrap();
        let delta = gesture.geometry.delta(gesture.origin, position);
        let value = (
            (gesture.original.0 + (delta.x / STAGE * 99.).round() as i64).clamp(0, 99),
            (gesture.original.1 - (delta.y / (BOTTOM - TOP) * 99.).round() as i64).clamp(0, 99),
        );
        if value != gesture.value {
            gesture.value = value;
            cx.notify();
        }
        true
    }
}

impl View<'_, '_> {
    pub(super) fn envelope(&self, operator: Option<u8>, window: &Window) -> Div {
        let prefix = operator.map_or_else(
            || "pitchEnvelope".to_owned(),
            |i| format!("operator.{}.envelope", i + 1),
        );
        let keys: [(String, String); 4] = std::array::from_fn(|i| {
            (
                format!("{prefix}.{}.rate", i + 1),
                format!("{prefix}.{}.level", i + 1),
            )
        });
        let mut editable = [false; 4];
        let values = std::array::from_fn(|i| {
            let (_, rate) = self.control(&keys[i].0);
            let (_, level) = self.control(&keys[i].1);
            editable[i] = !rate.automated && !level.automated;
            (self.shown(rate), self.shown(level))
        });
        let geometry = Geometry::new(self.orchestra, window);
        let active = self
            .orchestra
            .blue_x7
            .envelope
            .active
            .as_ref()
            .filter(|press| {
                press.operator == operator && press.matches(self.orchestra, window, self.cx)
            });
        let mut display = values;
        if let Some(press) = active {
            display[press.stage] = press.value;
        }
        let points = coordinates(display, operator.is_none());
        let fit = geometry.fit();
        let title = operator.map_or_else(
            || "Pitch Envelope Graph (Base: 50)".to_owned(),
            |i| format!("Operator {} Envelope", i + 1),
        );
        let stage_grid = self.grid(
            keys.map(|(rate, level)| {
                let i = self.control(&rate).1.key.split('.').nth_back(1).unwrap();
                div()
                    .flex()
                    .flex_col()
                    .rounded(unit(4.))
                    .p(unit(8.))
                    .gap(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::FAINT_DIVIDER))
                    .bg(rgb(palette::SURFACE).opacity(0.2))
                    .child(
                        label(format!("Stage {i}"))
                            .blue_text(TextRole::Callout)
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(unit(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.number(&rate, format!("R{i}"))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.number(&level, format!("L{i}"))),
                            ),
                    )
            }),
            4,
            12.,
        );
        div()
            .flex()
            .flex_col()
            .gap(unit(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .child(
                        row_with_gap(4.)
                            .flex_wrap()
                            .justify_between()
                            .child(heading(title))
                            .child(
                                label("Drag handles or use Arrow Keys")
                                    .blue_text(TextRole::Subheadline)
                                    .font_weight(FontWeight::BOLD),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .h(unit(geometry.height + 20.))
                            .rounded(unit(8.))
                            .border_1()
                            .border_color(rgba(palette::DIVIDER))
                            .bg(rgb(0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .relative()
                                    .flex_none()
                                    .w(unit(WIDTH * fit))
                                    .h(unit(HEIGHT * fit))
                                    .child(plot(points, fit, operator.is_none()))
                                    .children((0..4).map(|stage| {
                                        self.handle(
                                            operator,
                                            stage,
                                            values[stage],
                                            points[stage + 1],
                                            geometry,
                                            editable[stage],
                                            active.is_some_and(|g| g.stage == stage),
                                        )
                                    }))
                                    .child(capture(self.cx)),
                            ),
                    ),
            )
            .child(inset("Envelope (Rates & Levels 0–99)").child(stage_grid))
    }

    #[allow(clippy::too_many_arguments)]
    fn handle(
        &self,
        operator: Option<u8>,
        stage: usize,
        original: PointValue,
        xy: Point<f32>,
        geometry: Geometry,
        editable: bool,
        active: bool,
    ) -> Stateful<Div> {
        let target = self.target.clone();
        let key_target = self.target.clone();
        let focus = self.orchestra.blue_x7.envelope.focus[stage].clone();
        let fit = geometry.fit();
        let radius = if active { 6.5 } else { 5. };
        div()
            .id(("envelope-handle", stage))
            .debug_selector(move || format!("envelope-handle-{stage}"))
            .absolute()
            .left(unit((xy.x - radius) * fit))
            .top(unit((xy.y - radius) * fit))
            .size(unit(radius * 2. * fit))
            .rounded_full()
            .border_2()
            .border_color(rgb(palette::BRIGHT))
            .bg(rgb(if active {
                crate::style::palette::X7_ENVELOPE_ACTIVE
            } else {
                BLUE
            }))
            .role(Role::Slider)
            .aria_label(format!(
                "Stage {} Handle (Rate: {}, Level: {})",
                stage + 1,
                original.0,
                original.1
            ))
            .when_else(
                editable,
                |el| {
                    el.track_focus(&focus)
                        .tab_index(0)
                        .cursor_pointer()
                        .focus_visible(|el| el.border_color(rgb(palette::FOCUS)))
                        .hover(|el| el.bg(rgb(crate::style::palette::X7_ENVELOPE_ACTIVE)))
                        .on_mouse_down(
                            MouseButton::Left,
                            self.cx
                                .listener(move |this, event: &MouseDownEvent, window, cx| {
                                    if !target.current(this, window, cx)
                                        || this.current_field().is_some()
                                        || this.project.read(cx).pending(cx)
                                    {
                                        return;
                                    }
                                    cx.stop_propagation();
                                    window.prevent_default();
                                    window.focus(&focus, cx);
                                    let view = cx.weak_entity();
                                    let escape = cx.intercept_keystrokes({
                                        let host = window.window_handle();
                                        move |event, window, cx| {
                                            if event.keystroke.key == "escape"
                                                && window.window_handle() == host
                                                && view
                                                    .update(cx, |view, cx| {
                                                        let active =
                                                            view.blue_x7.envelope.active.is_some();
                                                        view.cancel_blue_x7_gesture(cx);
                                                        active
                                                    })
                                                    .unwrap_or(false)
                                            {
                                                cx.stop_propagation();
                                            }
                                        }
                                    });
                                    let blur = cx.on_blur(&focus, window, |this, _, cx| {
                                        this.cancel_blue_x7_gesture(cx)
                                    });
                                    let activation =
                                        cx.observe_window_activation(window, |this, window, cx| {
                                            if !window.is_window_active() {
                                                this.cancel_blue_x7_gesture(cx);
                                            }
                                        });
                                    this.blue_x7.envelope.active = Some(Press {
                                        target: target.clone(),
                                        operator,
                                        stage,
                                        geometry,
                                        origin: event.position,
                                        original,
                                        value: original,
                                        guards: [escape, blur, activation],
                                    });
                                    cx.notify();
                                }),
                        )
                        .on_key_down(self.cx.listener(
                            move |this, event: &KeyDownEvent, window, cx| {
                                let step = if event.keystroke.modifiers.shift {
                                    10
                                } else {
                                    1
                                };
                                let (rate, level) = original;
                                let (rate, level) = match event.keystroke.key.as_str() {
                                    "left" => (rate - step, level),
                                    "right" => (rate + step, level),
                                    "up" => (rate, level + step),
                                    "down" => (rate, level - step),
                                    _ => return,
                                };
                                if key_target.current(this, window, cx) {
                                    cx.stop_propagation();
                                    key_target.edit(
                                        BlueX7Edit::SetEnvelopePoint {
                                            operator,
                                            stage: stage as u8,
                                            rate: rate.clamp(0, 99),
                                            level: level.clamp(0, 99),
                                        },
                                        cx,
                                    );
                                }
                            },
                        ))
                },
                |el| el.opacity(0.5),
            )
    }
}

fn capture(cx: &Context<Orchestra>) -> impl IntoElement + use<> {
    let weak = cx.weak_entity();
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let view = weak.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture
                    || !view
                        .upgrade()
                        .is_some_and(|v| v.read(cx).blue_x7.envelope.active.is_some())
                {
                    return;
                }
                let _ = view.update(cx, |this, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.move_envelope(event.position, window, cx);
                    } else {
                        this.cancel_blue_x7_gesture(cx);
                    }
                });
            });
            let view = weak.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture
                    || event.button != MouseButton::Left
                    || !view
                        .upgrade()
                        .is_some_and(|v| v.read(cx).blue_x7.envelope.active.is_some())
                {
                    return;
                }
                let _ = view.update(cx, |this, cx| {
                    if !this.move_envelope(event.position, window, cx) {
                        return;
                    }
                    let Press {
                        target,
                        operator,
                        stage,
                        value,
                        original,
                        guards,
                        ..
                    } = this.blue_x7.envelope.active.take().unwrap();
                    drop(guards);
                    if value != original {
                        target.edit(
                            BlueX7Edit::SetEnvelopePoint {
                                operator,
                                stage: stage as u8,
                                rate: value.0,
                                level: value.1,
                            },
                            cx,
                        );
                    }
                    cx.stop_propagation();
                    cx.notify();
                });
            });
            let view = weak.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let _ = view.update(cx, |this, cx| this.cancel_blue_x7_gesture(cx));
                }
            });
        },
    )
    .absolute()
    .size(px(0.))
}

fn coordinates(values: Values, pitch: bool) -> [Point<f32>; 5] {
    let start = if pitch {
        BOTTOM - (BOTTOM - TOP) * (50. / 99.)
    } else {
        BOTTOM
    };
    let mut x = LEFT;
    let mut points = [point(LEFT, start); 5];
    for (index, (rate, level)) in values.into_iter().enumerate() {
        x += rate as f32 / 99. * STAGE;
        points[index + 1] = point(x, BOTTOM - level as f32 / 99. * (BOTTOM - TOP));
    }
    points
}

fn plot(points: [Point<f32>; 5], fit: f32, pitch: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let factor = fit * scale(window.rem_size());
            let to_px = |point: Point<f32>| bounds.origin + point.map(|v| px(v * factor));
            let mut grid = PathBuilder::stroke(px(factor));
            for stage in 1..4 {
                let x = LEFT + stage as f32 * STAGE;
                dashed(
                    &mut grid,
                    to_px(point(x, TOP)),
                    to_px(point(x, BOTTOM)),
                    4. * factor,
                );
            }
            dashed(
                &mut grid,
                to_px(point(LEFT, TOP)),
                to_px(point(WIDTH - LEFT, TOP)),
                3. * factor,
            );
            if pitch {
                let center = points[0].y;
                dashed(
                    &mut grid,
                    to_px(point(LEFT, center)),
                    to_px(point(WIDTH - LEFT, center)),
                    2. * factor,
                );
            }
            grid.move_to(to_px(point(LEFT, BOTTOM)));
            grid.line_to(to_px(point(WIDTH - LEFT, BOTTOM)));
            if let Ok(path) = grid.build() {
                window.paint_path(path, rgb(GRID));
            }
            let mut line = PathBuilder::stroke(px(2.5 * factor));
            let mut fill = PathBuilder::fill();
            line.move_to(to_px(points[0]));
            fill.move_to(to_px(points[0]));
            for point in points.into_iter().skip(1) {
                line.line_to(to_px(point));
                fill.line_to(to_px(point));
            }
            fill.line_to(to_px(point(points[4].x, BOTTOM)));
            fill.line_to(to_px(point(LEFT, BOTTOM)));
            fill.close();
            if let Ok(path) = fill.build() {
                window.paint_path(path, rgb(BLUE).opacity(0.12));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, rgb(BLUE));
            }
        },
    )
    .absolute()
    .size_full()
}

fn dashed(path: &mut PathBuilder, start: Point<Pixels>, end: Point<Pixels>, span: f32) {
    let delta = end - start;
    let length = f32::from(delta.x + delta.y);
    if span <= 0. || length <= 0. {
        return;
    }
    let mut offset = 0.;
    while offset < length {
        path.move_to(start + delta * (offset / length));
        path.line_to(start + delta * ((offset + span).min(length) / length));
        offset += 2. * span;
    }
}

#[cfg(test)]
mod tests {
    use super::{BOTTOM, LEFT, STAGE, TOP, coordinates};
    use gpui_kit::point;

    #[test]
    fn envelope_rates_are_cumulative_and_pitch_starts_at_level_fifty() {
        let points = coordinates([(99, 99), (50, 50), (0, 10), (99, 0)], true);
        assert_eq!(points[0].x, LEFT);
        assert_eq!(points[0].y, points[2].y);
        assert_eq!(points[1], point(LEFT + STAGE, TOP));
        assert_eq!(points[2].x, points[3].x);
        assert_eq!(points[4].y, BOTTOM);
    }
}
