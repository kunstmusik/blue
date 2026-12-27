//! An input belongs to one presentation and document revision. The workbench
//! settles it synchronously before Save or another command. Enter and blur
//! carry the input identity so a late event cannot finish its replacement.
use super::{EditOwner, MixerPanel, PanelKey, Request, Workbench, inserts::Scope};
use blue_data::project::{MixerEdit, ProjectOperation};
use gpui_kit::{
    component::input::{AnyInputState, InputEvent, InputState, TextareaState},
    *,
};

pub(in crate::workbench) struct FinishDraft(pub(in crate::workbench) EntityId);
impl EventEmitter<FinishDraft> for MixerPanel {}

pub(super) struct MixerDraft {
    scope: Scope,
    pub(super) input: AnyInputState,
    input_id: EntityId,
    pub(super) kind: Field,
    _events: Subscription,
    _keys: Option<Subscription>,
}

pub(super) enum Field {
    ExtraRenderTime,
    Level {
        target: String,
        original: f64,
    },
    SubchannelRename {
        target: String,
        original: String,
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
        match &self.input {
            AnyInputState::Input(input) => input.read(cx).is_composing(),
            AnyInputState::Textarea(input) => input.read(cx).is_composing(),
            _ => false,
        }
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
    pub(super) fn draft_id(&self) -> Option<EntityId> {
        self.draft.as_ref().map(|draft| draft.input_id)
    }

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
        self.cancel_slider_drag(cx);
        self.status = None;
        self.mount_field(scope.clone(), kind, value.into(), window, cx);
    }

    fn mount_field(
        &mut self,
        scope: Scope,
        kind: Field,
        value: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on_blur = !matches!(kind, Field::GroupRename { .. });
        let (input, input_id, events) = if matches!(kind, Field::SubchannelRename { .. }) {
            // The ordinary single-line input removes tabs and line breaks
            // from legacy names, even when the user submits them unchanged.
            let input = cx.new(|cx| {
                let mut field = TextareaState::new(window, cx)
                    .rows(1)
                    .soft_wrap(false)
                    .submit_on_enter(true)
                    .default_value(value);
                field.set_scrollbar_renderer(Some(std::rc::Rc::new(|_, _, _| {
                    div().into_any_element()
                })));
                field
            });
            input.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(window, cx);
            });
            let events = Self::field_events(&input, on_blur, window, cx);
            let id = input.entity_id();
            (AnyInputState::Textarea(input), id, events)
        } else {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
            input.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(window, cx);
            });
            let events = Self::field_events(&input, on_blur, window, cx);
            let id = input.entity_id();
            (AnyInputState::Input(input), id, events)
        };
        let keys = input.as_textarea().map(|_| {
            let panel = cx.weak_entity();
            cx.intercept_keystrokes(move |event, window, cx| {
                let mods = event.keystroke.modifiers;
                let key = event.keystroke.key.as_str();
                if mods.platform || mods.control || mods.alt || !matches!(key, "tab" | "enter") {
                    return;
                }
                _ = panel.update(cx, |panel, cx| {
                    let Some(draft) = &panel.draft else { return };
                    if draft.input_id != input_id
                        || !draft.input.focus_handle(cx).is_focused(window)
                        || !draft.scope.current(panel, window, cx)
                    {
                        return;
                    }
                    if draft.is_composing(cx) {
                        if key == "tab" || mods.shift {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    cx.stop_propagation();
                    match key {
                        "tab" if mods.shift => window.focus_prev(cx),
                        "tab" => window.focus_next(cx),
                        _ => panel.confirm(input_id, window, cx),
                    }
                });
            })
        });
        self.draft = Some(MixerDraft {
            scope,
            input,
            input_id,
            kind,
            _events: events,
            _keys: keys,
        });
        cx.notify();
    }

    fn field_events<T: EventEmitter<InputEvent> + 'static>(
        input: &Entity<T>,
        on_blur: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        crate::workbench::listeners::listen(
            cx,
            input,
            window,
            move |panel, input, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. })
                    || (on_blur && matches!(event, InputEvent::Blur))
                {
                    panel.confirm(input.entity_id(), window, cx);
                }
            },
        )
    }

    // Kit can switch tabs before blur, including after rejected publication.
    // Retain the value while hidden. Reopen with a fresh input identity so a
    // delayed event from the old host cannot submit the recovered text.
    pub(super) fn resume_field(&self, cx: &mut Context<Self>) {
        let (Some(host), Some(_)) = (self.host, &self.draft) else {
            return;
        };
        let view = cx.weak_entity();
        let presentation = self.presentation;
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                _ = view.update(cx, |panel, cx| {
                    if presentation != panel.presentation || !panel.owns_panel(window, cx) {
                        return;
                    }
                    let Some(scope) = Scope::new(panel, window, cx) else {
                        return;
                    };
                    if !scope.current(panel, window, cx) {
                        return;
                    }
                    let Some(draft) = panel.draft.take() else {
                        return;
                    };
                    if panel
                        .state
                        .as_ref()
                        .is_some_and(|s| draft.same_stamp(&s.stamp))
                    {
                        panel.mount_field(scope, draft.kind, draft.input.value(cx), window, cx);
                    }
                });
            });
        });
    }

    /// Opening a popup will blur the input. Finish that edit before capturing
    /// the popup's revision or the delayed blur could invalidate every choice.
    pub(super) fn prepare_popup(
        view: &Entity<Self>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Scope> {
        if !scope.current(view.read(cx), window, cx) {
            return None;
        }
        if view.read(cx).draft.is_some() {
            let owner = view.read(cx).owner.clone();
            if !owner
                .update(cx, |owner, cx| owner.settle_mixer(None, window, cx))
                .ok()?
            {
                return None;
            }
            view.update(cx, |panel, cx| panel.refresh(cx));
        }
        Scope::new(view.read(cx), window, cx)
    }

    pub(super) fn confirm(&self, input: EntityId, window: &Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && draft.input_id == input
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
                let focus = match &draft.kind {
                    Field::SubchannelRename { target, .. } => self
                        .routing
                        .strips
                        .get(target)
                        .map(|strip| &strip.name)
                        .unwrap_or(&self.focus),
                    _ => &self.focus,
                };
                window.focus(focus, cx);
            }
            self.status = None;
            cx.notify();
        }
    }

    fn prepare_draft(
        &mut self,
        previewing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<ProjectOperation>, ()> {
        let draft = self.draft.as_ref().ok_or(())?;
        if !draft.scope.matches_host(self, window, cx) || draft.is_composing(cx) {
            return Err(());
        }
        let text = draft.input.value(cx);
        let op = match &draft.kind {
            Field::Level { target, original } => {
                match super::number::parse_level(&text, *original) {
                    Ok(Some(level)) => MixerEdit::SetChannelLevel {
                        target: target.clone(),
                        level,
                    },
                    Ok(None) => return Ok(None),
                    Err(message) => {
                        if !previewing {
                            self.cancel_draft(window, cx);
                        }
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
                    if !previewing {
                        self.cancel_draft(window, cx);
                    }
                    self.status = Some("Enter a finite nonnegative number of beats.".into());
                    cx.notify();
                    return Err(());
                };
                MixerEdit::SetExtraRenderTime { beats }
            }
            Field::SubchannelRename { target, original } => {
                if text.as_ref() == original {
                    return Ok(None);
                }
                MixerEdit::RenameSubchannel {
                    target: target.clone(),
                    name: text.to_string(),
                }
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
        let panel = view.read(cx);
        if confirm.is_none()
            && (panel.send_dialog.is_some()
                || panel.level_drag.is_some()
                || panel.pan_drag.is_some())
        {
            view.update(cx, |panel, cx| {
                panel.cancel_slider_drag(cx);
                panel.cancel_send_amount(cx);
            });
        }
        let Some(draft) = &view.read(cx).draft else {
            return confirm.is_none();
        };
        if let Some(input) = confirm {
            if input != draft.input_id {
                return false;
            }
        } else if matches!(draft.kind, Field::GroupRename { .. }) {
            // A dialog requires explicit confirmation, even on Save.
            return false;
        }
        if draft.is_composing(cx) {
            return false;
        }
        let scope = draft.scope.clone();
        let Some(pane) = self.pane_for(PanelKey::Mixer, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        if !self.mixer_scope_current(id, &view, &scope, window, cx)
            || !self.project_accepts_editor_edits(window, cx)
            || !self.allow_publication(EditOwner::MixerField, window, cx)
        {
            return false;
        }
        // Blur and an outside press can both request settlement. Keep a
        // rejected preview draft alive through both attempts so the second
        // one cannot silently dismiss the panel.
        let previewing = self.rails.read(cx).active(id).is_some();
        let Some(Ok(op)) = self.in_panel_window(id, window, cx, |w, cx| {
            view.update(cx, |panel, cx| panel.prepare_draft(previewing, w, cx))
        }) else {
            return false;
        };
        if let Some(op) = op
            && !self.run_prepared_project_command(op.into(), EditOwner::MixerField, window, cx)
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
    pub(super) fn prepare_mixer_request(
        &mut self,
        request: &Request,
        view: &Entity<MixerPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Request> {
        if request.input != view.read(cx).draft_id()
            || !self.project_accepts_editor_edits(window, cx)
        {
            return None;
        }
        let mut request = request.clone();
        if request.input.is_some() {
            if !self.settle_mixer(None, window, cx) {
                return None;
            }
            request
                .scope
                .advance_after_draft(view.read(cx).stamp(cx)?)?;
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
    pub(in crate::workbench) fn test_start_render_time(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scope = Scope::new(self, window, cx).unwrap();
        self.start_extra_render_time_draft(&scope, window, cx);
    }

    pub(in crate::workbench) fn test_set_composing(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = &self.draft {
            match &draft.input {
                AnyInputState::Input(input) => input.update(cx, |state, cx| {
                    state.replace_and_mark_text_in_range(None, value, None, window, cx)
                }),
                AnyInputState::Textarea(input) => input.update(cx, |state, cx| {
                    state.replace_and_mark_text_in_range(None, value, None, window, cx)
                }),
                _ => unreachable!(),
            }
        }
    }

    pub(in crate::workbench) fn test_invalidate_presentation(&mut self, cx: &mut Context<Self>) {
        self.presentation_changed(None, cx);
    }
}
