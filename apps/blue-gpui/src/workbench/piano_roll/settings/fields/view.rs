//! Compact Additional Fields table inside the Properties scroll.
use super::*;
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName, Sizable, Size as InputSize,
        button::{Button, ButtonVariants},
        input::{Input, Textarea},
        popover::Popover,
    },
    prelude::FluentBuilder,
};

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll::settings) fn additional_fields(
        &self,
        draft: &SettingsDraft,
        disabled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let table = &draft.fields;
        let generation = (self.field_generation, self.property_generation);
        let definitions = &draft.binding.roll.field_definitions;
        let empty = definitions.is_empty();
        let header = div()
            .flex()
            .h(unit(20.))
            .items_center()
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::BOLD)
            .children(
                ["Name", "Type", "Min", "Max", "Default"]
                    .into_iter()
                    .enumerate()
                    .map(|(column, label)| cell(column, empty).child(label)),
            )
            .child(remove_cell());
        let rows =
            definitions
                .iter()
                .enumerate()
                .zip(&table.rows)
                .map(|((index, definition), row)| {
                    let menu = table.menu.as_ref().filter(|menu| menu.index == index);
                    let type_focus = &row.type_focus;
                    let remove_focus = &row.remove_focus;
                    let type_id = field_selector("type", index);
                    let selected = match definition.field_type {
                        PianoFieldType::Continuous => "Continuous",
                        PianoFieldType::Discrete => "Discrete",
                    };
                    let trigger = Button::new(control_id(&type_id, generation))
                        .ghost()
                        .compact()
                        .track_focus(type_focus)
                        .disabled(disabled)
                        .h(unit(26.))
                        .px(unit(8.))
                        .py_0()
                        .gap(unit(4.))
                        .rounded(unit(4.).to_pixels(window.rem_size()))
                        .border_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .text_color(rgb(palette::FOREGROUND))
                        .accessibility_label(format!("Field type for {}", definition.field_name))
                        .child(
                            div()
                                .text_size(unit(13.))
                                .line_height(unit(16.))
                                .font_weight(FontWeight::NORMAL)
                                .child(selected),
                        )
                        .child(
                            Icon::new(IconName::ChevronDown)
                                .size(unit(14.))
                                .text_color(rgb(palette::MUTED)),
                        );
                    let popover = Popover::new(control_id(&type_id, generation))
                        .anchor(Anchor::TopLeft)
                        .p_0()
                        .appearance(false)
                        .open(menu.is_some())
                        .trigger(trigger)
                        .on_open_change({
                            let editor = cx.weak_entity();
                            move |open, window, cx| {
                                let _ = editor.update(cx, |editor, cx| {
                                    if *open && !disabled {
                                        editor.emit_field_request(
                                            FieldAction::OpenType(index),
                                            generation,
                                            window,
                                            cx,
                                        );
                                    } else {
                                        editor.close_field_menu(index, window, cx);
                                    }
                                });
                            }
                        })
                        .when_some(menu.map(|menu| menu.view.clone()), |popover, menu| {
                            popover
                                .track_focus(&menu.focus_handle(cx))
                                .content(move |_, _, _| menu.clone())
                        });
                    let remove_id = field_selector("remove", index);
                    let remove = Button::new(control_id(&remove_id, generation))
                        .ghost()
                        .compact()
                        .track_focus(remove_focus)
                        .disabled(disabled)
                        .min_w_0()
                        .w(unit(12.))
                        .h(unit(20.))
                        .p_0()
                        .accessibility_label(format!("Remove field {}", definition.field_name))
                        .tooltip("Remove Field")
                        .text_color(rgb(palette::DANGER))
                        .child(Icon::new(IconName::Close).size(unit(12.)))
                        .on_click(cx.listener(move |editor, event, window, cx| {
                            editor.release_field_remove(index, generation, event, window, cx);
                        }));
                    let input =
                        |column| self.field_cell_input(index, column, draft, disabled, window, cx);
                    div()
                        .flex()
                        .items_center()
                        .h(unit(31.))
                        .border_t_1()
                        .border_color(rgba((palette::SURFACE_EDGE << 8) | 0x33))
                        .child(cell(0, false).child(input(FieldColumn::Name)))
                        .child(cell(1, false).child(self.reveal_field_control(
                            div().debug_selector(move || type_id.clone()).child(popover),
                            FieldControl::Type(index),
                            type_focus,
                            table,
                            window,
                            cx,
                        )))
                        .child(cell(2, false).child(input(FieldColumn::Min)))
                        .child(cell(3, false).child(input(FieldColumn::Max)))
                        .child(cell(4, false).child(input(FieldColumn::Default)))
                        .child(
                            remove_cell().child(
                                self.reveal_field_control(
                                    div()
                                        .debug_selector(move || remove_id.clone())
                                        .when(!disabled, |control| {
                                            control
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |editor, _, window, cx| {
                                                        editor.press_field_remove(
                                                            index, generation, window, cx,
                                                        );
                                                    }),
                                                )
                                                .on_mouse_up_out(
                                                    MouseButton::Left,
                                                    cx.listener(move |editor, _, _, _| {
                                                        editor.cancel_field_press(Some(index));
                                                    }),
                                                )
                                        })
                                        .child(remove),
                                    FieldControl::Remove(index),
                                    remove_focus,
                                    table,
                                    window,
                                    cx,
                                ),
                            ),
                        )
                });
        const ADD: &str = "piano-roll-add-field";
        let add = Button::new(control_id(ADD, generation))
            .ghost()
            .compact()
            .track_focus(&table.add_focus)
            .disabled(disabled)
            .h(unit(15.))
            .min_w_0()
            .p_0()
            .text_color(rgb(palette::PRIMARY))
            .child(
                div()
                    .text_size(unit(12.))
                    .line_height(unit(15.))
                    .font_weight(FontWeight::NORMAL)
                    .child("+ Add Field"),
            )
            .on_click(cx.listener(move |editor, _, window, cx| {
                editor.emit_field_request(FieldAction::Add, generation, window, cx);
            }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .px(unit(12.))
            .py(unit(8.))
            .gap(unit(4.))
            .child(
                div()
                    .text_size(unit(13.))
                    .line_height(unit(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(palette::MUTED))
                    .child("ADDITIONAL FIELDS"),
            )
            .child(
                div()
                    .id("piano-roll-field-table")
                    .debug_selector(|| "piano-roll-field-table".into())
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .on_scroll(cx.listener(|editor, _, window, cx| {
                        editor.field_form_scrolled(window, cx);
                    }))
                    .track_scroll(&table.horizontal)
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba((palette::SURFACE_EDGE << 8) | 0x66))
                    .bg(black())
                    .p(unit(4.))
                    .child(
                        div()
                            .min_w(unit(if empty { 214. } else { 391. }))
                            .child(header)
                            .children(rows),
                    ),
            )
            .child(self.reveal_field_control(
                div().debug_selector(|| ADD.into()).self_start().child(add),
                FieldControl::Add,
                &table.add_focus,
                table,
                window,
                cx,
            ))
    }

    fn field_cell_input(
        &self,
        index: usize,
        column: FieldColumn,
        draft: &SettingsDraft,
        disabled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let (id, label) = match column {
            FieldColumn::Name => ("name", "Field name"),
            FieldColumn::Min => ("min", "Min value"),
            FieldColumn::Max => ("max", "Max value"),
            FieldColumn::Default => ("default", "Default value"),
        };
        let id = field_selector(id, index);
        let debug_id = id.clone();
        let input = &draft.fields.rows[index].inputs[column as usize];
        let focus = input.focus_handle(cx);
        let name = column == FieldColumn::Name;
        let aria_label = format!("{label} for field {}", index + 1);
        let element = match &input.state {
            DraftState::Text(text) => Textarea::new(text)
                .with_size(InputSize::XSmall)
                .h(unit(16.))
                .px(-InputSize::XSmall.input_px())
                .py_0()
                .text_size(unit(13.))
                .line_height(unit(16.))
                .font_weight(FontWeight::NORMAL)
                .appearance(false)
                .aria_label(aria_label)
                .disabled(disabled)
                .into_any_element(),
            DraftState::Number(number) => Input::new(number)
                .with_size(InputSize::XSmall)
                .h(unit(20.))
                .pl(unit(6.))
                .pr(unit(20.))
                .py_0()
                .text_size(unit(13.))
                .line_height(unit(16.))
                .font_weight(FontWeight::NORMAL)
                .appearance(false)
                .aria_label(aria_label)
                .disabled(disabled)
                .into_any_element(),
        };
        let wrapper = div()
            .debug_selector(move || debug_id.clone())
            .w(unit(if name { 80. } else { 48. }))
            .h(unit(if name { 16. } else { 22. }))
            .flex()
            .items_center()
            .rounded(unit(4.))
            .when(!name, |el| {
                el.border_1().border_color(rgb(palette::SURFACE_EDGE))
            })
            .when(focus.is_focused(window), |el| {
                el.border_color(rgb(palette::FOCUS))
            })
            .child(element);
        let wrapper = if name || disabled {
            wrapper
        } else {
            self.with_field_stepper(wrapper, index, column, &id, focus.is_focused(window), cx)
        };
        self.reveal_field_control(
            wrapper,
            FieldControl::Cell(index, column),
            &focus,
            &draft.fields,
            window,
            cx,
        )
    }

    fn reveal_field_control(
        &self,
        element: Div,
        control: FieldControl,
        focus: &FocusHandle,
        table: &FieldTable,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        if !focus.is_focused(window) {
            return element;
        }
        let vertical = self.property_scroll.clone();
        let horizontal = table.horizontal.clone();
        let revealed = table.revealed.clone();
        let editor = cx.weak_entity();
        element.on_prepaint(move |bounds, window, cx| {
            let current = Some(FieldReveal {
                control,
                viewport: vertical.bounds().size,
                rem: window.rem_size(),
            });
            if revealed.replace(current) == current {
                return;
            }
            let vertical = vertical.clone();
            let horizontal = horizontal.clone();
            let editor = editor.clone();
            cx.defer(move |cx| {
                let viewport = vertical.bounds();
                let y = reveal_delta(
                    bounds.top(),
                    bounds.bottom(),
                    viewport.top(),
                    viewport.bottom(),
                );
                let h = horizontal.bounds();
                let x = if control == FieldControl::Add {
                    px(0.)
                } else {
                    reveal_delta(bounds.left(), bounds.right(), h.left(), h.right())
                };
                if y != px(0.) || x != px(0.) {
                    vertical.set_offset(vertical.offset() + point(px(0.), y));
                    horizontal.set_offset(horizontal.offset() + point(x, px(0.)));
                    let _ = editor.update(cx, |_, cx| cx.notify());
                }
            });
        })
    }
}

fn field_selector(column: &str, row: usize) -> String {
    format!("piano-roll-field-{column}-{row}")
}

fn control_id(id: &str, generation: (u64, u64)) -> SharedString {
    format!("{id}-{}-{}", generation.0, generation.1).into()
}

fn cell(column: usize, empty: bool) -> Div {
    // Match the Electron table's intrinsic column widths while distributing
    // spare width proportionally. The removal column remains fixed.
    let weights = if empty {
        [37.9, 32.6, 26.9, 29.4, 44.9]
    } else {
        [88., 110.1, 56., 56., 56.]
    };
    div()
        .flex()
        .items_center()
        .min_w(unit(weights[column]))
        .flex_basis(unit(weights[column]))
        .flex_grow(weights[column])
        .px(unit(4.))
}

fn remove_cell() -> Div {
    div()
        .flex()
        .items_center()
        .w(unit(24.))
        .flex_none()
        .px(unit(4.))
}

fn reveal_delta(from: Pixels, to: Pixels, low: Pixels, high: Pixels) -> Pixels {
    if from < low {
        low - from
    } else if to > high {
        high - to
    } else {
        px(0.)
    }
}
