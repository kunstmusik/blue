//! A score test reads an isolated snapshot and never starts a playback run.
use super::{Playback, Workbench, sound_object_editor::TestScope};
use crate::{
    csound,
    project::ProjectEditor,
    style::{palette, unit},
};
use blue_data::project::{
    MachineLanguage, MachineOutput, MachineScoreMode, PatternGridPatch, PianoRollPatch,
    ProjectDocument, ProjectEdit, ProjectOperation, ScoreScriptLanguage, SoundObjectContent,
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
    cell::RefCell,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const JAVA_DISABLED: &str = "Java is disabled for this project. Open a trusted project with --java-jar to test this SoundObject.";
const JAVASCRIPT_DISABLED: &str = "JavaScript is disabled for this project. Open a trusted project with --javascript to test this SoundObject.";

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
    scope: Option<TestScope>,
}

impl Request {
    pub(super) fn sound_object(scope: &TestScope, window: &Window, cx: &App) -> Self {
        Self {
            kind: EditorKind::SoundObject,
            target: scope.target().to_owned(),
            revision: scope.revision(),
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
            scope: Some(scope.clone()),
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
            scope: None,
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

#[derive(Clone)]
pub(super) enum ScriptRuntime {
    Java(blue_host::JavaConfig),
    JavaScript,
}

impl ScriptRuntime {
    fn granted(
        language: ScoreScriptLanguage,
        project: &ProjectEditor,
    ) -> Result<Self, &'static str> {
        match language {
            ScoreScriptLanguage::Python | ScoreScriptLanguage::Clojure => project
                .java_config()
                .cloned()
                .map(Self::Java)
                .ok_or(JAVA_DISABLED),
            ScoreScriptLanguage::JavaScript => project
                .javascript_enabled()
                .then_some(Self::JavaScript)
                .ok_or(JAVASCRIPT_DISABLED),
        }
    }

    pub(super) fn matches_grant(&self, project: &ProjectEditor) -> bool {
        match self {
            Self::Java(config) => project.java_config() == Some(config),
            Self::JavaScript => project.javascript_enabled(),
        }
    }
}

struct Run {
    ticket: Arc<AtomicBool>,
    scope: Option<TestScope>,
    runtime: Option<ScriptRuntime>,
    _closed: Subscription,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.ticket.store(true, Ordering::Release);
    }
}

struct Completion {
    request: Request,
    epoch: u64,
    draft: Option<Draft>,
    ticket: Arc<AtomicBool>,
}

struct Job {
    snapshot: ProjectDocument,
    target: String,
    draft: Option<Draft>,
    runtime: Option<ScriptRuntime>,
    ticket: Arc<AtomicBool>,
}

impl Job {
    fn run(mut self) -> Result<String, String> {
        if self.ticket.load(Ordering::Acquire) {
            return Err("SoundObject test cancelled".into());
        }
        if let Some(draft) = self.draft {
            let operation = draft.operation(&self.target, &self.snapshot);
            self.snapshot
                .submit(operation)
                .map_err(|error| error.to_string())?;
        }
        match self.runtime {
            Some(ScriptRuntime::Java(config)) => {
                blue_host::test_score_object(&self.snapshot, &self.target, &config, self.ticket)
            }
            Some(ScriptRuntime::JavaScript) => blue_host::test_javascript_score_object(
                &self.snapshot,
                &self.target,
                &blue_host::Options {
                    javascript: true,
                    cancelled: self.ticket,
                    ..Default::default()
                },
            ),
            None => self
                .snapshot
                .test_score_object(&self.target)
                .map_err(|error| error.to_string()),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    running: RefCell<Option<Run>>,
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

    pub(super) fn object_running(&self) -> bool {
        self.running
            .borrow()
            .as_ref()
            .is_some_and(|run| run.scope.is_some())
    }

    pub(super) fn object_ticket(&self) -> Option<Arc<AtomicBool>> {
        self.running
            .borrow()
            .as_ref()
            .filter(|run| run.scope.is_some())
            .map(|run| run.ticket.clone())
    }

    pub(super) fn cancel_object_ticket(&self, ticket: &Arc<AtomicBool>) -> bool {
        self.retire(ticket).is_some()
    }

    pub(super) fn cancel_object_unless(
        &self,
        keep: impl FnOnce(&TestScope, Option<&ScriptRuntime>) -> bool,
    ) -> bool {
        let mut running = self.running.borrow_mut();
        if running.as_ref().is_some_and(|run| {
            run.scope
                .as_ref()
                .is_some_and(|scope| !keep(scope, run.runtime.as_ref()))
        }) {
            running.take();
            true
        } else {
            false
        }
    }

    fn retire(&self, ticket: &Arc<AtomicBool>) -> Option<Run> {
        let mut running = self.running.borrow_mut();
        if running
            .as_ref()
            .is_some_and(|run| Arc::ptr_eq(&run.ticket, ticket))
        {
            running.take()
        } else {
            None
        }
    }
}

impl Workbench {
    pub(crate) fn cancel_pending_score_test(&self) {
        if let Some(panel) = self.score_panel() {
            panel.score_test.running.borrow_mut().take();
        }
    }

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
            EditorKind::SoundObject => {
                self.score_panel()
                    .zip(request.scope.as_ref())
                    .is_some_and(|(panel, scope)| {
                        scope.current(panel.sound_object.read(cx), window, cx)
                    })
            }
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

    fn begin_score_test(
        &self,
        request: &Request,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(Job, Completion)> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let panel = self.score_panel()?;
        let (document, epoch) = self.preview_source(request, window, cx)?;
        let state = &panel.score_test;
        if state.running.borrow().is_some() {
            return None;
        }
        let draft = match self.preview_draft(request, cx) {
            Ok(draft) => draft,
            Err(error) => {
                show(Err(error), state, window, cx);
                return None;
            }
        };
        let language = match &request.scope {
            Some(TestScope::Content(scope)) => match &scope.binding.content {
                SoundObjectContent::Script { language, .. } => Some(*language),
                _ => None,
            },
            Some(TestScope::Machine(scope)) => {
                // Configuration changes commit immediately. The snapshot may
                // additionally carry a pending text or automation patch.
                let sound = &scope.binding.sound;
                if sound.output == MachineOutput::Audio
                    || sound.score_mode != MachineScoreMode::Script
                {
                    None
                } else {
                    match sound.language {
                        MachineLanguage::Python => Some(ScoreScriptLanguage::Python),
                        MachineLanguage::Clojure => Some(ScoreScriptLanguage::Clojure),
                        MachineLanguage::JavaScript => Some(ScoreScriptLanguage::JavaScript),
                        MachineLanguage::External => None,
                    }
                }
            }
            _ => None,
        };
        let runtime = if let Some(language) = language {
            let Playback::Project(project) = &self.playback else {
                return None;
            };
            match ScriptRuntime::granted(language, project.read(cx)) {
                Ok(runtime) => Some(runtime),
                Err(message) => {
                    show(Err(message.into()), state, window, cx);
                    return None;
                }
            }
        } else {
            None
        };
        let snapshot = document.clone();
        let ticket = Arc::new(AtomicBool::new(false));
        let job = Job {
            snapshot,
            target: request.target.clone(),
            draft: draft.clone(),
            runtime: runtime.clone(),
            ticket: ticket.clone(),
        };
        let completion = Completion {
            request: request.clone(),
            epoch,
            draft,
            ticket: ticket.clone(),
        };
        let weak = Rc::downgrade(state);
        let host_id = request.host.window_id();
        let on_close = ticket.clone();
        let closed = cx.on_window_closed(move |_, id| {
            if id == host_id
                && let Some(state) = weak.upgrade()
            {
                state.retire(&on_close);
            }
        });
        state.running.replace(Some(Run {
            ticket,
            scope: request.scope.clone(),
            runtime,
            _closed: closed,
        }));
        if state.object_running() {
            panel.sound_object.update(cx, |_, cx| cx.notify());
        }
        Some((job, completion))
    }

    fn complete_score_test(
        &self,
        completion: &Completion,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(panel) = self.score_panel() else {
            return;
        };
        let state = &panel.score_test;
        let Some(run) = state.retire(&completion.ticket) else {
            return;
        };
        if run.scope.is_some() {
            panel.sound_object.update(cx, |_, cx| cx.notify());
        }
        let same_grant = run.runtime.as_ref().is_none_or(|runtime| {
            matches!(&self.playback, Playback::Project(project)
                if runtime.matches_grant(project.read(cx)))
        });
        if !run.ticket.load(Ordering::Acquire)
            && same_grant
            && !window.has_active_dialog(cx)
            && self
                .preview_source(&completion.request, window, cx)
                .is_some_and(|(_, current)| current == completion.epoch)
            && self.preview_draft(&completion.request, cx).as_ref() == Ok(&completion.draft)
        {
            show(result, state, window, cx);
        }
    }

    pub(super) fn test_score_object(
        &mut self,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((job, completion)) = self.begin_score_test(request, window, cx) else {
            return;
        };
        let Some(state) = self
            .score_panel()
            .map(|panel| Rc::downgrade(&panel.score_test))
        else {
            return;
        };
        let task = cx.background_executor().spawn(async move { job.run() });
        cx.spawn_in(window, async move |shell, cx| {
            let result = task.await;
            if cx
                .update(|window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.complete_score_test(&completion, result, window, cx);
                    });
                })
                .is_err()
                && let Some(state) = state.upgrade()
            {
                state.retire(&completion.ticket);
            }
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
