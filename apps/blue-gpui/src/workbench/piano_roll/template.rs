//! One text buffer, owned by the selected note. A blur may arrive after the
//! next pointer press. Never obtain the edit target from the new selection.
use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::PianoRollPatch;
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size as InputSize,
        checkbox::Checkbox,
        input::{InputEvent, Rope, Textarea, TextareaState},
    },
    prelude::FluentBuilder,
};

pub(super) struct TemplateDraft {
    binding: Rc<PianoRollBinding>,
    index: usize,
    input: Entity<TextareaState>,
    initial: Rope,
    checked: bool,
    error: Option<String>,
    _events: Subscription,
}

pub(crate) struct TemplateRequest {
    generation: u64,
    input: Entity<TextareaState>,
    text: Rope,
    checked: bool,
    pub(crate) properties: bool,
}

impl EventEmitter<TemplateRequest> for PianoRollEditor {}

impl TemplateDraft {
    fn original(&self) -> Option<&str> {
        self.binding.roll.note_details[self.index]
            .note_template
            .as_deref()
    }

    fn pending(&self, cx: &App) -> bool {
        if !self.checked {
            return self.original().is_some();
        }
        let state = self.input.read(cx);
        state.text() != &self.initial || state.is_composing()
    }
}

impl PianoRollEditor {
    // Save can publish a new projection while the composer is typing. Keep
    // this input (including caret and selection) only for the very same note.
    pub(super) fn finish_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut draft) = self.template.take() else {
            return;
        };
        if draft.checked
            && let Some(binding) = &self.binding
            && same_target(&draft.binding, binding)
            && self.selected.order.as_slice() == [draft.index]
            && binding.keys.get(draft.index) == draft.binding.keys.get(draft.index)
            && binding.roll.note_details[draft.index]
                .note_template
                .is_some()
        {
            draft.initial = draft.input.read(cx).text().clone();
            draft.error = None;
            draft.binding = binding.clone();
            self.template = Some(draft);
        } else if draft.input.focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn template_input(&self) -> Entity<TextareaState> {
        self.template.as_ref().unwrap().input.clone()
    }

    pub(super) fn sync_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.template_pending(cx) {
            return;
        }
        let (Some(binding), &[index], RollTab::Notes) =
            (&self.binding, self.selected.order.as_slice(), self.tab)
        else {
            self.template = None;
            return;
        };
        if self
            .template
            .as_ref()
            .is_some_and(|d| d.index == index && Rc::ptr_eq(binding, &d.binding))
        {
            return;
        }
        let Some(detail) = binding.roll.note_details.get(index) else {
            self.template = None;
            return;
        };
        let text = detail
            .note_template
            .as_ref()
            .unwrap_or(&binding.roll.template);
        let input = settings::text_buffer(text.clone(), window, cx);
        let initial = input.read(cx).text().clone();
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            |editor, input, event, window, cx| {
                let Some(draft) = editor.template.as_mut().filter(|d| d.input == *input) else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        draft.error = None;
                        cx.notify();
                    }
                    InputEvent::Blur
                        if !input.focus_handle(cx).is_focused(window)
                            && !input.read(cx).is_composing()
                            && draft.pending(cx) =>
                    {
                        editor.request_template(false, cx);
                    }
                    _ => {}
                }
            },
        );
        self.template = Some(TemplateDraft {
            binding: binding.clone(),
            index,
            input,
            initial,
            checked: detail.note_template.is_some(),
            error: None,
            _events: events,
        });
    }

    pub(super) fn template_pending(&self, cx: &App) -> bool {
        self.template.as_ref().is_some_and(|d| d.pending(cx))
    }

    pub(super) fn template_error(&self) -> bool {
        self.template.as_ref().is_some_and(|d| d.error.is_some())
    }

    pub(super) fn request_template(&self, properties: bool, cx: &mut Context<Self>) {
        if let Some(draft) = &self.template {
            cx.emit(TemplateRequest {
                generation: self.property_generation,
                input: draft.input.clone(),
                text: draft.input.read(cx).text().clone(),
                checked: draft.checked,
                properties,
            });
        }
    }

    pub(crate) fn template_request_is_current(&self, request: &TemplateRequest, cx: &App) -> bool {
        request.generation == self.property_generation
            && self.tab == RollTab::Notes
            && self.template.as_ref().is_some_and(|draft| {
                request.input == draft.input
                    && request.checked == draft.checked
                    && request.text == *draft.input.read(cx).text()
                    && self.properties_editable(&draft.binding, cx)
            })
    }

    pub(super) fn prepare_template(&self, cx: &App) -> Result<Option<PianoRollPatch>, String> {
        let Some(draft) = self.template.as_ref().filter(|d| d.pending(cx)) else {
            return Ok(None);
        };
        if !self.properties_editable(&draft.binding, cx) || self.tab != RollTab::Notes {
            return Err("The selected note changed. Cancel this draft and select it again.".into());
        }
        if draft.input.read(cx).is_composing() {
            return Err("Finish composing the note template before applying the edit.".into());
        }
        let template = if draft.checked {
            draft.input.read(cx).text().to_string()
        } else {
            String::new()
        };
        Ok(Some(draft.binding.patch(PianoRollEdit::SetNoteTemplate {
            index: draft.index,
            template,
        })))
    }

    pub(super) fn focused_template(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<&Entity<TextareaState>> {
        let input = &self.template.as_ref()?.input;
        input.focus_handle(cx).is_focused(window).then_some(input)
    }

    pub(super) fn template_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .focused_template(window, cx)
            .is_none_or(|input| input.read(cx).is_composing())
        {
            return false;
        }
        if key == "enter" && self.template_pending(cx) {
            self.request_template(false, cx);
        } else {
            self.template = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
        true
    }

    pub(super) fn show_template_error(
        &mut self,
        error: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        if let Some(draft) = self.template.as_mut() {
            if let (Some(binding), Some(domain)) = (&self.binding, self.domain)
                && Rc::ptr_eq(binding, &draft.binding)
            {
                self.selected = NoteSelection::new(vec![draft.index], binding, domain);
            }
            draft.error = Some(error);
            if window.is_window_active() {
                window.focus(&draft.input.focus_handle(cx), cx);
            }
            cx.notify();
        }
    }

    fn toggle_override(
        &mut self,
        input: &Entity<TextareaState>,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.template.as_ref() else {
            return;
        };
        if !window.is_window_active()
            || self.dock.geometry(cx).is_none()
            || self.tab != RollTab::Notes
            || draft.input != *input
            || self.selected.order.as_slice() != [draft.index]
            || !self.properties_editable(&draft.binding, cx)
        {
            return;
        }
        self.cancel(cx);
        let Some(draft) = self.template.as_mut() else {
            return;
        };
        draft.checked = checked;
        draft.error = None;
        if checked {
            window.focus(&input.focus_handle(cx), cx);
        } else if draft.original().is_some() {
            self.request_template(false, cx);
        } else {
            self.template = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    pub(super) fn template_controls(&self, roll: &PianoRollProjection, cx: &Context<Self>) -> Div {
        let draft = self.template.as_ref();
        let enabled = draft.is_some_and(|draft| {
            self.properties_editable(&draft.binding, cx)
                && self.selected.order.as_slice() == [draft.index]
        });
        let checked = draft.is_some_and(|d| d.checked);
        let handle = draft.map(|d| d.input.clone());
        let id = handle
            .as_ref()
            .map_or(0, |input| input.entity_id().as_u64());
        let view = cx.weak_entity();
        let border = if self.template_error() {
            palette::DANGER
        } else {
            palette::SURFACE_EDGE
        };
        let mut text = div()
            .debug_selector(|| "piano-roll-note-template".into())
            .flex_1()
            .min_w_0()
            .h(unit(22.))
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(border))
            .font_family(cx.theme().mono_font_family.clone());
        if let Some(draft) = draft.filter(|d| d.checked) {
            let size = InputSize::XSmall;
            text = text.child(
                Textarea::new(&draft.input)
                    .with_size(size)
                    .h(unit(20.))
                    .px(unit(8.).to_pixels(cx.theme().font_size) - size.input_px())
                    .py_0()
                    .blue_text(TextRole::Body)
                    .appearance(false)
                    .aria_label("Note template override")
                    .disabled(!enabled),
            );
        } else {
            text = text
                .px(unit(8.))
                .opacity(0.4)
                .child(div().truncate().child(roll.template.clone()));
        }
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(unit(8.))
            .child(
                div()
                    .debug_selector(|| "piano-roll-override".into())
                    .flex_none()
                    .flex()
                    .items_center()
                    .min_w(unit(69.))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .child(
                        Checkbox::new(("piano-roll-template-check", id))
                            .with_size(InputSize::XSmall)
                            .gap(unit(4.))
                            .blue_label("Override")
                            .checked(checked)
                            .disabled(!enabled)
                            .accessibility_label("Override note template")
                            .on_change(move |checked, window, cx| {
                                if let Some(input) = &handle {
                                    let _ = view.update(cx, |v, cx| {
                                        v.toggle_override(input, *checked, window, cx)
                                    });
                                }
                            }),
                    ),
            )
            .child(text)
            .when_some(draft.and_then(|d| d.error.as_ref()), |el, message| {
                el.child(
                    div()
                        .text_color(rgb(palette::DANGER))
                        .truncate()
                        .child(message.clone()),
                )
            })
    }
}
