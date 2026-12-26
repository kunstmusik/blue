//! The active slider owns its pan preview. A media observation can change
//! valid controls independently of the document revision.
use super::{GesturePreview, MixerPanel, Request, inserts::Scope};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, scale, unit};
use blue_data::project::{
    MixerChannel, MixerChannelKind, MixerEdit, MixerPanControl, MixerPanMode,
};
use gpui_kit::{
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, rc::Rc};

use MixerPanControl::{Left, Position, Right, Width};
use MixerPanMode::{Balance, DualPan, StereoPan};

const STEP: f64 = 0.01;
const THUMB_WIDTH: f32 = 8.;
const AUTOMATION_HINT: &str = "Pan is controlled by automation";

pub(super) struct Panner {
    mono: bool,
    sliders: [Slider; 4],
}

struct Slider {
    focus: FocusHandle,
    geometry: Rc<Cell<Option<Geometry>>>,
}

impl Panner {
    pub(super) fn new(cx: &mut Context<MixerPanel>) -> Self {
        Self {
            mono: false,
            sliders: std::array::from_fn(|_| Slider {
                focus: cx.focus_handle().tab_stop(true),
                geometry: Rc::new(Cell::new(None)),
            }),
        }
    }

    pub(super) fn set_mono(&mut self, mono: bool) {
        if self.mono != mono {
            self.mono = mono;
            for slider in &self.sliders {
                slider.geometry.set(None);
            }
        }
    }

    fn controls(&self, mode: MixerPanMode) -> &'static [MixerPanControl] {
        match (self.mono, mode) {
            (true, _) | (_, Balance) => &[Position],
            (_, StereoPan) => &[Position, Width],
            (_, DualPan) => &[Left, Right],
        }
    }
}

fn index(control: MixerPanControl) -> usize {
    match control {
        Position => 0,
        Width => 1,
        Left => 2,
        Right => 3,
    }
}

fn field_name(control: MixerPanControl) -> &'static str {
    match control {
        Position => "position",
        Width => "width",
        Left => "left",
        Right => "right",
    }
}

fn stored_pan(channel: &MixerChannel, control: MixerPanControl) -> f64 {
    match control {
        Position => channel.pan,
        Width => channel.pan_width,
        Left => channel.dual_pan_left,
        Right => channel.dual_pan_right,
    }
}

fn reset(control: MixerPanControl) -> f64 {
    match control {
        Position => 0.5,
        Left => 0.,
        Width | Right => 1.,
    }
}

fn mode_name(mode: MixerPanMode) -> &'static str {
    match mode {
        Balance => "Balance",
        StereoPan => "Stereo Pan",
        DualPan => "Dual Pan",
    }
}

fn round_pan(v: f64) -> f64 {
    (v.clamp(0., 1.) * 100.).round() / 100.
}

fn value_label(control: MixerPanControl, value: f64) -> String {
    if control == Width {
        return format!("{:.0}%", (value * 100.).round());
    }
    let signed = (round_pan(value) * 100.).round() as i32 * 2 - 100;
    match signed.cmp(&0) {
        std::cmp::Ordering::Less => format!("L{}", -signed),
        std::cmp::Ordering::Equal => "C".into(),
        std::cmp::Ordering::Greater => format!("R{signed}"),
    }
}

fn disclosed_width(position: f64, width: f64) -> Option<f64> {
    let effective = 2. * width * position.min(1. - position);
    (position < 0.1 || position > 0.9 || effective < width - 0.01).then_some(effective)
}

fn keyboard_pan(value: f64, key: &Keystroke) -> Option<f64> {
    if key.modifiers.platform || key.modifiers.control || key.modifiers.alt {
        return None;
    }
    Some(round_pan(match key.key.as_str() {
        "left" | "down" => value - STEP,
        "right" | "up" => value + STEP,
        "pagedown" => value - 0.1,
        "pageup" => value + 0.1,
        "home" => 0.,
        "end" => 1.,
        _ => return None,
    }))
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
    rem: Pixels,
}

impl Geometry {
    fn inset(self) -> Pixels {
        px((THUMB_WIDTH / 2. + 1.) * scale(self.rem))
    }

    fn travel(self) -> Pixels {
        self.bounds.size.width - self.inset() * 2.
    }

    fn position(self, x: Pixels) -> f64 {
        round_pan(f64::from(
            (x - self.bounds.left() - self.inset()) / self.travel(),
        ))
    }

    fn paint(self, value: f64, control: MixerPanControl, disabled: bool, window: &mut Window) {
        let zoom = scale(self.rem);
        let center = self.bounds.left() + self.inset() + self.travel() * value as f32;
        if control != Width {
            let notch = Bounds::new(
                point(self.bounds.center().x - px(zoom / 2.), self.bounds.top()),
                size(px(zoom), self.bounds.size.height),
            );
            window.paint_quad(fill(notch, rgb(palette::SURFACE_EDGE)));
        }
        let thumb = Bounds::new(
            point(
                center - px(THUMB_WIDTH * zoom / 2.),
                self.bounds.center().y - px(6. * zoom),
            ),
            size(px(THUMB_WIDTH * zoom), px(12. * zoom)),
        );
        let opacity = if disabled { 0.45 } else { 1. };
        window.paint_quad(
            fill(thumb, rgb(palette::PRIMARY).opacity(opacity)).corner_radii(px(2. * zoom)),
        );
    }
}

#[derive(Clone)]
struct PanScope {
    scope: Scope,
    media_revision: u64,
}

impl PanScope {
    fn current(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        self.media_revision == panel.project.read(cx).media_revision()
            && self.scope.current(panel, window, cx)
    }

    fn publish(
        &self,
        panel: &MixerPanel,
        op: MixerEdit,
        live: Option<GesturePreview>,
        window: &Window,
        cx: &mut Context<MixerPanel>,
    ) {
        if self.current(panel, window, cx) && !panel.project.read(cx).prompt_active() {
            cx.emit(
                Request::new(panel, &self.scope, op, Some(self.media_revision)).with_preview(live),
            );
        }
    }
}

pub(super) struct PanDrag {
    pub(super) host: AnyWindowHandle,
    scope: PanScope,
    target: String,
    control: MixerPanControl,
    geometry: Geometry,
    // A press on the handle keeps the exact value until the pointer moves.
    origin_x: Pixels,
    on_thumb: bool,
    original: f64,
    preview: f64,
    live: Option<GesturePreview>,
    reset: bool,
    _guards: [Subscription; 4],
}

impl MixerPanel {
    pub(super) fn refresh_panners(&mut self, cx: &mut Context<Self>) {
        let mut previous = std::mem::take(&mut self.panners);
        self.panners = self
            .state
            .iter()
            .flat_map(|state| &state.mixer.channels)
            .map(|channel| {
                let mono = channel.kind == MixerChannelKind::Source
                    && self.project.read(cx).mono_track(&channel.association);
                let mut panner = previous
                    .remove(&channel.id)
                    .unwrap_or_else(|| Panner::new(cx));
                panner.set_mono(mono);
                (channel.id.clone(), panner)
            })
            .collect();
    }

    pub(super) fn pan_section_height(&self) -> f32 {
        self.state
            .iter()
            .filter(|state| state.mixer.panning_enabled)
            .flat_map(|state| &state.mixer.channels)
            .map(|channel| {
                let panner = &self.panners[&channel.id];
                match (panner.mono, channel.pan_mode) {
                    (true, _) | (_, Balance) => 48.,
                    (_, DualPan) => 68.,
                    (_, StereoPan) => {
                        let position = self.displayed_pan(channel, Position);
                        let width = self.displayed_pan(channel, Width);
                        if disclosed_width(position, width).is_some() {
                            96.
                        } else {
                            68.
                        }
                    }
                }
            })
            .fold(0., f32::max)
    }

    fn displayed_pan(&self, channel: &MixerChannel, control: MixerPanControl) -> f64 {
        self.pan_drag
            .as_ref()
            .filter(|drag| drag.target == channel.id && drag.control == control)
            .map_or_else(|| stored_pan(channel, control), |drag| drag.preview)
    }

    pub(super) fn pan_section(
        &self,
        strip: usize,
        channel: &MixerChannel,
        display: &str,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Div {
        let panner = &self.panners[&channel.id];
        let scope = PanScope {
            scope: scope.clone(),
            media_revision: self.media_revision,
        };
        let width = (!panner.mono && channel.pan_mode == StereoPan)
            .then(|| {
                disclosed_width(
                    self.displayed_pan(channel, Position),
                    self.displayed_pan(channel, Width),
                )
            })
            .flatten();
        div()
            .debug_selector(move || format!("mixer-pan-section-{strip}"))
            .flex()
            .flex_col()
            .flex_none()
            .gap(unit(4.))
            .px(unit(4.))
            .py(unit(4.))
            .when(panner.mono, |section| {
                section.child(
                    div()
                        .debug_selector(move || format!("mixer-mono-pan-{strip}"))
                        .text_center()
                        .blue_text(TextRole::Subheadline)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette::MUTED))
                        .child("Pan"),
                )
            })
            .when(!panner.mono, |section| {
                section.child(Self::pan_mode_selector(strip, channel, display, &scope, cx))
            })
            .children(
                panner
                    .controls(channel.pan_mode)
                    .iter()
                    .map(|&control| self.pan_slider(strip, channel, control, display, &scope, cx)),
            )
            .when_some(width, |section, width| {
                section.child(
                    div()
                        .id(("mixer-effective-width", strip))
                        .debug_selector(move || format!("mixer-effective-width-{strip}"))
                        .role(Role::Note)
                        .aria_label(format!("{display} effective width"))
                        .text_center()
                        .blue_text(TextRole::Subheadline)
                        .text_color(rgb(palette::MUTED))
                        .child(format!("Effective width: {:.0}%", (width * 100.).round())),
                )
            })
    }

    fn pan_mode_selector(
        strip: usize,
        channel: &MixerChannel,
        display: &str,
        scope: &PanScope,
        cx: &Context<Self>,
    ) -> Div {
        let target = channel.id.clone();
        let current = channel.pan_mode;
        let scope = scope.clone();
        let view = cx.weak_entity();
        let selector = format!("mixer-pan-mode-{strip}");
        div()
            .debug_selector(move || selector.clone())
            .h(unit(20.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(palette::PANEL_HEADER))
            .child(
                Button::new(SharedString::from(format!("mixer-pan-mode-{target}")))
                    .ghost()
                    .compact()
                    .w_full()
                    .h(unit(18.))
                    .px(unit(5.))
                    .py_0()
                    .min_w_0()
                    .accessibility_label(format!("{display} Pan Mode"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(unit(2.))
                            .w_full()
                            .min_w_0()
                            .blue_text(TextRole::Subheadline)
                            .font_weight(FontWeight::NORMAL)
                            .child(div().truncate().child(mode_name(current)))
                            .child(Icon::new(IconName::ChevronDown).size(unit(10.))),
                    )
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        [Balance, StereoPan, DualPan]
                            .into_iter()
                            .fold(menu, |menu, mode| {
                                let view = view.clone();
                                let target = target.clone();
                                let scope = scope.clone();
                                let label = mode_name(mode);
                                menu.item(
                                    PopupMenuItem::element(move |_, _| {
                                        crate::style::popup::label(label).debug_selector(
                                            move || format!("mixer-pan-choice-{label}"),
                                        )
                                    })
                                    .accessibility_label(label)
                                    .checked(current == mode)
                                    .on_click(
                                        move |_, window, cx| {
                                            if mode != current {
                                                let _ = view.update(cx, |panel, cx| {
                                                    scope.publish(
                                                        panel,
                                                        MixerEdit::SetPanMode {
                                                            target: target.clone(),
                                                            mode,
                                                        },
                                                        None,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            }
                                        },
                                    ),
                                )
                            })
                    }),
            )
    }

    fn pan_slider(
        &self,
        strip: usize,
        channel: &MixerChannel,
        control: MixerPanControl,
        display: &str,
        scope: &PanScope,
        cx: &Context<Self>,
    ) -> Div {
        let panner = &self.panners[&channel.id];
        let slider = &panner.sliders[index(control)];
        let value = self.displayed_pan(channel, control);
        let disabled = channel.pan_automated[index(control)];
        let (caption, name) = match (control, panner.mono, channel.pan_mode) {
            (Position, true, _) => (None, "Mono Pan"),
            (Position, false, StereoPan) => (Some("P"), "Stereo Pan Position"),
            (Position, false, _) => (None, "Stereo Balance"),
            (Width, _, _) => (Some("W"), "Stereo Pan Width"),
            (Left, _, _) => (Some("L"), "Dual Pan Left"),
            (Right, _, _) => (Some("R"), "Dual Pan Right"),
        };
        let target = channel.id.clone();
        let rail_id = format!("mixer-pan-{}-{strip}", field_name(control));
        let bounds_cell = slider.geometry.clone();
        let measured_target = target.clone();
        let view = cx.weak_entity();
        let paint = canvas(
            move |bounds, window, cx| {
                let geometry = Geometry {
                    bounds,
                    rem: window.rem_size(),
                    viewport: window.viewport_size(),
                };
                let next = (geometry.travel() > px(0.)).then_some(geometry);
                if bounds_cell.replace(next) != next
                    && view.upgrade().is_some_and(|panel| {
                        panel.read(cx).pan_drag.as_ref().is_some_and(|drag| {
                            drag.target == measured_target
                                && drag.control == control
                                && Some(drag.geometry) != next
                        })
                    })
                {
                    let view = view.clone();
                    let target = measured_target.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |panel, cx| {
                            if panel.pan_drag.as_ref().is_some_and(|drag| {
                                drag.target == target
                                    && drag.control == control
                                    && Some(drag.geometry) != next
                            }) {
                                panel.cancel_pan_drag(cx);
                            }
                        });
                    });
                }
                next
            },
            move |_, geometry, window, _| {
                if let Some(geometry) = geometry {
                    geometry.paint(value, control, disabled, window);
                }
            },
        )
        .absolute()
        .inset_0();
        let label = value_label(control, value);
        let hint = format!("{name}: {label} ({value:.2})");
        let mut rail = div()
            .id(SharedString::from(format!(
                "mixer-pan-{}-{target}",
                field_name(control)
            )))
            .debug_selector({
                let rail_id = rail_id.clone();
                move || rail_id.clone()
            })
            .accessibility_id(rail_id)
            .role(Role::Slider)
            .aria_label(format!("{display} {name}"))
            .aria_orientation(Orientation::Horizontal)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .aria_numeric_value_step(STEP)
            .aria_numeric_value(value)
            .aria_value(label)
            .relative()
            .flex_1()
            .h(unit(16.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(palette::PANEL_HEADER))
            .child(paint);
        if disabled {
            rail = rail
                .aria_description(AUTOMATION_HINT)
                .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                .cursor_not_allowed()
                .tooltip(|window, cx| Tooltip::new(AUTOMATION_HINT).build(window, cx));
        } else {
            let base = stored_pan(channel, control);
            let pressed = target.clone();
            let key_target = target.clone();
            let key_scope = scope.clone();
            let media_revision = scope.media_revision;
            rail = rail
                .track_focus(&slider.focus)
                .tab_index(0)
                .cursor_pointer()
                .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    Self::slider_press_handler(
                        &scope.scope,
                        cx,
                        move |panel, scope, event, window, cx| {
                            panel.press_pan(
                                &pressed,
                                control,
                                PanScope {
                                    scope: scope.clone(),
                                    media_revision,
                                },
                                event,
                                window,
                                cx,
                            );
                        },
                    ),
                )
                .on_key_down(cx.listener(move |panel, event: &KeyDownEvent, window, cx| {
                    if let Some(next) = keyboard_pan(base, &event.keystroke) {
                        window.prevent_default();
                        cx.stop_propagation();
                        panel.command_pan(&key_target, control, &key_scope, next, window, cx);
                    }
                }));
            for (action, step) in [
                (AccessibleAction::Increment, STEP),
                (AccessibleAction::Decrement, -STEP),
            ] {
                let target = target.clone();
                let scope = scope.clone();
                let apply = cx.listener(move |panel, _: &(), window, cx| {
                    panel.command_pan(&target, control, &scope, round_pan(base + step), window, cx);
                });
                rail = rail.on_a11y_action(action, move |_, window, cx| apply(&(), window, cx));
            }
        }
        div()
            .flex()
            .items_center()
            .gap(unit(4.))
            .when_some(caption, |row, caption| {
                row.child(
                    div()
                        .w(unit(14.))
                        .flex_none()
                        .text_center()
                        .text_color(rgb(palette::MUTED))
                        .blue_text(TextRole::Subheadline)
                        .child(caption),
                )
            })
            .child(rail)
    }

    fn pan_target(
        &self,
        target: &str,
        control: MixerPanControl,
        scope: &PanScope,
        window: &Window,
        cx: &App,
    ) -> Option<f64> {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return None;
        }
        let mixer = &self.state.as_ref()?.mixer;
        let channel = mixer.channels.iter().find(|channel| channel.id == target)?;
        let panner = self.panners.get(target)?;
        (mixer.panning_enabled
            && !channel.pan_automated[index(control)]
            && panner.controls(channel.pan_mode).contains(&control))
        .then(|| stored_pan(channel, control))
    }

    fn press_pan(
        &mut self,
        target: &str,
        control: MixerPanControl,
        scope: PanScope,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !window.is_window_active() || self.draft.is_some() {
            return;
        }
        let Some(original) = self.pan_target(target, control, &scope, window, cx) else {
            return;
        };
        let slider = &self.panners[target].sliders[index(control)];
        let Some(geometry) = slider.geometry.get() else {
            return;
        };
        if geometry.rem != window.rem_size()
            || geometry.viewport != window.viewport_size()
            || !geometry.bounds.contains(&event.position)
        {
            return;
        }
        let x = event.position.x;
        let center =
            geometry.bounds.left() + geometry.inset() + geometry.travel() * original as f32;
        let offset = (x - center).abs();
        let on_thumb = offset <= geometry.inset();
        let reset = event.click_count == 2;
        let focus = slider.focus.clone();
        let guards = Self::slider_guards(&focus, window, cx);
        let preview = if reset || on_thumb {
            original
        } else {
            geometry.position(x)
        };
        let live = self.begin_channel_preview(target, Some(control), original, cx);
        if preview != original
            && let Some(live) = &live
        {
            live.update(preview);
        }
        self.pan_drag = Some(PanDrag {
            host: window.window_handle(),
            scope,
            target: target.to_owned(),
            control,
            geometry,
            origin_x: x,
            on_thumb,
            original,
            preview,
            live,
            reset,
            _guards: guards,
        });
        cx.notify();
    }

    pub(super) fn move_pan(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.pan_drag.as_ref() else {
            return false;
        };
        let slider = &self.panners[&drag.target].sliders[index(drag.control)];
        if !window.is_window_active()
            || !slider.focus.is_focused(window)
            || self.draft.is_some()
            || self
                .pan_target(&drag.target, drag.control, &drag.scope, window, cx)
                .is_none()
            || slider.geometry.get() != Some(drag.geometry)
            || window.rem_size() != drag.geometry.rem
            || window.viewport_size() != drag.geometry.viewport
        {
            self.cancel_pan_drag(cx);
            return false;
        }
        let drag = self.pan_drag.as_mut().unwrap();
        if !drag.reset {
            let next = if drag.on_thumb {
                let dx = position.x - drag.origin_x;
                if dx == px(0.) {
                    drag.original
                } else {
                    round_pan(drag.original + f64::from(dx / drag.geometry.travel()))
                }
            } else {
                drag.geometry.position(position.x)
            };
            if next != drag.preview {
                drag.preview = next;
                if let Some(live) = &drag.live {
                    live.update(next);
                }
                cx.notify();
            }
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn release_pan(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.move_pan(position, window, cx) {
            let drag = self.pan_drag.take().unwrap();
            if !drag.reset || drag.geometry.bounds.contains(&position) {
                let next = if drag.reset {
                    reset(drag.control)
                } else {
                    drag.preview
                };
                if next != drag.original {
                    drag.scope.publish(
                        self,
                        MixerEdit::SetPanValue {
                            target: drag.target,
                            control: drag.control,
                            value: next,
                        },
                        drag.live,
                        window,
                        cx,
                    );
                }
            }
            cx.notify();
        }
    }

    fn command_pan(
        &mut self,
        target: &str,
        control: MixerPanControl,
        scope: &PanScope,
        next: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_slider_drag(cx);
        if self
            .pan_target(target, control, scope, window, cx)
            .is_some_and(|value| value != next)
        {
            scope.publish(
                self,
                MixerEdit::SetPanValue {
                    target: target.to_owned(),
                    control,
                    value: next,
                },
                None,
                window,
                cx,
            );
        }
    }

    pub(super) fn cancel_pan_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let cancelled = self.pan_drag.take().is_some();
        if cancelled {
            cx.notify();
        }
        cancelled
    }
}
