//! JMask table gestures use a detached preview and publish once on release.
use super::*;
use blue_data::project::{JMaskTable, JMaskTablePoint};
use gpui_kit::component::ActiveTheme;

const GRAPH_BACKGROUND: u32 = 0x000000;
const GRAPH_BORDER: u32 = 0x555555;
const CURVE: u32 = 0x22cc44;
const ACTIVE_POINT: u32 = 0xff4d4f;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Hover {
    key: Key,
    plot: Plot,
    index: usize,
}

#[derive(Clone, Copy, PartialEq)]
struct Plot {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
    clip: Bounds<Pixels>,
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
            clip: bounds.intersect(&window.content_mask().bounds),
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
    #[cfg(test)]
    pub(in crate::workbench) fn jmask_feedback(&self) -> Option<JMaskTablePoint> {
        let state = self.sequencer.as_ref()?;
        if let Some(drag) = &state.jmask_drag {
            return drag.preview.points.get(drag.index).copied();
        }
        let draft = state.jmask.as_ref()?;
        let hover = draft.hover.get()?;
        let mut settings = draft.settings.clone();
        form::table_mut(&mut settings, hover.key)
            .ok()?
            .points
            .get(hover.index)
            .copied()
    }

    pub(in crate::workbench) fn cancel_jmask_drag(&mut self) -> bool {
        self.sequencer.as_mut().is_some_and(|state| {
            let hover = state
                .jmask
                .as_ref()
                .is_some_and(|draft| draft.hover.take().is_some());
            state.jmask_drag.take().is_some() || hover
        })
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
        draft.hover.set(None);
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
        let hover = self.state.jmask.as_ref().expect("JMask row").hover.clone();
        let duration = self.state.binding.duration_beats;
        let id = format!("{}-graph", key.selector());
        div().child(
            div()
                .id(id.clone())
                .debug_selector(move || id.clone())
                .when(scope.is_some(), |graph| graph.cursor_crosshair())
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
                            let drag = editor
                                .sequencer
                                .as_ref()
                                .and_then(|s| s.jmask_drag.as_ref())
                                .filter(|d| {
                                    d.key == key
                                        && Some(d.plot) == plot
                                        && d.scope.host == window.window_handle()
                                });
                            if hover.get().is_some_and(|h| {
                                h.key == key
                                    && (scope.is_none()
                                        || Some(h.plot) != plot
                                        || !window.is_window_active())
                            }) {
                                hover.set(None);
                            }
                            let current = drag.map_or(&table, |d| &d.preview);
                            window.paint_quad(fill(bounds, rgb(GRAPH_BACKGROUND)));
                            if let Some(plot) = plot {
                                let active = drag.map(|d| d.index).or_else(|| {
                                    hover
                                        .get()
                                        .filter(|h| {
                                            h.key == key
                                                && h.plot == plot
                                                && scope.is_some()
                                                && hit.is_hovered(window)
                                                && window.is_window_active()
                                        })
                                        .map(|h| h.index)
                                });
                                paint(plot, current, window);
                                if let Some(point) = active.and_then(|i| current.points.get(i)) {
                                    readout(
                                        plot,
                                        plot.position(current, *point),
                                        coordinates(*point, duration),
                                        window,
                                        cx,
                                    );
                                }
                            }
                            let weak = entity.downgrade();
                            if let (Some(scope), Some(plot)) = (scope.clone(), plot) {
                                let weak = weak.clone();
                                let hit = hit.clone();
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
                            let moving = hover.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture {
                                        return;
                                    }
                                    let Some(entity) = pointer.upgrade() else {
                                        return;
                                    };
                                    let editor = entity.read(cx);
                                    let state = editor.sequencer.as_ref();
                                    let drag = state.and_then(|s| s.jmask_drag.as_ref());
                                    // A modified press or a right click on a locked endpoint
                                    // does not own a drag. Keep hit-testing during that press.
                                    if drag.is_none() {
                                        let next = plot
                                            .filter(|_| {
                                                hit.is_hovered(window)
                                                    && window.is_window_active()
                                                    && scope.as_ref().is_some_and(|scope| {
                                                        editor.current(scope, window, cx)
                                                    })
                                                    && !editor.has_draft(cx)
                                            })
                                            .and_then(|plot| {
                                                plot.hit(&table, event.position)
                                                    .map(|index| Hover { key, plot, index })
                                            });
                                        if (next.is_some()
                                            || moving.get().is_some_and(|h| h.key == key))
                                            && moving.replace(next) != next
                                        {
                                            cx.notify(entity.entity_id());
                                        }
                                    } else if drag.is_some_and(|d| {
                                        d.key == key && d.scope.host == window.window_handle()
                                    }) {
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
                            let leave = hover.clone();
                            let id = entity.entity_id();
                            window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture && leave.take().is_some() {
                                    cx.notify(id);
                                }
                            });
                            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                                if phase == DispatchPhase::Capture && hover.take().is_some() {
                                    cx.notify(id);
                                }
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
        rgb(GRAPH_BACKGROUND),
        px(1.),
        rgb(GRAPH_BORDER),
        BorderStyle::Solid,
    ));
    if !table.min.is_finite() || !table.max.is_finite() || table.min >= table.max {
        return;
    }
    let points = table
        .points
        .iter()
        .filter(|p| p.time.is_finite() && p.value.is_finite());
    let color = rgb(CURVE);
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

fn coordinates(p: JMaskTablePoint, duration: f64) -> [String; 2] {
    [
        format!("x: {}", fixed(p.time * duration, 3)),
        format!("y: {}", fixed(p.value, 4)),
    ]
}

// Rust rounds decimal ties to even. Electron's toFixed rounds them away
// from zero. A binary float is exactly halfway at d decimal places iff
// multiplying by 2^(d+1) yields an odd integer. Avoid rounding a near-tie
// by multiplying by a decimal scale in floating point.
fn fixed(value: f64, digits: usize) -> String {
    debug_assert!(matches!(digits, 3 | 4));
    let numerator = value.abs() * (2_u32 << digits) as f64;
    if numerator % 2. == 1. {
        // The odd numerator fits in 53 bits, even before the factor of 625.
        let scaled = (numerator as u64 * 5_u64.pow(digits as u32)).div_ceil(2);
        let unit = 10_u64.pow(digits as u32);
        let sign = if value < 0. { "-" } else { "" };
        return format!("{sign}{}.{:0digits$}", scaled / unit, scaled % unit);
    }
    let value = if value == 0. { 0. } else { value };
    format!("{value:.digits$}")
}

fn label_origin(
    at: Point<Pixels>,
    clip: Bounds<Pixels>,
    label: Size<Pixels>,
    gap: Pixels,
) -> Point<Pixels> {
    let right = at.x + gap;
    let x = if right + label.width <= clip.right() {
        right
    } else {
        at.x - gap - label.width
    };
    point(
        x.clamp(clip.left(), (clip.right() - label.width).max(clip.left())),
        (at.y - label.height * 0.5)
            .clamp(clip.top(), (clip.bottom() - label.height).max(clip.top())),
    )
}

fn readout(plot: Plot, at: Point<Pixels>, text: [String; 2], window: &mut Window, cx: &mut App) {
    if plot.clip.size.width <= px(0.) || plot.clip.size.height <= px(0.) {
        return;
    }
    let radius = unit(4.).to_pixels(plot.rem);
    let leading = unit(TextRole::Subheadline.line_height()).to_pixels(plot.rem);
    let lines = text.map(|text| {
        let run = TextRun {
            len: text.len(),
            font: font(cx.theme().mono_font_family.clone()),
            color: rgb(palette::BRIGHT).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(
            text.into(),
            unit(TextRole::Subheadline.size()).to_pixels(plot.rem),
            &[run],
            None,
        )
    });
    let label = size(lines[0].width.max(lines[1].width), leading * 2.);
    let origin = label_origin(at, plot.clip, label, radius * 2.);
    window.with_content_mask(Some(ContentMask { bounds: plot.clip }), |window| {
        window.paint_quad(
            fill(
                Bounds::new(at - point(radius, radius), size(radius * 2., radius * 2.)),
                rgb(ACTIVE_POINT),
            )
            .corner_radii(radius),
        );
        for (i, line) in lines.into_iter().enumerate() {
            let _ = line.paint(
                origin + point(px(0.), leading * i as f32),
                leading,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn jmask_readout_rounds_exact_decimal_ties_like_electron() {
        assert_eq!(fixed(0.0625, 3), "0.063");
        assert_eq!(fixed(0.0625_f64.next_down(), 3), "0.062");
        assert_eq!(fixed(-0.03125, 4), "-0.0313");
        assert_eq!(fixed(-0., 4), "0.0000");
    }

    #[::core::prelude::v1::test]
    fn scrolled_hits_use_the_first_overlapping_point_and_the_scaled_radius() {
        let mut table = JMaskTable::with_endpoints(0., 4., 1., 3.);
        let point_value = JMaskTablePoint {
            time: 0.4,
            value: 2.,
        };
        table.points.insert(1, point_value);
        table.points.insert(2, point_value);
        for zoom in [1., 1.2] {
            let bounds = Bounds::new(
                point(px(-70.), px(215.)),
                size(px(600. * zoom), px(90. * zoom)),
            );
            let plot = Plot {
                bounds,
                rem: px(16. * zoom),
                viewport: size(px(900.), px(650.)),
                clip: bounds,
            };
            let at = plot.position(&table, point_value);
            assert_eq!(plot.hit(&table, at + point(px(5. * zoom), px(0.))), Some(1));
            assert_eq!(plot.hit(&table, at + point(px(5.1 * zoom), px(0.))), None);
            assert_eq!(
                coordinates(plot.value(&table, at), 4.),
                ["x: 1.600", "y: 2.0000"]
            );
            let endpoint = plot.value(&table, at);
            move_point(&mut table.points, 0, endpoint);
            assert_eq!(coordinates(table.points[0], 4.), ["x: 0.000", "y: 2.0000"]);
        }
    }

    #[::core::prelude::v1::test]
    fn coordinate_labels_flip_at_edges_and_anchor_inside_short_clips() {
        let visible = Bounds::new(point(px(41.), px(92.)), size(px(280.), px(40.)));
        let label = size(px(75.), px(32.));
        let gap = px(8.);
        assert_eq!(
            label_origin(visible.origin, visible, label, gap),
            point(px(49.), px(92.))
        );
        assert_eq!(
            label_origin(
                point(visible.right(), visible.bottom()),
                visible,
                label,
                gap
            ),
            point(px(238.), px(100.))
        );
        let tiny = Bounds::new(visible.origin, size(px(30.), px(7.)));
        assert_eq!(label_origin(tiny.center(), tiny, label, gap), tiny.origin);
    }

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
