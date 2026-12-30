use super::*;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::{
    highlighter::LanguageRegistry,
    input::{Editor, EditorState},
};

pub(super) struct CodeDialog {
    pub(super) dialog: DialogId,
    row: usize,
    input: Entity<EditorState>,
    initial: String,
}

impl Draft {
    pub(super) fn open_code(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.busy(cx) || self.inline_pending() {
            return;
        }
        let Some(fields::Row {
            original: NoteProcessor::Python { code },
            ..
        }) = self.selected_row_mut(row)
        else {
            return;
        };
        let input = cx.new(|cx| {
            let editor = EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(code.clone());
            if LanguageRegistry::singleton().language("python").is_some() {
                editor.language("python")
            } else {
                editor
            }
        });
        let initial = input.read(cx).text().to_string();
        let child = input.clone();
        let owner = cx.weak_entity();
        let id = input.entity_id();
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let cancel = owner.clone();
            let closed = owner.clone();
            let rem = window.rem_size();
            let viewport = window.viewport_size();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(760.).to_pixels(rem).min(viewport.width * 0.94))
                .h(crate::window_frame::dialog_height(
                    (viewport.height * 0.75)
                        .max(unit(420.).to_pixels(rem))
                        .min(viewport.height * 0.85),
                    px(0.),
                    window,
                ))
                .p_0()
                .rounded(unit(8.))
                .bg(rgb(palette::BACKGROUND))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    _ = cancel.update(cx, |draft, cx| draft.finish_code(id, false, window, cx));
                    false
                })
                .on_close(move |_, _, cx| {
                    _ = closed.update(cx, |draft, cx| draft.forget_code(id, cx));
                })
                .child(code_view(child.clone(), owner.clone()))
        });
        self.code_dialog = Some(CodeDialog {
            dialog,
            row,
            input: input.clone(),
            initial,
        });
        input.focus_handle(cx).focus(window, cx);
        self.pending(true);
        self.error = None;
        cx.notify();
    }

    fn forget_code(&mut self, id: EntityId, cx: &mut Context<Self>) {
        if self
            .code_dialog
            .as_ref()
            .is_some_and(|state| state.input.entity_id() == id)
        {
            self.code_dialog = None;
            self.pending(false);
            cx.notify();
        }
    }

    fn finish_code(
        &mut self,
        id: EntityId,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(window, cx) {
            self.close(window, cx);
            return;
        }
        let Some(state) = self
            .code_dialog
            .as_ref()
            .filter(|state| state.input.entity_id() == id)
        else {
            return;
        };
        if state.input.read(cx).is_composing() || window.active_dialog(cx) != Some(state.dialog) {
            return;
        }
        let dialog = state.dialog;
        if !accept && state.input.read(cx).text() != state.initial.as_str() {
            let text = state.input.read(cx).value();
            self.discard.ask(
                dialog,
                "Discard changes to this processor’s code?",
                window,
                cx,
                move |draft, window, cx| {
                    if draft.code_dialog.as_ref().is_some_and(|state| {
                        state.dialog == dialog
                            && state.input.entity_id() == id
                            && !state.input.read(cx).is_composing()
                            && state.input.read(cx).value() == text
                    }) {
                        draft.forget_code(id, cx);
                        window.close_dialog_by_id(dialog, cx);
                    }
                },
            );
            return;
        }
        let row = state.row;
        if accept {
            let text = state.input.read(cx).text().to_string();
            if text != state.initial && self.inline.is_some() {
                let Some(index) = self.selected.filter(|i| self.rows[*i].id == row) else {
                    return;
                };
                let mut processors: Vec<_> = self.rows.iter().map(|r| r.original.clone()).collect();
                processors[index] = NoteProcessor::Python { code: text };
                if !self.replace_inline(processors, Some(index), window, cx) {
                    return;
                }
            } else if text != state.initial
                && let Some(fields::Row {
                    original: NoteProcessor::Python { code },
                    ..
                }) = self.selected_row_mut(row)
            {
                *code = text;
            }
        }
        self.forget_code(id, cx);
        window.close_dialog_by_id(dialog, cx);
    }
}

fn code_view(input: Entity<EditorState>, owner: WeakEntity<Draft>) -> Div {
    let id = input.entity_id();
    let actions = owner.clone();
    let action = move |element: &'static str, label: &'static str, accept| {
        let owner = actions.clone();
        let button = if element == "processor-code-close" {
            view::button(element, label)
        } else {
            view::dialog_button(element, label)
        };
        button
            .debug_selector(move || element.into())
            .when(accept, |button| button.primary())
            .on_click(move |_, window, cx| {
                _ = owner.update(cx, |draft, cx| draft.finish_code(id, accept, window, cx));
            })
    };
    div()
        .debug_selector(|| "processor-code-dialog".into())
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .text_color(rgb(palette::FOREGROUND))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let stroke = &event.keystroke;
            if stroke.key == "enter"
                && (stroke.modifiers.platform || stroke.modifiers.control)
                && !stroke.modifiers.shift
                && !stroke.modifiers.alt
            {
                _ = owner.update(cx, |draft, cx| draft.finish_code(id, true, window, cx));
                cx.stop_propagation();
                window.prevent_default();
            }
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .px(unit(16.))
                .py(unit(12.))
                .border_b_1()
                .border_color(rgb(palette::BORDER))
                .child(crate::style::dialog_heading("PythonProcessor - Edit Code"))
                .child(
                    action("processor-code-close", "×", false)
                        .ghost()
                        .accessibility_label("Close"),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .p(unit(12.))
                .debug_selector(|| "processor-code-editor".into())
                .child(
                    Editor::new(&input)
                        .size_full()
                        .blue_text(TextRole::Body)
                        .bg(rgb(palette::CODE_BACKGROUND))
                        .aria_label("Python code editor"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .gap(unit(8.))
                .px(unit(16.))
                .py(unit(12.))
                .border_t_1()
                .border_color(rgb(palette::BORDER))
                .child(action("processor-code-cancel", "Cancel", false))
                .child(action("processor-code-save", "Save", true)),
        )
}
