//! The selected row's Kit buffers are local until Workbench publishes a patch.
//! Requests carry a snapshot so a delayed blur cannot commit a newer edit.
use super::*;
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState, Rope};
use gpui_kit::component::{Sizable, Size as InputSize};

#[derive(Default)]
pub(super) struct TextFields {
    buffers: Option<Buffers>,
    inline_name: bool,
    version: u64,
    announced_dirty: bool,
}

struct Buffers {
    name: Entity<InputState>,
    clean_name: Rope,
    score: Entity<EditorState>,
    clean_score: Rope,
    _events: [Subscription; 2],
}

#[derive(Clone, Copy)]
enum TextAction {
    Apply { close_inline: bool },
    Select { row: usize, inline_name: bool },
}

pub(crate) struct PatternTextRequest {
    action: TextAction,
    binding: Rc<PatternBinding>,
    row: usize,
    version: u64,
    name: Rope,
    score: Rope,
}

impl EventEmitter<PatternTextRequest> for PatternEditor {}

impl PatternEditor {
    #[cfg(test)]
    pub(crate) fn row_score_buffer(&self) -> Entity<EditorState> {
        self.text.buffers.as_ref().unwrap().score.clone()
    }

    pub(super) fn sync_text(&mut self, retain: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.text.version += 1;
        self.text.announced_dirty = false;
        if !retain {
            self.blur_text(window, cx);
            self.text.buffers = None;
            self.text.inline_name = false;
        }
        let Some(row) = self
            .binding
            .as_ref()
            .and_then(|b| b.grid.rows.get(self.row))
        else {
            self.blur_text(window, cx);
            self.text.buffers = None;
            return;
        };
        // Kit removes line breaks and tabs from single-line input. Use that
        // presentation as the clean baseline while preserving the XML value.
        let display_name = row.name.replace(['\n', '\r', '\t'], "");
        let clean_name = Rope::from(display_name.as_str());
        let clean_score = Rope::from(row.score.as_str());
        if let Some(buffers) = &mut self.text.buffers {
            let score = row.score.clone();
            buffers.name.update(cx, |input, cx| {
                if input.text() != &clean_name
                    || buffers.clean_name != clean_name
                    || input.is_composing()
                {
                    let selection = input.selections();
                    let offset = input.scroll_offset();
                    input.set_value(display_name.clone(), window, cx);
                    input.set_selections(selection, cx);
                    input.set_scroll_offset(offset, cx);
                }
            });
            buffers.score.update(cx, |editor, cx| {
                if editor.text() != &clean_score
                    || buffers.clean_score != clean_score
                    || editor.is_composing()
                {
                    let selection = editor.selections();
                    let offset = editor.scroll_offset();
                    editor.set_value(score, window, cx);
                    editor.set_selections(selection, cx);
                    editor.set_scroll_offset(offset, cx);
                }
            });
            buffers.clean_name = clean_name;
            buffers.clean_score = clean_score;
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx).default_value(display_name.clone()));
        let score = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .folding(false)
                .indent_guides(false)
                .soft_wrap(true)
                .placeholder("i1 <START> <DUR> ...")
                .default_value(row.score.clone())
        });
        let name_event = cx.subscribe_in(&name, window, |s, input, event, window, cx| {
            if s.text.buffers.as_ref().is_none_or(|b| &b.name != input) {
                return;
            }
            match event {
                InputEvent::Change => s.text_changed(true, cx),
                InputEvent::Blur | InputEvent::PressEnter { .. }
                    if !input.read(cx).is_composing() =>
                {
                    let blur = matches!(event, InputEvent::Blur);
                    if blur && input.focus_handle(cx).is_focused(window) {
                        return;
                    }
                    let close_inline = s.text.inline_name && blur;
                    if s.has_draft(cx) || close_inline {
                        s.request_text(TextAction::Apply { close_inline }, cx);
                    }
                }
                _ => {}
            }
        });
        let score_event = cx.subscribe_in(&score, window, |s, input, event, window, cx| {
            if s.text.buffers.as_ref().is_none_or(|b| &b.score != input) {
                return;
            }
            match event {
                InputEvent::Change => s.text_changed(false, cx),
                InputEvent::Blur
                    if !input.read(cx).is_composing()
                        && !input.focus_handle(cx).is_focused(window)
                        && s.has_draft(cx) =>
                {
                    s.request_text_commit(cx);
                }
                _ => {}
            }
        });
        self.text.buffers = Some(Buffers {
            name,
            clean_name,
            score,
            clean_score,
            _events: [name_event, score_event],
        });
    }

    fn text_changed(&mut self, name_changed: bool, cx: &mut Context<Self>) {
        // Kit can emit Change after PressEnter even when no text changed.
        // Requests compare the two ropes and the row interaction version.
        let pending = self.has_draft(cx);
        if name_changed || pending != self.text.announced_dirty {
            self.text.announced_dirty = pending;
            cx.notify();
        }
    }

    fn blur_text(&self, window: &mut Window, cx: &mut App) {
        if let Some(buffers) = &self.text.buffers
            && (buffers.name.focus_handle(cx).is_focused(window)
                || buffers.score.focus_handle(cx).is_focused(window))
        {
            window.focus(&self.focus, cx);
        }
    }

    pub(crate) fn set_inspector_pending(&mut self, pending: bool, cx: &mut Context<Self>) {
        if self.inspector_pending != pending {
            self.inspector_pending = pending;
            cx.notify();
        }
    }

    fn text_readonly(&self, cx: &App) -> bool {
        !self.editable || (self.inspector_pending && !self.has_draft(cx))
    }

    pub(crate) fn has_draft(&self, cx: &App) -> bool {
        self.text.buffers.as_ref().is_some_and(|buffers| {
            let name = buffers.name.read(cx);
            let score = buffers.score.read(cx);
            name.text() != &buffers.clean_name
                || score.text() != &buffers.clean_score
                || name.is_composing()
                || score.is_composing()
        })
    }

    pub(crate) fn prepare_draft(&self, cx: &App) -> Result<Option<PatternGridPatch>, String> {
        let (Some(binding), Some(buffers)) = (self.binding.as_deref(), &self.text.buffers) else {
            return Ok(None);
        };
        let name = buffers.name.read(cx);
        let score = buffers.score.read(cx);
        if name.is_composing() || score.is_composing() {
            return Err("Finish composing the pattern text before applying the edit.".into());
        }
        let row = self.row;
        let op = match (
            name.text() != &buffers.clean_name,
            score.text() != &buffers.clean_score,
        ) {
            (true, false) => PatternGridEdit::SetRowName {
                row,
                name: name.text().to_string(),
            },
            (false, true) => PatternGridEdit::SetRowScore {
                row,
                score: score.text().to_string(),
            },
            (false, false) => return Ok(None),
            (true, true) => {
                return Err("Finish editing one pattern field at a time.".into());
            }
        };
        if !self.valid_binding(binding, cx) {
            return Err("The pattern changed before the text edit could be applied.".into());
        }
        Ok(Some(binding.patch(op)))
    }

    pub(crate) fn finish_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_project(window, cx);
    }

    fn request_text(&self, action: TextAction, cx: &mut Context<Self>) {
        let (Some(binding), Some(buffers)) = (&self.binding, &self.text.buffers) else {
            return;
        };
        cx.emit(PatternTextRequest {
            action,
            binding: binding.clone(),
            row: self.row,
            version: self.text.version,
            name: buffers.name.read(cx).text().clone(),
            score: buffers.score.read(cx).text().clone(),
        });
    }

    pub(super) fn request_text_commit(&self, cx: &mut Context<Self>) {
        self.request_text(
            TextAction::Apply {
                close_inline: false,
            },
            cx,
        );
    }

    pub(super) fn request_row(
        &self,
        binding: &PatternBinding,
        row: usize,
        inline_name: bool,
        cx: &mut Context<Self>,
    ) {
        if self
            .binding
            .as_ref()
            .is_some_and(|b| same_binding(binding, b))
            && (row != self.row || (inline_name && !self.text.inline_name))
        {
            self.request_text(TextAction::Select { row, inline_name }, cx);
        }
    }

    pub(crate) fn request_is_current(&self, request: &PatternTextRequest, cx: &App) -> bool {
        self.row == request.row
            && self.text.version == request.version
            && self
                .binding
                .as_ref()
                .is_some_and(|b| same_binding(b, &request.binding))
            && self
                .project
                .read(cx)
                .inspected_pattern()
                .is_some_and(|b| same_binding(&b, &request.binding))
            && self.text.buffers.as_ref().is_some_and(|b| {
                b.name.read(cx).text() == &request.name && b.score.read(cx).text() == &request.score
            })
    }

    // Workbench has checked this request and synchronously published any draft.
    // The revision may have advanced, but its placement and old row must match.
    pub(crate) fn accept_text_request(
        &mut self,
        request: &PatternTextRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.row != request.row
            || self
                .binding
                .as_ref()
                .is_none_or(|b| !same_target(b, &request.binding))
        {
            return;
        }
        match request.action {
            TextAction::Apply { close_inline } => {
                if close_inline && self.text.inline_name {
                    self.text.inline_name = false;
                    self.text.version += 1;
                    cx.notify();
                }
            }
            TextAction::Select { row, inline_name } => {
                let Some(binding) = &self.binding else { return };
                if row >= binding.grid.rows.len() {
                    return;
                }
                let edit =
                    inline_name && !self.inspector_pending && self.valid_binding(binding, cx);
                if self.row != row {
                    self.row = row;
                    self.sync_text(false, window, cx);
                }
                self.text.inline_name = edit;
                self.text.version += 1;
                if edit && let Some(buffers) = &self.text.buffers {
                    buffers.name.update(cx, |input, cx| {
                        input.focus(window, cx);
                        input.set_selected_range(0..input.text().len(), cx);
                    });
                }
                cx.notify();
            }
        }
    }

    pub(super) fn watch_text_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let view = cx.weak_entity();
        let own_window = window.window_handle();
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != own_window {
                return;
            }
            match event.keystroke.key.as_str() {
                "escape" => {
                    let _ = view.update(cx, |s, cx| s.cancel_focused_text(window, cx));
                }
                "enter" if event.keystroke.modifiers == Modifiers::default() => {
                    let _ = view.update(cx, |s, cx| {
                        if s.text.buffers.as_ref().is_some_and(|buffers| {
                            buffers.name.focus_handle(cx).is_focused(window)
                                && !buffers.name.read(cx).is_composing()
                        }) {
                            if s.editable && s.has_draft(cx) {
                                s.request_text_commit(cx);
                            }
                            // Kit propagates single-line Enter. The fallback
                            // text input can replace a selection with an LF
                            // that the single-line control then strips.
                            cx.stop_propagation();
                        }
                    });
                }
                _ => {}
            }
        })
    }

    fn cancel_focused_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(buffers) = &self.text.buffers else {
            return;
        };
        let name_focused = buffers.name.focus_handle(cx).is_focused(window);
        let score_focused = buffers.score.focus_handle(cx).is_focused(window);
        let name = buffers.name.read(cx);
        let score = buffers.score.read(cx);
        if name_focused
            && !name.is_composing()
            && (self.text.inline_name || name.text() != &buffers.clean_name)
        {
            let canonical = buffers.clean_name.to_string();
            buffers
                .name
                .update(cx, |input, cx| input.set_value(canonical, window, cx));
            if self.text.inline_name {
                self.text.inline_name = false;
                window.focus(&self.focus, cx);
            }
        } else if score_focused && !score.is_composing() && score.text() != &buffers.clean_score {
            let canonical = buffers.clean_score.to_string();
            buffers
                .score
                .update(cx, |input, cx| input.set_value(canonical, window, cx));
        } else {
            return;
        }
        self.text.version += 1;
        self.text_changed(true, cx);
        cx.stop_propagation();
    }

    pub(super) fn row_name(&self, row: usize, canonical: &str, cx: &App) -> String {
        if row == self.row
            && let Some(buffers) = &self.text.buffers
        {
            return buffers.name.read(cx).value().to_string();
        }
        canonical.to_owned()
    }

    pub(super) fn inline_name(&self, row: usize) -> Option<&Entity<InputState>> {
        self.text
            .buffers
            .as_ref()
            .filter(|_| row == self.row && self.text.inline_name)
            .map(|b| &b.name)
    }

    pub(super) fn inline_name_input(&self, input: &Entity<InputState>, cx: &App) -> Div {
        div()
            .debug_selector(|| "pattern-row-inline-name".into())
            .h_full()
            .child(
                Input::new(input)
                    .with_size(InputSize::XSmall)
                    .h_full()
                    .appearance(false)
                    .px(unit(4.))
                    .py_0()
                    .text_size(unit(13.))
                    .line_height(unit(16.))
                    .aria_label("Pattern row name")
                    .readonly(self.text_readonly(cx)),
            )
    }

    pub(super) fn score_fields(&self, window: &Window, cx: &Context<Self>) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .flex_none()
            .h(relative(0.34))
            .min_h(unit(42.))
            .max_h(unit(130.))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE));
        let Some(buffers) = &self.text.buffers else {
            return panel
                .items_center()
                .justify_center()
                .child("No pattern rows.");
        };
        let focused = !self.text.inline_name && buffers.name.focus_handle(cx).is_focused(window);
        let name = div()
            .debug_selector(|| "pattern-row-name".into())
            .min_w_0()
            .w(unit(112.))
            .h(unit(22.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(if focused {
                palette::FOCUS
            } else {
                palette::SURFACE_EDGE
            }))
            .overflow_hidden();
        let name = if self.text.inline_name {
            name.px(unit(6.))
                .truncate()
                .child(buffers.name.read(cx).value())
        } else {
            name.child(
                Input::new(&buffers.name)
                    .with_size(InputSize::XSmall)
                    .h_full()
                    .appearance(false)
                    .px(unit(6.))
                    .py_0()
                    .text_size(unit(13.))
                    .line_height(unit(16.))
                    .aria_label("Pattern score name")
                    .readonly(self.text_readonly(cx)),
            )
        };
        panel
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .h(unit(28.))
                    .flex_none()
                    .px(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::MUTED))
                            .child("Pattern Score"),
                    )
                    .child(name),
            )
            .child(
                div()
                    .debug_selector(|| "pattern-row-score".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(rgb(palette::BACKGROUND))
                    .child(
                        Editor::new(&buffers.score)
                            .with_size(InputSize::XSmall)
                            .h(relative(1.))
                            .appearance(false)
                            .px(unit(2.))
                            .py(unit(6.))
                            .text_size(unit(13.))
                            .line_height(unit(16.))
                            .aria_label("Pattern score")
                            .readonly(self.text_readonly(cx)),
                    ),
            )
    }
}
