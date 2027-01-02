//! The detached view owns the indication and key scope. The Workbench owns
//! publication and cancels the request before releasing that view.
use super::{Orchestra, Playback, ProjectEditor, Workbench, frames, listeners};
use crate::{
    engine::{MachineApplyStatus as Status, Player},
    project::InstrumentTab,
    style::{BlueButton, BlueTypography, TextRole, palette, unit},
};
use gpui_kit::{
    assets::IconName,
    base::Tabs,
    component::{
        Disableable, Icon, WindowExt,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};

use std::{
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

struct Composition {
    token: Rc<()>,
    body: EntityId,
    changed: bool,
    _subscriptions: [Subscription; 2],
}

struct Body {
    input: EntityId,
    text: String,
    _watch: Subscription,
}

pub(in crate::workbench) struct Apply {
    project: Entity<ProjectEditor>,
    player: Entity<Player>,
    body: Option<Body>,
    status: Status,
    busy: bool,
    dismissed: bool,
    composition: Option<Composition>,
    action_focus: FocusHandle,
    press: Option<(Option<KeyboardButton>, Request)>,
}

pub(super) enum Request {
    Publish {
        input: EntityId,
        text: Option<String>,
        prompt: Option<u64>,
        editor_revision: u64,
        document_revision: u32,
        pass: Arc<AtomicBool>,
    },
    Output,
}

impl EventEmitter<Request> for Orchestra {}

fn enabled(status: &Status) -> bool {
    matches!(status, Status::Pending | Status::Failed(_))
}

impl Apply {
    fn ready(&self) -> bool {
        !self.busy && enabled(&self.status)
    }

    fn status(&self, track: &str, cx: &App) -> (Status, bool) {
        let project = self.project.read(cx);
        let committed = project.row_of(track).and_then(|row| row.text.as_deref());
        match (project.document(), committed, &self.body) {
            (Some(doc), Some(text), Some(body)) => self
                .player
                .read(cx)
                .track_draft_status(doc, track, text, &body.text),
            _ => (Status::Unavailable, false),
        }
    }
}

impl Orchestra {
    // Undo and discard can replace the input or refresh it without a user
    // Change event. Keep one observation per detached editor, never per tick.
    fn observe_track_body(&mut self, cx: &mut Context<Self>) {
        let (Some(apply), Some(track)) = (&mut self.track_apply, &self.track) else {
            return;
        };
        let input = apply
            .project
            .read(cx)
            .editor_of(track, InstrumentTab::Body)
            .cloned();
        if apply.body.as_ref().map(|b| b.input) != input.as_ref().map(|i| i.entity_id()) {
            apply.body = input.map(|editor| Body {
                input: editor.entity_id(),
                text: editor.read(cx).text().to_string(),
                _watch: cx.observe(&editor, |view, input, cx| {
                    let Some(body) = view.track_apply.as_mut().and_then(|a| a.body.as_mut()) else {
                        return;
                    };
                    if body.input != input.entity_id() {
                        return;
                    }
                    let editor = input.read(cx);
                    if !editor.is_composing() && editor.text() != body.text.as_str() {
                        body.text = editor.text().to_string();
                        view.refresh_apply(cx);
                    }
                }),
            });
        }
        self.refresh_apply(cx);
    }

    #[cfg(test)]
    pub(super) fn track_action_focus(&self) -> FocusHandle {
        self.track_apply.as_ref().unwrap().action_focus.clone()
    }

    pub(super) fn capture_track_apply(&self, window: &mut Window, cx: &mut App) -> Option<Request> {
        let apply = self.track_apply.as_ref()?;
        if !apply.ready() || apply.composition.is_some() || window.has_active_dialog(cx) {
            return None;
        }
        let project = apply.project.read(cx);
        if project.prompt_active() {
            return None;
        }
        let input = project.editor_of(self.track.as_ref()?, InstrumentTab::Body)?;
        let body = input.read(cx);
        Some(Request::Publish {
            input: input.entity_id(),
            // Only a preedit already active at press may finish after activation.
            text: (!body.is_composing()).then(|| body.text().to_string()),
            prompt: project.prompt_epoch(),
            editor_revision: project.editor_revision(),
            document_revision: project.document()?.revision(),
            pass: apply.player.read(cx).track_apply_run()?,
        })
    }

    fn request_track_apply(
        &mut self,
        mut request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(apply), Some(track)) = (&mut self.track_apply, &self.track) else {
            return;
        };
        if !apply.ready() || apply.composition.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let project = apply.project.read(cx);
        let Some(body) = project.editor_of(track, InstrumentTab::Body).cloned() else {
            return;
        };
        let Request::Publish {
            input,
            text,
            editor_revision,
            prompt,
            pass,
            ..
        } = &mut request
        else {
            return;
        };
        if body.entity_id() != *input
            || project.prompt_epoch() != *prompt
            || project.prompt_active()
            || project.editor_revision() != *editor_revision
            || !apply
                .player
                .read(cx)
                .track_apply_run()
                .is_some_and(|current| Arc::ptr_eq(&current, pass))
        {
            return;
        }
        if !body.read(cx).is_composing() {
            if text.is_some() {
                cx.emit(request);
            }
            return;
        }
        if text.is_some() {
            return;
        }
        // Kit reports one Change on commitment and none for a cancelled
        // preedit. Observe just this editor until unmark, then require exactly
        // that one draft change. Dropping the view or its pass drops the wait.
        *editor_revision += 1;
        let token = Rc::new(());
        let listener = token.clone();
        let change = cx.subscribe(
            &body,
            move |view, source, event: &gpui_kit::component::input::InputEvent, cx| {
                if matches!(event, gpui_kit::component::input::InputEvent::Change)
                    && !source.read(cx).is_composing()
                    && let Some(waiting) = view
                        .track_apply
                        .as_mut()
                        .and_then(|apply| apply.composition.as_mut())
                    && Rc::ptr_eq(&waiting.token, &listener)
                {
                    waiting.changed = true;
                }
            },
        );
        let mut waiting = Some((token.clone(), request));
        let unmark = cx.observe(&body, move |_, source, cx| {
            if source.read(cx).is_composing() {
                return;
            }
            let Some((token, mut request)) = waiting.take() else {
                return;
            };
            if let Request::Publish { text, .. } = &mut request {
                *text = Some(source.read(cx).text().to_string());
            }
            let owner = cx.weak_entity();
            cx.defer(move |cx| {
                _ = owner.update(cx, move |view, cx| {
                    let (Some(apply), Some(track)) = (&mut view.track_apply, &view.track) else {
                        return;
                    };
                    let Some(wait) = apply
                        .composition
                        .take_if(|wait| Rc::ptr_eq(&wait.token, &token))
                    else {
                        return;
                    };
                    if wait.changed
                        && apply.project.read(cx).editor_of(track, InstrumentTab::Body)
                            == Some(&source)
                        && !source.read(cx).is_composing()
                    {
                        cx.emit(request);
                    }
                });
            });
        });
        apply.composition = Some(Composition {
            token,
            body: body.entity_id(),
            changed: false,
            _subscriptions: [change, unmark],
        });
    }

    pub(super) fn cancel_track_apply(&mut self, cx: &mut App) {
        if let (Some(apply), Some(track)) = (self.track_apply.take(), &self.track) {
            apply.player.update(cx, |player, cx| {
                player.cancel_track_apply(track);
                cx.notify();
            });
        }
    }

    fn refresh_apply(&mut self, cx: &mut Context<Self>) {
        if let (Some(apply), Some(track)) = (&mut self.track_apply, &self.track) {
            let (next, busy) = apply.status(track, cx);
            if busy
                || !enabled(&next)
                || apply.composition.as_ref().is_some_and(|waiting| {
                    apply
                        .project
                        .read(cx)
                        .editor_of(track, InstrumentTab::Body)
                        .is_none_or(|body| body.entity_id() != waiting.body)
                })
            {
                apply.composition = None;
            }
            if next != apply.status || busy != apply.busy {
                apply.busy = busy;
                apply.status = next;
                apply.dismissed = false;
                cx.notify();
            }
        }
    }

    pub(in crate::workbench) fn track_apply_header(
        &self,
        panel: Div,
        tabs: Tabs,
        project: &ProjectEditor,
        active: InstrumentTab,
        cx: &Context<Self>,
    ) -> Div {
        let (Some(track), Some(apply)) = (&self.track, &self.track_apply) else {
            return panel.child(tabs);
        };
        let ready = apply.ready();
        let shortcut = if cfg!(target_os = "macos") {
            "Cmd+Shift+Enter"
        } else {
            "Ctrl+Shift+Enter"
        };
        let (badge, selector, color, message) = match &apply.status {
            Status::Applying => (
                "Applying",
                "track-apply-applying",
                palette::PRIMARY,
                "Waiting for the audio engine.",
            ),
            Status::Unavailable | Status::Current | Status::CurrentBusy | Status::Applied => {
                return panel.child(tabs);
            }
            Status::Pending | Status::PendingBusy => (
                "Modified",
                "track-apply-modified",
                palette::PRIMARY,
                if apply.busy {
                    "Wait for the previous Apply to finish."
                } else {
                    "Apply the edited body to future notes."
                },
            ),
            Status::Failed(reason) => (
                "Failed",
                "track-apply-failed",
                palette::DANGER,
                reason.as_str(),
            ),
            Status::NeedsPlay(reason) => (
                "Next Play",
                "track-apply-next-play",
                palette::MUTED,
                reason.as_str(),
            ),
            Status::Delayed(reason) => (
                "Applying",
                "track-apply-applying",
                palette::MUTED,
                reason.as_str(),
            ),
        };
        let control = Button::new("track-apply")
            .ghost()
            .compact()
            .flex_none()
            .debug_selector(|| "track-apply".into())
            .track_focus(&apply.action_focus)
            .accessibility_label("Apply to Audio")
            .w(unit(28.))
            .h(unit(28.))
            .icon(Icon::new(IconName::RefreshCw).size(unit(16.)))
            .text_color(rgb(color))
            .tooltip(format!("Apply to Audio   {shortcut}\n{message}"))
            .disabled(!ready)
            .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                let key = match event {
                    ClickEvent::Keyboard(event) => Some(event.button),
                    ClickEvent::Mouse(_) => None,
                    ClickEvent::Touch(_) => return,
                };
                if let Some((pressed, request)) = view
                    .track_apply
                    .as_mut()
                    .and_then(|apply| apply.press.take())
                    && pressed == key
                {
                    view.request_track_apply(request, window, cx);
                }
            }));
        // GPUI activates on release. Never retarget a held button or key repeat.
        let action = div()
            .mr(unit(8.))
            .capture_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.is_held {
                    return;
                }
                let key = match event.keystroke.key.as_str() {
                    "enter" => Some(KeyboardButton::Enter),
                    "space" => Some(KeyboardButton::Space),
                    _ => None,
                };
                let press = key
                    .filter(|_| !event.keystroke.modifiers.modified())
                    .and_then(|key| view.capture_track_apply(window, cx).map(|r| (Some(key), r)));
                if let Some(apply) = &mut view.track_apply {
                    apply.press = press;
                }
            }))
            .capture_any_mouse_down(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left {
                    let request = view.capture_track_apply(window, cx);
                    if let Some(apply) = &mut view.track_apply {
                        apply.press = request.map(|r| (None, r));
                    }
                }
            }))
            .child(control);
        let mut panel = panel.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .bg(rgb(palette::SIDEBAR))
                .gap(unit(4.))
                .child(tabs.flex_1().min_w_0())
                .children((!badge.is_empty()).then(|| {
                    div()
                        .flex_none()
                        .blue_text(TextRole::Callout)
                        .debug_selector(move || selector.into())
                        .text_color(rgb(color))
                        .child(badge)
                }))
                .child(action),
        );
        if !apply.dismissed
            && matches!(
                apply.status,
                Status::Failed(_) | Status::NeedsPlay(_) | Status::Delayed(_)
            )
        {
            panel = panel.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(unit(8.))
                    .px(unit(12.))
                    .py(unit(4.))
                    .debug_selector(|| "track-apply-message".into())
                    .blue_text(TextRole::Body)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(rgb(color))
                            .child(message.to_owned()),
                    )
                    .when(matches!(apply.status, Status::Failed(_)), |bar| {
                        bar.child(
                            Button::new("track-output")
                                .compact()
                                .blue_label("Open Csound Output")
                                .debug_selector(|| "track-output".into())
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Request::Output))),
                        )
                    })
                    .child(
                        Button::new("track-dismiss")
                            .compact()
                            .blue_label("Dismiss")
                            .debug_selector(|| "track-dismiss".into())
                            .on_click(cx.listener(|view, _, _, cx| {
                                if let Some(apply) = &mut view.track_apply {
                                    apply.dismissed = true;
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        if active == InstrumentTab::Body
            && let Some(input) = project.editor_of(track, active)
        {
            let input = input.clone();
            panel = panel.capture_key_down(cx.listener(
                move |view, event: &KeyDownEvent, window, cx| {
                    let m = event.keystroke.modifiers;
                    let primary = if cfg!(target_os = "macos") {
                        m.platform && !m.control
                    } else {
                        m.control && !m.platform
                    };
                    if event.keystroke.key == "enter"
                        && primary
                        && m.shift
                        && !m.alt
                        && input.focus_handle(cx).is_focused(window)
                        && !input.read(cx).is_composing()
                        && !input.read(cx).completion_menu_state().open
                    {
                        cx.stop_propagation();
                        window.prevent_default();
                        if ready
                            && !event.is_held
                            && let Some(request) = view.capture_track_apply(window, cx)
                        {
                            view.request_track_apply(request, window, cx);
                        }
                    }
                },
            ));
        }
        panel
    }
}

impl Workbench {
    pub(super) fn bind_track_apply(
        &self,
        view: &Entity<Orchestra>,
        handle: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let Playback::Project(project) = &self.playback else {
            return Vec::new();
        };
        let player = self.player.clone();
        view.update(cx, |view, cx| {
            if view.track.is_none() {
                return;
            }
            view.track_apply = Some(Apply {
                project: project.clone(),
                body: None,
                status: Status::Unavailable,
                busy: false,
                player: player.clone(),
                dismissed: false,
                composition: None,
                action_focus: cx.focus_handle(),
                press: None,
            });
            view.observe_track_body(cx);
            cx.notify();
        });
        let watched = view.clone();
        let editor = view.clone();
        vec![
            cx.observe(&player, move |_, _, cx| {
                watched.update(cx, |view, cx| view.refresh_apply(cx));
            }),
            cx.observe(project, move |_, _, cx| {
                editor.update(cx, |view, cx| view.observe_track_body(cx));
            }),
            listeners::listen_in(
                cx,
                view,
                handle,
                |this, view, request: &Request, window, cx| {
                    let Some(track) = view.read(cx).track.clone() else {
                        return;
                    };
                    if !this.owns_track_instrument(&track, window, cx)
                        || this.track_instrument_view(&track) != Some(view)
                    {
                        return;
                    }
                    let Request::Publish {
                        prompt,
                        input,
                        text,
                        editor_revision,
                        document_revision,
                        pass,
                    } = request
                    else {
                        let (owner, main, sender) =
                            (cx.weak_entity(), this.main_window, view.entity_id());
                        cx.defer(move |cx| {
                            _ = frames::with_main(&owner, main, cx, |this, win, cx| {
                                if this
                                    .track_instrument_view(&track)
                                    .is_some_and(|v| v.entity_id() == sender)
                                {
                                    this.show_output(win, cx);
                                }
                            });
                        });
                        return;
                    };
                    let Playback::Project(project) = &this.playback else {
                        return;
                    };
                    let project = project.clone();
                    let current = |this: &Self, cx: &App| {
                        let Some(doc) = project.read(cx).document() else {
                            return false;
                        };
                        let player = this.player.read(cx);
                        player
                            .track_apply_run()
                            .is_some_and(|token| Arc::ptr_eq(&token, pass))
                            && this.track_editors.open.get(&track).is_some_and(|slot| {
                                &slot.view == view
                                    && slot.revision == doc.track_instrument_revision(&track)
                            })
                            && text.as_deref().is_some_and(|visible| {
                                let Some(committed) =
                                    doc.track_instrument_target(&track).and_then(|t| t.text)
                                else {
                                    return false;
                                };
                                let (status, busy) =
                                    player.track_draft_status(doc, &track, &committed, visible);
                                !busy && enabled(&status)
                            })
                    };
                    if window.has_active_dialog(cx)
                        || project.read(cx).prompt_epoch() != *prompt
                        || project
                            .read(cx)
                            .editor_of(&track, InstrumentTab::Body)
                            .is_none_or(|body| {
                                body.entity_id() != *input
                                    || text
                                        .as_ref()
                                        .is_none_or(|text| body.read(cx).text() != text.as_str())
                            })
                        || project.read(cx).editor_revision() != *editor_revision
                        || project
                            .read(cx)
                            .document()
                            .is_none_or(|doc| doc.revision() != *document_revision)
                        || !project.read(cx).can_prepare_edit()
                        || project.read(cx).project_code_composing(cx)
                        || !current(this, cx)
                    {
                        return;
                    }
                    if this.competing_project_draft(cx)
                        || this.timeline_renaming(cx)
                        || project.read(cx).pending_except_track_body(Some(&track), cx)
                    {
                        super::super::files::alert(
                            "Apply or discard the other pending edits before applying this Track body to audio.",
                            window,
                            cx,
                        );
                        return;
                    }
                    let Some(body) = project.read(cx).editor_of(&track, InstrumentTab::Body) else {
                        return;
                    };
                    let intended = body.read(cx).text().clone();
                    if !this.settle_project_text(window, cx)
                        || window.has_active_dialog(cx)
                        || project.read(cx).prompt_epoch() != *prompt
                        || !current(this, cx)
                    {
                        return;
                    }
                    let committed = project
                        .read(cx)
                        .document()
                        .and_then(|doc| doc.track_instrument_target(&track))
                        .and_then(|row| row.text);
                    if committed.as_deref().is_none_or(|text| intended != text) {
                        super::super::files::alert(
                            "The Track body changed. Check the current code before applying again.",
                            window,
                            cx,
                        );
                        return;
                    }
                    this.player.update(cx, |player, cx| {
                        if let Some(doc) = project.read(cx).document() {
                            player.apply_track_body(doc, &track);
                            cx.notify();
                        }
                    });
                },
            ),
        ]
    }
}
