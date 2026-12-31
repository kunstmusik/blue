//! The Send modal owns linear amount previews. Each pointer capture or
//! sequence of held keys settles once against its captured editor stamp.
use super::{GesturePreview, MixerPanel, SendDialog, palette, unit};
use blue_data::project::MixerEdit;
use gpui_kit::*;
use std::{cell::Cell, rc::Rc};

const STEP: f64 = 0.01;
const KNOB_RADIUS: f32 = 8.;
const AUTOMATED: &str = "The send amount is controlled by automation.";

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Geometry {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
}

impl Geometry {
    fn radius(self) -> Pixels {
        unit(KNOB_RADIUS).to_pixels(self.rem)
    }

    fn travel(self) -> Pixels {
        self.bounds.size.width - self.radius() * 2.
    }

    fn left(self) -> Pixels {
        self.bounds.left() + self.radius()
    }

    fn amount_at(self, x: Pixels) -> f64 {
        quantize(f64::from((x - self.left()) / self.travel()))
    }

    fn thumb(self, value: f64) -> Pixels {
        self.left() + self.travel() * value.clamp(0., 1.) as f32
    }

    fn matches(self, window: &Window) -> bool {
        self.rem == window.rem_size() && self.viewport == window.viewport_size()
    }

    fn paint(self, value: f64, disabled: bool, window: &mut Window) {
        if self.travel() <= px(0.) {
            return;
        }
        let center = self.bounds.center().y;
        let height = unit(8.).to_pixels(self.rem);
        let x = self.thumb(value);
        let left = self.bounds.left();
        let accent = rgb(if disabled {
            palette::MUTED
        } else {
            palette::FOCUS
        });
        let track = |width| Bounds::new(point(left, center - height / 2.), size(width, height));
        window
            .paint_quad(fill(track(self.travel()), rgb(palette::MUTED)).corner_radii(height / 2.));
        let inset = unit(1.).to_pixels(self.rem);
        let fill_height = height - inset * 2.;
        let middle = Bounds::new(
            point(left + inset, center - fill_height / 2.),
            size((x - left - inset).max(px(0.)), fill_height),
        );
        window.paint_quad(fill(middle, accent).corner_radii(fill_height / 2.));
        let radius = self.radius();
        window.paint_quad(
            fill(
                Bounds::new(
                    point(x - radius, center - radius),
                    size(radius * 2., radius * 2.),
                ),
                accent,
            )
            .corner_radii(radius),
        );
    }
}

pub(super) enum AmountGesture {
    Pointer {
        geometry: Geometry,
        base: f64,
        start_x: Pixels,
        on_thumb: bool,
        preview: f64,
        live: Option<GesturePreview>,
    },
    Keyboard {
        preview: f64,
        live: Option<GesturePreview>,
        pressed: Vec<String>,
    },
}

impl AmountGesture {
    pub(super) fn preview(&self) -> f64 {
        match self {
            Self::Pointer { preview, .. } | Self::Keyboard { preview, .. } => *preview,
        }
    }
}

fn quantize(amount: f64) -> f64 {
    (amount.clamp(0., 1.) * 100.).round() / 100.
}

fn key_amount(key: &str, amount: f64) -> Option<f64> {
    // Electron steps the integer percent thumb, even for imported fractional values.
    let units = (amount.clamp(0., 1.) * 100.).round();
    let next = match key {
        "left" | "down" => units - 1.,
        "right" | "up" => units + 1.,
        "pageup" => units + 10.,
        "pagedown" => units - 10.,
        "home" => 0.,
        "end" => 100.,
        _ => return None,
    };
    Some(next.clamp(0., 100.) / 100.)
}

impl MixerPanel {
    pub(in crate::workbench) fn cancel_send_amount(&mut self, cx: &mut Context<Self>) -> bool {
        let cancelled = self
            .send_dialog
            .as_mut()
            .and_then(SendDialog::editor_mut)
            .and_then(|editor| editor.gesture.take())
            .is_some();
        if cancelled {
            cx.notify();
        }
        cancelled
    }

    fn amount_ready(
        &self,
        form: EntityId,
        window: &Window,
        cx: &App,
    ) -> Option<(&SendDialog, f64)> {
        let dialog = self
            .send_dialog
            .as_ref()
            .filter(|dialog| dialog.form == form && dialog.ready(self, window, cx))?;
        let editor = dialog.editor()?;
        let send = editor.entry.send.as_ref()?;
        (!send.amount_automated && !editor.destination_open).then_some((dialog, send.amount))
    }

    fn amount_press(
        &mut self,
        form: EntityId,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((dialog, base)) = self
            .amount_ready(form, window, cx)
            .filter(|_| window.is_window_active())
        else {
            return;
        };
        let editor = dialog.editor().unwrap();
        if editor.gesture.is_some() {
            return;
        }
        let Some(geometry) = editor
            .geometry
            .get()
            .filter(|geometry| geometry.matches(window) && geometry.travel() > px(0.))
        else {
            return;
        };
        let on_thumb = (x - geometry.thumb(base)).abs() <= geometry.radius();
        let preview = if on_thumb {
            base
        } else {
            geometry.amount_at(x)
        };
        let live = self.begin_amount_preview(dialog, base, cx);
        if preview != base
            && let Some(live) = &live
        {
            live.update(preview);
        }
        dialog.focus.amount.focus(window, cx);
        self.send_dialog
            .as_mut()
            .unwrap()
            .editor_mut()
            .unwrap()
            .gesture = Some(AmountGesture::Pointer {
            geometry,
            base,
            start_x: x,
            on_thumb,
            preview,
            live,
        });
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn pointer_amount(
        &mut self,
        form: EntityId,
        x: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<f64> {
        if !window.is_window_active()
            || !self
                .amount_ready(form, window, cx)
                .is_some_and(|(dialog, _)| dialog.focus.amount.is_focused(window))
        {
            self.cancel_send_amount(cx);
            return None;
        }
        let editor = self.send_dialog.as_mut()?.editor_mut()?;
        let Some(AmountGesture::Pointer {
            geometry,
            base,
            start_x,
            on_thumb,
            preview,
            live,
        }) = editor.gesture.as_mut()
        else {
            return None;
        };
        if !geometry.matches(window) || editor.geometry.get() != Some(*geometry) {
            self.cancel_send_amount(cx);
            return None;
        }
        let next = if *on_thumb {
            let dx = x - *start_x;
            if dx == px(0.) {
                *base
            } else {
                quantize(*base + f64::from(dx / geometry.travel()))
            }
        } else {
            geometry.amount_at(x)
        };
        if *preview != next {
            *preview = next;
            if let Some(live) = live {
                live.update(next);
            }
            cx.notify();
        }
        Some(next)
    }

    fn amount_release(
        &mut self,
        form: EntityId,
        x: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.pointer_amount(form, x, window, cx).is_some() {
            self.finish_amount(form, window, cx);
        }
    }

    fn amount_key_down(
        &mut self,
        form: EntityId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if !window.is_window_active() || key.modifiers != Modifiers::default() {
            return;
        }
        let Some((dialog, base)) = self
            .amount_ready(form, window, cx)
            .filter(|(dialog, _)| dialog.focus.amount.is_focused(window))
        else {
            return;
        };
        let gesture = &dialog.editor().unwrap().gesture;
        let now = gesture.as_ref().map_or(base, AmountGesture::preview);
        let Some(next) = key_amount(&key.key, now) else {
            return;
        };
        let new_live = if gesture.is_none() && !event.is_held {
            self.begin_amount_preview(dialog, base, cx)
        } else {
            None
        };
        window.prevent_default();
        cx.stop_propagation();
        let gesture = &mut self
            .send_dialog
            .as_mut()
            .unwrap()
            .editor_mut()
            .unwrap()
            .gesture;
        match gesture {
            Some(AmountGesture::Pointer { .. }) => return,
            Some(AmountGesture::Keyboard {
                pressed,
                preview,
                live,
            }) => {
                if !pressed.contains(&key.key) {
                    pressed.push(key.key.clone());
                }
                if *preview != next {
                    *preview = next;
                    if let Some(live) = live {
                        live.update(next);
                    }
                }
            }
            None if !event.is_held => {
                if next != base
                    && let Some(live) = &new_live
                {
                    live.update(next);
                }
                *gesture = Some(AmountGesture::Keyboard {
                    pressed: vec![key.key.clone()],
                    preview: next,
                    live: new_live,
                });
            }
            None => return,
        }
        cx.notify();
    }

    fn amount_key_up(
        &mut self,
        form: EntityId,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self
            .send_dialog
            .as_mut()
            .filter(|dialog| dialog.form == form && dialog.focus.amount.is_focused(window))
        else {
            return;
        };
        let gesture = &mut dialog.editor_mut().unwrap().gesture;
        let Some(AmountGesture::Keyboard { pressed, .. }) = gesture else {
            return;
        };
        if !pressed.contains(&event.keystroke.key) {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        pressed.retain(|key| key != &event.keystroke.key);
        if pressed.is_empty() {
            self.finish_amount(form, window, cx);
        }
    }

    fn begin_amount_preview(
        &self,
        dialog: &SendDialog,
        value: f64,
        cx: &App,
    ) -> Option<GesturePreview> {
        let entry = &dialog.editor()?.entry;
        self.begin_preview(&entry.id, &entry.send.as_ref()?.parameter_id, value, cx)
    }

    fn finish_amount(&mut self, form: EntityId, window: &Window, cx: &mut Context<Self>) {
        let Some(gesture) = self
            .send_dialog
            .as_mut()
            .filter(|dialog| dialog.form == form)
            .and_then(SendDialog::editor_mut)
            .and_then(|editor| editor.gesture.take())
        else {
            return;
        };
        let (amount, live) = match gesture {
            AmountGesture::Pointer { preview, live, .. }
            | AmountGesture::Keyboard { preview, live, .. } => (preview, live),
        };
        cx.notify();
        if window.is_window_active()
            && let Some((dialog, base)) = self.amount_ready(form, window, cx)
            && amount != base
        {
            let target = dialog.editor().unwrap().entry.id.clone();
            self.edit_send(
                form,
                MixerEdit::SetSendAmount { target, amount },
                live,
                window,
                cx,
            );
        }
    }
}

pub(super) fn slider(
    panel: &WeakEntity<MixerPanel>,
    dialog: &SendDialog,
    form: EntityId,
) -> Stateful<Div> {
    let editor = dialog.editor().unwrap();
    let send = editor.entry.send.as_ref().unwrap();
    let value = editor
        .gesture
        .as_ref()
        .map_or(send.amount, AmountGesture::preview);
    let measured: Rc<Cell<Option<Geometry>>> = editor.geometry.clone();
    let send_automated = send.amount_automated;

    let paint = canvas(
        move |bounds, window, _| {
            let geometry = Geometry {
                bounds,
                rem: window.rem_size(),
                viewport: window.viewport_size(),
            };
            measured.set(Some(geometry));
            geometry
        },
        move |_, geometry, window, _| geometry.paint(value, send_automated, window),
    )
    .absolute()
    .inset_0();
    let mut rail = div()
        .id("mixer-send-amount")
        .debug_selector(|| "mixer-send-amount".into())
        .role(Role::Slider)
        .aria_label(format!(
            "Send amount for {}",
            super::display_destination(&editor.entry.name)
        ))
        .aria_orientation(Orientation::Horizontal)
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
        .aria_numeric_value_step(STEP)
        .aria_numeric_value(value)
        .aria_value(crate::workbench::transport::format::fixed(value, 2))
        .relative()
        .min_w_0()
        .flex_1()
        .h(unit(16.))
        .rounded(unit(4.))
        .child(paint);
    if send.amount_automated {
        rail = rail
            .aria_description(AUTOMATED)
            .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
            .cursor_not_allowed();
    } else {
        let press = panel.clone();
        let key_down = panel.clone();
        let key_up = panel.clone();
        rail = rail
            .track_focus(&dialog.focus.amount)
            .cursor_pointer()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = press.update(cx, |panel, cx| {
                    panel.amount_press(form, event.position.x, window, cx)
                });
            })
            .on_key_down(move |event, window, cx| {
                let _ = key_down.update(cx, |panel, cx| {
                    panel.amount_key_down(form, event, window, cx)
                });
            })
            .on_key_up(move |event, window, cx| {
                let _ = key_up.update(cx, |panel, cx| panel.amount_key_up(form, event, window, cx));
            })
            .child(capture(panel.clone(), dialog.host, form));
    }
    rail
}

fn capture(
    panel: WeakEntity<MixerPanel>,
    host: AnyWindowHandle,
    form: EntityId,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            let view = panel.clone();
            let owner = move |cx: &App| {
                view.upgrade().filter(|panel| {
                    panel
                        .read(cx)
                        .send_dialog
                        .as_ref()
                        .filter(|dialog| dialog.host == host && dialog.form == form)
                        .and_then(SendDialog::editor)
                        .is_some_and(|editor| {
                            matches!(editor.gesture, Some(AmountGesture::Pointer { .. }))
                        })
                })
            };
            let moving = owner.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && let Some(panel) = moving(cx)
                {
                    panel.update(cx, |panel, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            panel.pointer_amount(form, event.position.x, window, cx);
                        } else {
                            panel.cancel_send_amount(cx);
                        }
                    });
                    cx.stop_propagation();
                }
            });
            let release = owner.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && let Some(panel) = release(cx)
                {
                    panel.update(cx, |panel, cx| {
                        panel.amount_release(form, event.position.x, window, cx)
                    });
                    cx.stop_propagation();
                }
            });
            let exit = owner.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && let Some(panel) = exit(cx)
                {
                    panel.update(cx, |panel, cx| panel.cancel_send_amount(cx));
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && let Some(panel) = owner(cx)
                {
                    panel.update(cx, |panel, cx| panel.cancel_send_amount(cx));
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size(px(0.))
}
