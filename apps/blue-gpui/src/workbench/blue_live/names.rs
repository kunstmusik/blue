use super::{BlueLive, BlueLiveEdit, Scope, palette, unit};
use crate::style::{BlueButton, BlueTypography, TextRole};
use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        input::{Textarea, TextareaState},
    },
    prelude::*,
    *,
};

impl BlueLive {
    pub(super) fn rename_object(
        &mut self,
        scope: &Scope,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_draft(cx) {
            self.report("Apply or revert the pending Blue Live edit first.", cx);
            return;
        }
        let Some(name) = self
            .projection
            .as_ref()
            .and_then(|view| view.by_id(&id))
            .map(|cell| cell.name.clone())
        else {
            return;
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(name)
        });
        let owner = cx.weak_entity();
        let scope = scope.clone();
        let form = cx.new(|_| Rename {
            owner,
            scope,
            id,
            input: input.clone(),
            dialog: None,
            error: None,
        });
        let content = form.clone();
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let confirm = content.downgrade();
            let cancel = content.downgrade();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(390.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .title("Rename Live SoundObject")
                .close_button(false)
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    let _ = confirm.update(cx, |form, cx| form.confirm(window, cx));
                    false
                })
                .on_cancel(move |_, window, cx| {
                    let _ = cancel.update(cx, |form, cx| form.dismiss(window, cx));
                    false
                })
                .child(content.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(dialog));
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

struct Rename {
    owner: WeakEntity<BlueLive>,
    scope: Scope,
    id: String,
    input: Entity<TextareaState>,
    dialog: Option<DialogId>,
    error: Option<&'static str>,
}

impl Rename {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).is_composing() {
            self.close(window, cx);
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        if input.is_composing() {
            return;
        }
        let name = input.value().to_string();
        if name.trim().is_empty() {
            self.error = Some("Enter a SoundObject name.");
            cx.notify();
            return;
        }
        let id = self.id.clone();
        let scope = &self.scope;
        let committed = self
            .owner
            .update(cx, |panel, cx| {
                if !panel.current(scope, window, cx)
                    || panel.selected_id().as_deref() != Some(id.as_str())
                {
                    return false;
                }
                if panel
                    .projection
                    .as_ref()
                    .and_then(|view| view.by_id(&id))
                    .is_some_and(|cell| cell.name == name)
                {
                    return true;
                }
                panel.apply(scope, BlueLiveEdit::Rename { id, name }, window, cx)
            })
            .unwrap_or(false);
        if committed {
            self.close(window, cx);
        } else {
            self.error = Some(
                "The Live cell changed or another edit is pending. Cancel and open the cell menu again.",
            );
            cx.notify();
        }
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .child(
                Textarea::new(&self.input)
                    .aria_label("SoundObject name")
                    .w_full()
                    .blue_text(TextRole::Body),
            )
            .when_some(self.error, |view, error| {
                view.child(div().text_color(rgb(palette::WARNING)).child(error))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        Button::new("blue-live-rename-cancel")
                            .outline()
                            .blue_label("Cancel")
                            .on_click(cx.listener(|form, _, window, cx| form.dismiss(window, cx))),
                    )
                    .child(
                        Button::new("blue-live-rename-confirm")
                            .debug_selector(|| "blue-live-rename-confirm".into())
                            .primary()
                            .blue_label("Rename")
                            .on_click(cx.listener(|form, _, window, cx| form.confirm(window, cx))),
                    ),
            )
    }
}
