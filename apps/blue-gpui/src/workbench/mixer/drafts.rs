//! An input belongs to one presentation and document revision. The workbench
//! settles it synchronously before Save or another command. Enter and blur
//! carry the input identity so a late event cannot finish its replacement.
use super::{MixerPanel, PanelKey, Request, Workbench, inserts::Scope};
use blue_data::project::{MixerEdit, ProjectOperation};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};

pub(in crate::workbench) struct FinishDraft(pub(in crate::workbench) EntityId);
impl EventEmitter<FinishDraft> for MixerPanel {}

pub(super) struct MixerDraft {
    scope: Scope,
    pub(super) input: Entity<InputState>,
    pub(super) kind: Field,
    _events: Subscription,
}

pub(super) enum Field {
    ExtraRenderTime,
    Level {
        target: String,
        original: f64,
    },
    GroupRename {
        association: String,
        error: Option<String>,
        cancel: FocusHandle,
        ok: FocusHandle,
    },
}

impl MixerDraft {
    pub(super) fn is_composing(&self, cx: &App) -> bool {
        self.input.read(cx).is_composing()
    }

    pub(super) fn same_stamp(&self, stamp: &super::Stamp) -> bool {
        self.scope.same_stamp(stamp)
    }

    pub(super) fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &mut App) {
        let Field::GroupRename { cancel, ok, .. } = &self.kind else {
            return;
        };
        let input = self.input.focus_handle(cx);
        let stops = [&input, cancel, ok];
        let current = stops.iter().position(|f| f.is_focused(window)).unwrap_or(0);
        window.focus(stops[(current + if reverse { 2 } else { 1 }) % 3], cx);
    }
}

impl MixerPanel {
    pub(super) fn start_extra_render_time_draft(
        &mut self,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &self.state else { return };
        let value = format_beats(state.mixer.extra_render_time);
        self.start_draft(scope, Field::ExtraRenderTime, value, window, cx);
    }

    pub(super) fn start_group_rename_draft(
        &mut self,
        scope: &Scope,
        association: String,
        current_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = Field::GroupRename {
            association,
            error: None,
            cancel: cx.focus_handle().tab_stop(true),
            ok: cx.focus_handle().tab_stop(true),
        };
        self.start_draft(scope, field, current_name, window, cx);
    }

    pub(super) fn start_draft(
        &mut self,
        scope: &Scope,
        kind: Field,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return;
        }
        if self
            .owner
            .upgrade()
            .is_some_and(|owner| owner.read(cx).timeline_renaming(cx))
        {
            self.status = Some("Finish the Score rename or press Escape first.".into());
            cx.notify();
            return;
        }
        if self.draft.is_some() {
            self.status = Some("Finish the Mixer edit or press Escape first.".into());
            cx.notify();
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        self.cancel_slider_drag(cx);
        let on_blur = !matches!(kind, Field::GroupRename { .. });
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |panel, input, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. })
                    || (on_blur && matches!(event, InputEvent::Blur))
                {
                    panel.confirm(input.entity_id(), window, cx);
                }
            },
        );
        self.status = None;
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.draft = Some(MixerDraft {
            scope: scope.clone(),
            input,
            kind,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn confirm(&self, input: EntityId, window: &Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && draft.input.entity_id() == input
            && !draft.is_composing(cx)
            && draft.scope.current(self, window, cx)
            && !self.project.read(cx).prompt_active()
        {
            cx.emit(FinishDraft(input));
        }
    }

    pub(super) fn cancel_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft.take() {
            if matches!(draft.kind, Field::GroupRename { .. })
                || draft.input.focus_handle(cx).is_focused(window)
            {
                window.focus(&self.focus, cx);
            }
            self.status = None;
            cx.notify();
        }
    }

    fn prepare_draft(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<ProjectOperation>, ()> {
        let draft = self.draft.as_ref().ok_or(())?;
        if !draft.scope.matches_host(self, window, cx) || draft.is_composing(cx) {
            return Err(());
        }
        let text = draft.input.read(cx).value();
        let op = match &draft.kind {
            Field::Level { target, original } => {
                match super::number::parse_level(&text, *original) {
                    Ok(Some(level)) => MixerEdit::SetChannelLevel {
                        target: target.clone(),
                        level,
                    },
                    Ok(None) => return Ok(None),
                    Err(message) => {
                        self.cancel_draft(window, cx);
                        self.status = Some(message.into());
                        cx.notify();
                        return Err(());
                    }
                }
            }
            Field::ExtraRenderTime => {
                let Some(beats) = text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
                else {
                    self.cancel_draft(window, cx);
                    self.status = Some("Enter a finite nonnegative number of beats.".into());
                    cx.notify();
                    return Err(());
                };
                MixerEdit::SetExtraRenderTime { beats }
            }
            Field::GroupRename { association, .. } => {
                if matches!(
                    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'),
                    "" | "null"
                ) {
                    if let Some(MixerDraft {
                        kind: Field::GroupRename { error, .. },
                        ..
                    }) = self.draft.as_mut()
                    {
                        *error = Some("Enter a nonempty group name other than \"null\".".into());
                    }
                    cx.notify();
                    return Err(());
                }
                MixerEdit::RenameGroup {
                    association: association.clone(),
                    name: text.to_string(),
                }
            }
        };
        Ok(Some(draft.scope.operation(op)))
    }
}

impl Workbench {
    pub(in crate::workbench) fn mixer_editing(&self, cx: &App) -> bool {
        self.mixer
            .as_ref()
            .is_some_and(|view| view.read(cx).draft.is_some())
    }

    pub(in crate::workbench) fn settle_mixer(
        &mut self,
        confirm: Option<EntityId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = self.mixer.clone() else {
            return true;
        };
        let Some(draft) = &view.read(cx).draft else {
            return true;
        };
        if let Some(input) = confirm {
            if input != draft.input.entity_id() {
                return false;
            }
        } else if matches!(draft.kind, Field::GroupRename { .. }) {
            // A dialog requires explicit confirmation, even on Save.
            return false;
        }
        if draft.is_composing(cx)
            || !self.ready_for_arrangement(window, cx)
            || !self.allow_publication(
                Some(crate::workbench::PreparedField::Mixer),
                false,
                window,
                cx,
            )
        {
            return false;
        }
        let Some(pane) = self.pane_for(PanelKey::Mixer, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        if !self.active_panel(id, cx) {
            return false;
        }
        let Some(Ok(op)) = self.in_panel_window(id, window, cx, |w, cx| {
            view.update(cx, |panel, cx| panel.prepare_draft(w, cx))
        }) else {
            return false;
        };
        if let Some(op) = op
            && !self.run_prepared_project_command(
                op.into(),
                Some(crate::workbench::PreparedField::Mixer),
                window,
                cx,
            )
        {
            return false;
        }
        self.in_panel_window(id, window, cx, |w, cx| {
            view.update(cx, |panel, cx| panel.cancel_draft(w, cx));
        });
        true
    }

    // A Kit button keeps focus on the input. Validate its original request
    // first. Only our own synchronous numeric edit can advance the stamp here.
    pub(in crate::workbench) fn prepare_mixer_request(
        &mut self,
        request: &Request,
        view: &Entity<MixerPanel>,
        host: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Request> {
        if !request.current(view.read(cx), host, cx) || !self.ready_for_arrangement(window, cx) {
            return None;
        }
        let mut request = request.clone();
        if self.mixer_editing(cx) {
            if !self.settle_mixer(None, window, cx) {
                return None;
            }
            if !request.media_current(view.read(cx), cx) {
                return None;
            }
            let ProjectOperation::Mixer(patch) = &mut request.op else {
                return None;
            };
            let stamp = view.read(cx).stamp(cx)?;
            if stamp.document != patch.document {
                return None;
            }
            patch.revision = stamp.revision;
        }
        Some(request)
    }
}

pub(super) fn format_beats(beats: f64) -> String {
    if beats == 0.0 {
        "0".into()
    } else {
        beats.to_string()
    }
}

#[cfg(test)]
impl MixerPanel {
    pub(in crate::workbench) fn test_set_composing(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = &self.draft {
            draft.input.update(cx, |state, cx| {
                state.replace_and_mark_text_in_range(None, value, None, window, cx);
            });
        }
    }

    pub(in crate::workbench) fn test_invalidate_presentation(&mut self, cx: &mut Context<Self>) {
        self.presentation_changed(None, cx);
    }
}
