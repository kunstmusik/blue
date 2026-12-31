use super::{configuration::summary, *};
use crate::style::{BlueTypography, DialogButton, TextRole, inset_dialog_footer};

pub(super) fn input(
    id: &'static str,
    label: &'static str,
    input: &Text,
    height: f32,
    disabled: bool,
) -> Div {
    div()
        .debug_selector(move || id.into())
        .child(crate::style::compact_textarea(
            Textarea::new(&input.state)
                .aria_label(label)
                .w_full()
                .disabled(disabled),
            height,
        ))
}

fn field(label: &'static str, control: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(unit(3.))
        .child(div().text_color(rgb(palette::MUTED)).child(label))
        .child(control)
}

impl TrackerColumns {
    fn column_list(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let height = unit(36. * self.columns.len().clamp(1, 5) as f32 + 2.);
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(unit(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .child(div().text_color(rgb(palette::MUTED)).child("Columns"))
                    .child(
                        compact_action("tracker-column-add")
                            .child(action_icon(ActionIcon::Plus))
                            .blue_label("Add Column")
                            .debug_selector(|| "tracker-column-add".into())
                            .disabled(self.saving)
                            .on_click(cx.listener(|form, _, window, cx| form.add(window, cx))),
                    ),
            )
            .child(
                div()
                    .h(height)
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .rounded(unit(4.))
                    .bg(rgb(palette::LIST_BACKGROUND))
                    .when(self.columns.is_empty(), |list| {
                        list.child(
                            div()
                                .p(unit(6.))
                                .text_color(rgb(palette::MUTED))
                                .child("No columns"),
                        )
                    })
                    .when(!self.columns.is_empty(), |list| {
                        list.child(
                            uniform_list(
                                "tracker-column-list",
                                self.columns.len(),
                                move |range, _, cx| {
                                    let Some(view) = owner.upgrade() else {
                                        return Vec::new();
                                    };
                                    let form = view.read(cx);
                                    range
                                        .filter_map(|index| {
                                            let slot = form.columns.get(index)?;
                                            Some(form.column_row(index, slot, &owner))
                                        })
                                        .collect()
                                },
                            )
                            .track_scroll(&self.column_scroll)
                            .size_full(),
                        )
                    }),
            )
    }

    fn column_row(&self, index: usize, slot: &Slot, owner: &WeakEntity<Self>) -> Div {
        let key = slot.key;
        let enabled = !self.saving && self.configuration.is_none();
        let name = match &slot.name {
            Some(name) => div().child(crate::style::compact_textarea(
                Textarea::new(&name.state)
                    .aria_label("Column name")
                    .w_full()
                    .readonly(!enabled),
                26.,
            )),
            None => div().child(
                button(("tracker-column-name", key), slot.column.name.clone())
                    .w_full()
                    .justify_start()
                    .h(unit(26.))
                    .disabled(!enabled)
                    .on_click({
                        let owner = owner.clone();
                        move |_, window, cx| {
                            _ = owner.update(cx, |form, cx| form.edit_name(index, window, cx));
                        }
                    }),
            ),
        };
        let configure = owner.clone();
        let up = owner.clone();
        let down = owner.clone();
        let remove = owner.clone();
        div().h(unit(36.)).px(unit(4.)).py(unit(2.)).child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap(unit(4.))
                .px(unit(4.))
                .rounded(unit(4.))
                .bg(rgb(palette::POPOVER))
                .child(
                    name.flex_1()
                        .min_w_0()
                        .debug_selector(move || format!("tracker-column-name-{index}")),
                )
                .child(
                    button(("tracker-column-summary", key), summary(&slot.column))
                        .debug_selector(move || format!("tracker-column-row-{index}"))
                        .h(unit(26.))
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .tooltip("Configure column")
                        .disabled(!enabled)
                        .on_click(move |_, window, cx| {
                            _ = configure.update(cx, |form, cx| form.configure(index, window, cx));
                        }),
                )
                .child(
                    compact_action(("tracker-column-up", key))
                        .child(action_icon(ActionIcon::ArrowUp))
                        .debug_selector(move || format!("tracker-column-up-{index}"))
                        .accessibility_label("Move column up")
                        .tooltip("Move column up")
                        .disabled(!enabled || index == 0)
                        .on_click(move |_, window, cx| {
                            _ = up.update(cx, |form, cx| form.move_column(index, -1, window, cx));
                        }),
                )
                .child(
                    compact_action(("tracker-column-down", key))
                        .child(action_icon(ActionIcon::ArrowDown))
                        .debug_selector(move || format!("tracker-column-down-{index}"))
                        .accessibility_label("Move column down")
                        .tooltip("Move column down")
                        .disabled(!enabled || index + 1 == self.columns.len())
                        .on_click(move |_, window, cx| {
                            _ = down.update(cx, |form, cx| form.move_column(index, 1, window, cx));
                        }),
                )
                .child(
                    compact_action(("tracker-column-remove", key))
                        .child(action_icon(ActionIcon::X))
                        .debug_selector(move || format!("tracker-column-remove-{index}"))
                        .text_color(rgb(palette::DANGER))
                        .accessibility_label("Remove column")
                        .tooltip("Remove column")
                        .disabled(!enabled)
                        .on_click(move |_, window, cx| {
                            _ = remove.update(cx, |form, cx| form.remove(index, window, cx));
                        }),
                ),
        )
    }
}

impl Render for TrackerColumns {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stale = !self.current(window, cx);
        let busy = self.saving || self.configuration.is_some();
        let message = if stale {
            Some("The selected Tracker changed. Reopen Track Properties to apply an edit.")
        } else {
            self.message.as_deref()
        };
        div()
            .debug_selector(|| "tracker-track-properties".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(unit(8.))
            .blue_text(TextRole::Body)
            .child(
                div()
                    .id("tracker-track-properties-fields")
                    .track_scroll(&self.details_scroll)
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(unit(10.))
                    .p(unit(2.))
                    .child(
                        div()
                            .flex()
                            .gap(unit(8.))
                            .child(field(
                                "Name",
                                input("tracker-track-name", "Name", &self.name, 28., false),
                            ))
                            .child(field(
                                "Instrument ID",
                                input(
                                    "tracker-instrument",
                                    "Instrument ID",
                                    &self.instrument,
                                    28.,
                                    false,
                                ),
                            )),
                    )
                    .child(field(
                        "Note Template",
                        div().debug_selector(|| "tracker-template".into()).child(
                            Textarea::new(&self.template.state)
                                .aria_label("Note Template")
                                .h(unit(64.))
                                .w_full()
                                .blue_text(TextRole::Body),
                        ),
                    ))
                    .child(self.column_list(cx)),
            )
            .children(message.map(error))
            .child(
                inset_dialog_footer()
                    .child(
                        button("tracker-column-cancel", "Cancel")
                            .when(!busy, |button| button.dialog_cancel(cx))
                            .debug_selector(|| "tracker-column-cancel".into())
                            .disabled(busy)
                            .on_click(cx.listener(|form, _, window, cx| {
                                if !form.saving
                                    && form.configuration.is_none()
                                    && !form.composing(cx)
                                {
                                    form.close(window, cx);
                                }
                            })),
                    )
                    .child(
                        button("tracker-column-apply", "Save")
                            .when(!stale && !busy, |button| button.dialog_confirm(cx))
                            .debug_selector(|| "tracker-column-apply".into())
                            .disabled(stale || busy)
                            .on_click(cx.listener(|form, _, window, cx| form.apply(window, cx))),
                    ),
            )
    }
}

pub(super) fn error(message: &str) -> Div {
    div()
        .flex_none()
        .debug_selector(|| "tracker-column-error".into())
        .text_color(rgb(palette::DANGER))
        .child(message.to_owned())
}
