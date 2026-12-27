//! A stale save leaves the draft and its original revision attached to the
//! item. A dialog response only applies to that exact editor and host.
use super::{Item, Origin};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        WindowExt as _,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
    },
    *,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workbench::library_item) enum ConflictKind {
    /// A peer wrote the item. Undoing all local edits can still return to clean.
    StaleRevision,
    /// Our write succeeded, so the old baseline can no longer prove a clean draft.
    ChangedDuringSave,
}

pub(in crate::workbench::library_item) struct Conflict {
    origin: Origin,
    kind: ConflictKind,
    prompt: Option<Prompt>,
}

struct Prompt {
    submitted: crate::workbench::library_item::draft::Submission,
    ticket: u64,
    host: AnyWindowHandle,
    id: DialogId,
}

impl Prompt {
    fn close_later(self, cx: &mut Context<Item>) {
        cx.defer(move |cx| {
            let _ = self.host.update(cx, |_, window, cx| {
                window.close_dialog_by_id(self.id, cx);
            });
        });
    }
}

impl Item {
    pub(in crate::workbench::library_item) fn conflict_kind(&self) -> Option<ConflictKind> {
        let conflict = self.conflict.as_ref()?;
        (self.content.as_ref()?.origin == conflict.origin).then_some(conflict.kind)
    }

    pub(in crate::workbench::library_item) fn has_library_conflict(&self) -> bool {
        self.conflict_kind().is_some()
    }

    pub(in crate::workbench::library_item) fn note_library_conflict(
        &mut self,
        kind: ConflictKind,
        window: &mut Window,
        cx: &mut Context<Self>,
        visible: bool,
    ) {
        let Some(content) = &self.content else {
            return;
        };
        let origin = content.origin.clone();
        if !matches!(origin, Origin::User { .. }) {
            return;
        }
        self.retire_library_conflict(cx);
        self.conflict = Some(Conflict {
            kind,
            origin,
            prompt: None,
        });
        if visible {
            self.show_library_conflict(window, cx);
        }
        cx.notify();
    }

    pub(in crate::workbench::library_item) fn retire_library_conflict(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if let Some(Conflict {
            prompt: Some(prompt),
            ..
        }) = self.conflict.take()
        {
            prompt.close_later(cx);
        }
    }

    pub(in crate::workbench::library_item) fn show_library_conflict(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = window.window_handle();
        if !self.has_library_conflict()
            || self.busy
            || self
                .draft
                .as_ref()
                .is_none_or(|draft| draft.host != host || draft.composing(cx))
            || self
                .conflict
                .as_ref()
                .is_some_and(|conflict| conflict.prompt.is_some())
        {
            return;
        }

        let Some(submitted) = self.draft.as_ref().map(|draft| draft.submission(cx)) else {
            return;
        };
        let ticket = self.invalidate();
        self.sync_roll_ui(window, cx);
        self.sync_knobs(window, cx);
        let close = cx.weak_entity();
        let cancel = close.clone();
        let reload = close.clone();
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            let close = close.clone();
            let cancel = cancel.clone();
            let reload = reload.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(448.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .p(unit(16.).to_pixels(window.rem_size()))
                .rounded(unit(4.))
                .bg(rgb(palette::SIDEBAR))
                .border_color(rgb(palette::SURFACE_EDGE))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let close = close.clone();
                    cx.defer(move |cx| {
                        let _ = close.update(cx, |item, cx| {
                            item.clear_conflict_prompt(ticket, cx);
                        });
                    });
                })
                .child(
                    div()
                        .debug_selector(|| "library-item-conflict-dialog".into())
                        .flex()
                        .flex_col()
                        .gap(unit(12.))
                        .blue_text(TextRole::Body)
                        .child(
                            div()
                                .blue_text(TextRole::Title2)
                                .font_weight(FontWeight::BOLD)
                                .child("Library item changed"),
                        )
                        .child(
                            div()
                                .text_color(rgb(palette::MUTED))
                                .child(
                                    "The saved item changed elsewhere. Reload the latest item and discard this draft, or cancel and keep editing the draft.",
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(unit(8.))
                                .child(
                                    Button::new("library-item-conflict-cancel")
                                        .debug_selector(|| "library-item-conflict-cancel".into())
                                        .outline()
                                        .blue_label("Cancel")
                                        .on_click(move |_, window, cx| {
                                            let _ = cancel.update(cx, |item, cx| {
                                                item.respond_to_conflict(ticket, false, window, cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("library-item-conflict-reload")
                                        .debug_selector(|| "library-item-conflict-reload".into())
                                        .custom(
                                            ButtonCustomVariant::new(cx)
                                                .foreground(rgb(palette::BACKGROUND).into())
                                                .hover(rgb(palette::BRIGHT).into())
                                                .active(rgb(palette::FOCUS).into()),
                                        )
                                        .bg(rgb(palette::FOCUS))
                                        .text_color(rgb(palette::BACKGROUND))
                                        .blue_label("Reload latest")
                                        .on_click(move |_, window, cx| {
                                            let _ = reload.update(cx, |item, cx| {
                                                item.respond_to_conflict(ticket, true, window, cx);
                                            });
                                        }),
                                ),
                        ),
                )
        });
        if let Some(conflict) = &mut self.conflict {
            conflict.prompt = Some(Prompt {
                submitted,
                ticket,
                host,
                id,
            });
        }
    }

    fn clear_conflict_prompt(&mut self, ticket: u64, cx: &mut Context<Self>) {
        if let Some(conflict) = &mut self.conflict
            && conflict
                .prompt
                .as_ref()
                .is_some_and(|prompt| prompt.ticket == ticket)
        {
            conflict.prompt = None;
            cx.notify();
        }
    }

    pub(in crate::workbench::library_item) fn respond_to_conflict(
        &mut self,
        ticket: u64,
        reload: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = window.window_handle();
        let current = self.has_library_conflict()
            && self.request == ticket
            && !self.busy
            && self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.host == host && !draft.composing(cx));
        if let Some(conflict) = &mut self.conflict
            && conflict
                .prompt
                .as_ref()
                .is_some_and(|prompt| prompt.ticket == ticket && prompt.host == host)
            && let Some(prompt) = conflict.prompt.take()
        {
            let unchanged = self
                .draft
                .as_ref()
                .is_some_and(|draft| draft.submission(cx) == prompt.submitted);
            prompt.close_later(cx);
            if reload && current && unchanged {
                self.publish(true, window, cx);
            }
            cx.notify();
        }
    }
}
