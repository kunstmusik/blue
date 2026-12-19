//! MixerPanel owns one pointer preview at a time. Only release, reset and
//! keyboard or accessibility commands submit a revision-bound level edit.
use super::{MixerPanel, inserts::Scope, number::level_label};
use crate::style::{palette, scale, unit};
use blue_data::project::{MixerChannel, MixerEdit};
use gpui_kit::{component::tooltip::Tooltip, *};
use std::{cell::Cell, rc::Rc};

pub(super) const MIN_DB: f64 = -96.;
pub(super) const MAX_DB: f64 = 12.;
pub(super) const AUTOMATION_HINT: &str = "Level is controlled by automation";
pub(super) const MIN_HEIGHT: f32 = 60.;
const WIDTH: f32 = 24.;
const INSET: f32 = 12.;
const DB_SPAN: f64 = MAX_DB - MIN_DB;
const KEY_STEP: f64 = 0.1;

pub(super) struct Fader {
    focus: FocusHandle,
    geometry: Rc<Cell<Option<Geometry>>>,
}

impl Fader {
    pub(super) fn new(cx: &mut Context<MixerPanel>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            geometry: Rc::new(Cell::new(None)),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
    rem: Pixels,
}

impl Geometry {
    fn new(bounds: Bounds<Pixels>, viewport: Size<Pixels>, rem: Pixels) -> Option<Self> {
        (bounds.size.height > px(0.) && bounds.size.width > px(0.) && rem > px(0.)).then_some(
            Self {
                bounds,
                viewport,
                rem,
            },
        )
    }

    fn travel(self) -> Pixels {
        self.bounds.size.height.max(self.scaled(MIN_HEIGHT)) - self.scaled(2. * INSET)
    }

    fn scaled(self, value: f32) -> Pixels {
        px(value * scale(self.rem))
    }

    fn center_y(self, fraction: f64) -> Pixels {
        self.bounds.top() + self.scaled(INSET) + self.travel() * (1. - fraction as f32)
    }

    fn relative_db(self, original: f64, fraction: f64, dy: Pixels) -> f64 {
        if dy == px(0.) {
            return original;
        }
        let movement = f64::from(f32::from(dy)) / f64::from(f32::from(self.travel()));
        let next = (fraction + movement).clamp(0., 1.);
        round_db(MIN_DB + DB_SPAN * next.cbrt(), 100.)
    }

    fn paint(self, db: f64, active: bool, disabled: bool, window: &mut Window) {
        let x = self.bounds.center().x;
        let y = self.center_y(db_fraction(db));
        let bar = |y, width, height| {
            Bounds::new(
                point(x - self.scaled(width / 2.), y - self.scaled(height / 2.)),
                size(self.scaled(width), self.scaled(height)),
            )
        };
        let rail = Bounds::new(
            point(x - self.scaled(1.), self.center_y(1.)),
            size(self.scaled(2.), self.travel()),
        );
        let opacity = if disabled { 0.6 } else { 1. };
        window.paint_quad(
            fill(rail, rgb(palette::SURFACE_EDGE).opacity(0.7 * opacity))
                .corner_radii(self.scaled(1.)),
        );
        window.paint_quad(fill(
            bar(self.center_y(db_fraction(0.)), 10., 1.),
            rgb(palette::MUTED).opacity(opacity),
        ));
        window.paint_quad(quad(
            bar(y, 22., 10.),
            self.scaled(1.5),
            linear_gradient(
                180.,
                linear_color_stop(rgb(palette::EMPHASIS).opacity(opacity), 0.),
                linear_color_stop(rgb(palette::MUTED).opacity(opacity), 1.),
            ),
            self.scaled(1.),
            rgb(palette::ON_PRIMARY).opacity(opacity),
            BorderStyle::Solid,
        ));
        let line = if active {
            palette::FOCUS
        } else {
            palette::ON_PRIMARY
        };
        window.paint_quad(fill(bar(y, 18., 1.5), rgb(line).opacity(opacity)));
    }
}

fn db_fraction(db: f64) -> f64 {
    if db.is_finite() {
        ((db - MIN_DB) / DB_SPAN).clamp(0., 1.).powi(3)
    } else {
        0.
    }
}

fn round_db(db: f64, factor: f64) -> f64 {
    (db.clamp(MIN_DB, MAX_DB) * factor + 0.5).floor() / factor
}

fn keyboard_db(current: f64, key: &Keystroke) -> Option<f64> {
    if key.modifiers.platform || key.modifiers.control || key.modifiers.alt {
        return None;
    }
    let step = if key.modifiers.shift { 1. } else { KEY_STEP };
    let delta = match key.key.as_str() {
        "up" | "right" => step,
        "down" | "left" => -step,
        "pageup" => 1.,
        "pagedown" => -1.,
        "home" => return Some(MIN_DB),
        "end" => return Some(MAX_DB),
        _ => return None,
    };
    Some(round_db(current + delta, 10_000.))
}

pub(super) struct LevelDrag {
    host: AnyWindowHandle,
    scope: Scope,
    target: String,
    geometry: Geometry,
    origin_y: Pixels,
    original: f64,
    fraction: f64,
    preview: f64,
    reset: bool,
    _guards: [Subscription; 4],
}

impl MixerPanel {
    pub(super) fn displayed_level(&self, channel: &MixerChannel) -> f64 {
        self.level_drag
            .as_ref()
            .filter(|drag| drag.target == channel.id)
            .map_or(channel.level, |drag| drag.preview)
    }

    pub(super) fn fader(
        &self,
        index: usize,
        channel: &MixerChannel,
        display: &str,
        level: f64,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let control = &self.faders[&channel.id];
        let target = SharedString::from(channel.id.clone());
        let id = format!("mixer-fader-{index}");
        let disabled = channel.level_automated;
        let dragging = self
            .level_drag
            .as_ref()
            .is_some_and(|drag| drag.target == channel.id);

        let cell = control.geometry.clone();
        let focus = control.focus.clone();
        let measured_target = target.clone();
        let view = cx.weak_entity();
        let paint = canvas(
            move |bounds, window, cx| {
                let next = Geometry::new(bounds, window.viewport_size(), window.rem_size());
                if cell.replace(next) != next
                    && view.upgrade().is_some_and(|panel| {
                        panel.read(cx).level_drag.as_ref().is_some_and(|drag| {
                            drag.target == measured_target.as_ref() && Some(drag.geometry) != next
                        })
                    })
                {
                    let view = view.clone();
                    let target = measured_target.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |panel, cx| {
                            if panel.level_drag.as_ref().is_some_and(|drag| {
                                drag.target == target.as_ref() && Some(drag.geometry) != next
                            }) {
                                panel.cancel_level_drag(cx);
                            }
                        });
                    });
                }
                next
            },
            move |_, geometry, window, _| {
                if let Some(geometry) = geometry {
                    let active = !disabled
                        && (dragging
                            || focus.is_focused(window)
                            || geometry.bounds.contains(&window.mouse_position()));
                    geometry.paint(level, active, disabled, window);
                }
            },
        )
        .absolute()
        .inset_0();

        let slider = div()
            .relative()
            .id(SharedString::from(format!("mixer-fader-{target}")))
            .debug_selector({
                let id = id.clone();
                move || id.clone()
            })
            .accessibility_id(id)
            .role(Role::Slider)
            .aria_label(format!("Gain for {display}"))
            .aria_orientation(Orientation::Vertical)
            .aria_min_numeric_value(MIN_DB)
            .aria_max_numeric_value(MAX_DB)
            .aria_numeric_value_step(KEY_STEP)
            .aria_numeric_value(level)
            .aria_value(level_label(level))
            .w(unit(WIDTH))
            .min_h(unit(MIN_HEIGHT))
            .flex_1()
            .rounded(unit(3.))
            .child(paint);

        if disabled {
            return slider
                .aria_description(AUTOMATION_HINT)
                .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                .cursor_not_allowed()
                .tooltip(|window, cx| Tooltip::new(AUTOMATION_HINT).build(window, cx));
        }

        let key_target = target.clone();
        let key_scope = scope.clone();
        let base = channel.level;
        let mut slider = slider
            .track_focus(&control.focus)
            .tab_index(0)
            .cursor_pointer()
            .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
            .on_mouse_down(
                MouseButton::Left,
                Self::fader_press_handler(target, scope, cx),
            )
            .on_key_down(cx.listener(move |panel, event: &KeyDownEvent, window, cx| {
                if let Some(next) = keyboard_db(base, &event.keystroke) {
                    window.prevent_default();
                    cx.stop_propagation();
                    panel.command_level(key_target.as_ref(), &key_scope, next, window, cx);
                }
            }));
        for (action, step) in [
            (AccessibleAction::Increment, KEY_STEP),
            (AccessibleAction::Decrement, -KEY_STEP),
        ] {
            let target = channel.id.clone();
            let scope = scope.clone();
            let apply = cx.listener(move |panel, _: &(), window, cx| {
                panel.command_level(&target, &scope, round_db(base + step, 10_000.), window, cx);
            });
            slider = slider.on_a11y_action(action, move |_, window, cx| apply(&(), window, cx));
        }
        slider
    }

    fn level_target(&self, target: &str, scope: &Scope, window: &Window, cx: &App) -> Option<f64> {
        if self.draft.is_some()
            || !scope.current(self, window, cx)
            || self.project.read(cx).prompt_active()
        {
            return None;
        }
        self.state
            .as_ref()?
            .mixer
            .channels
            .iter()
            .find(|channel| channel.id == target && !channel.level_automated)
            .map(|channel| channel.level)
    }

    fn fader_press_handler(
        target: SharedString,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
        let receiver = cx.weak_entity();
        let origin = scope.clone();
        move |event, window, cx| {
            let Some(panel) = receiver.upgrade() else {
                return;
            };
            let current = panel.read(cx);
            if current.draft.is_none() {
                panel.update(cx, |panel, cx| {
                    panel.press_level(&target, &origin, event, window, cx)
                });
                return;
            }
            if !origin.current(current, window, cx) {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }

            // Settle the text owner's operation before taking the pointer.
            // Only its revision can change. Keep the captured document and host.
            let Some(owner) = current.owner.upgrade() else {
                return;
            };
            let Some(stamp) = current.stamp(cx) else {
                return;
            };
            let root = crate::window_content_id(window, cx);
            let presentation = current.presentation;
            window.prevent_default();
            cx.stop_propagation();
            if !owner.update(cx, |owner, cx| owner.settle_mixer(None, window, cx)) {
                return;
            }

            panel.update(cx, |panel, cx| {
                panel.refresh(cx);
                if panel.presentation != presentation
                    || crate::window_content_id(window, cx) != root
                    || panel
                        .stamp(cx)
                        .is_none_or(|current| current.document != stamp.document)
                {
                    return;
                }
                if let Some(scope) = Scope::new(panel, window, cx) {
                    panel.press_level(&target, &scope, event, window, cx);
                }
            });
        }
    }

    fn press_level(
        &mut self,
        target: &str,
        scope: &Scope,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.level_drag.is_some() {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if !scope.current(self, window, cx) {
            return;
        }
        let Some(fader) = self.faders.get(target) else {
            return;
        };
        let focus = fader.focus.clone();
        let Some(geometry) = fader.geometry.get() else {
            return;
        };
        if geometry.rem != window.rem_size() || geometry.viewport != window.viewport_size() {
            return;
        }

        let Some(original) = self.level_target(target, scope, window, cx) else {
            return;
        };
        focus.focus(window, cx);
        window.prevent_default();
        cx.stop_propagation();

        let view = cx.weak_entity();
        let host = window.window_handle();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            if key.key == "escape"
                && !key.modifiers.shift
                && !key.modifiers.platform
                && !key.modifiers.control
                && !key.modifiers.alt
                && window.window_handle() == host
                && view
                    .update(cx, |panel, cx| panel.cancel_level_drag(cx))
                    .unwrap_or(false)
            {
                window.prevent_default();
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus, window, |panel, _, cx| {
            panel.cancel_level_drag(cx);
        });
        let activation = cx.observe_window_activation(window, |panel, window, cx| {
            if !window.is_window_active() {
                panel.cancel_level_drag(cx);
            }
        });
        let resize = cx.observe_window_bounds(window, |panel, _, cx| {
            panel.cancel_level_drag(cx);
        });
        self.level_drag = Some(LevelDrag {
            host,
            scope: scope.clone(),
            target: target.to_owned(),
            geometry,
            origin_y: event.position.y,
            original,
            fraction: db_fraction(original),
            preview: original,
            reset: event.click_count == 2,
            _guards: [escape, blur, activation, resize],
        });
        cx.notify();
    }

    pub(super) fn capture_level_mouse(cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let host = window.window_handle();
                let owns_mouse = move |cx: &App| {
                    view.upgrade().filter(|panel| {
                        panel
                            .read(cx)
                            .level_drag
                            .as_ref()
                            .is_some_and(|drag| drag.host == host)
                    })
                };
                let move_owner = owns_mouse.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(panel) = move_owner(cx)
                    {
                        panel.update(cx, |panel, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                panel.move_level(event.position.y, window, cx);
                            } else {
                                panel.cancel_level_drag(cx);
                            }
                        });
                    }
                });
                let release_owner = owns_mouse.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(panel) = release_owner(cx)
                    {
                        panel.update(cx, |panel, cx| {
                            panel.release_level(event.position, window, cx)
                        });
                    }
                });
                let cancel_capture = move |phase, cx: &mut App| {
                    if phase == DispatchPhase::Capture
                        && let Some(panel) = owns_mouse(cx)
                    {
                        panel.update(cx, |panel, cx| panel.cancel_level_drag(cx));
                    }
                };
                let on_exit = cancel_capture.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    on_exit(phase, cx);
                });
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                    cancel_capture(phase, cx);
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }

    fn move_level(&mut self, y: Pixels, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.level_drag.as_ref() else {
            return false;
        };
        let fader = &self.faders[&drag.target];
        if !window.is_window_active()
            || !fader.focus.is_focused(window)
            || self
                .level_target(&drag.target, &drag.scope, window, cx)
                .is_none()
            || fader.geometry.get() != Some(drag.geometry)
            || window.rem_size() != drag.geometry.rem
            || window.viewport_size() != drag.geometry.viewport
        {
            self.cancel_level_drag(cx);
            return false;
        }
        let drag = self.level_drag.as_mut().unwrap();
        if !drag.reset {
            let next = drag
                .geometry
                .relative_db(drag.original, drag.fraction, drag.origin_y - y);
            if next != drag.preview {
                drag.preview = next;
                cx.notify();
            }
        }
        cx.stop_propagation();
        true
    }

    fn release_level(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if self.move_level(position.y, window, cx) {
            let drag = self.level_drag.take().unwrap();
            if !drag.reset || drag.geometry.bounds.contains(&position) {
                let next = if drag.reset { 0. } else { drag.preview };
                self.command_level(&drag.target, &drag.scope, next, window, cx);
            }
            cx.notify();
        }
    }

    fn command_level(
        &mut self,
        target: &str,
        scope: &Scope,
        next: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_level_drag(cx);
        if self
            .level_target(target, scope, window, cx)
            .is_some_and(|value| value != next)
        {
            self.publish(
                scope,
                MixerEdit::SetChannelLevel {
                    target: target.to_owned(),
                    level: next,
                },
                window,
                cx,
            );
        }
    }

    pub(super) fn cancel_level_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let cancelled = self.level_drag.take().is_some();
        if cancelled {
            cx.notify();
        }
        cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn taper_matches_electron_and_keeps_the_exact_press_value() {
        assert_eq!(db_fraction(MIN_DB), 0.);
        assert_eq!(db_fraction(MAX_DB), 1.);
        assert!((db_fraction(0.) - 512. / 729.).abs() < 1e-12);
        assert_eq!(db_fraction(-42.), 0.125);
        let bounds = Bounds::new(Point::default(), size(px(24.), px(240.)));
        let fader = Geometry::new(bounds, bounds.size, px(16.)).unwrap();
        assert_eq!(fader.relative_db(-6., db_fraction(-6.), px(-125.)), MIN_DB);
        for zoom in [1., 1.2, 1.5, 1.] {
            let viewport = size(px(900.), px(650.));
            let bounds = Bounds::new(point(px(5.), px(20.)), size(px(24. * zoom), px(50. * zoom)));
            let geometry = Geometry::new(bounds, viewport, px(16. * zoom)).unwrap();
            let half = geometry.travel() / 2.;
            assert!((f32::from(half) / zoom - 18.).abs() < 1e-4);
            assert_eq!(geometry.relative_db(MIN_DB, 0., half), -10.28);
            assert_eq!(geometry.relative_db(0., db_fraction(0.), px(500.)), MAX_DB);
            assert_eq!(geometry.relative_db(0., db_fraction(0.), px(-500.)), MIN_DB);
            for original in [-102.12345, -31.56789, 28.12345] {
                assert_eq!(
                    geometry.relative_db(original, db_fraction(original), px(0.)),
                    original
                );
            }
            assert!(Geometry::new(Bounds::default(), viewport, px(16. * zoom)).is_none());
        }
    }
}
