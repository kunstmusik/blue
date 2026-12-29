use super::*;
use crate::style::BlueButton;
use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::workbench::keyboard::RoutingSelector;
use blue_data::project::{MidiInputScale, MidiKeyMapping, MidiVelocityMapping};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonVariants},
        input::Textarea,
        menu::{ContextMenuExt, DropdownMenu},
    },
    prelude::FluentBuilder,
};

const KEYS: [(MidiKeyMapping, &str); 6] = [
    (MidiKeyMapping::Midi, "MIDI"),
    (MidiKeyMapping::Pch, "Csound PCH"),
    (MidiKeyMapping::Oct, "Csound OCT"),
    (MidiKeyMapping::Constant, "Constant"),
    (MidiKeyMapping::TuningBluePch, "Tuning - bluePCH"),
    (MidiKeyMapping::TuningCps, "Tuning - CPS"),
];

const VELOCITIES: [(MidiVelocityMapping, &str); 4] = [
    (MidiVelocityMapping::Midi, "MIDI"),
    (MidiVelocityMapping::Constant, "Constant"),
    (MidiVelocityMapping::Amp0Dbfs, "Amp (0dbfs = 1)"),
    (MidiVelocityMapping::Amp, "Amp (max 32768)"),
];

impl Render for Midi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .id("midi-input")
            .debug_selector(|| "midi-input".into())
            .size_full()
            .min_w_0()
            .overflow_y_scroll()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body);
        let Some((values, scope)) = self.values.as_ref().zip(self.scope(window, cx)) else {
            return body.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette::MUTED))
                    .child("No project loaded"),
            );
        };
        let weak = cx.weak_entity();
        let enabled = self.current(&scope, window, cx);
        body.child(
            div()
                .p(unit(12.))
                .flex()
                .flex_col()
                .gap(unit(12.))
                .child(row(
                    "Key Mapping",
                    mapping(
                        ("midi-input-key-mapping", "Key Mapping"),
                        (values.key_mapping, KEYS),
                        enabled,
                        (scope.clone(), weak.clone()),
                        |value| MidiInputEdit {
                            key_mapping: Some(value),
                            ..Default::default()
                        },
                    ),
                ))
                .child(row("Scale", self.scale(values, &scope, enabled, cx)))
                .child(row(
                    "Constant",
                    self.constant(Constant::Pitch, values, &scope, enabled, cx),
                ))
                .child(
                    div()
                        .my(unit(4.))
                        .border_t_1()
                        .border_color(rgba(palette::DIVIDER)),
                )
                .child(row(
                    "Vel Mapping",
                    mapping(
                        ("midi-input-velocity-mapping", "Velocity Mapping"),
                        (values.velocity_mapping, VELOCITIES),
                        enabled,
                        (scope.clone(), weak),
                        |value| MidiInputEdit {
                            velocity_mapping: Some(value),
                            ..Default::default()
                        },
                    ),
                ))
                .child(row(
                    "Constant",
                    self.constant(Constant::Amplitude, values, &scope, enabled, cx),
                ))
                .child(row(
                    "Routing",
                    RoutingSelector::Mapping(cx.entity_id())
                        .button(self.project.read(cx).midi_routing.mode(), enabled),
                ))
                .when_some(self.physical_routing_status.clone(), |form, message| {
                    form.child(
                        div()
                            .id("midi-physical-routing-status")
                            .role(Role::Status)
                            .debug_selector(|| "midi-physical-routing-status".into())
                            .text_color(rgb(palette::MUTED))
                            .blue_text(TextRole::Callout)
                            .child(message),
                    )
                })
                .when_some(self.error.as_ref(), |form, error| {
                    form.child(
                        div()
                            .debug_selector(|| "midi-input-error".into())
                            .text_color(rgb(palette::DANGER))
                            .child(error.clone()),
                    )
                }),
        )
    }
}

impl Midi {
    fn constant(
        &self,
        kind: Constant,
        values: &MidiInputSnapshot,
        scope: &Scope,
        enabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let (id, label) = match kind {
            Constant::Pitch => ("midi-input-pitch-constant", "Pitch constant"),
            Constant::Amplitude => ("midi-input-amp-constant", "Amplitude constant"),
        };
        let control = control().debug_selector(move || id.into());
        if let Some(field) = self
            .field
            .as_ref()
            .filter(|field| field.kind == kind && &field.scope == scope)
        {
            return control.child(
                Textarea::new(&field.input)
                    .h(unit(24.))
                    .aria_label(label)
                    .appearance(false)
                    .bordered(false)
                    .blue_text(TextRole::Body),
            );
        }
        let scope = scope.clone();
        let value = kind.value(values).to_owned();
        control.child(
            Button::new(id)
                .ghost()
                .compact()
                .w_full()
                .h(unit(24.))
                .px(unit(8.))
                .disabled(!enabled)
                .accessibility_label(label)
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .truncate()
                        .text_left()
                        .blue_text(TextRole::Body)
                        .font_weight(FontWeight::NORMAL)
                        .child(value),
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.open_constant(kind, &scope, window, cx);
                })),
        )
    }

    fn scale(
        &self,
        values: &MidiInputSnapshot,
        scope: &Scope,
        enabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let name = if values.scale.name.is_empty() {
            "12TET".into()
        } else {
            values.scale.name.clone()
        };
        let loading = self
            .pick
            .as_ref()
            .is_some_and(|(_, pending)| pending == scope);
        let reset = enabled && values.scale != MidiInputScale::default();
        let choose_scope = scope.clone();
        let reset_scope = scope.clone();
        let weak = cx.weak_entity();
        div()
            .id("midi-input-scale")
            .debug_selector(|| "midi-input-scale".into())
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(unit(4.))
            .child(
                control().w_auto().flex_1().min_w_0().child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_left()
                        .px(unit(8.))
                        .child(name),
                ),
            )
            .child(
                Button::new("midi-input-load-scale")
                    .debug_selector(|| "midi-input-load-scale".into())
                    .outline()
                    .compact()
                    .h(unit(26.))
                    .px(unit(6.))
                    .bg(rgb(palette::SURFACE))
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .blue_label("…")
                    .accessibility_label("Load Scala scale")
                    .disabled(!enabled || loading)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.choose_scale(&choose_scope, window, cx);
                    })),
            )
            .context_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                let weak = weak.clone();
                let scope = reset_scope.clone();
                menu.item(popup::item("Reset (12TET)").disabled(!reset).on_click(
                    move |_, window, cx| {
                        _ = weak.update(cx, |view, cx| {
                            view.apply(
                                &scope,
                                MidiInputEdit {
                                    scale: Some(MidiInputScale::default()),
                                    ..Default::default()
                                },
                                window,
                                cx,
                            );
                        });
                    },
                ))
            })
    }
}

fn control() -> Div {
    div()
        .w_full()
        .min_w_0()
        .min_h(unit(26.))
        .flex()
        .items_center()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
}

fn row(label: &'static str, field: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(unit(12.))
        .child(
            div()
                .w(relative(0.55))
                .max_w(unit(96.))
                .flex_shrink_0()
                .text_right()
                .child(label),
        )
        .child(div().min_w_0().flex_1().child(field))
}

fn mapping<T: Copy + PartialEq + 'static, const N: usize>(
    (id, label): (&'static str, &'static str),
    (current, options): (T, [(T, &'static str); N]),
    enabled: bool,
    (scope, view): (Scope, WeakEntity<Midi>),
    edit: fn(T) -> MidiInputEdit,
) -> Div {
    let selected = options
        .iter()
        .find_map(|(value, label)| (*value == current).then_some(*label))
        .unwrap_or_default();
    control().debug_selector(move || id.into()).child(
        Button::new(id)
            .ghost()
            .compact()
            .w_full()
            .min_w_0()
            .min_h(unit(24.))
            .h_auto()
            .px(unit(8.))
            .py(unit(4.))
            .accessibility_label(label)
            .disabled(!enabled)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(unit(3.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_left()
                            .blue_text(TextRole::Body)
                            .font_weight(FontWeight::NORMAL)
                            .child(selected),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(12.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                options.into_iter().fold(menu, |menu, (value, label)| {
                    let view = view.clone();
                    let scope = scope.clone();
                    menu.item(popup::item(label).checked(value == current).on_click(
                        move |_, window, cx| {
                            _ = view.update(cx, |view, cx| {
                                view.apply(&scope, edit(value), window, cx);
                            });
                        },
                    ))
                })
            }),
    )
}
