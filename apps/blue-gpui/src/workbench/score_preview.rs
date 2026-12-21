//! A score test reads an isolated snapshot and never starts a playback run.
use super::{Playback, Workbench};
use crate::{
    csound,
    style::{palette, unit},
};
use blue_data::project::{
    PatternGridPatch, PianoRollPatch, ProjectDocument, ProjectEdit, ProjectOperation,
    SoundObjectPatch,
};
use gpui_kit::{
    component::{
        WindowExt,
        button::Button,
        dialog::DialogEntrance,
        input::{Editor, EditorState},
    },
    *,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Clone, Copy)]
pub(crate) enum EditorKind {
    Generic,
    Pattern,
    PianoRoll,
    SoundObject,
}

#[derive(Clone)]
pub(crate) struct Request {
    kind: EditorKind,
    target: String,
    revision: u32,
    host: AnyWindowHandle,
    root: Option<EntityId>,
}

impl Request {
    pub(super) fn sound_object(
        binding: &crate::project::SoundObjectBinding,
        window: &Window,
        cx: &App,
    ) -> Self {
        Self {
            kind: EditorKind::SoundObject,
            target: binding.target.clone(),
            revision: binding.revision,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
        }
    }

    pub(crate) fn emit<T: EventEmitter<Self>>(
        kind: EditorKind,
        target: &str,
        revision: u32,
        window: &Window,
        cx: &mut Context<T>,
    ) {
        cx.emit(Self {
            kind,
            target: target.into(),
            revision,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
        });
    }
}

pub(crate) fn button(id: &'static str, target: &str, revision: u32) -> Button {
    Button::new(SharedString::from(format!("{id}-{target}-{revision}")))
        .debug_selector(move || id.into())
        .outline()
        .compact()
        .h(unit(22.))
        .px(unit(8.))
        .py_0()
        .label("Test")
        .tooltip("Test generated score")
        // Keep the original draft focused until its snapshot has been taken.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

#[derive(Clone, Debug, PartialEq)]
enum Draft {
    Text(String),
    Pattern(PatternGridPatch),
    PianoRoll(PianoRollPatch),
    SoundObject(SoundObjectPatch),
}

impl Draft {
    fn operation(self, target: &str, document: &ProjectDocument) -> ProjectOperation {
        match self {
            Self::Text(score_text) => ProjectOperation::Text(document.patch(
                Some(target.to_owned()),
                ProjectEdit {
                    score_text: Some(score_text),
                    ..Default::default()
                },
            )),
            Self::Pattern(patch) => ProjectOperation::PatternGrid(patch),
            Self::PianoRoll(patch) => ProjectOperation::PianoRoll(patch),
            Self::SoundObject(patch) => ProjectOperation::SoundObject(patch),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    running: Cell<bool>,
    // The window owns the dialog. Removing its root drops this marker even
    // when the window closes without dispatching the dialog's Close action.
    modal: RefCell<Weak<()>>,
    #[cfg(test)]
    editor: RefCell<Option<WeakEntity<EditorState>>>,
}

impl State {
    pub(super) fn visible(&self) -> bool {
        self.modal.borrow().strong_count() > 0
    }
}

impl Workbench {
    fn preview_source<'a>(
        &'a self,
        request: &Request,
        window: &mut Window,
        cx: &'a App,
    ) -> Option<(&'a ProjectDocument, u64)> {
        if request.host != window.window_handle()
            || request.root.is_none()
            || request.root != crate::window_content_id(window, cx)
            || !self.score_panel_in(window, cx)
        {
            return None;
        }
        let Playback::Project(project) = &self.playback else {
            return None;
        };
        let project = project.read(cx);
        let selected = match request.kind {
            EditorKind::Generic if !project.has_object_editor() => {
                project.selected_score() == Some(request.target.as_str())
            }
            EditorKind::Generic => false,
            EditorKind::Pattern => project
                .inspected_pattern()
                .is_some_and(|binding| binding.grid.id == request.target),
            EditorKind::PianoRoll => project
                .inspected_piano_roll()
                .is_some_and(|binding| binding.roll.id == request.target),
            EditorKind::SoundObject => project
                .inspected_sound_object()
                .is_some_and(|binding| binding.target == request.target),
        };
        let document = project.history()?.document();
        (selected && document.revision() == request.revision)
            .then(|| (document, project.editor_revision()))
    }

    fn preview_draft(&self, request: &Request, cx: &App) -> Result<Option<Draft>, String> {
        let (Some(panel), Playback::Project(project)) = (self.score_panel(), &self.playback) else {
            return Ok(None);
        };
        match request.kind {
            EditorKind::Generic => {
                let project = project.read(cx);
                let (Some(draft), Some((_, target))) = (&project.draft, project.selected_phrase())
                else {
                    return Ok(None);
                };
                let input = draft.score.read(cx);
                if input.is_composing() {
                    return Err("Finish composing the score before testing it.".into());
                }
                let text = input.text();
                Ok((text != target.text.as_str()).then(|| Draft::Text(text.to_string())))
            }
            EditorKind::Pattern => panel
                .pattern
                .read(cx)
                .prepare_draft(cx)
                .map(|draft| draft.map(Draft::Pattern)),
            EditorKind::PianoRoll => panel
                .piano_roll
                .read(cx)
                .prepare_properties(cx)
                .map(|draft| draft.map(Draft::PianoRoll)),
            EditorKind::SoundObject => panel
                .sound_object
                .read(cx)
                .prepare(cx)
                .map(|draft| draft.map(Draft::SoundObject)),
        }
    }

    pub(super) fn test_score_object(
        &mut self,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let (Some(panel), Some((document, epoch))) =
            (self.score_panel(), self.preview_source(request, window, cx))
        else {
            return;
        };
        let state = panel.score_test.clone();
        if state.running.get() {
            return;
        }
        let draft = match self.preview_draft(request, cx) {
            Ok(draft) => draft,
            Err(error) => {
                show(Err(error), &state, window, cx);
                return;
            }
        };
        let mut snapshot = document.clone();
        let request = request.clone();
        let pending = draft.clone();
        let target = request.target.clone();
        let task = cx.background_executor().spawn(async move {
            if let Some(draft) = pending {
                let operation = draft.operation(&target, &snapshot);
                snapshot
                    .submit(operation)
                    .map_err(|error| error.to_string())?;
            }
            snapshot
                .test_score_object(&target)
                .map_err(|error| error.to_string())
        });
        state.running.set(true);
        cx.spawn_in(window, async move |shell, cx| {
            let result = task.await;
            state.running.set(false);
            let _ = cx.update(|window, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    if !window.has_active_dialog(cx)
                        && shell
                            .preview_source(&request, window, cx)
                            .is_some_and(|(_, current)| current == epoch)
                        && shell.preview_draft(&request, cx).as_ref() == Ok(&draft)
                    {
                        show(result, &state, window, cx);
                    }
                });
            });
        })
        .detach();
    }
}

fn show(result: Result<String, String>, state: &State, window: &mut Window, cx: &mut App) {
    let success = result.is_ok();
    let title = if success {
        "Generated Score"
    } else {
        "Score generation failed"
    };
    let text = match result {
        Ok(notes) if notes.is_empty() => "; no notes".into(),
        Ok(notes) | Err(notes) => notes,
    };
    let editor = cx.new(|cx| {
        let editor = EditorState::new(window, cx)
            .line_number(success)
            .soft_wrap(!success)
            .default_value(text);
        if success {
            editor.language(csound::LANGUAGE)
        } else {
            editor
        }
    });
    #[cfg(test)]
    state.editor.replace(Some(editor.downgrade()));
    let marker = Rc::new(());
    *state.modal.borrow_mut() = Rc::downgrade(&marker);
    window.open_dialog(cx, move |dialog, window, _| {
        let marker = marker.clone();
        let editor = editor.clone();
        let viewport = window.viewport_size();
        let width = unit(760.).to_pixels(window.rem_size());
        let height = unit(if success { 400. } else { 240. }).to_pixels(window.rem_size());
        let margin = unit(32.).to_pixels(window.rem_size());
        dialog
            .centered()
            .entrance(DialogEntrance::None)
            .w(width.min(viewport.width - margin))
            .h(height.min(viewport.height - margin))
            .min_h_0()
            .p_0()
            .gap_0()
            .rounded(unit(8.))
            .bg(rgb(palette::POPOVER))
            .border_color(rgb(palette::BORDER))
            .title(
                div()
                    .w_full()
                    .px(unit(16.))
                    .py(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::BORDER))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(palette::EMPHASIS))
                    .child(title),
            )
            .on_ok(|_, _, _| false)
            .content(move |content, _, _| {
                // Keep the marker for focus events delivered while this
                // dialog owns the editor's former focus.
                let _ = &marker;
                content.min_h_0().p_0().child(
                    div()
                        .debug_selector(|| "generated-score-preview".into())
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            Editor::new(&editor)
                                .aria_label(title)
                                .readonly(true)
                                .appearance(false)
                                .bordered(false)
                                .h(relative(1.))
                                .text_size(unit(13.))
                                .line_height(unit(18.))
                                .bg(rgb(palette::CANVAS)),
                        ),
                )
            })
    });
}

#[cfg(test)]
mod tests;
