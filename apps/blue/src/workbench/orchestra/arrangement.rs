//! Arrangement rows select by assignment identity. Each control owns its press.
use super::{BeginField, FieldKind, Orchestra};
use crate::project::Target;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::InstrumentTarget;
use gpui_kit::{
    component::{ActiveTheme, Icon, IconName, Sizable, Size as InputSize, input::Textarea},
    prelude::FluentBuilder,
    *,
};

pub(super) const INPUT: u32 = 0x0a0f1a;

const USE_WIDTH: f32 = 50.;
const ID_WIDTH: f32 = 74.;

impl Orchestra {
    pub(super) fn arrangement(
        &self,
        rows: &[InstrumentTarget],
        selected: Option<&str>,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(crate::style::palette::LIST_BACKGROUND))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .debug_selector(|| "orchestra-arrangement".into())
            .child(
                div()
                    .h(unit(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .px(unit(12.))
                    .bg(rgb(palette::SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::MUTED))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .child("A R R A N G E M E N T"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .blue_text(TextRole::Callout)
                                    .child(format!("{} instruments", rows.len())),
                            ),
                    )
                    .child(self.add_button(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(unit(28.5))
                    .bg(rgb(palette::SURFACE))
                    .blue_text(TextRole::Headline)
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::MUTED))
                    .child(
                        use_column().child(div().truncate().child(crate::style::measured("Use"))),
                    )
                    .child(
                        id_column()
                            .child(div().truncate().child(crate::style::measured("Instr ID"))),
                    )
                    .child(
                        name_column()
                            .child(div().truncate().child(crate::style::measured("Instr Name"))),
                    ),
            )
            .child(
                self.arrangement_library_drop(
                    div()
                        .id("assignments")
                        .debug_selector(|| "orchestra-table".into())
                        .track_focus(&self.table_focus)
                        .tab_index(0)
                        .on_key_down(cx.listener(Self::transfer_from_table))
                        .on_action(cx.listener(
                            |this, _: &gpui_kit::component::input::Copy, window, cx| {
                                if !this.copy_selected(window, cx) {
                                    cx.propagate();
                                }
                            },
                        ))
                        .on_action(cx.listener(
                            |this, _: &gpui_kit::component::input::Cut, window, cx| {
                                if !this.cut_selected(window, cx) {
                                    cx.propagate();
                                }
                            },
                        ))
                        .on_action(cx.listener(
                            |this, _: &gpui_kit::component::input::Paste, window, cx| {
                                if !this.paste_selected(window, cx) {
                                    cx.propagate();
                                }
                            },
                        ))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .children(rows.iter().enumerate().map(|(i, row)| {
                            self.arrangement_row(i, row, selected == Some(row.id.as_str()), cx)
                        })),
                    None,
                    None,
                    cx,
                ),
            )
    }

    fn arrangement_row(
        &self,
        index: usize,
        row: &InstrumentTarget,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = row.id.clone();
        let kind = row.kind.rsplit('.').next().unwrap_or(row.kind);
        let name = if row.name.is_empty() {
            "(unnamed)"
        } else {
            &row.name
        };
        let tip = format!("{}   {name}\n{kind}", row.arrangement_id);
        let enabled = if row.enabled { "Enabled" } else { "Disabled" };
        let selected_id = id.clone();

        let row_element = div()
            .id(SharedString::from(format!("assignment-{id}")))
            .debug_selector(move || format!("instrument-{index}"))
            .role(Role::Row)
            .aria_label(format!("{}, {name}, {enabled}", row.arrangement_id))
            .aria_selected(selected)
            .tab_index(0)
            .flex()
            .items_center()
            .h(unit(35.))
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .cursor_pointer()
            .when_else(
                selected,
                |el| el.bg(rgba(palette::SELECTION)),
                |el| el.hover(|style| style.bg(rgb(palette::BUTTON))),
            )
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .child(
                use_column()
                    .justify_center()
                    .child(self.use_cell(index, row, cx)),
            )
            .child(id_column().child(self.text_cell(index, row, FieldKind::Id, cx)))
            .child(name_column().child(self.text_cell(index, row, FieldKind::Name, cx)))
            .tooltip(move |window, cx| crate::style::hint(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                // Keep the current editor focused until the project accepts a switch.
                window.prevent_default();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if !this.finish_blue_x7_press(cx) {
                    this.cancel_blue_x7_gesture(cx);
                    this.project.update(cx, |project, cx| {
                        project.request_switch(Target::Instrument(selected_id.clone()), window, cx);
                    });
                }
            }));
        let row_element =
            self.arrangement_library_drop(row_element, Some(id.clone()), Some(row), cx);
        self.arrangement_menu(row_element, id, cx)
    }

    fn use_cell(&self, index: usize, row: &InstrumentTarget, cx: &Context<Self>) -> Stateful<Div> {
        let id = row.id.clone();
        div()
            .id("assignment-use")
            .debug_selector(move || format!("instrument-use-{index}"))
            .role(Role::CheckBox)
            .aria_label(if row.enabled {
                "Disable assignment"
            } else {
                "Enable assignment"
            })
            .aria_toggled(if row.enabled {
                Toggled::True
            } else {
                Toggled::False
            })
            .tab_index(0)
            .flex()
            .items_center()
            .justify_center()
            .size(unit(18.))
            .rounded(unit(2.))
            .cursor_pointer()
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            .child(enabled_mark(row.enabled))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    preserve_selection(event, window, cx);
                    // Commit the previous value before release captures the
                    // toggle operation's document revision.
                    this.finish_field(cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_assignment(id.clone(), window, cx);
            }))
    }

    fn text_cell(
        &self,
        index: usize,
        row: &InstrumentTarget,
        kind: FieldKind,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (which, label, value) = match kind {
            FieldKind::Id => ("id", "Instrument ID", row.arrangement_id.as_str()),
            FieldKind::Name => ("name", "Instrument Name", row.name.as_str()),
            _ => unreachable!("arrangement cells only present ID and name"),
        };
        let id = row.id.clone();
        let active = self.field_input(kind, &id);
        let wrapper = cell()
            .id(which)
            .debug_selector(move || format!("instrument-{which}-{index}"))
            .when(kind == FieldKind::Id, |cell| {
                cell.font_family(cx.theme().mono_font_family.clone())
            });
        if let Some(input) = active {
            return wrapper
                .border_color(rgb(palette::PRIMARY))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    Textarea::new(input)
                        .with_size(InputSize::XSmall)
                        .h(unit(20.))
                        .w_full()
                        .px_0()
                        .py_0()
                        .blue_text(TextRole::Body)
                        .appearance(false)
                        .aria_label(label)
                        .when(kind == FieldKind::Id, |input| {
                            input.font_family(cx.theme().mono_font_family.clone())
                        }),
                );
        }
        wrapper
            .role(Role::Button)
            .aria_label(format!("{label}, {value}"))
            .tab_index(0)
            .cursor_text()
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .child(div().truncate().child(if value.is_empty() {
                "(unnamed)".to_owned()
            } else {
                value.to_owned()
            }))
            .on_mouse_down(MouseButton::Left, preserve_selection)
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(BeginField(kind, id.clone()));
            }))
    }
}

fn preserve_selection(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

fn column() -> Div {
    div()
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .px(unit(8.))
}

fn use_column() -> Div {
    column()
        .flex_none()
        .w(unit(USE_WIDTH))
        .max_w(relative(0.22))
}

fn id_column() -> Div {
    column().flex_none().w(unit(ID_WIDTH)).max_w(relative(0.30))
}

fn name_column() -> Div {
    column().flex_1()
}

fn cell() -> Div {
    div()
        .flex()
        .items_center()
        .w_full()
        .min_w_0()
        .h(unit(22.))
        .px(unit(4.))
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(INPUT))
}

fn enabled_mark(enabled: bool) -> Div {
    div()
        .size(unit(13.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(unit(2.))
        .border_1()
        .when_else(
            enabled,
            |el| {
                el.border_color(rgb(palette::PRIMARY))
                    .bg(rgb(palette::PRIMARY))
                    .child(
                        Icon::new(IconName::Check)
                            .size(unit(12.))
                            .text_color(rgb(palette::ON_PRIMARY)),
                    )
            },
            |el| el.border_color(rgb(palette::MUTED)).bg(rgb(INPUT)),
        )
}
