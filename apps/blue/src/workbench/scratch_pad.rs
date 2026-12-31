//! The buffer owns text and IME composition until blur or an explicit
//! Workbench settlement. Only project history owns committed Scratch Pad data.
#[cfg(test)]
mod tests;

use super::{Command, EditOwner, PanelKey, Workbench};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    panels::CodeViewport,
    project::ProjectEditor,
    style::{palette, unit},
};
use blue_data::project::{ProjectDocument, ProjectOperation, ScratchPadEdit, ScratchPadPatch};
use gpui_kit::{
    component::{
        Disableable, Sizable,
        checkbox::Checkbox,
        input::{EditorState, InputEvent},
    },
    prelude::FluentBuilder,
    *,
};
use std::time::Duration;

pub(super) const PENDING: &str = "Finish the Scratch Pad edit or press Escape there first.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Scope {
    host: AnyWindowHandle,
    root: EntityId,
    input: EntityId,
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

pub(super) struct Request {
    scope: Scope,
    wrap: Option<bool>,
}

pub(super) struct ScratchPad {
    project: Entity<ProjectEditor>,
    host: AnyWindowHandle,
    buffer: Option<Buffer>,
    viewport: CodeViewport,
    error: Option<String>,
    prompt_active: bool,
    project_pending: bool,
    _project: Subscription,
    _keys: Subscription,
}

struct Buffer {
    input: Entity<EditorState>,
    document: String,
    revision: u32,
    text: String,
    wrap: bool,
    _events: Subscription,
}

impl Buffer {
    fn dirty(&self, cx: &App) -> bool {
        let editor = self.input.read(cx);
        editor.is_composing() || editor.text() != self.text.as_str()
    }
}

impl EventEmitter<Request> for ScratchPad {}

impl ScratchPad {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = cx.weak_entity();
        let project_subscription = App::observe(cx, &project, move |_, cx| {
            let Some(editor) = editor.upgrade() else {
                return;
            };
            let host = editor.read(cx).host;
            let _ = host.update(cx, |_, window, cx| {
                editor.update(cx, |view, cx| {
                    let prompt = view.project.read(cx).prompt_active();
                    let pending = view.project.read(cx).pending(cx);
                    if view.prompt_active != prompt || view.project_pending != pending {
                        view.project_pending = pending;
                        view.prompt_active = prompt;
                        cx.notify();
                    }
                    if !view.dirty(cx) {
                        view.sync(window, cx);
                    }
                });
            });
        });
        let editor = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers != Modifiers::default()
                || !owner.upgrade().is_some_and(|owner| {
                    owner
                        .read(cx)
                        .pane_for(PanelKey::ScratchPad, cx)
                        .is_some_and(|pane| {
                            let id = pane.entity_id().into();
                            owner.read(cx).active_panel(id, cx)
                                && owner.read(cx).panel_window(id, cx) == window.window_handle()
                        })
                })
            {
                return;
            }
            let _ = editor.update(cx, |view, cx| {
                if !view.prompt_active
                    && view.host == window.window_handle()
                    && view
                        .buffer
                        .as_ref()
                        .is_some_and(|buffer| buffer.input.focus_handle(cx).is_focused(window))
                    && view.discard(window, cx)
                {
                    cx.stop_propagation();
                }
            });
        });
        let mut view = Self {
            prompt_active: project.read(cx).prompt_active(),
            project_pending: project.read(cx).pending(cx),
            project,
            host: window.window_handle(),
            buffer: None,
            viewport: CodeViewport::default(),
            error: None,
            _project: project_subscription,
            _keys: keys,
        };
        view.sync(window, cx);
        view
    }

    fn current<'a>(&self, cx: &'a App) -> Option<&'a ProjectDocument> {
        Some(self.project.read(cx).history()?.document())
    }

    fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        let buffer = self.buffer.as_ref()?;
        if window.window_handle() != self.host {
            return None;
        }
        Some(Scope {
            host: self.host,
            root: crate::window_content_id(window, cx)?,
            input: buffer.input.entity_id(),
            document: buffer.document.clone(),
            revision: buffer.revision,
            prompt: self.project.read(cx).prompt_epoch(),
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.buffer.as_ref().is_some_and(|buffer| buffer.dirty(cx))
    }

    fn prepare(&self, wrap: Option<bool>, cx: &App) -> Result<Option<ScratchPadPatch>, String> {
        let Some(buffer) = &self.buffer else {
            return Ok(None);
        };
        let input = buffer.input.read(cx);
        if input.is_composing() {
            return Err("Finish composing text before applying Scratch Pad changes.".into());
        }
        let text = (input.text() != buffer.text.as_str()).then(|| input.text().to_string());
        let word_wrap_enabled = wrap.filter(|wrap| *wrap != buffer.wrap);
        if text.is_none() && word_wrap_enabled.is_none() {
            return Ok(None);
        }
        if !self.current(cx).is_some_and(|document| {
            buffer.document == document.document_id() && buffer.revision == document.revision()
        }) {
            return Err(
                "The project changed. Copy the retained text or press Escape to discard it.".into(),
            );
        }
        Ok(Some(ScratchPadPatch {
            document: buffer.document.clone(),
            revision: buffer.revision,
            edit: ScratchPadEdit {
                text,
                word_wrap_enabled,
            },
        }))
    }

    fn report(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self
            .buffer
            .as_ref()
            .is_some_and(|buffer| buffer.dirty(cx) && !buffer.input.read(cx).is_composing())
        {
            return false;
        }
        self.sync(window, cx);
        true
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.current(cx) else {
            self.buffer = None;
            self.error = None;
            cx.notify();
            return;
        };
        if self.error.is_none()
            && self.buffer.as_ref().is_some_and(|buffer| {
                buffer.revision == doc.revision()
                    && buffer.document == doc.document_id()
                    && !buffer.dirty(cx)
            })
        {
            return;
        }
        let Ok(snapshot) = doc.scratch_pad() else {
            return;
        };
        let revision = doc.revision();
        let wrap = snapshot.word_wrap_enabled;
        let document = doc.document_id().to_owned();
        let text = snapshot.text.to_owned();
        if let Some(buffer) = &mut self.buffer
            && buffer.document == document
        {
            buffer.revision = revision;
            if buffer.input.read(cx).text() != text.as_str() {
                buffer
                    .input
                    .update(cx, |input, cx| input.set_value(text.clone(), window, cx));
            }
            if buffer.wrap != wrap {
                buffer
                    .input
                    .update(cx, |input, cx| input.set_soft_wrap(wrap, window, cx));
            }
            buffer.text = text;
            buffer.wrap = wrap;
        } else {
            let (input, events) = Self::editor(&text, wrap, window, cx);
            self.buffer = Some(Buffer {
                input,
                document,
                revision,
                text,
                wrap,
                _events: events,
            });
        }
        self.error = None;
        cx.notify();
    }

    fn editor(
        text: &str,
        wrap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<EditorState>, Subscription) {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(wrap)
                .smart_indent(false)
                .undo_group_interval(Duration::from_millis(500))
                .placeholder("Write project notes…")
                .default_value(text.to_owned())
        });
        let events =
            super::listeners::listen(cx, &editor, window, |view, input, event, window, cx| {
                if view
                    .buffer
                    .as_ref()
                    .is_none_or(|buffer| &buffer.input != input)
                {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        view.error = None;
                        cx.notify();
                    }
                    InputEvent::Focus => cx.notify(),
                    InputEvent::Blur => {
                        if !input.focus_handle(cx).is_focused(window)
                            && !input.read(cx).is_composing()
                            && view.dirty(cx)
                            && let Some(scope) = view.scope(window, cx)
                        {
                            cx.emit(Request { scope, wrap: None });
                        }
                        cx.notify();
                    }
                    _ => {}
                }
            });
        (editor, events)
    }

    fn rehost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.host = window.window_handle();
        self.prompt_active = self.project.read(cx).prompt_active();
        self.project_pending = self.project.read(cx).pending(cx);
        // A closed native host cannot deliver subsequent project notifications.
        // Recreate a clean buffer from the current document on the new host.
        if !self.dirty(cx) {
            self.buffer = None;
            self.sync(window, cx);
            return;
        }
        if let Some(buffer) = &mut self.buffer {
            let text = buffer.input.read(cx).text().to_string();
            let (input, events) = Self::editor(&text, buffer.wrap, window, cx);
            buffer.input = input;
            buffer._events = events;
        }
    }
}

impl Render for ScratchPad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Kit installs native focus and input listeners at editor construction.
        if window.window_handle() != self.host {
            self.rehost(window, cx);
        }
        let panel = div()
            .debug_selector(|| "scratch-pad".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND));
        let Some(buffer) = &self.buffer else {
            return panel
                .items_center()
                .justify_center()
                .blue_text(TextRole::Body)
                .text_color(rgb(palette::MUTED))
                .child("No project loaded");
        };
        let disabled = self.prompt_active || (self.project_pending && !buffer.dirty(cx));
        let edge = if buffer.input.focus_handle(cx).is_focused(window) {
            palette::FOCUS
        } else {
            palette::SURFACE_EDGE
        };
        panel
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .p(unit(12.))
                    .child(
                        div()
                            .debug_selector(|| "scratch-pad-text".into())
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .rounded(unit(8.))
                            .border_1()
                            .border_color(rgb(edge))
                            .child(self.viewport.element_with(
                                &buffer.input,
                                "Scratch Pad",
                                |editor| editor.disabled(disabled).blue_text(TextRole::Body),
                            )),
                    ),
            )
            .when(self.project_pending, |panel| {
                panel.child(
                    div()
                        .debug_selector(|| "scratch-pad-pending-project".into())
                        .px(unit(12.))
                        .pb(unit(8.))
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::WARNING))
                        .child(if buffer.dirty(cx) {
                            "Both drafts are pending. Copy your notes or press Escape here before applying the other edit."
                        } else {
                            "Apply or discard the project text edit before editing notes."
                        }),
                )
            })
            .children(self.error.as_ref().map(|text| {
                div()
                    .debug_selector(|| "scratch-pad-error".into())
                    .px(unit(12.))
                    .pb(unit(8.))
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::DANGER))
                    .child(text.clone())
            }))
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SURFACE))
                    .px(unit(12.))
                    .py(unit(8.))
                    .child(
                        Checkbox::new("scratch-pad-wrap")
                            .debug_selector(|| "scratch-pad-wrap".into())
                            .blue_label("Word Wrap")
                            .small()
                            .checked(buffer.wrap)
                            .disabled(disabled)
                            .on_click(cx.listener(|view, checked, window, cx| {
                                if let Some(scope) = view.scope(window, cx) {
                                    cx.emit(Request {
                                        scope,
                                        wrap: Some(*checked),
                                    });
                                }
                            })),
                    ),
            )
    }
}

impl Workbench {
    pub(super) fn bind_scratch_pad(
        view: &Entity<ScratchPad>,
        pane: &Entity<super::Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let panel = pane.entity_id().into();
        let mut dirty = false;
        [
            Self::subscribe_panel(
                view,
                panel,
                cx,
                move |owner, view, request: &Request, window, cx| {
                    if owner.scratch_pad.as_ref() == Some(view)
                        && owner.active_panel(panel, cx)
                        && view.read(cx).scope(window, cx).as_ref() == Some(&request.scope)
                        && !view.read(cx).project.read(cx).prompt_active()
                    {
                        owner.publish_scratch_pad(request.wrap, window, cx);
                    }
                },
            ),
            Self::observe_main(cx, view, window, move |owner, view, window, cx| {
                let next = view.read(cx).dirty(cx);
                if next != dirty {
                    dirty = next;
                    owner.update_edited(window, cx);
                    owner.sync_native_menu(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    pub(super) fn scratch_pad_dirty(&self, cx: &App) -> bool {
        self.scratch_pad
            .as_ref()
            .is_some_and(|view| view.read(cx).dirty(cx))
    }

    pub(super) fn settle_scratch_pad(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.publish_scratch_pad(None, window, cx)
    }

    pub(super) fn discard_scratch_pad(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.scratch_pad.as_ref() else {
            return false;
        };
        self.in_view_window(PanelKey::ScratchPad, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.discard(window, cx))
        })
        .unwrap_or(false)
    }

    fn publish_scratch_pad(
        &mut self,
        wrap: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = self.scratch_pad.clone() else {
            return true;
        };
        let patch = match view.read(cx).prepare(wrap, cx) {
            Ok(Some(patch)) => patch,
            Ok(None) => return true,
            Err(error) => {
                view.update(cx, |view, cx| view.report(error, cx));
                return false;
            }
        };
        let label = match (patch.edit.text.is_some(), patch.edit.word_wrap_enabled) {
            (false, Some(true)) => "Enable Scratch Pad Word Wrap",
            (false, Some(false)) => "Disable Scratch Pad Word Wrap",
            (true, Some(true)) => "Edit Scratch Pad and Enable Word Wrap",
            (true, Some(false)) => "Edit Scratch Pad and Disable Word Wrap",
            (_, None) => "Edit Scratch Pad",
        };
        if !self.run_prepared_project_command(
            Command::Operation(Box::new(ProjectOperation::ScratchPad(patch)), label),
            EditOwner::ScratchPad,
            window,
            cx,
        ) {
            return false;
        }
        self.in_view_window(PanelKey::ScratchPad, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.sync(window, cx));
        });
        true
    }
}
