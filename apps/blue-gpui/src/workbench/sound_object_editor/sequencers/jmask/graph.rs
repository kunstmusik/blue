//! JMask table gestures use a detached preview and publish once on release.
use super::*;
use blue_data::project::{JMaskTable, JMaskTablePoint};

#[derive(Clone, Copy, PartialEq)]
struct Plot {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
}
impl Plot {
    fn new(bounds: Bounds<Pixels>, window: &Window) -> Option<Self> {
        let rem = window.rem_size();
        let pad = unit(5.).to_pixels(rem);
        let size = size(bounds.size.width - pad * 2., bounds.size.height - pad * 2.);
        (size.width > px(0.) && size.height > px(0.)).then_some(Self {
            bounds: Bounds::new(bounds.origin + point(pad, pad), size),
            rem,
            viewport: window.viewport_size(),
        })
    }
    fn position(self, table: &JMaskTable, p: JMaskTablePoint) -> Point<Pixels> {
        let range = table.max - table.min;
        let y = if range > 0. && range.is_finite() {
            (p.value - table.min) / range
        } else if range.is_infinite() {
            (p.value * 0.5 - table.min * 0.5) / (table.max * 0.5 - table.min * 0.5)
        } else {
            0.
        };
        self.bounds.origin
            + point(
                self.bounds.size.width * p.time.clamp(0., 1.) as f32,
                self.bounds.size.height * (1. - y.clamp(0., 1.) as f32),
            )
    }
    fn value(self, table: &JMaskTable, at: Point<Pixels>) -> JMaskTablePoint {
        let x = ((at.x - self.bounds.left()) / self.bounds.size.width).clamp(0., 1.);
        let y = ((at.y - self.bounds.top()) / self.bounds.size.height).clamp(0., 1.);
        JMaskTablePoint {
            time: f64::from(x),
            value: table.min * f64::from(y) + table.max * (1. - f64::from(y)),
        }
    }
    fn hit(self, table: &JMaskTable, at: Point<Pixels>) -> Option<usize> {
        let radius = f32::from(unit(5.).to_pixels(self.rem));
        table.points.iter().position(|p| {
            let delta = self.position(table, *p) - at;
            f32::from(delta.x).hypot(f32::from(delta.y)) <= radius
        })
    }
}

fn move_point(points: &mut [JMaskTablePoint], index: usize, mut value: JMaskTablePoint) {
    if index >= points.len() {
        return;
    }
    value.time = if index == 0 {
        0.
    } else if index + 1 == points.len() {
        1.
    } else {
        let left = points[index - 1].time;
        let right = points[index + 1].time;
        if left > right {
            return;
        }
        value.time.clamp(left, right)
    };
    points[index] = value;
}

pub(in super::super) struct Drag {
    scope: Scope,
    key: Key,
    plot: Plot,
    owner: Rc<()>,
    index: usize,
    press: Point<Pixels>,
    base: JMaskTable,
    preview: JMaskTable,
    _activation: Subscription,
    _blur: Subscription,
}

impl SoundObjectEditor {
    pub(in crate::workbench) fn cancel_jmask_drag(&mut self) -> bool {
        self.sequencer
            .as_mut()
            .is_some_and(|state| state.jmask_drag.take().is_some())
    }

    fn jmask_press(
        &mut self,
        scope: &Scope,
        key: Key,
        plot: Plot,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) || !window.is_window_active() {
            return;
        }
        let Some(state) = &self.sequencer else { return };
        let Some(draft) = &state.jmask else { return };
        let mut settings = draft.settings.clone();
        let Ok(table) = form::table_mut(&mut settings, key) else {
            return;
        };
        if !table.min.is_finite()
            || !table.max.is_finite()
            || table.min >= table.max
            || table
                .points
                .iter()
                .any(|p| !p.time.is_finite() || !p.value.is_finite())
        {
            return;
        }
        let hit = plot.hit(table, event.position);
        if event.button == MouseButton::Right {
            if let Some(index) = hit.filter(|i| *i > 0 && *i + 1 < table.points.len()) {
                self.change_sequence(scope, window, cx, |content| {
                    let SoundObjectContent::JMask { settings } = content else {
                        return Err("The JMask changed.".into());
                    };
                    form::table_mut(settings, key)?.points.remove(index);
                    Ok(())
                });
                cx.stop_propagation();
            }
            return;
        }
        if event.button != MouseButton::Left || event.modifiers != Modifiers::default() {
            return;
        }
        let mut base = table.clone();
        let index = match hit {
            Some(index) => index,
            None if plot.bounds.contains(&event.position) => {
                let value = plot.value(table, event.position);
                let at = base
                    .points
                    .partition_point(|point| point.time <= value.time);
                base.points.insert(at, value);
                at
            }
            None => return,
        };
        let focus = state.jmask_focus.clone();
        window.focus(&focus, cx);
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() && editor.cancel_jmask_drag() {
                cx.notify();
            }
        });
        let blur = cx.on_blur(&focus, window, |editor, _, cx| {
            if editor.cancel_jmask_drag() {
                cx.notify();
            }
        });
        self.sequencer.as_mut().unwrap().jmask_drag = Some(Drag {
            scope: scope.clone(),
            key,
            plot,
            owner: Rc::new(()),
            index,
            press: event.position,
            preview: base.clone(),
            base,
            _activation: activation,
            _blur: blur,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn jmask_move(
        &mut self,
        key: Key,
        plot: Option<Plot>,
        position: Point<Pixels>,
        released: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self
            .sequencer
            .as_mut()
            .and_then(|state| state.jmask_drag.take())
        else {
            return;
        };
        if drag.key != key {
            self.sequencer.as_mut().unwrap().jmask_drag = Some(drag);
            return;
        }
        let valid = plot == Some(drag.plot)
            && window.is_window_active()
            && self
                .sequencer
                .as_ref()
                .is_some_and(|state| state.jmask_focus.is_focused(window))
            && self.current(&drag.scope, window, cx)
            && !self.has_draft(cx);
        if !valid {
            cx.notify();
            return;
        }
        let mut table = drag.base.clone();
        if position != drag.press {
            let value = drag.plot.value(&table, position);
            move_point(&mut table.points, drag.index, value);
        }
        if released {
            self.change_sequence(&drag.scope, window, cx, |content| {
                let SoundObjectContent::JMask { settings } = content else {
                    return Err("The JMask changed.".into());
                };
                *form::table_mut(settings, key)? = table;
                Ok(())
            });
            cx.stop_propagation();
        } else {
            drag.preview = table;
            self.sequencer.as_mut().unwrap().jmask_drag = Some(drag);
        }
        cx.notify();
    }
}

impl Row<'_, '_> {
    pub(super) fn graph(&self, key: Key, table: &JMaskTable) -> Div {
        let scope = self
            .scope
            .clone()
            .filter(|_| self.editable && !self.state.changed(self.cx));
        let view = self.cx.weak_entity();
        let measure = view.clone();
        let table = table.clone();
        let id = format!("{}-graph", key.selector());
        div().child(
            div()
                .id(id.clone())
                .debug_selector(move || id.clone())
                .w_full()
                .h(unit(100.))
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            let plot = Plot::new(bounds, window);
                            if let Some(entity) = measure.upgrade()
                                && let Some(drag) = entity
                                    .read(cx)
                                    .sequencer
                                    .as_ref()
                                    .and_then(|s| s.jmask_drag.as_ref())
                                && drag.key == key
                                && drag.scope.host == window.window_handle()
                                && Some(drag.plot) != plot
                            {
                                let owner = drag.owner.clone();
                                let weak = entity.downgrade();
                                cx.defer(move |cx| {
                                    _ = weak.update(cx, |view, cx| {
                                        if view
                                            .sequencer
                                            .as_ref()
                                            .and_then(|s| s.jmask_drag.as_ref())
                                            .is_some_and(|d| Rc::ptr_eq(&owner, &d.owner))
                                            && view.cancel_jmask_drag()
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
                        move |bounds, (plot, hit), window, cx| {
                            let Some(entity) = view.upgrade() else { return };
                            let editor = entity.read(cx);
                            let current = editor
                                .sequencer
                                .as_ref()
                                .and_then(|s| s.jmask_drag.as_ref())
                                .filter(|d| d.key == key && Some(d.plot) == plot)
                                .map_or(&table, |d| &d.preview);
                            window.paint_quad(fill(bounds, rgb(0x000000)));
                            if let Some(plot) = plot {
                                paint(plot, current, window);
                            }
                            let weak = entity.downgrade();
                            if let (Some(scope), Some(plot)) = (scope.clone(), plot) {
                                let weak = weak.clone();
                                window.on_mouse_event(
                                    move |event: &MouseDownEvent, phase, window, cx| {
                                        if phase == DispatchPhase::Bubble && hit.is_hovered(window)
                                        {
                                            _ = weak.update(cx, |view, cx| {
                                                view.jmask_press(
                                                    &scope, key, plot, event, window, cx,
                                                )
                                            });
                                        }
                                    },
                                );
                            }
                            let pointer = weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase == DispatchPhase::Capture
                                        && let Some(entity) = pointer.upgrade()
                                        && entity
                                            .read(cx)
                                            .sequencer
                                            .as_ref()
                                            .and_then(|s| s.jmask_drag.as_ref())
                                            .is_some_and(|d| {
                                                d.key == key
                                                    && d.scope.host == window.window_handle()
                                            })
                                    {
                                        entity.update(cx, |view, cx| {
                                            if event.pressed_button == Some(MouseButton::Left) {
                                                view.jmask_move(
                                                    key,
                                                    plot,
                                                    event.position,
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                            } else if view
                                                .sequencer
                                                .as_ref()
                                                .and_then(|s| s.jmask_drag.as_ref())
                                                .is_some_and(|d| d.key == key)
                                                && view.cancel_jmask_drag()
                                            {
                                                cx.notify();
                                            }
                                        });
                                    }
                                },
                            );
                            let pointer = weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase == DispatchPhase::Capture
                                        && event.button == MouseButton::Left
                                        && let Some(entity) = pointer.upgrade()
                                        && entity
                                            .read(cx)
                                            .sequencer
                                            .as_ref()
                                            .and_then(|s| s.jmask_drag.as_ref())
                                            .is_some_and(|d| {
                                                d.key == key
                                                    && d.scope.host == window.window_handle()
                                            })
                                    {
                                        entity.update(cx, |view, cx| {
                                            view.jmask_move(
                                                key,
                                                plot,
                                                event.position,
                                                true,
                                                window,
                                                cx,
                                            )
                                        });
                                    }
                                },
                            );
                            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                                if phase == DispatchPhase::Capture
                                    && let Some(entity) = weak.upgrade()
                                    && entity
                                        .read(cx)
                                        .sequencer
                                        .as_ref()
                                        .and_then(|s| s.jmask_drag.as_ref())
                                        .is_some_and(|d| {
                                            d.key == key && d.scope.host == window.window_handle()
                                        })
                                {
                                    entity.update(cx, |view, cx| {
                                        if view
                                            .sequencer
                                            .as_ref()
                                            .and_then(|s| s.jmask_drag.as_ref())
                                            .is_some_and(|d| d.key == key)
                                            && view.cancel_jmask_drag()
                                        {
                                            cx.notify();
                                        }
                                    });
                                }
                            });
                        },
                    )
                    .size_full(),
                ),
        )
    }
}

fn paint(plot: Plot, table: &JMaskTable, window: &mut Window) {
    window.paint_quad(quad(
        plot.bounds,
        px(0.),
        rgb(0x000000),
        px(1.),
        rgb(0x555555),
        BorderStyle::Solid,
    ));
    if !table.min.is_finite() || !table.max.is_finite() || table.min >= table.max {
        return;
    }
    let points = table
        .points
        .iter()
        .filter(|p| p.time.is_finite() && p.value.is_finite());
    let color = rgb(0x22cc44);
    let mut path = PathBuilder::stroke(unit(2.).to_pixels(plot.rem));
    let radius = unit(3.5).to_pixels(plot.rem);
    for (i, p) in points.enumerate() {
        let at = plot.position(table, *p);
        if i == 0 {
            path.move_to(at);
        } else {
            path.line_to(at);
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
    use super::*;
    #[::core::prelude::v1::test]
    fn dragging_pins_endpoints_and_bounds_interior() {
        let mut points = vec![
            JMaskTablePoint {
                time: 0.,
                value: 0.,
            },
            JMaskTablePoint {
                time: 0.5,
                value: 0.5,
            },
            JMaskTablePoint {
                time: 1.,
                value: 1.,
            },
        ];
        move_point(
            &mut points,
            0,
            JMaskTablePoint {
                time: 0.4,
                value: 0.7,
            },
        );
        move_point(
            &mut points,
            1,
            JMaskTablePoint {
                time: 1.,
                value: 0.2,
            },
        );
        assert_eq!(points[0].time, 0.);
        assert_eq!(points[0].value, 0.7);
        assert_eq!(points[1].time, 1.);
        assert_eq!(points[2].time, 1.);
    }
}
