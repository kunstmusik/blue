//! Text drafts and pane lifetime for the selected placed SoundObject.
mod lines;
pub(super) mod machine;
mod scripts;
mod sequencers;
pub(super) mod track_clip;
mod view;

pub(super) use sequencers::TrackerColumns;

use crate::{
    panels::CodeViewport,
    project::{PolyBinding, ProjectEditor, SoundObjectBinding},
};
use blue_data::project::{SoundObjectContent, SoundObjectEdit, SoundObjectPatch};
use gpui_kit::{
    component::{
        Disableable, WindowExt,
        button::Button,
        input::{EditorState, InputEvent, TextareaState},
    },
    *,
};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone)]
pub(super) struct Scope {
    pub(super) binding: Rc<SoundObjectBinding>,
    pub(super) host: AnyWindowHandle,
    root: EntityId,
    prompt: Option<u64>,
    presentation: u64,
}

#[derive(Clone)]
pub(super) struct PolyScope {
    binding: Rc<PolyBinding>,
    revision: u32,
    host: AnyWindowHandle,
    root: EntityId,
    prompt: Option<u64>,
    presentation: u64,
}

#[derive(Clone)]
pub(super) enum TestScope {
    Content(Scope),
    Machine(machine::Scope),
    Poly(PolyScope),
}

impl TestScope {
    pub(super) fn target(&self) -> &str {
        match self {
            Self::Content(scope) => &scope.binding.target,
            Self::Machine(scope) => &scope.binding.target,
            Self::Poly(scope) => &scope.binding.target,
        }
    }

    pub(super) fn revision(&self) -> u32 {
        match self {
            Self::Content(scope) => scope.binding.revision,
            Self::Machine(scope) => scope.binding.revision,
            Self::Poly(scope) => scope.revision,
        }
    }

    pub(super) fn current(&self, view: &SoundObjectEditor, window: &Window, cx: &App) -> bool {
        match self {
            Self::Content(scope) => view.current(scope, window, cx),
            Self::Machine(scope) => view.machine_scope_current(scope, window, cx),
            Self::Poly(scope) => view.poly_scope(window, cx).is_some_and(|current| {
                Rc::ptr_eq(&scope.binding, &current.binding)
                    && scope.revision == current.revision
                    && scope.host == current.host
                    && scope.root == current.root
                    && scope.prompt == current.prompt
                    && scope.presentation == current.presentation
            }),
        }
    }
}

pub(super) fn test_shortcut(key: &Keystroke) -> bool {
    key.key == "t"
        && !key.modifiers.shift
        && !key.modifiers.alt
        && if cfg!(target_os = "macos") {
            key.modifiers.platform && !key.modifiers.control
        } else {
            key.modifiers.control && !key.modifiers.platform
        }
}

pub(super) enum Request {
    Apply(Scope),
    Idle(TestScope),
    Test(TestScope),
    Machine(machine::Scope, machine::Action),
    TrackClip(track_clip::Scope, track_clip::Action),
    CommitContent(Scope, SoundObjectContent),
    CommitTrackerColumns {
        scope: Scope,
        content: SoundObjectContent,
        form: WeakEntity<TrackerColumns>,
    },
    Browse(Scope),
    CommitLine {
        scope: Scope,
        content: SoundObjectContent,
        active: usize,
    },
}

impl EventEmitter<Request> for SoundObjectEditor {}

struct Draft {
    // Project publication can synchronously refresh the Score panel.
    publishing: bool,
    binding: Rc<SoundObjectBinding>,
    code: Entity<EditorState>,
    clean_code: String,
    process_on_load: Option<bool>,
    command: Option<Entity<TextareaState>>,
    clean_command: Option<String>,
    _events: Vec<Subscription>,
}

impl Draft {
    fn changed(&self, cx: &App) -> bool {
        self.composing(cx)
            || self.code.read(cx).text() != self.clean_code.as_str()
            || matches!(
                self.binding.content,
                SoundObjectContent::Script { on_load_processable, .. }
                    if Some(on_load_processable) != self.process_on_load
            )
            || self
                .command
                .as_ref()
                .zip(self.clean_command.as_ref())
                .is_some_and(|(input, clean)| input.read(cx).text() != clean.as_str())
    }

    fn composing(&self, cx: &App) -> bool {
        self.code.read(cx).is_composing()
            || self
                .command
                .as_ref()
                .is_some_and(|input| input.read(cx).is_composing())
    }

    fn content(&self, cx: &App) -> SoundObjectContent {
        let code = self.code.read(cx).text();
        let changed_code = |original: &str| {
            if code == self.clean_code.as_str() {
                original.to_owned()
            } else {
                code.to_string()
            }
        };
        match &self.binding.content {
            SoundObjectContent::Comment { text } => SoundObjectContent::Comment {
                text: changed_code(text),
            },
            SoundObjectContent::AudioFile {
                file_path,
                csound_post_code,
            } => SoundObjectContent::AudioFile {
                file_path: file_path.clone(),
                csound_post_code: changed_code(csound_post_code),
            },
            SoundObjectContent::External {
                command_line,
                score_text,
                syntax_type,
            } => {
                let command_line = self
                    .command
                    .as_ref()
                    .zip(self.clean_command.as_deref())
                    .and_then(|(input, clean)| {
                        let text = input.read(cx).text();
                        (text != clean).then(|| text.to_string())
                    })
                    .unwrap_or_else(|| command_line.clone());
                SoundObjectContent::External {
                    command_line,
                    score_text: changed_code(score_text),
                    syntax_type: syntax_type.clone(),
                }
            }
            SoundObjectContent::Script {
                language,
                text,
                on_load_processable,
            } => SoundObjectContent::Script {
                language: *language,
                text: changed_code(text),
                on_load_processable: self.process_on_load.unwrap_or(*on_load_processable),
            },
            content => content.clone(),
        }
    }
}

pub(crate) struct SoundObjectEditor {
    project: Entity<ProjectEditor>,
    score_test: Rc<super::score_preview::State>,
    draft: Option<Draft>,
    lines: Option<lines::LineState>,
    line_splits: lines::LineSplits,
    sequencer: Option<sequencers::State>,
    machine: Option<machine::State>,
    machine_surface: Entity<super::bsb::BsbSurface>,
    player: Entity<crate::engine::Player>,
    /// The Apply to Audio state last seen, so a worker reply redraws.
    seen_machine_apply: Option<crate::engine::MachineApplyStatus>,
    apply_audio_focus: FocusHandle,
    painted_machine_cursor: Option<f64>,
    track_clip: Option<track_clip::State>,
    viewport: CodeViewport,
    host: AnyWindowHandle,
    inputs_host: AnyWindowHandle,
    project_editable: bool,
    visible: bool,
    presentation: u64,
    code_tab: bool,
    inspector_pending: bool,
    notice: Option<String>,
    audio: Option<(String, blue_host::TrackAudioFile)>,
    audio_error: Option<String>,
    audio_grant: Option<Arc<AtomicBool>>,
    probe: Option<Task<()>>,
    idle_edit: Option<Task<()>>,
    _escape: Subscription,
    _project_events: Subscription,
}

impl SoundObjectEditor {
    pub(in crate::workbench) fn reset_line_splits(&mut self, cx: &mut Context<Self>) {
        self.line_splits.reset();
        self.machine_surface
            .update(cx, |surface, cx| surface.reset_sheet_width(cx));
        self.reset_machine_opcode_split(cx);
        cx.notify();
    }

    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<super::Workbench>,
        player: &Entity<crate::engine::Player>,
        score_test: Rc<super::score_preview::State>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project_events =
            super::listeners::follow_project(cx, &project, |view| view.host, Self::sync_project);
        let editor = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "enter" && event.keystroke.modifiers == Modifiers::default() {
                _ = editor.update(cx, |editor, cx| editor.submit_sequence_field(window, cx));
                return;
            }
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers != Modifiers::default()
                || window.has_active_dialog(cx)
            {
                return;
            }
            _ = editor.update(cx, |editor, cx| {
                if editor
                    .sequencer
                    .as_ref()
                    .is_some_and(|state| state.jmask_gesture_active(window))
                    && editor.scope(window, cx).is_some()
                    && editor.cancel_jmask_drag()
                {
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if editor.waveform_drag_focused(window) && editor.cancel_waveform_drag() {
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if editor.cancel_line_edit(window, cx)
                    || editor.cancel_sequence_field(window, cx)
                    || editor.cancel_machine_edit(window, cx)
                    || editor.cancel_track_field(window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                if editor.scope(window, cx).is_some()
                    && editor.score_test.object_running()
                    && editor.draft.as_ref().is_some_and(|draft| {
                        !draft.composing(cx) && draft.code.focus_handle(cx).is_focused(window)
                    })
                {
                    editor.cancel_object_test(cx);
                    cx.stop_propagation();
                    return;
                }
                if editor.scope(window, cx).is_some()
                    && let Some(draft) = &editor.draft
                    && draft.changed(cx)
                    && !draft.composing(cx)
                {
                    let command = draft
                        .command
                        .as_ref()
                        .is_some_and(|input| input.focus_handle(cx).is_focused(window));
                    if command || draft.code.focus_handle(cx).is_focused(window) {
                        cx.stop_propagation();
                        editor.reset(window, cx, Some(command));
                    }
                }
            });
        });
        let machine_editor = cx.weak_entity();
        let machine_surface = cx.new(|cx| {
            super::bsb::BsbSurface::machine(project.clone(), owner, machine_editor, player, cx)
        });
        cx.observe(player, |view, _, cx| {
            // Against what is on screen, which other redraws also change.
            let apply = view.machine_apply_status(cx);
            if view.machine_cursor(cx) != view.painted_machine_cursor
                || apply != view.seen_machine_apply
            {
                view.seen_machine_apply = apply;
                cx.notify();
            }
        })
        .detach();
        let mut field_pending = false;
        cx.observe(&machine_surface, move |view, surface, cx| {
            let pending = surface.read(cx).pending_field(cx);
            if pending {
                view.cancel_object_test(cx);
            }
            if std::mem::replace(&mut field_pending, pending) != pending {
                cx.notify();
            }
        })
        .detach();
        let mut view = Self {
            project,
            score_test,
            draft: None,
            lines: None,
            line_splits: lines::LineSplits::new(cx),
            sequencer: None,
            machine: None,
            machine_surface,
            player: player.clone(),
            seen_machine_apply: None,
            apply_audio_focus: cx.focus_handle(),
            painted_machine_cursor: None,
            track_clip: None,
            viewport: CodeViewport::default(),
            host: window.window_handle(),
            inputs_host: window.window_handle(),
            project_editable: false,
            visible: true,
            presentation: 0,
            code_tab: false,
            inspector_pending: false,
            notice: None,
            audio: None,
            audio_error: None,
            audio_grant: None,
            probe: None,
            idle_edit: None,
            _escape: escape,
            _project_events: project_events,
        };
        view.sync_project(window, cx);
        view
    }

    pub(super) fn set_presentation(
        &mut self,
        host: AnyWindowHandle,
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        if host != self.host || visible != self.visible {
            self.idle_edit.take();
            self.host = host;
            self.visible = visible;
            self.presentation += 1;
            self.resume_track_field_on_presentation(cx);
            self.suspend_machine_opcodes(cx);
            self.cancel_object_test(cx);
            self.cancel_line_drag();
            self.cancel_jmask_drag();
            self.cancel_waveform_drag();
            self.reset_waveform_focus(cx);
            self.cancel_machine_automation_drag();
            self.sync_machine_mount(cx);
            self.observe_audio(cx);
            self.prioritize_track_waveform(cx);
            cx.notify();
        }
    }

    pub(super) fn set_inspector_pending(&mut self, pending: bool, cx: &mut Context<Self>) {
        if self.inspector_pending != pending {
            self.inspector_pending = pending;
            if self.machine.is_some() {
                self.presentation += 1;
                self.suspend_machine_opcodes(cx);
                self.sync_machine_mount(cx);
            }
            if pending {
                self.cancel_machine_automation_drag();
                self.cancel_object_test(cx);
            }
            cx.notify();
        }
    }

    fn readonly(&self, cx: &App) -> bool {
        let project = self.project.read(cx);
        !project.can_set_range(cx)
            || (self.inspector_pending && !self.has_draft(cx))
            || !self.editor_binding().is_some_and(|current| {
                project
                    .inspected_sound_object()
                    .is_some_and(|binding| Rc::ptr_eq(&binding, current))
            })
    }

    pub(super) fn sync_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let next = project.inspected_sound_object();
        let grant_changed = match (self.audio_grant.as_ref(), project.audio_grant()) {
            (Some(before), Some(now)) => !Arc::ptr_eq(before, now),
            (None, None) => false,
            _ => true,
        };
        let editable = project.can_set_range(cx);
        if self
            .score_test
            .cancel_object_unless(|scope| scope.current(self, window, cx))
        {
            cx.notify();
        }
        // A grant change need not replace the object binding. Clear stale
        // metadata even when an in-progress text draft prevents rebinding.
        if grant_changed
            && self
                .draft
                .as_ref()
                .is_some_and(|d| matches!(&d.binding.content, SoundObjectContent::AudioFile { .. }))
        {
            self.observe_audio(cx);
            cx.notify();
        }
        let editable_changed = std::mem::replace(&mut self.project_editable, editable) != editable;
        self.sync_track_clip(cx);
        if editable_changed && self.track_clip.is_some() {
            cx.notify();
        }
        if self.sync_machine(editable_changed, window, cx) {
            return;
        }
        if self.sync_line_project(next.as_ref(), editable_changed, window, cx) {
            return;
        }
        if self.sync_sequencer(next.as_ref(), editable_changed, window, cx) {
            return;
        }
        let Some(draft) = &self.draft else {
            if next.is_some() || self.project.read(cx).inspected_machine().is_some() {
                self.reset(window, cx, None);
            } else if self.project.read(cx).inspected_poly().is_some() {
                cx.notify();
            }
            return;
        };
        let same_target = next.as_ref().is_some_and(|next| {
            next.document == draft.binding.document && next.target == draft.binding.target
        });
        if same_target
            && next
                .as_ref()
                .is_some_and(|next| Rc::ptr_eq(next, &draft.binding))
            && self.inputs_host == window.window_handle()
        {
            if editable_changed {
                cx.notify();
            }
            return;
        }
        if draft.publishing && same_target && self.inputs_host == window.window_handle() {
            // Keep the live editor until finish_text_publication can check
            // the command result and match the submitted content.
            return;
        }
        if draft.composing(cx)
            || draft.changed(cx)
                && !next
                    .as_ref()
                    .is_some_and(|next| same_target && next.content == draft.content(cx))
        {
            // Keep a stale draft recoverable until the user explicitly cancels.
            cx.notify();
            return;
        }
        let focused = if same_target {
            let command = draft
                .command
                .as_ref()
                .is_some_and(|input| input.focus_handle(cx).is_focused(window));
            (command || draft.code.focus_handle(cx).is_focused(window)).then_some(command)
        } else {
            None
        };
        if !same_target {
            self.code_tab = false;
            self.audio = None;
        }
        self.reset(window, cx, focused);
    }

    pub(super) fn rehost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs_host != window.window_handle() && !self.has_draft(cx) {
            if self.track_clip.is_some() {
                self.inputs_host = window.window_handle();
                self.rebind_track_field(window, cx);
            } else {
                self.reset(window, cx, None);
            }
        }
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>, focus_command: Option<bool>) {
        self.idle_edit.take();
        // Replacing inputs invalidates their requests even on the same placement.
        self.presentation += 1;
        self.cancel_object_test(cx);
        self.notice = None;
        self.inputs_host = window.window_handle();
        self.machine_surface.update(cx, |surface, cx| {
            surface.cancel_field(cx);
        });
        if self.reset_machine(window, cx) {
            self.lines = None;
            self.sequencer = None;
            self.draft = None;
            self.sync_machine_mount(cx);
            cx.notify();
            return;
        }
        self.sync_machine_mount(cx);
        if self.reset_sequencer(window, cx) {
            self.lines = None;
            self.draft = None;
            cx.notify();
            return;
        }
        if self.reset_lines(window, cx) {
            self.draft = None;
            cx.notify();
            return;
        }
        self.draft = self
            .project
            .read(cx)
            .inspected_sound_object()
            .map(|binding| {
                let (text, grammar, process_on_load) = match &binding.content {
                    SoundObjectContent::Comment { text } => (text, None, None),
                    SoundObjectContent::AudioFile {
                        csound_post_code, ..
                    } => (csound_post_code, Some(crate::csound::LANGUAGE), None),
                    SoundObjectContent::External {
                        score_text,
                        syntax_type,
                        ..
                    } => {
                        let grammar = crate::script_highlighting::external(syntax_type);
                        (score_text, grammar, None)
                    }
                    SoundObjectContent::Script {
                        text,
                        language,
                        on_load_processable,
                    } => (
                        text,
                        scripts::editor_language(*language),
                        Some(*on_load_processable),
                    ),
                    SoundObjectContent::LineObject { .. }
                    | SoundObjectContent::ZakLineObject { .. }
                    | SoundObjectContent::JMask { .. }
                    | SoundObjectContent::TrackerObject { .. } => {
                        unreachable!("structured editors use their own inputs")
                    }
                };
                let comment = matches!(binding.content, SoundObjectContent::Comment { .. });
                let code = cx.new(|cx| {
                    let buffer = EditorState::new(window, cx)
                        .line_number(true)
                        .soft_wrap(comment)
                        .default_value(text.clone());
                    if let Some(grammar) = grammar {
                        buffer.language(grammar)
                    } else {
                        buffer
                    }
                });
                let command = match &binding.content {
                    SoundObjectContent::External { command_line, .. } => Some(cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .rows(1)
                            .soft_wrap(false)
                            .submit_on_enter(true)
                            .default_value(command_line.clone())
                    })),
                    _ => None,
                };
                let mut events = vec![cx.observe(&code, |view, editor, cx| {
                    if editor.read(cx).is_composing() {
                        view.cancel_object_test(cx);
                    }
                    cx.notify();
                })];
                events.push(super::listeners::listen(
                    cx,
                    &code,
                    window,
                    |view, input, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change | InputEvent::Focus)
                            && view
                                .draft
                                .as_ref()
                                .is_some_and(|draft| draft.code == *input)
                        {
                            if matches!(event, InputEvent::Change) {
                                view.cancel_object_test(cx);
                            } else if !view.has_draft(cx) {
                                return;
                            }
                            view.schedule_edit(window, cx);
                        }
                    },
                ));
                if let Some(input) = &command {
                    events.push(cx.observe(input, |view, input, cx| {
                        if input.read(cx).is_composing() {
                            view.cancel_object_test(cx);
                        }
                        cx.notify();
                    }));
                    let id = input.entity_id();
                    events.push(super::listeners::listen(
                        cx,
                        input,
                        window,
                        move |view, input, event, window, cx| {
                            if matches!(event, InputEvent::Change | InputEvent::Focus)
                                && view
                                    .draft
                                    .as_ref()
                                    .and_then(|draft| draft.command.as_ref())
                                    .is_some_and(|current| current.entity_id() == id)
                            {
                                if matches!(event, InputEvent::Change) {
                                    view.cancel_object_test(cx);
                                } else if !view.has_draft(cx) {
                                    return;
                                }
                                view.schedule_edit(window, cx);
                            }
                            if matches!(event, InputEvent::PressEnter { shift: false, .. })
                                && !input.read(cx).is_composing()
                                && view
                                    .draft
                                    .as_ref()
                                    .and_then(|draft| draft.command.as_ref())
                                    .is_some_and(|current| current.entity_id() == id)
                                && let Some(scope) = view.scope(window, cx)
                            {
                                cx.emit(Request::Apply(scope));
                            }
                        },
                    ));
                }
                match focus_command {
                    Some(true) => {
                        if let Some(input) = &command {
                            input.focus_handle(cx).focus(window, cx);
                        }
                    }
                    Some(false) => code.focus_handle(cx).focus(window, cx),
                    None => {}
                }
                Draft {
                    publishing: false,
                    clean_code: code.read(cx).text().to_string(),
                    process_on_load,
                    clean_command: command
                        .as_ref()
                        .map(|input| input.read(cx).text().to_string()),
                    binding,
                    code,
                    command,
                    _events: events,
                }
            });
        self.observe_audio(cx);
        cx.notify();
    }

    // A file chooser is not the only way the path changes. Re-open the header
    // on selection and undo, with the same authorization boundary as playback.
    fn observe_audio(&mut self, cx: &mut Context<Self>) {
        self.probe = None;
        self.audio_grant = self.project.read(cx).audio_grant().cloned();
        self.audio = None;
        self.audio_error = None;
        let Some(draft) = &self.draft else { return };
        let binding = draft.binding.clone();
        let SoundObjectContent::AudioFile { file_path, .. } = &binding.content else {
            return;
        };
        if !self.visible || file_path.is_empty() {
            return;
        }
        let Some(options) = self.project.read(cx).audio_probe_options() else {
            self.audio_error = Some("Audio folder access is required to inspect this file.".into());
            return;
        };
        let path = file_path.clone();
        let revoked = options.audio_revoked.clone();
        let task = cx
            .background_executor()
            .spawn(async move { blue_host::inspect_project_audio(&path, &options) });
        self.probe = Some(cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |view, cx| {
                if !view.visible
                    || !view.current_audio_grant(&revoked, cx)
                    || !view
                        .draft
                        .as_ref()
                        .is_some_and(|current| Rc::ptr_eq(&current.binding, &binding))
                {
                    return;
                }
                match result {
                    Ok(mut media) => {
                        if let SoundObjectContent::AudioFile { file_path, .. } = &binding.content {
                            media.path = file_path.clone();
                            view.audio = Some((binding.target.clone(), media));
                        }
                    }
                    Err(error) => {
                        view.audio_error = Some(format!("Cannot read audio file. {error}"))
                    }
                }
                cx.notify();
            });
        }));
    }

    fn current_audio_grant(&self, token: &Arc<AtomicBool>, cx: &App) -> bool {
        !token.load(Ordering::Acquire)
            && self
                .project
                .read(cx)
                .audio_grant()
                .is_some_and(|grant| Arc::ptr_eq(grant, token))
    }

    pub(super) fn poly_scope(&self, window: &Window, cx: &App) -> Option<PolyScope> {
        if !self.visible
            || self.host != window.window_handle()
            || self.inspector_pending
            || self.has_draft(cx)
        {
            return None;
        }
        let project = self.project.read(cx);
        if !project.can_set_range(cx) {
            return None;
        }
        Some(PolyScope {
            binding: project.inspected_poly()?,
            revision: project.history()?.document().revision(),
            host: self.host,
            root: crate::window_content_id(window, cx)?,
            prompt: project.prompt_epoch(),
            presentation: self.presentation,
        })
    }

    fn test_button(
        &self,
        id: &'static str,
        scope: Option<TestScope>,
        cx: &Context<Self>,
    ) -> Button {
        let (target, revision) = scope
            .as_ref()
            .map_or(("", 0), |scope| (scope.target(), scope.revision()));
        let running = self.score_test.object_ticket();
        super::score_preview::test_action(id, target, revision, running.is_some())
            .disabled(scope.is_none())
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(scope) = &scope {
                    if !scope.current(view, window, cx) {
                        return;
                    }
                    if let Some(ticket) = &running {
                        if view.score_test.cancel_object_ticket(ticket) {
                            cx.notify();
                        }
                    } else {
                        view.test(scope, window, cx);
                    }
                }
            }))
    }

    fn test(&self, scope: &TestScope, window: &Window, cx: &mut Context<Self>) {
        if !self.score_test.object_running() && scope.current(self, window, cx) {
            cx.emit(Request::Test(scope.clone()));
        }
    }

    fn cancel_object_test(&self, cx: &mut Context<Self>) {
        if self.score_test.cancel_object_unless(|_| false) {
            cx.notify();
        }
    }

    // Structured field commits rebuild their inputs. A blur timer must
    // not steal focus from the next field or retire an active Test.
    pub(super) fn idle_edit_allowed(&self, window: &Window, cx: &App) -> bool {
        !self.score_test.object_running()
            && !self
                .sequencer
                .as_ref()
                .is_some_and(|state| state.field_focused(window, cx))
            && !self.automation_field_focused(window, cx)
    }

    // Group a burst of typing into one typed operation. Explicit boundaries
    // (Save, history and playback) use the same synchronous settlement path.
    fn schedule_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.idle_edit.take();
        let scope = if let Some(scope) = self.machine_scope(window, cx) {
            TestScope::Machine(scope)
        } else if let Some(scope) = self.scope(window, cx) {
            TestScope::Content(scope)
        } else {
            return;
        };
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(500));
        self.idle_edit = Some(cx.spawn_in(window, async move |weak, cx| {
            timer.await;
            _ = weak.update_in(cx, |editor, window, cx| {
                if !window.has_active_dialog(cx)
                    && editor.idle_edit_allowed(window, cx)
                    && editor.prepare(cx).is_ok_and(|patch| patch.is_some())
                {
                    // Workbench checks the captured frame, binding and presentation.
                    cx.emit(Request::Idle(scope));
                }
            });
        }));
    }

    #[cfg(test)]
    pub(super) fn text_input_id(&self) -> EntityId {
        self.draft.as_ref().unwrap().code.entity_id()
    }

    pub(super) fn begin_text_publication(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.publishing = true;
        }
    }

    pub(super) fn finish_text_publication(&mut self, accepted: bool, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft
            && !std::mem::take(&mut draft.publishing)
        {
            return;
        }
        if !accepted {
            return;
        }
        self.idle_edit.take();
        if let Some(draft) = &mut self.draft
            && let Some(binding) = self.project.read(cx).inspected_sound_object()
            && binding.document == draft.binding.document
            && binding.target == draft.binding.target
            && binding.content == draft.content(cx)
        {
            let restart_probe = self.probe.is_some()
                && !Rc::ptr_eq(&draft.binding, &binding)
                && self.audio.is_none()
                && self.audio_error.is_none();
            draft.binding = binding;
            draft.clean_code = draft.code.read(cx).text().to_string();
            draft.clean_command = draft
                .command
                .as_ref()
                .map(|input| input.read(cx).text().to_string());
            self.notice = None;
            if restart_probe {
                self.observe_audio(cx);
            }
            cx.notify();
        } else {
            self.accept_machine_text(cx);
        }
    }

    pub(super) fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_track_field(cx);
        self.reset(window, cx, None);
    }

    pub(super) fn has_pending_draft(&self, cx: &App) -> bool {
        self.has_draft(cx) || self.track_field_pending(cx)
    }

    pub(crate) fn has_draft(&self, cx: &App) -> bool {
        self.machine_dirty(cx)
            || self.line_fields_changed(cx)
            || self.sequencer.as_ref().is_some_and(|view| view.changed(cx))
            || self.draft.as_ref().is_some_and(|draft| draft.changed(cx))
    }

    fn editor_binding(&self) -> Option<&Rc<SoundObjectBinding>> {
        self.lines
            .as_ref()
            .map(|view| &view.binding)
            .or_else(|| self.sequencer.as_ref().map(|view| &view.binding))
            .or_else(|| self.draft.as_ref().map(|draft| &draft.binding))
    }

    pub(super) fn prepare(&self, cx: &App) -> Result<Option<SoundObjectPatch>, String> {
        if let Some(machine) = &self.machine {
            return self.prepare_machine(machine, cx);
        }
        if let Some(view) = self.sequencer.as_ref() {
            return self.prepare_sequence(view, cx);
        }
        if self.lines.is_some() {
            return self.prepare_line_fields(cx);
        }
        let Some(draft) = self.draft.as_ref().filter(|draft| draft.changed(cx)) else {
            return Ok(None);
        };
        if draft.composing(cx) {
            return Err("Finish composing the SoundObject text first.".into());
        }
        let project = self.project.read(cx);
        if self.inspector_pending
            || !project.can_set_range(cx)
            || !project
                .inspected_sound_object()
                .is_some_and(|binding| Rc::ptr_eq(&binding, &draft.binding))
        {
            return Err("The current SoundObject edit cannot be applied. Resolve any competing edit or press Escape in its field.".into());
        }
        let content = draft.content(cx);
        Ok(Some(
            draft.binding.patch(SoundObjectEdit::SetContent { content }),
        ))
    }

    pub(super) fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        if !self.visible || self.host != window.window_handle() {
            return None;
        }
        let project = self.project.read(cx);
        Some(Scope {
            binding: project.inspected_sound_object()?,
            host: self.host,
            root: crate::window_content_id(window, cx)?,
            prompt: project.prompt_epoch(),
            presentation: self.presentation,
        })
    }

    fn rendered_scope(
        &self,
        binding: &Rc<SoundObjectBinding>,
        presentation: u64,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        self.scope(window, cx).filter(|scope| {
            scope.presentation == presentation && Rc::ptr_eq(&scope.binding, binding)
        })
    }

    pub(super) fn current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        self.scope(window, cx).is_some_and(|current| {
            Rc::ptr_eq(&current.binding, &scope.binding)
                && current.host == scope.host
                && current.root == scope.root
                && current.prompt == scope.prompt
                && current.presentation == scope.presentation
                && !self.readonly(cx)
        })
    }

    pub(super) fn begin_browse(&mut self, window: &Window, cx: &App) -> Option<Scope> {
        self.presentation += 1;
        self.scope(window, cx)
    }

    pub(super) fn audio_selected(
        &mut self,
        media: blue_host::TrackAudioFile,
        cx: &mut Context<Self>,
    ) {
        if let Some(binding) = self.project.read(cx).inspected_sound_object() {
            self.audio = Some((binding.target.clone(), media));
        }
        self.notice = None;
        cx.notify();
    }

    pub(super) fn report(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }
}

#[cfg(test)]
mod audio_tests {
    use crate::{Input, SaveAsProject, project::ProjectEditor, test_support};
    use gpui_kit::{self as gpui, Modifiers, TestAppContext};

    #[gpui::test]
    fn audio_file_metadata_follows_grant_and_save_as_without_reselection(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("original.blue");
        let xml = test_support::SINE
            .replace("GenericScore", "AudioFile")
            .replace(
                "<score>i1 0 2 440 0.2</score>",
                "<soundFileName>sample.wav</soundFileName>",
            );
        std::fs::write(&file, xml).unwrap();
        test_support::write_track_wave(&root.join("sample.wav"), 100, 200);
        test_support::init(cx);
        let (shell, mut view) =
            test_support::open(cx, Input::from(ProjectEditor::open(file, true)));
        if view.has_pending_prompt() {
            view.simulate_prompt_answer("Cancel");
            view.run_until_parked();
        }
        let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
        let project = cx.read(|cx| editor.read(cx).project.clone());
        let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
        view.simulate_click(block.center(), Modifiers::none());
        view.run_until_parked();
        let status = |cx: &gpui::App| {
            let editor = editor.read(cx);
            (editor.audio.is_some(), editor.audio_error.is_some())
        };
        assert_eq!(cx.read(status), (false, true));
        let grant = |view: &mut gpui::VisualTestContext| {
            view.update(|_, cx| {
                project.update(cx, |project, cx| {
                    project.grant_audio_folder(root.clone(), cx)
                })
            });
            view.run_until_parked();
        };
        grant(&mut view);
        assert_eq!(cx.read(status), (true, false));
        let first = cx.read(|cx| editor.read(cx).audio_grant.clone().unwrap());
        view.dispatch_action(SaveAsProject);
        view.run_until_parked();
        cx.simulate_new_path_selection(|_| Some(root.join("copy.blue")));
        view.run_until_parked();
        assert_eq!(cx.read(status), (false, true));
        grant(&mut view);
        assert_eq!(cx.read(status), (true, false));
        // A delayed result for the identical folder must fail after regrant.
        assert!(!cx.read(|cx| editor.read(cx).current_audio_grant(&first, cx)));
    }
}
