//! The panel observes only its current body. Workbench may settle that one
//! draft, then Player owns publication even if the panel moves or closes.
use super::{InstrumentTab, InstrumentTarget, Orchestra, ProjectEditor, owns_panel};
use crate::{
    engine::{OrchestraApplyStatus as Status, Player},
    style::{BlueTypography, TextRole, palette, unit},
    workbench::{Playback, Workbench, files},
};
use gpui_kit::{
    assets::IconName,
    base::Tabs,
    component::{
        Disableable, Icon, WindowExt,
        button::{Button, ButtonVariants},
        dock::PanelId,
    },
    *,
};
use std::sync::{Arc, atomic::AtomicBool};

pub(super) fn supported(row: &InstrumentTarget) -> bool {
    matches!(
        row.kind,
        "blue.orchestra.GenericInstrument" | "blue.orchestra.BlueSynthBuilder"
    )
}

struct Source {
    target: String,
    input: EntityId,
    text: String,
    blocked: bool,
    _watch: Subscription,
}

pub(super) struct Apply {
    player: Entity<Player>,
    source: Option<Source>,
    status: Status,
    busy: bool,
    action_focus: FocusHandle,
    press: Option<(Option<KeyboardButton>, Request)>,
}

impl Apply {
    pub(super) fn visible(&self) -> bool {
        !matches!(self.status, Status::Unavailable | Status::Loaded)
    }
}

struct Request {
    window: AnyWindowHandle,
    root: EntityId,
    document: String,
    revision: u32,
    draft: u64,
    prompt: Option<u64>,
    target: String,
    input: EntityId,
    text: String,
    pass: Arc<AtomicBool>,
    shortcut: bool,
}

impl EventEmitter<Request> for Orchestra {}

fn ready(status: &Status, busy: bool) -> bool {
    !busy && matches!(status, Status::Modified | Status::Failed(_))
}

impl Request {
    fn current(&self, project: &ProjectEditor, player: &Player, window: &Window, cx: &App) -> bool {
        let Some(doc) = project.document() else {
            return false;
        };
        self.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
            && project.can_prepare_edit()
            && project.prompt_epoch() == self.prompt
            && project
                .transport()
                .is_some_and(|t| t.patch.document == self.document)
            && project.selected_instrument() == Some(self.target.as_str())
            && project.instrument_tab() == InstrumentTab::Body
            && project.row_of(&self.target).is_some_and(supported)
            && project
                .instrument_editor(InstrumentTab::Body)
                .is_some_and(|input| {
                    let body = input.read(cx);
                    self.input == input.entity_id()
                        && (!self.shortcut || input.focus_handle(cx).is_focused(window))
                        && !body.completion_menu_state().open
                        && !body.is_composing()
                        && body.text() == self.text.as_str()
                })
            && !project.project_code_composing(cx)
            && player
                .orchestra_apply_run()
                .is_some_and(|pass| Arc::ptr_eq(&self.pass, &pass))
            && ready(
                &player.orchestra_apply_status(doc, &self.target, &self.text),
                player.orchestra_apply_busy(),
            )
    }
}

impl Orchestra {
    #[cfg(test)]
    pub(in crate::workbench) fn apply_focus(&self) -> FocusHandle {
        self.apply.as_ref().unwrap().action_focus.clone()
    }

    fn observe_body(&mut self, cx: &mut Context<Self>) {
        let Some(apply) = &mut self.apply else { return };
        let project = self.project.read(cx);
        let input = project
            .selected_instrument()
            .filter(|id| project.row_of(id).is_some_and(supported))
            .map(str::to_owned)
            .zip(project.instrument_editor(InstrumentTab::Body).cloned());
        let body_active = project.instrument_tab() == InstrumentTab::Body;
        if input.as_ref().map(|(_, e)| e.entity_id()) != apply.source.as_ref().map(|s| s.input) {
            apply.press = None;
            apply.source = input.map(|(target, editor)| Source {
                target,
                input: editor.entity_id(),
                text: editor.read(cx).text().to_string(),
                blocked: editor.read(cx).is_composing()
                    || editor.read(cx).completion_menu_state().open,
                // Programmatic replacement also notifies the editor but may
                // suppress InputEvent::Change. Never publish IME preedit.
                _watch: cx.observe(&editor, |view, input, cx| {
                    let Some(apply) = &mut view.apply else { return };
                    let Some(source) = &mut apply.source else {
                        return;
                    };
                    if source.input != input.entity_id() {
                        return;
                    }
                    let editor = input.read(cx);
                    let blocked = editor.is_composing() || editor.completion_menu_state().open;
                    let guard_changed = source.blocked != blocked;
                    if guard_changed {
                        source.blocked = blocked;
                        apply.press = None;
                    }
                    if !editor.is_composing() && editor.text() != source.text.as_str() {
                        apply.press = None;
                        source.text = editor.text().to_string();
                        view.refresh_audio(cx);
                    }
                    if guard_changed {
                        cx.notify();
                    }
                }),
            });
        }
        if !body_active {
            apply.press = None;
        }
        self.refresh_audio(cx);
    }

    fn refresh_audio(&mut self, cx: &mut Context<Self>) {
        let Some(apply) = &mut self.apply else { return };
        let player = apply.player.read(cx);
        let status = match (&apply.source, self.project.read(cx).document()) {
            (Some(source), Some(doc)) => {
                player.orchestra_apply_status(doc, &source.target, &source.text)
            }
            _ => Status::Unavailable,
        };
        let busy = player.orchestra_apply_busy();
        if apply.status != status || apply.busy != busy {
            apply.press = None;
            apply.status = status;
            apply.busy = busy;
            cx.notify();
        }
    }

    fn capture_apply(&self, shortcut: bool, window: &mut Window, cx: &mut App) -> Option<Request> {
        let apply = self.apply.as_ref()?;
        if window.has_active_dialog(cx)
            || !ready(&apply.status, apply.busy)
            || self.opcodes.read(cx).retaining_draft(cx)
        {
            return None;
        }
        let project = self.project.read(cx);
        let source = apply.source.as_ref()?;
        let player = apply.player.read(cx);
        let request = Request {
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            document: project.transport()?.patch.document.clone(),
            revision: project.document()?.revision(),
            draft: project.editor_revision(),
            prompt: project.prompt_epoch(),
            target: source.target.clone(),
            input: source.input,
            text: source.text.clone(),
            pass: player.orchestra_apply_run()?,
            shortcut,
        };
        request
            .current(project, player, window, cx)
            .then_some(request)
    }

    pub(super) fn apply_header(
        &self,
        panel: Div,
        tabs: Tabs,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let Some(apply) = &self.apply else {
            return panel.child(tabs);
        };
        let host = window.window_handle();
        let editor = self.project.read(cx);
        let blocker = if !editor.can_prepare_edit() {
            Some("Finish the project prompt or open an editable project.")
        } else if apply.source.as_ref().is_some_and(|s| s.blocked)
            || editor.project_code_composing(cx)
        {
            Some("Finish composing text or dismiss code completion first.")
        } else if self.opcodes.read(cx).retaining_draft(cx) {
            Some("Apply or discard the pending opcode edits first.")
        } else {
            None
        };
        let enabled = ready(&apply.status, apply.busy) && blocker.is_none();
        let (badge, selector, color, reason) = presentation(&apply.status, apply.busy);
        let hint = blocker.unwrap_or(reason);
        let button = Button::new("orchestra-apply-audio")
            .compact()
            .ghost()
            .flex_none()
            .debug_selector(|| "orchestra-apply-audio".into())
            .track_focus(&apply.action_focus)
            .accessibility_label("Apply to Audio")
            .w(unit(28.))
            .h(unit(28.))
            .icon(Icon::new(IconName::RefreshCw).size(unit(16.)))
            .text_color(rgb(color))
            .tooltip(format!(
                "Apply to Audio   {}\n{hint}",
                if cfg!(target_os = "macos") {
                    "Cmd+Shift+Enter"
                } else {
                    "Ctrl+Shift+Enter"
                }
            ))
            .disabled(!enabled)
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                if host != window.window_handle() {
                    return;
                }
                let key = match event {
                    ClickEvent::Keyboard(event) => Some(event.button),
                    ClickEvent::Mouse(_) => None,
                    ClickEvent::Touch(_) => return,
                };
                if let Some((pressed, request)) =
                    view.apply.as_mut().and_then(|apply| apply.press.take())
                    && pressed == key
                {
                    cx.emit(request)
                }
            }));
        let action = div()
            .flex_none()
            .mr(unit(8.))
            // GPUI activates a focused button on release. Pin the body and
            // playback run at the start of either gesture, never on repeat.
            .capture_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                if event.is_held || host != window.window_handle() {
                    return;
                }
                let key = match event.keystroke.key.as_str() {
                    "enter" => Some(KeyboardButton::Enter),
                    "space" => Some(KeyboardButton::Space),
                    _ => None,
                };
                let press = key
                    .filter(|_| enabled && !event.keystroke.modifiers.modified())
                    .and_then(|key| {
                        view.capture_apply(false, window, cx)
                            .map(|r| (Some(key), r))
                    });
                if let Some(apply) = &mut view.apply {
                    apply.press = press;
                }
            }))
            .capture_any_mouse_down(
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Left && host == window.window_handle() {
                        let request = view.capture_apply(false, window, cx);
                        if let Some(apply) = &mut view.apply {
                            apply.press = request.map(|r| (None, r));
                        }
                    }
                }),
            )
            .child(button);
        let mut panel = panel.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(unit(4.))
                .bg(rgb(palette::SIDEBAR))
                .child(tabs.flex_1().min_w_0())
                .children((!badge.is_empty()).then(|| {
                    div()
                        .flex_none()
                        .blue_text(TextRole::Callout)
                        .debug_selector(move || selector.into())
                        .text_color(rgb(color))
                        .child(badge)
                }))
                .children((!matches!(apply.status, Status::NextPlay(_))).then_some(action)),
        );
        if matches!(apply.status, Status::NextPlay(_) | Status::Failed(_)) {
            panel = panel.child(
                div()
                    .id("orchestra-apply-reason")
                    .flex_none()
                    .max_h(unit(54.))
                    .overflow_y_scroll()
                    .px(unit(12.))
                    .py(unit(4.))
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(color))
                    .child(reason.to_owned()),
            );
        }
        let Some(input) = self
            .project
            .read(cx)
            .instrument_editor(InstrumentTab::Body)
            .cloned()
        else {
            return panel;
        };
        panel.capture_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            let m = event.keystroke.modifiers;
            let primary = if cfg!(target_os = "macos") {
                m.platform && !m.control
            } else {
                m.control && !m.platform
            };
            if primary
                && m.shift
                && !m.alt
                && event.keystroke.key == "enter"
                && host == window.window_handle()
                && input.focus_handle(cx).is_focused(window)
                && !input.read(cx).is_composing()
                && !input.read(cx).completion_menu_state().open
                && !window.has_active_dialog(cx)
            {
                cx.stop_propagation();
                window.prevent_default();
                if !event.is_held
                    && let Some(request) = view.capture_apply(true, window, cx)
                    && request.input == input.entity_id()
                {
                    cx.emit(request)
                }
            }
        }))
    }
}

fn presentation(status: &Status, busy: bool) -> (&'static str, &'static str, u32, &str) {
    match status {
        Status::Unavailable => (
            "",
            "",
            palette::MUTED,
            "Start eligible Score or Clip playback to apply this instrument.",
        ),
        Status::Loaded => (
            "",
            "",
            palette::MUTED,
            "Audio is using this instrument body.",
        ),
        Status::Modified => (
            "Modified",
            "orchestra-apply-modified",
            palette::PRIMARY,
            if busy {
                "Wait for the previous Apply to finish."
            } else {
                "Apply the edited body to future notes."
            },
        ),
        Status::Applying => (
            "Applying",
            "orchestra-apply-applying",
            palette::PRIMARY,
            "Waiting for the audio engine.",
        ),
        Status::Failed(reason) => ("Failed", "orchestra-apply-failed", palette::DANGER, reason),
        Status::NextPlay(reason) => (
            "Next Play",
            "orchestra-apply-next-play",
            palette::MUTED,
            reason,
        ),
    }
}

fn visible(owner: &Workbench, panel: PanelId, window: &Window, cx: &App) -> bool {
    if !owns_panel(owner, window, cx) {
        return false;
    }
    let rails = owner.rails.read(cx);
    let area = rails
        .host(panel)
        .map_or_else(|| owner.area.clone(), |(_, area)| area);
    let area = area.read(cx);
    !area.is_zoomed() || crate::workbench::score_panel::visible_tab(area, panel).is_some()
}

impl Workbench {
    pub(in crate::workbench) fn bind_orchestra_apply(
        view: &Entity<Orchestra>,
        player: &Entity<Player>,
        panel: PanelId,
        cx: &mut Context<Self>,
    ) -> Subscription {
        view.update(cx, |view, cx| {
            view.apply = Some(Apply {
                player: player.clone(),
                source: None,
                status: Status::Unavailable,
                busy: false,
                action_focus: cx.focus_handle(),
                press: None,
            });
            view.observe_body(cx);
            cx.observe(player, |view, _, cx| view.refresh_audio(cx))
                .detach();
            cx.observe(&view.project, |view, _, cx| view.observe_body(cx))
                .detach();
        });
        Self::subscribe_panel(
            view,
            panel,
            cx,
            move |owner, view, request: &Request, window, cx| {
                let Playback::Project(project) = &owner.playback else {
                    return;
                };
                let project = project.clone();
                if window.has_active_dialog(cx) {
                    return;
                }
                let editor = project.read(cx);
                if owner.orchestra.as_ref() != Some(view)
                    || view.read(cx).project != project
                    || !visible(owner, panel, window, cx)
                    || request.draft != editor.editor_revision()
                    || editor
                        .document()
                        .is_none_or(|doc| doc.revision() != request.revision)
                    || !request.current(editor, owner.player.read(cx), window, cx)
                {
                    return;
                }
                if owner.competing_project_draft(cx)
                    || owner.timeline_renaming(cx)
                    || editor.pending_except_orchestra_body(cx)
                {
                    files::alert(
                        "Apply or discard other pending edits before applying this instrument body to audio.",
                        window,
                        cx,
                    );
                    return;
                }
                if !owner.settle_project_text(window, cx) || window.has_active_dialog(cx) {
                    return;
                }
                let editor = project.read(cx);
                if !visible(owner, panel, window, cx)
                    || !request.current(editor, owner.player.read(cx), window, cx)
                    || editor
                        .row_of(&request.target)
                        .and_then(|row| row.text.as_deref())
                        != Some(request.text.as_str())
                {
                    return;
                }
                let result = owner.player.update(cx, |player, cx| {
                    let Some(doc) = project.read(cx).document() else {
                        return Ok(());
                    };
                    player.apply_orchestra(doc, &request.target, &request.text, &request.pass)?;
                    cx.notify();
                    Ok::<(), String>(())
                });
                if let Err(reason) = result {
                    files::alert(&reason, window, cx)
                }
            },
        )
    }
}
