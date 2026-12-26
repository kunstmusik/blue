use super::{Action, Libraries, Requested, Review, Stage, host::Recovery};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_host::libraries::ImportSource;
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size, WindowExt as _,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
    },
    prelude::FluentBuilder,
    *,
};
use std::{collections::BTreeMap, path::Path};

pub(super) struct Dialog {
    id: DialogId,
    review: Review,
}

impl Dialog {
    pub(super) fn close_later(self, host: AnyWindowHandle, cx: &mut Context<Libraries>) {
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| window.close_dialog_by_id(self.id, cx));
        });
    }
}

struct Body {
    owner: WeakEntity<Libraries>,
    serial: u64,
    _updates: Subscription,
}

impl Render for Body {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner.upgrade().map_or_else(div, |view| {
            view.read(cx)
                .exchange_body(&self.owner, self.serial, window, cx)
        })
    }
}

impl Libraries {
    pub(super) fn review_exchange(
        &mut self,
        serial: u64,
        review: Review,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(operation) = &mut self.exchange.current else {
            return;
        };
        let owner = cx.weak_entity();
        let navigator = cx.entity();
        let content = cx.new(|cx| Body {
            owner: owner.clone(),
            serial,
            _updates: cx.observe(&navigator, |_, _, cx| cx.notify()),
        });
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let closed = owner.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(416.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .p(unit(16.).to_pixels(window.rem_size()))
                .rounded(unit(4.))
                .bg(rgb(palette::SIDEBAR))
                .border_color(rgb(palette::SURFACE_EDGE))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let closed = closed.clone();
                    cx.defer(move |cx| {
                        _ = closed.update(cx, |pane, cx| {
                            if pane.exchange.current.as_ref().is_some_and(|operation| {
                                operation.serial == serial
                                    && matches!(operation.stage, Stage::Reviewing(_))
                            }) {
                                pane.exchange.current = None;
                                cx.notify();
                            }
                        });
                    });
                })
                .child(content.clone())
        });
        operation.stage = Stage::Reviewing(Dialog { id, review });
        cx.notify();
    }

    pub(in crate::workbench::libraries) fn recovery_view(
        &self,
        error: String,
        cx: &Context<Self>,
    ) -> Div {
        let buttons = [
            ("library-retry", Action::Retry, "Retry"),
            ("library-restore", Action::Restore, "Restore Backup"),
            ("library-fresh", Action::Fresh, "Create Fresh"),
        ];
        div()
            .debug_selector(|| "library-browse-failure".into())
            .bg(rgb(palette::BACKGROUND))
            .flex()
            .flex_col()
            .justify_center()
            .items_start()
            .gap(unit(8.))
            .flex_1()
            .p(unit(16.))
            .child(
                div()
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .child("Libraries need recovery"),
            )
            .child(div().text_color(rgb(palette::MUTED)).child(error))
            .child("Projects, playback, and other app features remain available.")
            .children(buttons.into_iter().map(|(id, action, label)| {
                div().child(
                    Button::new(id)
                        .with_size(Size::Small)
                        .when_else(
                            matches!(action, Action::Fresh),
                            |button| button.danger(),
                            |button| button.outline(),
                        )
                        .disabled(self.exchange_pending())
                        .blue_label(label)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Requested(action)))),
                )
            }))
            .child(
                div()
                    .text_color(rgb(palette::MUTED))
                    .child("Recovery preserves the failed database before replacing it."),
            )
    }

    fn exchange_body(
        &self,
        owner: &WeakEntity<Self>,
        serial: u64,
        window: &Window,
        cx: &App,
    ) -> Div {
        let Some(operation) = self
            .exchange
            .current
            .as_ref()
            .filter(|operation| operation.serial == serial)
        else {
            return div();
        };
        let Stage::Reviewing(dialog) = &operation.stage else {
            return div();
        };
        let (title, label, content, destructive) = match &dialog.review {
            Review::Import { preview, choices } => (
                "Review Library Import",
                "Import",
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(8.))
                    .children(preview.sources.iter().map(|s| import_source(s, choices, owner, serial)))
                    .child(
                        div().text_color(rgb(palette::MUTED)).child(
                            "Exact duplicates are skipped. Different items with the same name are kept with an Imported suffix.",
                        ),
                    ),
                false,
            ),
            Review::Export(preview) => {
                let overwrites = preview.outputs.iter().any(|output| output.overwrites_existing);
                (
                    "Review Library Export",
                    if overwrites { "Overwrite" } else { "Export" },
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(8.))
                        .children(preview.outputs.iter().map(|output| {
                            card(format!("{} · {}",super::super::type_label(output.library_type),file_name(&output.target_path)))
                                .child(div().text_color(rgb(palette::MUTED)).child(
                                    output.target_path.display().to_string(),
                                ))
                                .child(
                                    div().text_color(rgb(palette::MUTED)).child(format!(
                                        "{}, {} archived{}",
                                        count(output.item_count,"item"),
                                        output.unsupported_preserved_count,
                                        if output.overwrites_existing { " · Replaces existing file" } else { "" },
                                    )),
                                )
                        }))
                        .when(preview.unrepresentable_count > 0, |div| {
                            div.child(format!(
                                "{} items cannot be represented in legacy XML.",
                                preview.unrepresentable_count
                            ))
                        }),
                    overwrites,
                )
            }
            Review::Recover(action) => {
                let (title, text) = match action {
                    Recovery::Fresh => (
                        "Create a Fresh Library?",
                        "Blue will preserve the failed database and start with an empty library.".into(),
                    ),
                    Recovery::Restore(path) => (
                        "Restore Library Backup?",
                        format!("Blue will verify “{}” and preserve the failed database before restoring it.", path.display()),
                    ),
                    Recovery::Retry => return div(),
                };
                (title, "Replace Library", div().child(text), true)
            }
        };
        let cancel = owner.clone();
        let confirm = owner.clone();
        div()
            .debug_selector(|| "library-exchange-dialog".into())
            .flex()
            .flex_col()
            .gap(unit(12.))
            .blue_text(TextRole::Body)
            .child(
                div()
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("library-exchange-review")
                    .max_h(crate::window_frame::dialog_height(
                        (window.viewport_size().height * 0.60).min(
                            (window.viewport_size().height
                                - unit(138.).to_pixels(window.rem_size()))
                            .max(px(64.)),
                        ),
                        unit(138.),
                        window,
                    ))
                    .overflow_y_scroll()
                    .child(content),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .flex_wrap()
                    .child(
                        Button::new("library-exchange-cancel")
                            .debug_selector(|| "library-exchange-cancel".into())
                            .with_size(Size::Small)
                            .outline()
                            .blue_label("Cancel")
                            .on_click(move |_, window, cx| {
                                _ = cancel.update(cx, |pane, cx| {
                                    if pane.exchange_current(serial, window) {
                                        pane.cancel_exchange(cx);
                                    }
                                });
                            }),
                    )
                    .child(
                        Button::new("library-exchange-confirm")
                            .debug_selector(|| "library-exchange-confirm".into())
                            .with_size(Size::Small)
                            .when_else(
                                destructive,
                                |button| button.danger(),
                                |button| {
                                    button
                                        .custom(
                                            ButtonCustomVariant::new(cx)
                                                .foreground(rgb(palette::BACKGROUND).into())
                                                .hover(rgb(palette::BRIGHT).into())
                                                .active(rgb(palette::FOCUS).into()),
                                        )
                                        .bg(rgb(palette::FOCUS))
                                        .text_color(rgb(palette::BACKGROUND))
                                },
                            )
                            .disabled(!dialog.review.can_confirm())
                            .blue_label(label)
                            .on_click(move |_, window, cx| {
                                _ = confirm.update(cx, |pane, cx| {
                                    pane.confirm_exchange(serial, window, cx);
                                });
                            }),
                    ),
            )
    }

    fn confirm_exchange(&mut self, serial: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.exchange_current(serial, window) {
            self.exchange_stale(serial, cx);
            return;
        }
        if self
            .item
            .as_ref()
            .and_then(|item| item.upgrade())
            .is_some_and(|item| item.read(cx).blocks_exchange(cx))
        {
            self.cancel_exchange(cx);
            self.exchange.status =
                Some("A library draft changed. Save or revert it and review again.".into());
            return;
        }
        if let Some(operation) = &self.exchange.current
            && let Stage::Reviewing(dialog) = &operation.stage
            && dialog.review.can_confirm()
        {
            self.run_exchange(serial, dialog.review.job(), window, cx);
        }
    }

    fn choose_exchange_folder(
        &mut self,
        serial: u64,
        conflict_id: &str,
        node_id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.exchange_current(serial, window) {
            return;
        }
        if let Some(operation) = &mut self.exchange.current
            && let Stage::Reviewing(dialog) = &mut operation.stage
            && let Review::Import { choices, preview } = &mut dialog.review
            && preview
                .sources
                .iter()
                .flat_map(|source| &source.folder_conflicts)
                .any(|conflict| {
                    conflict.conflict_id == conflict_id
                        && conflict
                            .candidates
                            .iter()
                            .any(|candidate| candidate.node_id == node_id)
                })
        {
            choices.insert(conflict_id.to_owned(), node_id.to_owned());
            cx.notify();
        }
    }
}

fn card(title: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(unit(4.))
        .p(unit(8.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .rounded(unit(4.))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn count(n: u64, label: &str) -> String {
    format!("{n} {label}{}", if n == 1 { "" } else { "s" })
}

fn import_source(
    source: &ImportSource,
    choices: &BTreeMap<String, String>,
    owner: &WeakEntity<Libraries>,
    serial: u64,
) -> Div {
    let body = card(file_name(&source.source_path)).child(
        div()
            .text_color(rgb(palette::MUTED))
            .child(source.source_path.display().to_string()),
    );
    if let Some(error) = &source.error {
        return body.child(div().text_color(rgb(palette::DANGER)).child(error.clone()));
    }
    body.child(div().text_color(rgb(palette::MUTED)).child(format!(
        "{}, {}, {} unsupported · {}, {}",
        count(source.item_count, "item"),
        count(source.folder_count, "folder"),
        source.unsupported_count,
        count(source.exact_duplicate_count, "exact duplicate"),
        count(source.alias_conflict_count, "name conflict"),
    )))
    .children(source.diagnostics.iter().map(|diagnostic| {
        div()
            .text_color(rgb(palette::MUTED))
            .child(format!("{} {}", diagnostic.message, diagnostic.recovery))
    }))
    .children(source.folder_conflicts.iter().map(|conflict| {
        div()
            .flex()
            .flex_col()
            .gap(unit(4.))
            .child(format!(
                "Destination for {}",
                conflict.source_breadcrumb.join(" / ")
            ))
            .children(conflict.candidates.iter().map(|candidate| {
                let owner = owner.clone();
                let conflict_id = conflict.conflict_id.clone();
                let node_id = candidate.node_id.clone();
                let selected = choices.get(&conflict_id) == Some(&node_id);
                Button::new(SharedString::from(format!("{conflict_id}-{node_id}")))
                    .with_size(Size::Small)
                    .when_else(
                        selected,
                        |button| {
                            button
                                .bg(rgb(palette::FOCUS))
                                .text_color(rgb(palette::BACKGROUND))
                        },
                        |button| button.outline(),
                    )
                    .blue_label(format!(
                        "{} · {}",
                        candidate.breadcrumb.join(" / "),
                        candidate.node_id.chars().take(8).collect::<String>()
                    ))
                    .on_click(move |_, window, cx| {
                        _ = owner.update(cx, |pane, cx| {
                            pane.choose_exchange_folder(serial, &conflict_id, &node_id, window, cx);
                        });
                    })
            }))
    }))
}
