use super::{Keyboard, Mode};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName, Sizable, Size as ControlSize,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::{InputEvent, InputState, NumberInput},
        menu::DropdownMenu,
    },
    prelude::FluentBuilder,
    *,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Field {
    Channel,
    Velocity,
    Octave,
}

impl Field {
    fn bounds(self) -> (u8, u8) {
        match self {
            Self::Channel => (1, 16),
            Self::Velocity => (0, 127),
            Self::Octave => (0, 7),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Channel => "Channel",
            Self::Velocity => "Velocity",
            Self::Octave => "Octave",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Channel => "virtual-keyboard-channel",
            Self::Velocity => "virtual-keyboard-velocity",
            Self::Octave => "virtual-keyboard-octave",
        }
    }
}

pub(super) struct Controls {
    pub(super) window: AnyWindowHandle,
    numbers: [Entity<InputState>; 3],
    _subscriptions: Vec<Subscription>,
}

impl Controls {
    fn number(&self, field: Field) -> &Entity<InputState> {
        &self.numbers[field as usize]
    }
}

impl Keyboard {
    pub(super) fn bind_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = window.window_handle();
        if self
            .host
            .as_ref()
            .is_some_and(|controls| controls.window == host)
        {
            return;
        }
        self.cancel(cx);
        let fields = [Field::Channel, Field::Velocity, Field::Octave];
        let numbers = fields.map(|field| {
            let (min, max) = field.bounds();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(self.value(field).to_string())
                    .min(f64::from(min))
                    .max(f64::from(max))
            })
        });
        let mut subscriptions = Vec::with_capacity(5);
        for (field, number) in fields.into_iter().zip(&numbers) {
            subscriptions.push(super::super::listeners::listen(
                cx,
                number,
                window,
                move |this, source, event, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                        || !this.host.as_ref().is_some_and(|controls| {
                            controls.window == host && controls.number(field) == source
                        })
                        || source.read(cx).is_composing()
                    {
                        return;
                    }
                    let text = source.read(cx).value();
                    let value = text
                        .trim()
                        .parse()
                        .unwrap_or_else(|_| i32::from(this.value(field)));
                    this.change(field, value, window, cx);
                },
            ));
        }
        subscriptions.push(cx.on_blur(&self.focus, window, move |this, _, cx| {
            if this
                .host
                .as_ref()
                .is_some_and(|controls| controls.window == host)
            {
                this.cancel(cx);
            }
        }));
        subscriptions.push(
            cx.observe_window_activation(window, move |this, window, cx| {
                if !window.is_window_active()
                    && this
                        .host
                        .as_ref()
                        .is_some_and(|controls| controls.window == host)
                {
                    this.cancel(cx);
                }
            }),
        );
        self.host = Some(Controls {
            window: host,
            numbers,
            _subscriptions: subscriptions,
        });
    }

    pub(super) fn value(&self, field: Field) -> u8 {
        match field {
            Field::Channel => self.channel,
            Field::Velocity => self.velocity,
            Field::Octave => self.octave,
        }
    }

    pub(super) fn change(
        &mut self,
        field: Field,
        value: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (min, max) = field.bounds();
        let value = value.clamp(i32::from(min), i32::from(max)) as u8;
        if self.value(field) != value {
            match field {
                Field::Channel => {
                    self.cancel(cx);
                    self.channel = value;
                }
                Field::Velocity => self.velocity = value,
                Field::Octave => self.octave = value,
            }
            self.notice = None;
            cx.notify();
        }
        if let Some(controls) = &self.host {
            let number = controls.number(field);
            let text = value.to_string();
            if number.read(cx).value().as_ref() != text {
                number.update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
    }

    fn number(&self, field: Field) -> impl IntoElement + use<> {
        let controls = self.host.as_ref().expect("keyboard controls bound");
        let enabled = field != Field::Velocity || self.velocity_override;
        div()
            .debug_selector(move || field.selector().into())
            .w(unit(if field == Field::Velocity { 56. } else { 48. }))
            .h(unit(26.))
            .flex_none()
            .when(!enabled, |this| this.opacity(0.5))
            .child(
                NumberInput::new(controls.number(field))
                    .with_size(ControlSize::Small)
                    .size_full()
                    .stepper(false)
                    .rounded(unit(4.))
                    .bg(rgb(palette::BACKGROUND))
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .disabled(!enabled)
                    .accessibility_label(format!("MIDI {}", field.label())),
            )
    }

    fn routing_selector(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let selected = self.routing_view.0;
        let editor = cx.weak_entity();
        label("Routing").child(
            Button::new("virtual-keyboard-routing")
                .debug_selector(|| "virtual-keyboard-routing".into())
                .ghost()
                .rounded(px(4.))
                .bg(rgb(palette::BACKGROUND))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .text_color(rgb(palette::FOREGROUND))
                .px(unit(6.))
                .py_0()
                .gap(unit(6.))
                .blue_label(selected.label())
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(unit(12.))
                        .text_color(rgb(palette::MUTED)),
                )
                .accessibility_label("MIDI routing mode for Virtual Keyboard and physical input")
                .compact()
                .h(unit(26.))
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, popup_window, _| {
                    let menu = crate::menus::bounded_popup(menu, popup_window);
                    [Mode::Focused, Mode::Direct]
                        .into_iter()
                        .fold(menu, |menu, mode| {
                            let editor = editor.clone();
                            let id = match mode {
                                Mode::Focused => "keyboard-route-focused",
                                Mode::Direct => "keyboard-route-direct",
                            };
                            menu.item(
                                crate::style::popup::identified(mode.label(), id)
                                    .checked(mode == selected)
                                    .on_click(move |_, window, cx| {
                                        _ = editor.update(cx, |editor, cx| {
                                            if editor.in_host(window) {
                                                editor.project.update(cx, |project, cx| {
                                                    if project.midi_routing.set_mode(mode) {
                                                        cx.notify();
                                                    }
                                                });
                                            }
                                        });
                                    }),
                            )
                        })
                }),
        )
    }

    pub(super) fn toolbar(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let enabled = self.port.as_ref().is_some_and(super::Port::ready);
        let checked = self.velocity_override;
        let velocity = Checkbox::new("virtual-keyboard-velocity-override")
            .debug_selector(|| "virtual-keyboard-velocity-override".into())
            .blue_label("Velocity")
            .checked(checked)
            .accessibility_label("Enable Velocity Override")
            .text_color(rgb(palette::MUTED))
            .on_click(cx.listener(|this, value, window, cx| {
                if this.in_host(window) {
                    this.cancel(cx);
                    this.velocity_override = *value;
                    this.notice = None;
                    cx.notify();
                }
            }));
        div()
            .id("virtual-keyboard-controls")
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .overflow_x_scroll()
            .gap(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .px(unit(12.))
            .py(unit(8.))
            .child(self.routing_selector(cx))
            .when(self.routing_view.0 == Mode::Direct, |toolbar| {
                toolbar.child(label("Channel").child(self.number(Field::Channel)))
            })
            .when(self.routing_view.0 == Mode::Focused, |toolbar| {
                toolbar.child(
                    div()
                        .debug_selector(|| "virtual-keyboard-focused-target".into())
                        .id("virtual-keyboard-focused-target")
                        .role(Role::Status)
                        .aria_label(format!("Focused target: {}", self.routing_view.1))
                        .max_w(unit(275.))
                        .truncate()
                        .text_color(rgb(palette::MUTED))
                        .child(self.routing_view.1.clone()),
                )
            })
            .child(label(velocity).child(self.number(Field::Velocity)))
            .child(label("Octave").child(self.number(Field::Octave)))
            .when_some(self.notice.clone(), |toolbar, notice| {
                toolbar.child(
                    div()
                        .flex_none()
                        .text_color(rgb(palette::MUTED))
                        .child(notice),
                )
            })
            .child(
                Button::new("virtual-keyboard-all-notes-off")
                    .debug_selector(|| "virtual-keyboard-all-notes-off".into())
                    .blue_label("All Notes Off")
                    .compact()
                    .flex_none()
                    .ml_auto()
                    .h(unit(26.))
                    .px(unit(12.))
                    .rounded(unit(4.).to_pixels(window.rem_size()))
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SURFACE))
                    .blue_text(TextRole::Body)
                    .disabled(!enabled)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.in_host(window) {
                            this.panic(cx);
                        }
                    })),
            )
    }
}

fn label(content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(6.))
        .text_color(rgb(palette::MUTED))
        .child(content)
}
