//! A confirmation belongs to one draft dialog, including a nested code editor.
use crate::style::{BlueButton, palette, unit};
use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
    },
    *,
};
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(in crate::workbench) struct DiscardPrompt(Rc<Cell<Option<DialogId>>>);

impl DiscardPrompt {
    pub(in crate::workbench) fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(id) = self.0.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(in crate::workbench) fn ask<T: 'static>(
        &self,
        parent: DialogId,
        message: &'static str,
        window: &mut Window,
        cx: &mut Context<T>,
        discard: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) {
        if window.active_dialog(cx) != Some(parent) {
            return;
        }
        let owner = cx.weak_entity();
        let keep_focus = cx.focus_handle();
        let focus = keep_focus.clone();
        let pending = self.0.clone();
        let discard = Rc::new(discard);
        // Capture this question's identity separately from the mutable slot.
        let question = Rc::new(Cell::new(None));
        let prompt = question.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let owner = owner.clone();
            let discard = discard.clone();
            let pending = pending.clone();
            let prompt = prompt.clone();
            let answer = move |confirmed: bool, window: &mut Window, cx: &mut App| {
                let Some(id) = prompt.get() else { return };
                if pending.get() != Some(id) || window.active_dialog(cx) != Some(id) {
                    return;
                }
                pending.set(None);
                window.close_dialog_by_id(id, cx);
                if confirmed && window.active_dialog(cx) == Some(parent) {
                    _ = owner.update(cx, |draft, cx| discard(draft, window, cx));
                }
            };
            let cancel = answer.clone();
            let keep = answer.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(420.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.90))
                .bg(rgb(palette::POPOVER))
                .title("Discard Unsaved Changes?")
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    cancel(false, window, cx);
                    false
                })
                .child(crate::style::measured(message))
                .footer(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(unit(8.))
                        .child(
                            Button::new("draft-keep-editing")
                                .debug_selector(|| "draft-keep-editing".into())
                                .track_focus(&focus)
                                .blue_label("Keep Editing")
                                .on_click(move |_, window, cx| keep(false, window, cx)),
                        )
                        .child(
                            Button::new("draft-discard")
                                .debug_selector(|| "draft-discard".into())
                                .danger()
                                .blue_label("Discard Changes")
                                .on_click(move |_, window, cx| answer(true, window, cx)),
                        ),
                )
        });
        self.0.set(Some(id));
        question.set(Some(id));
        keep_focus.focus(window, cx);
    }
}
