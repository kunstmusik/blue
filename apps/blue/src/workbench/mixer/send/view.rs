use super::{
    Choice, Editor, MixerPanel, Mode, SendDialog, amount, display_destination, palette, unit,
};
use crate::style::{BlueTypography, TextRole};
use gpui_kit::{
    base::{A11yDisabledExt, Button, Popup, Select},
    component::{Icon, IconName},
    prelude::FluentBuilder,
    *,
};

// Electron's app-input token.
const INPUT: u32 = 0x0a0f1a;

pub(super) struct SendForm {
    pub(super) panel: WeakEntity<MixerPanel>,
}

impl Render for SendForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = cx.entity_id();
        let body = div()
            .flex()
            .flex_col()
            .blue_text(TextRole::Body)
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(palette::FOREGROUND));
        let Some(panel) = self.panel.upgrade() else {
            return body;
        };
        let Some(dialog) = panel
            .read(cx)
            .send_dialog
            .as_ref()
            .filter(|dialog| dialog.form == form)
        else {
            return body;
        };
        match &dialog.mode {
            Mode::Choose { moving, rows } => body
                .debug_selector(|| "mixer-send-chooser".into())
                .gap(unit(8.))
                .child(
                    div()
                        .text_color(rgb(palette::MUTED))
                        .child(if moving.is_some() {
                            "Choose a chain and position"
                        } else {
                            "Choose a destination"
                        }),
                )
                .child(self.choices(rows, window, form, &dialog.focus))
                .when(rows.iter().all(|row| row.operation.is_none()), |body| {
                    body.child(
                        div()
                            .id("mixer-send-unavailable")
                            .role(Role::Status)
                            .child("No valid destination is available."),
                    )
                })
                .child(self.dismiss_button(dialog, form, "Cancel", "mixer-send-cancel")),
            Mode::Edit(editor) => {
                let send = editor.entry.send.as_ref().unwrap();
                let value = editor
                    .gesture
                    .as_ref()
                    .map_or(send.amount, amount::AmountGesture::preview);
                let disabled =
                    editor.pending.is_some() || panel.read(cx).project.read(cx).prompt_active();
                body.debug_selector(|| "mixer-send-editor".into())
                    .gap(unit(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(unit(4.))
                            .child("Send Channel")
                            .child(self.destination(dialog, editor, form, disabled, window))
                            .when_some(send.issue.as_ref(), |row, issue| {
                                row.child(
                                    div()
                                        .id("mixer-send-destination-warning")
                                        .debug_selector(|| "mixer-send-destination-warning".into())
                                        .role(Role::Status)
                                        .blue_text(TextRole::Subheadline)
                                        .text_color(rgb(palette::WARNING))
                                        .child(crate::history::routing_message(*issue)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(unit(4.))
                            .child("Amount")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(unit(8.))
                                    .child(endpoint("0.0"))
                                    .child(amount::slider(&self.panel, dialog, form))
                                    .child(endpoint("1.0")),
                            )
                            .child(
                                div()
                                    .text_center()
                                    .child(crate::workbench::transport::format::fixed(value, 2)),
                            )
                            .when(send.amount_automated, |row| {
                                row.child(
                                    div()
                                        .id("mixer-send-amount-automated")
                                        .debug_selector(|| "mixer-send-amount-automated".into())
                                        .role(Role::Status)
                                        .blue_text(TextRole::Subheadline)
                                        .text_color(rgb(palette::MUTED))
                                        .child("The send amount is controlled by automation."),
                                )
                            }),
                    )
                    .when(disabled, |body| {
                        body.child(
                            div()
                                .id("mixer-send-busy")
                                .role(Role::Status)
                                .child("Project edit in progress."),
                        )
                    })
                    .child(self.dismiss_button(dialog, form, "Close", "mixer-send-close"))
            }
        }
    }
}

fn endpoint(value: &'static str) -> Div {
    div()
        .flex_none()
        .blue_text(TextRole::Subheadline)
        .text_color(rgb(palette::MUTED))
        .child(value)
}

impl SendForm {
    fn choices(
        &self,
        rows: &[Choice],
        window: &Window,
        form: EntityId,
        focus: &super::Focus,
    ) -> Stateful<Div> {
        div()
            .id("mixer-send-choices")
            .debug_selector(|| "mixer-send-list".into())
            .track_scroll(&focus.scroll)
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .max_h(window.viewport_size().height * 0.45)
            .children(rows.iter().enumerate().map(|(index, row)| {
                let panel = self.panel.clone();
                let selectable = row.operation.is_some();
                div()
                    .debug_selector(move || format!("mixer-send-choice-{index}"))
                    .child(
                        Button::new(("mixer-send-choice", index))
                            .track_focus(&focus.choices[index])
                            .flex()
                            .flex_col()
                            .items_start()
                            .w_full()
                            .min_h(unit(28.))
                            .px(unit(8.))
                            .py(unit(5.))
                            .rounded(unit(4.))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgba(palette::SELECTION)))
                            .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
                            .styles(|styles| {
                                styles.disabled(|style| style.text_color(rgb(palette::MUTED)))
                            })
                            .disabled(!selectable)
                            .accessibility_label(match &row.reason {
                                Some(reason) => format!("{} — {reason}", row.label),
                                None => row.label.clone(),
                            })
                            .child(
                                div()
                                    .blue_text(TextRole::Body)
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .child(row.label.clone())
                                    .when_some(row.reason.clone(), |row, reason| {
                                        row.child(div().blue_text(TextRole::Callout).child(reason))
                                    }),
                            )
                            .on_click(move |_, window, cx| {
                                let _ = panel.update(cx, |panel, cx| {
                                    panel.choose_send(form, index, window, cx)
                                });
                            }),
                    )
            }))
    }

    fn dismiss_button(
        &self,
        dialog: &SendDialog,
        form: EntityId,
        label: &'static str,
        selector: &'static str,
    ) -> Div {
        let panel = self.panel.clone();
        div().flex().justify_end().child(
            div().debug_selector(move || selector.into()).child(
                Button::new(selector)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(unit(25.))
                    .px(unit(10.))
                    .rounded(unit(8.))
                    .border_1()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba(palette::SELECTION)))
                    .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                    .blue_text(TextRole::Callout)
                    .font_weight(FontWeight::MEDIUM)
                    .border_color(rgba(palette::SELECTION))
                    .bg(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::BRIGHT))
                    .track_focus(&dialog.focus.dismiss)
                    .accessibility_label(label)
                    .child(label)
                    .on_click(move |_, window, cx| {
                        let _ = panel.update(cx, |panel, cx| panel.close_send(form, window, cx));
                    }),
            ),
        )
    }

    fn destination(
        &self,
        dialog: &SendDialog,
        editor: &Editor,
        form: EntityId,
        disabled: bool,
        window: &Window,
    ) -> Popup {
        let select = self.panel.clone();
        let pointer = self.panel.clone();
        let focus = &dialog.focus.destination;
        let trigger = Select::new("mixer-send-destination-select")
            .focus_handle(focus)
            .accessibility_label("Send Channel")
            .accessibility_value(display_destination(&editor.entry.name).to_owned())
            .open(editor.destination_open)
            .on_open_change(move |open, window, cx| {
                if !disabled {
                    let _ = select.update(cx, |panel, cx| {
                        if open {
                            panel.open_send_targets(form, window, cx);
                        } else {
                            panel.close_send_targets(form, window, cx);
                        }
                    });
                }
            })
            .child(
                div()
                    .id("mixer-send-destination")
                    .debug_selector(|| "mixer-send-destination".into())
                    .flex()
                    .min_w_0()
                    .h(unit(26.))
                    .px(unit(8.))
                    .gap(unit(6.))
                    .items_center()
                    .justify_between()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgb(if focus.is_focused(window) {
                        palette::FOCUS
                    } else {
                        palette::SURFACE_EDGE
                    }))
                    .bg(rgb(INPUT))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        if !disabled {
                            let _ = pointer.update(cx, |panel, cx| {
                                if !panel.close_send_targets(form, window, cx) {
                                    panel.open_send_targets(form, window, cx);
                                }
                            });
                        }
                    })
                    .child(
                        crate::style::control_text(
                            display_destination(&editor.entry.name).to_owned(),
                        )
                        .min_w_0()
                        .truncate(),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(13.))
                            .flex_none()
                            .text_color(rgb(palette::MUTED)),
                    ),
            );
        let popup = Popup::new("mixer-send-target-popup", trigger)
            .anchor(Anchor::TopLeft)
            .offset(unit(4.).to_pixels(window.rem_size()));
        if editor.destination_open {
            let width = unit(286.).to_pixels(window.rem_size()).min(
                (window.viewport_size().width - unit(72.).to_pixels(window.rem_size())).max(px(0.)),
            );
            popup.content(self.targets(dialog, editor, form, width))
        } else {
            popup
        }
    }

    fn targets(
        &self,
        dialog: &SendDialog,
        editor: &Editor,
        form: EntityId,
        width: Pixels,
    ) -> Stateful<Div> {
        let outside = self.panel.clone();
        div()
            .id("mixer-send-target-list")
            .debug_selector(|| "mixer-send-target-list".into())
            .role(Role::ListBox)
            .key_context(crate::workbench::preview_focus::PANEL_POPUP)
            .aria_label("Send Channel")
            .track_focus(&dialog.focus.targets)
            .track_scroll(&editor.target_scroll)
            .overflow_y_scroll()
            .occlude()
            .flex()
            .flex_col()
            .w(width)
            .max_h(unit(240.))
            .p(unit(4.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::POPOVER))
            .on_mouse_down_out(move |_, window, cx| {
                if outside
                    .update(cx, |panel, cx| panel.close_send_targets(form, window, cx))
                    .unwrap_or(false)
                {
                    cx.stop_propagation();
                }
            })
            .children(editor.rows.iter().enumerate().map(|(index, row)| {
                let selectable = row.operation.is_some();
                let pointer = self.panel.clone();
                let accessible = self.panel.clone();
                let pointer_scope = dialog.scope.clone();
                let accessible_scope = dialog.scope.clone();
                div()
                    .id(("mixer-send-target", index))
                    .debug_selector(move || format!("mixer-send-target-{index}"))
                    .role(Role::ListBoxOption)
                    .aria_selected(row.selected)
                    .flex()
                    .min_h(unit(24.))
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(unit(8.))
                    .px(unit(8.))
                    .py(unit(3.))
                    .rounded(unit(4.))
                    .when(editor.active_target == Some(index), |row| {
                        row.aria_active_descendant().bg(rgba(palette::SELECTION))
                    })
                    .when(selectable, |row| {
                        row.cursor_pointer()
                            .hover(|style| style.bg(rgba(palette::SELECTION)))
                            .on_click(move |_, window, cx| {
                                let _ = pointer.update(cx, |panel, cx| {
                                    panel.choose_send_target(
                                        form,
                                        index,
                                        &pointer_scope,
                                        window,
                                        cx,
                                    )
                                });
                            })
                            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                                let _ = accessible.update(cx, |panel, cx| {
                                    panel.choose_send_target(
                                        form,
                                        index,
                                        &accessible_scope,
                                        window,
                                        cx,
                                    )
                                });
                            })
                    })
                    .when(!selectable, |row| row.text_color(rgb(palette::MUTED)))
                    .child(
                        div().flex().flex_col().child(row.label.clone()).when_some(
                            row.reason.clone(),
                            |row, reason| {
                                row.child(div().blue_text(TextRole::Callout).child(reason))
                            },
                        ),
                    )
                    .when(row.selected, |row| {
                        row.child(
                            Icon::new(IconName::Check)
                                .size(unit(13.))
                                .text_color(rgb(palette::PRIMARY)),
                        )
                    })
                    .a11y_disabled(!selectable)
            }))
    }
}
