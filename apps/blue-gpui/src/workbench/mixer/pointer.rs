//! A slider takes the pointer after any existing text draft settles.
//! Both controls share window capture and cancellation.
use super::{MixerPanel, inserts::Scope};
use gpui_kit::*;

impl MixerPanel {
    pub(super) fn slider_press_handler<F>(
        scope: &Scope,
        cx: &Context<Self>,
        press: F,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<F>
    where
        F: Fn(&mut Self, &Scope, &MouseDownEvent, &mut Window, &mut Context<Self>) + 'static,
    {
        let receiver = cx.weak_entity();
        let origin = scope.clone();
        move |event, window, cx| {
            let Some(panel) = receiver.upgrade() else {
                return;
            };
            let current = panel.read(cx);
            if current.level_drag.is_some() || current.pan_drag.is_some() {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            if current.draft.is_none() {
                panel.update(cx, |panel, cx| press(panel, &origin, event, window, cx));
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
                    press(panel, &scope, event, window, cx);
                }
            });
        }
    }

    pub(super) fn slider_guards(
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 4] {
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
                    .update(cx, |panel, cx| panel.cancel_slider_drag(cx))
                    .unwrap_or(false)
            {
                window.prevent_default();
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(focus, window, |panel, _, cx| {
            panel.cancel_slider_drag(cx);
        });
        let activation = cx.observe_window_activation(window, |panel, window, cx| {
            if !window.is_window_active() {
                panel.cancel_slider_drag(cx);
            }
        });
        let resize = cx.observe_window_bounds(window, |panel, _, cx| {
            panel.cancel_slider_drag(cx);
        });
        [escape, blur, activation, resize]
    }

    pub(super) fn cancel_slider_drag(&mut self, cx: &mut Context<Self>) -> bool {
        self.cancel_level_drag(cx) || self.cancel_pan_drag(cx)
    }

    pub(super) fn cancel_row_press(&mut self, cx: &mut Context<Self>) {
        // Changing the row element ID expires GPUI's pending mouse-down.
        if self.row_activation.take().is_some() {
            self.row_epoch = self.row_epoch.wrapping_add(1);
            cx.notify();
        }
    }

    pub(super) fn capture_mixer_mouse(cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let host = window.window_handle();
                let pending_press = view.clone();
                let row_owner = view.clone();
                let owns_mouse = move |cx: &App| {
                    view.upgrade().filter(|panel| {
                        let panel = panel.read(cx);
                        panel
                            .level_drag
                            .as_ref()
                            .is_some_and(|drag| drag.host == host)
                            || panel
                                .pan_drag
                                .as_ref()
                                .is_some_and(|drag| drag.host == host)
                    })
                };
                let move_owner = owns_mouse.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left)
                        && let Some(owner) = row_owner.upgrade()
                        && owner.read(cx).host == Some(host)
                    {
                        if owner.read(cx).active_row_move.upgrade().is_some() {
                            cx.stop_active_drag(window);
                        } else if owner.read(cx).row_activation.is_some() {
                            owner.update(cx, |panel, cx| panel.cancel_row_press(cx));
                            // GPUI can otherwise start a drag in bubble using
                            // just the old press and the distance travelled.
                            cx.stop_propagation();
                        }
                    }
                    if let Some(panel) = move_owner(cx) {
                        panel.update(cx, |panel, cx| {
                            if event.pressed_button != Some(MouseButton::Left) {
                                panel.cancel_slider_drag(cx);
                            } else if panel.pan_drag.is_some() {
                                panel.move_pan(event.position, window, cx);
                            } else {
                                panel.move_level(event.position.y, window, cx);
                            }
                        });
                    }
                });
                let release_owner = owns_mouse.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(owner) = pending_press.upgrade()
                        && owner.read(cx).host == Some(host)
                        && owner.read(cx).row_activation.is_some()
                    {
                        owner.update(cx, |panel, _| panel.row_activation = None);
                    }
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(panel) = release_owner(cx)
                    {
                        panel.update(cx, |panel, cx| {
                            if panel.pan_drag.is_some() {
                                panel.release_pan(event.position, window, cx);
                            } else {
                                panel.release_level(event.position, window, cx);
                            }
                        });
                    }
                });
                let cancel_capture = move |phase, cx: &mut App| {
                    if phase == DispatchPhase::Capture
                        && let Some(panel) = owns_mouse(cx)
                    {
                        panel.update(cx, |panel, cx| panel.cancel_slider_drag(cx));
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
}
