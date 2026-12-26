use super::{MapEditor, Row, TimingMap};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size as InputSize,
        button::{Button, ButtonVariants},
        input::Input,
        scroll::ScrollableElement,
    },
    *,
};

impl Render for MapEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tempo = self.map == TimingMap::Tempo;
        let selector = if tempo {
            "tempo-map-editor"
        } else {
            "meter-map-editor"
        };
        div()
            .debug_selector(move || selector.into())
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .px(unit(16.))
                    .pt(unit(12.))
                    .pb(unit(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .blue_text(TextRole::Title3)
                    .child(self.map.title()),
            )
            .child(
                div()
                    .id("timing-map-rows")
                    .max_h(crate::window_frame::dialog_height(
                        unit(200.)
                            .to_pixels(window.rem_size())
                            .min(window.viewport_size().height * 0.55),
                        unit(170.),
                        window,
                    ))
                    .min_h_0()
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .bg(rgb(palette::LIST_BACKGROUND))
                    .px(unit(16.))
                    .pb(unit(8.))
                    .child(
                        columns()
                            .text_color(rgb(palette::MUTED))
                            .h(unit(24.))
                            .children(tempo.then(|| unit_column().child("Time Unit")))
                            .child(field_column().child(if tempo { "Start" } else { "Measure" }))
                            .child(field_column().child(if tempo {
                                "Tempo (BPM)"
                            } else {
                                "Time Signature"
                            }))
                            .child(action_column()),
                    )
                    .children(
                        self.rows
                            .iter()
                            .enumerate()
                            .map(|(index, row)| self.row(row, index, cx)),
                    )
                    .overflow_scrollbar(),
            )
            .children(self.error.as_ref().map(|error| {
                div()
                    .debug_selector(|| "timing-map-error".into())
                    .px(unit(16.))
                    .py(unit(6.))
                    .text_color(rgb(palette::DANGER))
                    .blue_text(TextRole::Callout)
                    .child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(unit(8.))
                    .px(unit(16.))
                    .py(unit(8.))
                    .border_t_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(button("timing-map-add", "Add").on_click(cx.listener(
                        |form, _, window, cx| {
                            form.add(window, cx);
                        },
                    )))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(8.))
                            .child(
                                button("timing-map-cancel", "Cancel")
                                    .track_focus(&self.cancel)
                                    .on_click(cx.listener(|form, _, window, cx| {
                                        if !form.composing(cx) {
                                            form.close(window, cx);
                                        }
                                    })),
                            )
                            .child(
                                button("timing-map-ok", "OK")
                                    .track_focus(&self.save)
                                    .on_click(
                                        cx.listener(|form, _, window, cx| form.confirm(window, cx)),
                                    ),
                            ),
                    ),
            )
    }
}

impl MapEditor {
    fn row(&self, row: &Row, index: usize, cx: &Context<Self>) -> Div {
        let tempo = self.map == TimingMap::Tempo;
        let id = row.id;
        let coordinate = if tempo { "Start beat" } else { "Measure" };
        let value = if tempo { "Tempo BPM" } else { "Time signature" };
        columns()
            .border_t_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .py(unit(3.))
            .children(tempo.then(|| {
                unit_column()
                    .px(unit(6.))
                    .h(unit(23.))
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .bg(rgb(palette::SIDEBAR))
                    .rounded(unit(4.))
                    .child(div().truncate().child("Csound Beats"))
            }))
            .child(
                field_column()
                    .debug_selector(move || format!("timing-coordinate-{index}"))
                    .child(
                        Input::new(&row.coordinate)
                            .with_size(InputSize::Small)
                            .h(unit(23.))
                            .blue_text(TextRole::Body)
                            .aria_label(format!("{coordinate} for row {}", index + 1))
                            .disabled(index == 0),
                    ),
            )
            .child(
                field_column()
                    .debug_selector(move || format!("timing-value-{index}"))
                    .child(
                        Input::new(&row.value)
                            .with_size(InputSize::Small)
                            .h(unit(23.))
                            .blue_text(TextRole::Body)
                            .aria_label(format!("{value} for row {}", index + 1)),
                    ),
            )
            .child(
                action_column().child(
                    Button::new(("delete-timing-row", id))
                        .ghost()
                        .debug_selector(move || format!("timing-delete-{index}"))
                        .blue_label("Del")
                        .accessibility_label(format!("Delete row {}", index + 1))
                        .disabled(index == 0)
                        .h(unit(23.))
                        .px(unit(6.))
                        .text_color(rgb(palette::DANGER))
                        .on_click(
                            cx.listener(move |form, _, window, cx| form.delete(id, window, cx)),
                        ),
                ),
            )
    }
}

fn columns() -> Div {
    div().flex().items_center().gap(unit(8.)).min_w_0()
}

fn unit_column() -> Div {
    div()
        .w(unit(112.))
        .max_w(relative(0.25))
        .flex_none()
        .min_w_0()
}

fn field_column() -> Div {
    div().min_w_0().flex_1()
}

fn action_column() -> Div {
    div()
        .flex()
        .justify_center()
        .w(unit(48.))
        .max_w(relative(0.18))
        .flex_none()
}

pub(super) fn button(id: &'static str, text: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .outline()
        .blue_label(text)
        .h(unit(26.))
        .px(unit(12.))
}
