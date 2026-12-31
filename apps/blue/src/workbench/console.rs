//! A console belongs to one project and attached panel. The interpreter runs
//! only on explicit submission. Losing the attachment invalidates replies
//! before cancelling the worker and never writes project state.
#[cfg(test)]
mod tests;
mod view;
mod worker;

use crate::project::ProjectEditor;
use blue_data::project::ScriptKind;
use blue_host::{ConsoleBindings, ConsoleLanguage, JavaConfig, JavaScriptConsole, Options};
use gpui_kit::{
    component::{
        WindowExt,
        input::{InputEvent, TextareaState},
    },
    *,
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError},
    },
    time::Duration,
};
use worker::{Evaluation, Worker};

const MAX_TEXT_BYTES: usize = 16 * 1024;
const HISTORY_LIMIT: usize = 100;
const TRANSCRIPT_LIMIT: usize = 256;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    JavaScript,
    Python,
    Clojure,
}

impl Language {
    const fn kind(self) -> ScriptKind {
        match self {
            Self::JavaScript => ScriptKind::JavaScript,
            Self::Python | Self::Clojure => ScriptKind::Java,
        }
    }

    pub(super) const fn title(self) -> &'static str {
        match self {
            Self::JavaScript => "JavaScript Console",
            Self::Python => "Python Console",
            Self::Clojure => "Clojure REPL",
        }
    }

    fn project_comment(self, title: &str) -> String {
        let prefix = match self {
            Self::JavaScript => "//",
            Self::Python => "#",
            Self::Clojure => ";;",
        };
        const TRUNCATED: &str = "… [truncated]";
        let mut comment = format!("{prefix} project: ");
        let mut chars = title.chars().peekable();
        while let Some(ch) = chars.next() {
            let start = comment.len();
            comment.push(ch);
            // Keep the authored separators intact, treating CRLF as one break.
            if ch == '\r' && chars.next_if_eq(&'\n').is_some() {
                comment.push('\n');
            }
            if matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                comment.push_str(prefix);
                comment.push(' ');
            }
            // The transcript limit must not split a separator from its prefix.
            if comment.len() + TRUNCATED.len() > MAX_TEXT_BYTES {
                comment.truncate(start);
                comment.push_str(TRUNCATED);
                break;
            }
        }
        comment
    }

    fn native(self) -> Option<ConsoleLanguage> {
        match self {
            Self::JavaScript => None,
            Self::Python => Some(ConsoleLanguage::Python),
            Self::Clojure => Some(ConsoleLanguage::Clojure),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Grant {
    JavaScript,
    Java(ConsoleLanguage, JavaConfig),
}

#[derive(PartialEq, Eq)]
struct Scope {
    document: String,
    grant: Option<Grant>,
}

impl Scope {
    fn capture(project: &ProjectEditor, language: Language) -> Option<Self> {
        let document = project.transport()?.patch.document.clone();
        let grant = match language.native() {
            Some(native) => project
                .java_config_for(native == ConsoleLanguage::Clojure)
                .map(|config| Grant::Java(native, config)),
            None => project.javascript_enabled().then_some(Grant::JavaScript),
        };
        Some(Self { document, grant })
    }
}

enum ConsoleWorker {
    Java(Worker),
    JavaScript {
        runtime: JavaScriptConsole,
        ticket: Arc<AtomicBool>,
    },
}

impl ConsoleWorker {
    fn start(grant: Grant) -> Result<Self, String> {
        match grant {
            Grant::Java(language, config) => Worker::new(language, config).map(Self::Java),
            Grant::JavaScript => {
                let ticket = Arc::default();
                let runtime = JavaScriptConsole::start(&Options {
                    javascript: true,
                    cancelled: Arc::clone(&ticket),
                    ..Options::default()
                })?;
                Ok(Self::JavaScript { runtime, ticket })
            }
        }
    }

    fn ticket(&self) -> &Arc<AtomicBool> {
        match self {
            Self::Java(worker) => &worker.cancel,
            Self::JavaScript { ticket, .. } => ticket,
        }
    }

    fn submit(
        &self,
        code: String,
        bindings: ConsoleBindings,
    ) -> Result<Receiver<Evaluation>, String> {
        match self {
            Self::Java(worker) => worker.submit(code, bindings),
            Self::JavaScript { runtime, .. } => runtime.submit(code, Some(bindings)),
        }
    }
}

impl Drop for ConsoleWorker {
    fn drop(&mut self) {
        if let Self::JavaScript { ticket, .. } = self {
            // Stop polling this panel's response and interrupt its worker.
            // The VM is disposed by the native worker, never on the UI thread.
            ticket.store(true, Ordering::Release);
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Command,
    Status,
    Output,
    Error,
}

#[derive(Default)]
struct History {
    commands: VecDeque<String>,
    browsing: Option<usize>,
    draft: String,
}

impl History {
    fn record(&mut self, code: String) {
        if self.commands.len() == HISTORY_LIMIT {
            self.commands.pop_front();
        }
        self.commands.push_back(code);
        self.browsing = None;
        self.draft.clear();
    }

    fn navigate(&mut self, previous: bool, input: &str) -> Option<String> {
        self.browsing = match (previous, self.browsing) {
            (true, None) => {
                let last = self.commands.len().checked_sub(1)?;
                self.draft = input.to_owned();
                Some(last)
            }
            (true, Some(index)) => Some(index.saturating_sub(1)),
            (false, Some(index)) if index + 1 < self.commands.len() => Some(index + 1),
            (false, Some(_)) => {
                self.browsing = None;
                return Some(std::mem::take(&mut self.draft));
            }
            (false, None) => return None,
        };
        self.browsing.map(|index| self.commands[index].clone())
    }
}

pub(super) struct Console {
    language: Language,
    project: Entity<ProjectEditor>,
    scope: Option<Scope>,
    title: SharedString,
    input: Entity<TextareaState>,
    scroll: ScrollHandle,
    transcript: VecDeque<(Kind, SharedString)>,
    history: History,
    host: Option<AnyWindowHandle>,
    pending_clear: bool,
    worker: Option<ConsoleWorker>,
    busy: bool,
    failed: bool,
    _subscriptions: [Subscription; 3],
}

impl Console {
    pub(super) fn new(
        language: Language,
        project: Entity<ProjectEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
                .placeholder(match language {
                    Language::JavaScript => "Try 1 + 1",
                    Language::Python => "Try print(blueProjectDir)",
                    Language::Clojure => "Try (+ 1 1)",
                })
        });
        let submit = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
            InputEvent::Change => {
                this.history.browsing = None;
                this.history.draft.clear();
            }
            _ => {}
        });
        let focus = input.focus_handle(cx);
        let console = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            if matches!(key.key.as_str(), "enter" | "up" | "down" | "escape")
                && focus.is_focused(window)
            {
                let _ = console.update(cx, |this, cx| this.key_down(key, window, cx));
            }
        });
        let project_changed = cx.observe(&project, |this, _, cx| this.refresh_project(cx));
        let scope = Scope::capture(project.read(cx), language);
        let title = project_title(project.read(cx));
        Self {
            language,
            project,
            scope,
            title,
            input,
            scroll: ScrollHandle::new(),
            transcript: VecDeque::new(),
            history: History::default(),
            host: None,
            pending_clear: false,
            worker: None,
            busy: false,
            failed: false,
            _subscriptions: [submit, keys, project_changed],
        }
    }

    /// Workbench tracks which frame owns this tab, including when it is hidden.
    pub(super) fn set_host(&mut self, host: Option<AnyWindowHandle>, cx: &mut Context<Self>) {
        if self.host == host {
            return;
        }
        let was_closed = self.host.is_none();
        self.host = host;
        let had_worker = self.retire();
        if host.is_none() {
            self.clear_project_text();
        } else if was_closed {
            self.project_line();
        } else if had_worker {
            self.push(Kind::Status, "Interpreter reset after moving the panel.");
        }
        self.clear_input_when_attached(cx);
        cx.notify();
    }

    pub(super) fn reset(&mut self, cx: &mut Context<Self>) {
        self.refresh_project(cx);
        if self.host.is_none() || self.unavailable().is_some() {
            return;
        }
        self.retire();
        self.push(
            Kind::Status,
            "Interpreter reset. Submit a command to start a fresh session.",
        );
        cx.notify();
    }

    fn refresh_project(&mut self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let scope = Scope::capture(project, self.language);
        let title = project_title(project);
        let same_document = self
            .scope
            .as_ref()
            .zip(scope.as_ref())
            .is_some_and(|(old, new)| old.document == new.document);
        if same_document && self.scope != scope {
            // Only the permission changed: the typed text and transcript stay.
            if self
                .scope
                .as_ref()
                .is_some_and(|scope| scope.grant.is_some())
            {
                // A withdrawn permission lets the running command finish.
                if self.busy && scope.as_ref().is_some_and(|scope| scope.grant.is_none()) {
                    return;
                }
                self.retire();
            }
            self.scope = scope;
            self.title = title;
        } else if self.scope != scope {
            self.retire();
            self.scope = scope;
            self.title = title;
            self.clear_project_text();
            if self.host.is_some() {
                self.project_line();
            }
            self.clear_input_when_attached(cx);
        } else if self.title == title {
            return;
        } else {
            self.title = title;
        }
        cx.notify();
    }

    fn clear_project_text(&mut self) {
        self.history = History::default();
        self.transcript.clear();
        self.pending_clear = true;
    }

    fn clear_input_when_attached(&self, cx: &mut Context<Self>) {
        if let Some(host) = self.host.filter(|_| self.pending_clear) {
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = host.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.host == Some(host) && this.pending_clear {
                            this.input
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            this.pending_clear = false;
                            cx.notify();
                        }
                    });
                });
            });
        }
    }

    fn project_line(&mut self) {
        if self.unavailable().is_none() {
            self.push(Kind::Status, &self.language.project_comment(&self.title));
        }
    }

    pub(super) fn unavailable(&self) -> Option<&'static str> {
        self.scope.is_none().then_some("No project loaded.")
    }

    fn owns_window(&self, window: &Window) -> bool {
        self.host == Some(window.window_handle())
    }

    fn key_down(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_window(window)
            || window.has_active_dialog(cx)
            || self.input.read(cx).is_composing()
        {
            return;
        }
        match key.key.as_str() {
            // Consume Enter before the textarea can insert a newline by
            // propagating its submit action back to platform text input.
            "enter" if !key.modifiers.shift && !key.modifiers.alt => self.submit(window, cx),
            "escape" if key.modifiers == Modifiers::default() && self.busy => self.cancel(cx),
            "up" | "down"
                if key.modifiers == Modifiers::default()
                    && self.unavailable().is_none()
                    && !self.pending_clear =>
            {
                let input = self.input.read(cx).text().to_string();
                let Some(value) = self.history.navigate(key.key == "up", &input) else {
                    return;
                };
                self.input.update(cx, |input, cx| {
                    let end = value.len();
                    input.set_value(value, window, cx);
                    input.set_selected_range(end..end, cx);
                });
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_project(cx);
        if self.busy
            || self.pending_clear
            || !self.owns_window(window)
            || window.has_active_dialog(cx)
        {
            return;
        }
        let input = self.input.read(cx);
        if input.is_composing() {
            return;
        }
        let code = input.text().to_string();
        if code.trim().is_empty() {
            return;
        }
        if code.len() > MAX_TEXT_BYTES {
            self.push(Kind::Error, "Console commands may use up to 16 KiB.");
            cx.notify();
            return;
        }
        let lang = self.language;
        let name = format!("the {}", self.language.title());
        let view = cx.weak_entity();
        if !crate::script_permission::permit(
            &self.project,
            move |_| match lang {
                Language::Clojure => crate::script_permission::only_clojure(&name),
                _ => crate::script_permission::only(lang.kind(), &name),
            },
            window,
            cx,
            move |window, cx| {
                let _ = view.update(cx, |view, cx| view.submit(window, cx));
            },
        ) {
            return;
        }
        // The permission may have arrived just now.
        self.refresh_project(cx);
        let Some(grant) = self.scope.as_ref().and_then(|scope| scope.grant.clone()) else {
            return;
        };
        // The committed project, read again for every command.
        let project = self.project.read(cx);
        let bindings = project
            .document()
            .ok_or_else(|| "No project loaded.".to_owned())
            .and_then(|document| {
                ConsoleBindings::new(document, project.path(), project.directory())
            });
        let bindings = match bindings {
            Ok(bindings) => bindings,
            Err(error) => {
                self.push(Kind::Error, &error);
                cx.notify();
                return;
            }
        };
        let response = self.submit_to_worker(grant, code.clone(), bindings);
        let (ticket, response) = match response {
            Ok(request) => request,
            Err(error) => {
                self.retire();
                self.failed = true;
                self.push(Kind::Error, &error);
                cx.notify();
                return;
            }
        };
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.history.record(code.clone());
        self.push(Kind::Command, &code);
        self.busy = true;
        self.failed = false;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let result = loop {
                if ticket.load(Ordering::Acquire) {
                    return;
                }
                match response.try_recv() {
                    Ok(result) => break result,
                    Err(TryRecvError::Disconnected) => {
                        break Err("The console worker disconnected".into());
                    }
                    Err(TryRecvError::Empty) => executor.timer(Duration::from_millis(25)).await,
                }
            };
            let _ = view.update(cx, |this, cx| this.complete(&ticket, result, cx));
        })
        .detach();
        cx.notify();
    }

    fn submit_to_worker(
        &mut self,
        grant: Grant,
        code: String,
        bindings: ConsoleBindings,
    ) -> Result<(Arc<AtomicBool>, Receiver<Evaluation>), String> {
        let worker = match &mut self.worker {
            Some(worker) => worker,
            slot @ None => slot.insert(ConsoleWorker::start(grant)?),
        };
        Ok((Arc::clone(worker.ticket()), worker.submit(code, bindings)?))
    }

    fn complete(&mut self, ticket: &Arc<AtomicBool>, result: Evaluation, cx: &mut Context<Self>) {
        self.refresh_project(cx);
        if !self.busy
            || self.host.is_none()
            || ticket.load(Ordering::Acquire)
            || !self
                .worker
                .as_ref()
                .is_some_and(|worker| Arc::ptr_eq(ticket, worker.ticket()))
        {
            return;
        }
        self.busy = false;
        match result {
            Ok(reply) => {
                self.push(Kind::Output, &reply.stdout);
                self.push(Kind::Error, &reply.stderr);
                match reply.result {
                    Ok(value) => self.push(Kind::Output, &value),
                    Err(error) => self.push(Kind::Error, &error),
                }
            }
            Err(error) => {
                self.retire();
                self.failed = true;
                self.push(Kind::Error, &error);
            }
        }
        // Apply a permission that was withdrawn meanwhile.
        self.refresh_project(cx);
        cx.notify();
    }

    fn retire(&mut self) -> bool {
        self.busy = false;
        self.failed = false;
        // Take the ticket out of the public state before cancelling.
        self.worker.take().is_some()
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.retire();
            self.push(
                Kind::Status,
                "Evaluation cancelled. The interpreter was reset.",
            );
            cx.notify();
        }
    }

    fn push(&mut self, kind: Kind, text: &str) {
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return;
        }
        let text = if text.len() > MAX_TEXT_BYTES {
            format!(
                "{}… [truncated]",
                &text[..text.floor_char_boundary(MAX_TEXT_BYTES)]
            )
            .into()
        } else {
            SharedString::from(text.to_owned())
        };
        if self.transcript.len() == TRANSCRIPT_LIMIT {
            self.transcript.pop_front();
        }
        self.transcript.push_back((kind, text));
        self.scroll.scroll_to_bottom();
    }
}

impl Focusable for Console {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

fn project_title(project: &ProjectEditor) -> SharedString {
    if let Some(properties) = project
        .project_properties()
        .filter(|p| !p.title.trim().is_empty())
    {
        return properties.title.into();
    }
    project
        .path()
        .and_then(|path| path.file_stem())
        .map(|name| SharedString::from(name.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Untitled".into())
}
