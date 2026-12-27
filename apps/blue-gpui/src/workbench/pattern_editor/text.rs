//! The pattern's Kit buffers are local until Workbench publishes a patch.
//! Requests carry a snapshot so a delayed blur cannot commit a newer edit.
use super::*;
use crate::style::{BlueTypography, TextRole};
use dimensions::{Dimension, dimension_number};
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

enum TextAction {
    Apply { close_inline: bool },
    Select { row: usize, inline_name: bool },
    EditGrid(PatternGridEdit),
    FinishDimension(Dimension),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextField {
    Name,
    Score,
    Dimension(Dimension),
}

enum PreparedDraft {
    Unfinished,
    Canonical,
    Edit(PatternGridPatch),
}

struct FieldValue<'a> {
    value: &'a Rope,
    clean: &'a Rope,
    composing: bool,
}

impl FieldValue<'_> {
    fn pending(&self) -> bool {
        self.value != self.clean || self.composing
    }
}

pub(crate) struct PatternTextRequest {
    action: TextAction,
    binding: Rc<PatternBinding>,
    row: usize,
    version: u64,
    values: [Option<Rope>; 4],
}

impl EventEmitter<PatternTextRequest> for PatternEditor {}

impl PatternEditor {
    #[cfg(test)]
    pub(crate) fn row_name_focus(&self, cx: &App) -> FocusHandle {
        self.text.buffers.as_ref().unwrap().name.focus_handle(cx)
    }

    #[cfg(test)]
    pub(crate) fn row_score_buffer(&self) -> Entity<EditorState> {
        self.text.buffers.as_ref().unwrap().score.clone()
    }

    pub(super) fn invalidate_text_requests(&mut self) {
        self.text.version += 1;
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
        let name_event = crate::workbench::listeners::listen(
            cx,
            &name,
            window,
            |s, input, event, window, cx| {
                if s.text.buffers.as_ref().is_none_or(|b| &b.name != input) {
                    return;
                }
                match event {
                    InputEvent::Focus => s.reveal_input(input, window, cx),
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
            },
        );
        let score_event = crate::workbench::listeners::listen(
            cx,
            &score,
            window,
            |s, input, event, window, cx| {
                if s.text.buffers.as_ref().is_none_or(|b| &b.score != input) {
                    return;
                }
                match event {
                    InputEvent::Focus => s.reveal_input(input, window, cx),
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
            },
        );
        self.text.buffers = Some(Buffers {
            name,
            clean_name,
            score,
            clean_score,
            _events: [name_event, score_event],
        });
    }

    pub(super) fn text_changed(&mut self, name_changed: bool, cx: &mut Context<Self>) {
        // Kit can emit Change after PressEnter even when no text changed.
        // Requests compare buffer values and the interaction version.
        let pending = self.has_draft(cx);
        if name_changed || pending != self.text.announced_dirty {
            self.text.announced_dirty = pending;
            cx.notify();
        }
    }

    fn blur_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(buffers) = &self.text.buffers
            && (buffers.name.focus_handle(cx).is_focused(window)
                || buffers.score.focus_handle(cx).is_focused(window))
        {
            self.focus_grid(window, cx);
        }
    }

    pub(crate) fn set_inspector_pending(&mut self, pending: bool, cx: &mut Context<Self>) {
        if self.inspector_pending != pending {
            self.inspector_pending = pending;
            cx.notify();
        }
    }

    pub(super) fn text_readonly(&self, cx: &App) -> bool {
        !self.editable || (self.inspector_pending && !self.has_draft(cx))
    }

    fn fields<'a>(&'a self, cx: &'a App) -> [(TextField, Option<FieldValue<'a>>); 4] {
        let buffers = self.text.buffers.as_ref();
        let field = |dimension| {
            self.dimension_input(dimension).map(|field| {
                let state = field.state.read(cx);
                FieldValue {
                    value: state.text(),
                    clean: &field.clean,
                    composing: state.is_composing(),
                }
            })
        };
        [
            (
                TextField::Name,
                buffers.map(|buffers| {
                    let state = buffers.name.read(cx);
                    FieldValue {
                        value: state.text(),
                        clean: &buffers.clean_name,
                        composing: state.is_composing(),
                    }
                }),
            ),
            (
                TextField::Score,
                buffers.map(|buffers| {
                    let state = buffers.score.read(cx);
                    FieldValue {
                        value: state.text(),
                        clean: &buffers.clean_score,
                        composing: state.is_composing(),
                    }
                }),
            ),
            (
                TextField::Dimension(Dimension::Beats),
                field(Dimension::Beats),
            ),
            (
                TextField::Dimension(Dimension::Subdivisions),
                field(Dimension::Subdivisions),
            ),
        ]
    }

    pub(crate) fn has_draft(&self, cx: &App) -> bool {
        self.fields(cx)
            .into_iter()
            .any(|(_, value)| value.is_some_and(|v| v.pending()))
    }

    pub(super) fn has_other_draft(&self, dimension: Dimension, cx: &App) -> bool {
        self.fields(cx).into_iter().any(|(field, value)| {
            field != TextField::Dimension(dimension) && value.is_some_and(|v| v.pending())
        })
    }

    pub(crate) fn prepare_draft(&self, cx: &App) -> Result<Option<PatternGridPatch>, String> {
        Ok(match self.classify_draft(cx)? {
            PreparedDraft::Edit(patch) => Some(patch),
            PreparedDraft::Canonical | PreparedDraft::Unfinished => None,
        })
    }

    /// Unlike ordinary blur, an explicit trigger must not discard invalid input.
    pub(crate) fn trigger_will_edit(&self, cx: &App) -> Result<bool, String> {
        match self.classify_draft(cx)? {
            PreparedDraft::Edit(_) => Ok(true),
            PreparedDraft::Canonical => Ok(false),
            PreparedDraft::Unfinished => {
                Err("Finish or cancel the Pattern field before triggering.".into())
            }
        }
    }

    fn classify_draft(&self, cx: &App) -> Result<PreparedDraft, String> {
        let Some(binding) = self.binding.as_deref() else {
            return Ok(PreparedDraft::Unfinished);
        };
        let mut pending = self.fields(cx).into_iter().filter_map(|(field, value)| {
            value
                .filter(|value| value.pending())
                .map(|value| (field, value))
        });
        let Some((field, value)) = pending.next() else {
            return Ok(PreparedDraft::Unfinished);
        };
        if value.composing {
            return Err("Finish composing the pattern text before applying the edit.".into());
        }
        if pending.next().is_some() {
            return Err("Finish editing one pattern field at a time.".into());
        }
        if !self.valid_binding(binding, cx) {
            return Err("The pattern changed before the edit could be applied.".into());
        }
        let row = self.row;
        let op = match field {
            TextField::Name => PatternGridEdit::SetRowName {
                row,
                name: value.value.to_string(),
            },
            TextField::Score => PatternGridEdit::SetRowScore {
                row,
                score: value.value.to_string(),
            },
            TextField::Dimension(dimension) => {
                let Some(value) = dimension_number(value.value) else {
                    return Ok(PreparedDraft::Unfinished);
                };
                if self
                    .dimension_input(dimension)
                    .is_some_and(|input| input.canonical == value)
                {
                    return Ok(PreparedDraft::Canonical);
                }
                dimension.edit(value)
            }
        };
        Ok(PreparedDraft::Edit(binding.patch(op)))
    }

    pub(crate) fn finish_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_project(window, cx);
        if self.has_draft(cx) {
            // A numeric no-op or invalid edit settles to the canonical
            // display without a document revision.
            self.restore_dirty_dimensions(window, cx);
            self.text.version += 1;
            self.text_changed(false, cx);
        }
    }

    fn request_text(&self, action: TextAction, cx: &mut Context<Self>) {
        let Some(binding) = &self.binding else {
            return;
        };
        cx.emit(PatternTextRequest {
            action,
            binding: binding.clone(),
            row: self.row,
            version: self.text.version,
            values: self
                .fields(cx)
                .map(|(_, value)| value.map(|v| v.value.clone())),
        });
    }

    pub(super) fn request_grid_edit(
        &self,
        binding: &PatternBinding,
        op: PatternGridEdit,
        cx: &mut Context<Self>,
    ) {
        if !self.inspector_pending && self.valid_binding(binding, cx) {
            self.request_text(TextAction::EditGrid(op), cx);
        }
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
            && self
                .fields(cx)
                .into_iter()
                .zip(&request.values)
                .all(|((_, value), captured)| value.map(|v| v.value) == captured.as_ref())
    }

    // Workbench has checked this request and synchronously published any draft.
    // The revision may have advanced, but its placement and old row must match.
    pub(crate) fn accept_text_request(
        &mut self,
        request: &PatternTextRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PatternGridPatch> {
        let binding = self.binding.as_ref()?;
        if self.row != request.row || !same_target(binding, &request.binding) {
            return None;
        }
        match &request.action {
            TextAction::Apply { close_inline } => {
                if *close_inline && self.text.inline_name {
                    self.text.inline_name = false;
                    self.text.version += 1;
                    cx.notify();
                }
            }
            TextAction::FinishDimension(dimension) => {
                if self.focused_dimension(window, cx) == Some(*dimension) {
                    self.focus_grid(window, cx);
                }
            }
            TextAction::Select { row, inline_name } => {
                let row = *row;
                if row >= binding.grid.rows.len() {
                    return None;
                }
                let edit =
                    *inline_name && !self.inspector_pending && self.valid_binding(binding, cx);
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
            TextAction::EditGrid(op) => {
                return (!self.inspector_pending && self.valid_binding(binding, cx))
                    .then(|| binding.patch(op.clone()));
            }
        }
        None
    }

    pub(super) fn watch_text_keys(cx: &mut Context<Self>) -> Subscription {
        let view = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            if !view
                .upgrade()
                .is_some_and(|view| view.read(cx).host == window.window_handle())
            {
                return;
            }
            match event.keystroke.key.as_str() {
                "escape" if !event.keystroke.modifiers.shift => {
                    let _ = view.update(cx, |s, cx| s.cancel_focused_text(window, cx));
                }
                "enter" if event.keystroke.modifiers == Modifiers::default() => {
                    let _ = view.update(cx, |s, cx| {
                        if s.accepts_single_line_enter(window, cx) {
                            if let Some(dimension) = s.focused_dimension(window, cx) {
                                // Workbench releases focus only after it has
                                // settled this exact field and revision.
                                s.request_text(TextAction::FinishDimension(dimension), cx);
                            } else if s.editable && s.has_draft(cx) {
                                s.request_text_commit(cx);
                            }
                            // Avoid the fallback text input replacing the
                            // selection with a subsequently stripped LF.
                            cx.stop_propagation();
                        }
                    });
                }
                key @ ("up" | "down") if event.keystroke.modifiers == Modifiers::default() => {
                    let _ = view.update(cx, |s, cx| {
                        if let Some(dimension) = s.focused_dimension(window, cx)
                            && let Some(field) = s.dimension_input(dimension)
                            && !field.state.read(cx).is_composing()
                            && let Some(binding) = s.binding.clone()
                        {
                            s.step_dimension(
                                &binding,
                                dimension,
                                if key == "up" { 1 } else { -1 },
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }
                    });
                }
                _ => {}
            }
        })
    }

    fn accepts_single_line_enter(&self, window: &Window, cx: &App) -> bool {
        if let Some(dimension) = self.focused_dimension(window, cx) {
            return self
                .dimension_input(dimension)
                .is_some_and(|field| !field.state.read(cx).is_composing());
        }
        self.text.buffers.as_ref().is_some_and(|buffers| {
            buffers.name.focus_handle(cx).is_focused(window)
                && !buffers.name.read(cx).is_composing()
        })
    }

    fn cancel_focused_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cancel_focused_dimension(window, cx) {
            self.text.version += 1;
            self.text_changed(false, cx);
            cx.notify();
            cx.stop_propagation();
            return;
        }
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
                self.focus_grid(window, cx);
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
                    .blue_text(TextRole::Body)
                    .aria_label("Pattern row name")
                    .readonly(self.text_readonly(cx)),
            )
    }

    pub(super) fn score_fields(&self, window: &Window, cx: &Context<Self>) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .min_h_0()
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
                    .blue_text(TextRole::Body)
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
                            .blue_text(TextRole::Body)
                            .aria_label("Pattern score")
                            .readonly(self.text_readonly(cx)),
                    ),
            )
    }
}
