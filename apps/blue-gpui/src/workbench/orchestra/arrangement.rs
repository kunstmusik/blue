//! Read-only arrangement cells. The whole row selects its stable assignment.
use super::Orchestra;
use crate::project::Target;
use crate::style::{palette, unit};
use blue_data::project::InstrumentTarget;
use gpui_kit::{
    component::{ActiveTheme, Icon, IconName, tooltip::Tooltip},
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
            .bg(rgb(0x000000))
            .text_size(unit(13.))
            .line_height(unit(16.))
            .text_color(rgb(palette::FOREGROUND))
            .debug_selector(|| "orchestra-arrangement".into())
            .child(
                div()
                    .h(unit(48.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(unit(12.))
                    .bg(rgb(palette::SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::MUTED))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child("A R R A N G E M E N T"),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(unit(12.))
                            .line_height(unit(15.))
                            .child(format!("{} instruments", rows.len())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(unit(28.5))
                    .bg(rgb(palette::SURFACE))
                    .font_weight(FontWeight::MEDIUM)
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::MUTED))
                    .child(use_column().child(div().truncate().child("Use")))
                    .child(id_column().child(div().truncate().child("Instr ID")))
                    .child(name_column().child(div().truncate().child("Instr Name"))),
            )
            .child(
                div()
                    .id("assignments")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows.iter().enumerate().map(|(i, row)| {
                        self.arrangement_row(i, row, selected == Some(row.id.as_str()), cx)
                    })),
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
        let mono = cx.theme().mono_font_family.clone();

        div()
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
                    .child(enabled_mark(row.enabled)),
            )
            .child(
                id_column().child(
                    cell()
                        .font_family(mono)
                        .child(div().truncate().child(row.arrangement_id.clone())),
                ),
            )
            .child(name_column().child(cell().child(div().truncate().child(name.to_owned()))))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                // Keep the current editor focused until the project accepts a switch.
                window.prevent_default();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.project.update(cx, |project, cx| {
                    project.request_switch(Target::Instrument(id.clone()), window, cx);
                });
            }))
    }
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
