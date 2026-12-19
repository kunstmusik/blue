//! Fixed tabs and a scrollable, compact Piano Roll Properties form.
use super::{scales::ScaleControl, *};
use gpui_kit::{
    base::{Radio, RadioGroup},
    component::{
        Sizable, Size as InputSize,
        button::{Button, ButtonVariants},
        input::{Input, Textarea},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
};

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Instrument => "Instrument ID",
            Self::Template => "Note Template",
            Self::Frequency => "Base Frequency",
            Self::Transposition => "Transposition",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Instrument => "piano-roll-instrument-id",
            Self::Template => "piano-roll-template",
            Self::Frequency => "piano-roll-base-frequency",
            Self::Transposition => "piano-roll-transposition",
        }
    }
}

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll) fn property_tabs(
        &self,
        height: f32,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_none()
            .h(unit(height))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(
                [
                    (RollTab::Notes, "piano-roll-tab-notes", "Notes", 66.59),
                    (
                        RollTab::Properties,
                        "piano-roll-tab-properties",
                        "Properties",
                        92.59,
                    ),
                ]
                .map(|(tab, selector, label, width)| {
                    let active = self.tab == tab;
                    div()
                        .debug_selector(move || selector.into())
                        .h_full()
                        .w(unit(width))
                        .flex_none()
                        .border_b(px(2.))
                        .border_color(if active {
                            rgb(palette::PRIMARY).into()
                        } else {
                            transparent_black()
                        })
                        .child(
                            Button::new(selector)
                                .ghost()
                                .compact()
                                .h_full()
                                .w_full()
                                .min_w_0()
                                .px(unit(4.))
                                .aria_selected(active)
                                .py_0()
                                .rounded_none()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(if active {
                                    palette::PRIMARY
                                } else {
                                    palette::MUTED
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .text_center()
                                        .text_size(unit(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .line_height(unit(12.))
                                        .child(label),
                                )
                                .on_click(cx.listener(move |editor, _, window, cx| match tab {
                                    RollTab::Notes => editor.request_notes_tab(window, cx),
                                    RollTab::Properties => editor.show_properties(window, cx),
                                })),
                        )
                }),
            )
    }

    pub(in crate::workbench::piano_roll) fn property_form(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let draft = self.properties.as_ref()?;
        let disabled = !self.properties_editable(&draft.binding, cx);
        let field = |field| self.property_input(field, draft, disabled, window, cx);
        let generation = self.property_generation;
        let viewport = draft.form_viewport.clone();
        let focused_row = draft.focused_row(window, cx);
        let scroll = self.property_scroll.clone();
        let measure = cx.weak_entity();
        let view = cx.weak_entity();
        let method = RadioGroup::new("piano-roll-pitch-generation")
            .axis(Axis::Horizontal)
            .flex()
            .items_center()
            .flex_wrap()
            .gap(unit(8.))
            .children(
                [
                    ("piano-roll-pitch-frequency", "Frequency"),
                    ("piano-roll-pitch-pch", "PCH"),
                    ("piano-roll-pitch-midi", "MIDI"),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, (id, label))| {
                    let checked = draft.pitch_method == index as i64;
                    let view = view.clone();
                    let activate = move |window: &mut Window, cx: &mut App| {
                        let _ = view.update(cx, |editor, cx| {
                            editor.choose_pitch_method(index as i64, generation, window, cx);
                        });
                    };
                    let activate_checked = activate.clone();
                    Radio::new((id, generation))
                        .track_focus(&draft.radio_focus[index])
                        .disabled(disabled)
                        .checked(checked)
                        .flex()
                        .items_center()
                        .gap(unit(4.))
                        .rounded(unit(2.))
                        .focus_visible(|style| style.bg(rgba(palette::ACCENT)))
                        .accessibility_label(label)
                        // Keep a pending text control focused until the click can settle it.
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_change(move |_, _, window, cx| activate(window, cx))
                        // Kit's change callback deliberately skips an already selected radio.
                        .when(checked && !disabled, |el| {
                            el.on_click(move |_, window, cx| activate_checked(window, cx))
                        })
                        .child(pitch_radio_indicator(checked))
                        .child(div().debug_selector(move || id.into()).child(label))
                }),
            );
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .on_prepaint(move |bounds, window, cx| {
                    let current = Some(FormViewport {
                        size: bounds.size,
                        rem: window.rem_size(),
                        focused_row,
                    });
                    if viewport.replace(current) != current
                        && let Some(row) = focused_row
                    {
                        cx.defer(move |cx| {
                            scroll.scroll_to_item(row);
                            let _ = measure.update(cx, |_, cx| cx.notify());
                        });
                    }
                })
                .child(
                    div()
                        .id("piano-roll-properties-form")
                        .debug_selector(|| "piano-roll-properties-form".into())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .restrict_scroll_to_axis()
                        .on_scroll(cx.listener(|editor, _, window, cx| {
                            editor.field_form_scrolled(window, cx);
                        }))
                        .track_scroll(&self.property_scroll)
                        .py(unit(8.))
                        .children([
                            row(Field::Instrument.label(), field(Field::Instrument)),
                            row(Field::Template.label(), field(Field::Template)),
                            row("Scale", self.scale_controls(draft, disabled, cx)),
                            row(Field::Frequency.label(), field(Field::Frequency)),
                            row("Pitch Generation", div().min_h(unit(16.)).child(method)),
                            row(Field::Transposition.label(), field(Field::Transposition)),
                        ])
                        .child(self.additional_fields(draft, disabled, window, cx)),
                )
                .children(draft.error.as_ref().map(|error| {
                    div()
                        .id("piano-roll-properties-error")
                        .debug_selector(|| "piano-roll-properties-error".into())
                        .flex_none()
                        .max_h(relative(0.42))
                        .overflow_y_scroll()
                        .px(unit(12.))
                        .py(unit(4.))
                        .text_color(rgb(palette::DANGER))
                        .child(error.clone())
                })),
        )
    }

    fn scale_controls(&self, draft: &SettingsDraft, disabled: bool, cx: &Context<Self>) -> Div {
        const LOAD: &str = "Load .scl scale file";
        const RESET: &str = "Right-click to reset to 12TET";
        let generation = (self.scale_generation, self.property_generation);
        let field = control()
            .id(("piano-roll-scale", generation.0))
            .debug_selector(|| "piano-roll-scale".into())
            .flex_1()
            .min_w_0()
            .px(unit(8.))
            .child(
                div()
                    .truncate()
                    .child(draft.binding.roll.scale_name.clone()),
            )
            .when(!disabled, |field| {
                field
                    .tooltip(|window, cx| Tooltip::new(RESET).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |editor, _, window, cx| {
                            editor.press_scale(ScaleControl::Reset, generation, window, cx);
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Right,
                        cx.listener(|editor, _, _, _| {
                            editor.scale_press = None;
                        }),
                    )
                    .on_aux_click(cx.listener(move |editor, event, window, cx| {
                        editor.activate_scale(ScaleControl::Reset, generation, event, window, cx);
                    }))
            });
        let load = control()
            .id(("piano-roll-load-scale", generation.0))
            .debug_selector(|| "piano-roll-load-scale".into())
            .role(accesskit::Role::Button)
            .aria_label(LOAD)
            .flex_none()
            .w(unit(28.3))
            .justify_center()
            .line_height(unit(16.))
            .text_color(rgb(palette::MUTED))
            .child("...")
            .when(disabled, |button| button.opacity(0.54))
            .when(!disabled, |button| {
                button
                    .track_focus(&draft.scale_focus)
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba((palette::SURFACE_EDGE << 8) | 0x4d)))
                    .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                    .tooltip(|window, cx| Tooltip::new(LOAD).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |editor, _, window, cx| {
                            editor.press_scale(ScaleControl::Load, generation, window, cx);
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|editor, _, _, _| {
                            editor.scale_press = None;
                        }),
                    )
                    .on_click(cx.listener(move |editor, event, window, cx| {
                        editor.activate_scale(ScaleControl::Load, generation, event, window, cx);
                    }))
            });
        div()
            .flex()
            .items_center()
            .gap(unit(4.))
            .child(field)
            .child(load)
    }

    fn property_input(
        &self,
        field: Field,
        draft: &SettingsDraft,
        disabled: bool,
        window: &Window,
        cx: &App,
    ) -> Div {
        let input = &draft.inputs[field as usize];
        let element = match &input.state {
            DraftState::Text(text) => Textarea::new(text)
                .with_size(InputSize::XSmall)
                .h(unit(24.))
                .px(unit(8.).to_pixels(window.rem_size()) - InputSize::XSmall.input_px())
                .text_size(unit(13.))
                .appearance(false)
                .aria_label(field.label())
                .disabled(disabled)
                .when(field == Field::Template, |el| {
                    el.font_family(cx.theme().mono_font_family.clone())
                })
                .into_any_element(),
            DraftState::Number(number) => Input::new(number)
                .h_full()
                .px(unit(8.))
                .text_size(unit(13.))
                .appearance(false)
                .aria_label(field.label())
                .disabled(disabled)
                .into_any_element(),
        };
        control()
            .debug_selector(move || field.selector().into())
            .when(
                matches!(field, Field::Frequency | Field::Transposition),
                |el| el.w(unit(154.)).max_w_full(),
            )
            .when(input.focus_handle(cx).is_focused(window), |el| {
                el.border_color(rgb(palette::PRIMARY))
            })
            .child(element)
    }
}

fn pitch_radio_indicator(checked: bool) -> Div {
    // The Electron native control uses gray fill and rim when unselected.
    const RADIO_FILL: u32 = 0x3b3b3b;
    const RADIO_RIM: u32 = 0x858585;
    div()
        .size(unit(13.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(rgb(if checked { palette::PRIMARY } else { RADIO_RIM }))
        .when(!checked, |el| el.bg(rgb(RADIO_FILL)))
        .when(checked, |el| {
            el.child(
                div()
                    .size(unit(8.))
                    .rounded_full()
                    .bg(rgb(palette::PRIMARY)),
            )
        })
}

fn row(label: &'static str, value: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(8.))
        .px(unit(12.))
        .py(unit(6.))
        .child(div().w(unit(112.)).flex_none().text_right().child(label))
        .child(div().flex_1().min_w_0().child(value))
}

fn control() -> Div {
    div()
        .h(unit(26.))
        .w_full()
        .flex()
        .items_center()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::BACKGROUND))
        .text_color(rgb(palette::EMPHASIS))
}
