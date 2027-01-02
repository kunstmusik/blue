//! Workbench coordinates the UDO definition draft with the owning project's history.
use super::{
    EditOwner, Pane, PaneActivity, PanelKey, Playback, ProjectOperation, Workbench, files,
    opcodes::{OpcodeCommand, OpcodeEvent, OpcodePanel, OpcodeSelection},
};
use blue_data::project::{
    ArrangementEdit, ArrangementPatch, OpcodeDefinition, ProjectOpcodeDefinitionPatch,
    ProjectOpcodeEdit, ProjectOpcodeState, ProjectOpcodeStyle,
};
use gpui_kit::{component::dock::PanelId, *};

/// Where a UDO editor is shown.
#[derive(Clone)]
pub(super) enum OpcodeHost {
    Panel(PanelKey),
    Track(String),
}

pub(super) const PENDING: &str =
    "Finish the UDO edit or press Escape in its editor before applying another change.";

impl Workbench {
    pub(super) fn bind_opcodes(
        view: &Entity<OpcodePanel>,
        pane: &Entity<Pane>,
        key: PanelKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
        let panel = PanelId::from(pane.entity_id());
        let mut pending = false;
        [
            Self::subscribe_main(
                cx,
                pane,
                window,
                move |owner, _, active: &PaneActivity, window, cx| {
                    if !active.0
                        && let Some(view) = owner.opcode_panel(&OpcodeHost::Panel(key), cx)
                    {
                        owner.in_view_window(key, window, cx, |window, cx| {
                            view.update(cx, |panel, cx| {
                                panel.deactivate(cx);
                                panel.dismiss_preview(window, cx);
                            });
                        });
                    }
                },
            ),
            Self::subscribe_panel(view, panel, cx, move |owner, view, event, window, cx| {
                owner.opcode_event(&OpcodeHost::Panel(key), view, event, window, cx);
            }),
            Self::subscribe_main(cx, view, window, move |owner, view, event, window, cx| {
                if matches!(event, OpcodeEvent::Changed) {
                    let host = OpcodeHost::Panel(key);
                    owner.opcode_changed(&host, view.clone(), &mut pending, window, cx);
                }
            }),
        ]
    }

    pub(super) fn bind_track_opcodes(
        &mut self,
        view: &Entity<OpcodePanel>,
        track: String,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let host = OpcodeHost::Track(track);
        let changed = host.clone();
        let mut pending = false;
        [
            super::listeners::listen_in(cx, view, handle, move |owner, view, event, window, cx| {
                owner.opcode_event(&host, view, event, window, cx);
            }),
            Self::subscribe_main(cx, view, window, move |owner, view, event, window, cx| {
                if matches!(event, OpcodeEvent::Changed) {
                    owner.opcode_changed(&changed, view.clone(), &mut pending, window, cx);
                }
            }),
        ]
    }

    fn opcode_host_ready(&self, host: &OpcodeHost, window: &Window, cx: &App) -> bool {
        match host {
            OpcodeHost::Panel(key) => self.pane_for(*key, cx).is_some_and(|pane| {
                let panel = pane.entity_id().into();
                self.active_panel(panel, cx)
                    && self.panel_window(panel, cx) == window.window_handle()
            }),
            OpcodeHost::Track(track) => self.owns_track_instrument(track, window, cx),
        }
    }

    fn in_opcode_host<R>(
        &self,
        host: &OpcodeHost,
        window: &mut Window,
        cx: &mut App,
        update: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> Option<R> {
        match host {
            OpcodeHost::Panel(key) => self.in_view_window(*key, window, cx, update),
            OpcodeHost::Track(track) => {
                let handle = self.track_editors.handle(track)?;
                if handle == window.window_handle() {
                    Some(update(window, cx))
                } else {
                    handle.update(cx, |_, window, cx| update(window, cx)).ok()
                }
            }
        }
    }

    fn opcode_event(
        &mut self,
        host: &OpcodeHost,
        view: &Entity<OpcodePanel>,
        event: &OpcodeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opcode_panel(host, cx).as_ref() != Some(view)
            || !self.opcode_host_ready(host, window, cx)
        {
            return;
        }
        match event {
            OpcodeEvent::Typing(focus) if focus.is_focused(window) => {
                if let Some(from) = view.read(cx).command_scope(window, cx) {
                    self.schedule_opcode_edit(host, view, from, window, cx);
                }
            }
            OpcodeEvent::ContinueTyping(from) if view.read(cx).accepts_scope(from, window, cx) => {
                self.schedule_opcode_edit(host, view, from.as_ref().clone(), window, cx);
            }
            OpcodeEvent::Select { rows, from }
                if view.read(cx).accepts_selection(rows, from, window, cx)
                    && self.settle_opcode_view(view, window, cx)
                    && self.opcode_host_ready(host, window, cx) =>
            {
                view.update(cx, |view, cx| view.select_rows(rows, window, cx));
            }
            OpcodeEvent::Commit { from } if view.read(cx).accepts_commit(from, window, cx) => {
                self.settle_opcode_view(view, window, cx);
            }
            OpcodeEvent::Command { action, from }
                if view.read(cx).accepts_command(action, from, window, cx) =>
            {
                if matches!(
                    action,
                    OpcodeCommand::Remove(_) | OpcodeCommand::RemoveMany(_)
                ) {
                    self.confirm_opcode_removal(host, action, from, window, cx);
                } else {
                    self.apply_opcode_list(view, action, from, window, cx);
                }
            }
            _ => {}
        }
    }

    fn schedule_opcode_edit(
        &self,
        host: &OpcodeHost,
        view: &Entity<OpcodePanel>,
        from: OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let epoch = project.read(cx).prompt_epoch();
        let source = view.downgrade();
        let host = host.clone();
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(500));
        let task = cx.spawn_in(window, async move |weak, cx| {
            timer.await;
            _ = weak.update_in(cx, |owner, window, cx| {
                let Some(view) = source.upgrade() else { return };
                let Playback::Project(project) = &owner.playback else {
                    return;
                };
                if cx.active_window() != Some(window.window_handle())
                    || !owner.opcode_host_ready(&host, window, cx)
                    || owner.opcode_panel(&host, cx).as_ref() != Some(&view)
                    || project.read(cx).prompt_epoch() != epoch
                    || !project.read(cx).can_set_range(cx)
                    || view.read(cx).preview_visible()
                    || !view.read(cx).accepts_scope(&from, window, cx)
                    || owner
                        .opcode_views(cx)
                        .iter()
                        .any(|(_, other)| other != &view && other.read(cx).dirty(cx))
                {
                    return;
                }
                let Ok(Some(patch)) = view.read(cx).prepare_draft(cx) else {
                    return;
                };
                let Some(operation) = owner.opcode_operation(&view, patch.clone(), cx) else {
                    return;
                };
                if owner.run_automatic_project_command(
                    operation.into(),
                    EditOwner::Opcode,
                    window,
                    cx,
                ) {
                    view.update(cx, |panel, cx| panel.finish(&patch, true, window, cx));
                }
            });
        });
        view.update(cx, |panel, _| panel.typing = Some(task));
    }

    fn opcode_changed(
        &mut self,
        host: &OpcodeHost,
        view: Entity<OpcodePanel>,
        pending: &mut bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opcode_panel(host, cx).as_ref() != Some(&view) {
            return;
        }
        let next = view.read(cx).dirty(cx);
        if *pending != next {
            *pending = next;
            if !next {
                self.sync_opcodes(window, cx);
            }
            self.update_edited(window, cx);
            cx.notify();
        }
    }

    fn confirm_opcode_removal(
        &self,
        key: &OpcodeHost,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Playback::Project(project), Some(view)) = (&self.playback, self.opcode_panel(key, cx))
        else {
            return;
        };
        if self.opcode_draft(cx) {
            files::alert(PENDING, window, cx);
            return;
        }
        let Some(state) = view.read(cx).state() else {
            return;
        };
        let Some(title) = action.removal_title(state) else {
            return;
        };
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &title,
            Some("Remove the selected definitions from the project?"),
            &["Cancel", "Remove"],
            cx,
        );
        let answer = crate::file_dialog::panel_question(answer, window, cx);
        let host = window.window_handle();
        let project = project.downgrade();
        let view = view.downgrade();
        let key = key.clone();
        let from = from.clone();
        let action = action.clone();
        // Release the project prompt even if its detached window closed.
        cx.spawn(async move |shell, cx| {
            let remove = matches!(answer.await, Ok(1));
            cx.update(|cx| {
                let current = project
                    .update(cx, |p, cx| p.finish_prompt(snapshot, cx))
                    .unwrap_or(false);
                if !remove || !current {
                    return;
                }
                let _ = host.update(cx, |_, window, cx| {
                    let _ = shell.update(cx, |owner, cx| {
                        let Some(view) = view.upgrade() else { return };
                        if owner.opcode_panel(&key, cx).as_ref() == Some(&view)
                            && owner.owns_project_window(window, cx)
                            && owner.opcode_host_ready(&key, window, cx)
                            && window.window_handle() == host
                            && view.read(cx).accepts_command(&action, &from, window, cx)
                        {
                            owner.apply_opcode_list(&view, &action, &from, window, cx);
                        }
                    });
                });
            });
        })
        .detach();
    }

    fn apply_opcode_list(
        &mut self,
        view: &Entity<OpcodePanel>,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A rejected list operation must not publish a pending text edit or
        // consume the redo branch before the command has been validated.
        if self.opcode_draft(cx) {
            files::alert(PENDING, window, cx);
            return;
        }
        let Some(state) = view.read(cx).state() else {
            return;
        };
        let panel = view.read(cx);
        let Some(doc) = panel.document(cx) else {
            return;
        };
        let default_udo_style = crate::settings::default_udo_style(cx);
        let PreparedList { edit, select, cut } = match list_edit(
            state,
            action,
            from.add_anchor(state),
            doc,
            panel.instrument_target(),
            default_udo_style,
        ) {
            Ok(prepared) => prepared,
            Err(reason) => {
                files::alert(&reason.to_string(), window, cx);
                return;
            }
        };
        let inserted = match &edit {
            ProjectOpcodeEdit::Insert { definitions, .. } => definitions.len(),
            _ => 1,
        };
        let patch = ProjectOpcodeDefinitionPatch {
            document: state.document.clone(),
            revision: state.revision,
            edit,
        };
        let Some(operation) = self.opcode_operation(view, patch, cx) else {
            return;
        };
        if !self.run_prepared_project_command(operation.into(), EditOwner::Opcode, window, cx) {
            return;
        }
        if let Some(payload) = cut {
            payload.publish(cx);
        }
        if action.moves_group() {
            view.update(cx, |view, cx| view.reset_group_anchor(cx));
        }
        if let Some(index) = select {
            // Resolve the newly allocated keys from the committed list.
            view.update(cx, |view, cx| {
                view.select_edited_range(index, inserted, window, cx)
            });
        }
    }

    fn opcode_panel(&self, host: &OpcodeHost, cx: &App) -> Option<Entity<OpcodePanel>> {
        match host {
            OpcodeHost::Panel(PanelKey::Opcodes) => self.opcodes.clone(),
            OpcodeHost::Panel(PanelKey::Orchestra) => {
                Some(self.orchestra.as_ref()?.read(cx).opcodes.clone())
            }
            OpcodeHost::Panel(_) => None,
            OpcodeHost::Track(track) => {
                Some(self.track_instrument_view(track)?.read(cx).opcodes.clone())
            }
        }
    }

    fn opcode_views(&self, cx: &App) -> Vec<(OpcodeHost, Entity<OpcodePanel>)> {
        [PanelKey::Opcodes, PanelKey::Orchestra]
            .map(OpcodeHost::Panel)
            .into_iter()
            .chain(
                self.track_editors
                    .views()
                    .map(|(track, _)| OpcodeHost::Track(track.clone())),
            )
            .filter_map(|host| self.opcode_panel(&host, cx).map(|view| (host, view)))
            .collect()
    }

    fn opcode_operation(
        &self,
        view: &Entity<OpcodePanel>,
        patch: ProjectOpcodeDefinitionPatch,
        cx: &App,
    ) -> Option<ProjectOperation> {
        if self.opcodes.as_ref() == Some(view) {
            return Some(ProjectOperation::ProjectOpcodeDefinition(patch));
        }
        let target = view.read(cx).instrument_target()?.to_owned();
        Some(ProjectOperation::Arrangement(ArrangementPatch {
            document: patch.document,
            revision: patch.revision,
            op: ArrangementEdit::Opcode {
                target,
                edit: patch.edit,
            },
        }))
    }

    pub(super) fn opcode_draft(&self, cx: &App) -> bool {
        self.opcode_views(cx)
            .iter()
            .any(|(_, view)| view.read(cx).dirty(cx))
    }

    pub(super) fn sync_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, view) in self.opcode_views(cx) {
            self.in_opcode_host(&key, window, cx, |window, cx| {
                view.update(cx, |view, cx| view.refresh(window, cx));
            });
        }
    }

    pub(super) fn cancel_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut drafts = self
            .opcode_views(cx)
            .into_iter()
            .filter(|(_, view)| view.read(cx).dirty(cx));
        let Some((key, view)) = drafts.next() else {
            return false;
        };
        if drafts.next().is_some() || view.read(cx).composing(cx) {
            return false;
        }
        self.in_opcode_host(&key, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.cancel(window, cx))
        })
        .unwrap_or(false)
    }

    fn settle_opcode_view(
        &mut self,
        source: &Entity<OpcodePanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .opcode_views(cx)
            .iter()
            .any(|(_, view)| view != source && view.read(cx).dirty(cx))
        {
            files::alert(PENDING, window, cx);
            return false;
        }
        self.settle_opcodes(window, cx)
    }

    pub(super) fn settle_opcodes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut drafts = self
            .opcode_views(cx)
            .into_iter()
            .filter(|(_, view)| view.read(cx).dirty(cx));
        let Some((key, view)) = drafts.next() else {
            return true;
        };
        if drafts.next().is_some() {
            files::alert(PENDING, window, cx);
            return false;
        }
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        if !self.owns_project_window(window, cx) {
            return false;
        }
        if !project.read(cx).can_set_range(cx) {
            files::alert(
                "Finish the pending project edit or prompt before applying a UDO edit.",
                window,
                cx,
            );
            return false;
        }
        let patch = match view.read(cx).prepare_draft(cx) {
            Ok(Some(patch)) => patch,
            Ok(None) => return true,
            Err(reason) => {
                files::alert(reason, window, cx);
                return false;
            }
        };
        let Some(operation) = self.opcode_operation(&view, patch.clone(), cx) else {
            return false;
        };
        if !self.run_prepared_project_command(operation.into(), EditOwner::Opcode, window, cx) {
            return false;
        }
        self.in_opcode_host(&key, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.finish(&patch, false, window, cx));
        })
        .is_some()
    }
}

pub(super) struct PreparedList {
    pub edit: ProjectOpcodeEdit,
    pub select: Option<usize>,
    pub cut: Option<super::opcodes::Clipboard>,
}

pub(super) fn list_edit(
    state: &ProjectOpcodeState,
    action: &OpcodeCommand,
    add_anchor: Option<&str>,
    document: &blue_data::project::ProjectDocument,
    owner: Option<&str>,
    default_udo_style: ProjectOpcodeStyle,
) -> Result<PreparedList, blue_data::project::EditError> {
    use blue_data::project::EditError::{InvalidProjectOpcodePosition, MissingProjectOpcodeTarget};
    let slot = |id: &str| {
        state
            .opcodes
            .iter()
            .position(|row| row.id == id)
            .ok_or(MissingProjectOpcodeTarget)
    };
    let insert = |after: &Option<String>, definitions| {
        let index = match after {
            Some(id) => slot(id)? + 1,
            None => state.opcodes.len(),
        };
        Ok::<_, blue_data::project::EditError>((
            ProjectOpcodeEdit::Insert {
                after: after.clone(),
                definitions,
            },
            Some(index),
        ))
    };
    let mut cut = None;
    let (edit, select) = match action {
        OpcodeCommand::Insert { after, definitions } => insert(after, definitions.clone())?,
        OpcodeCommand::Paste { after, definition } => insert(
            after,
            vec![document.opcode_paste_definition(owner, definition)?],
        )?,
        OpcodeCommand::Add => {
            let index = match add_anchor {
                Some(id) => slot(id)? + 1,
                None => state.opcodes.len(),
            };
            (
                ProjectOpcodeEdit::Add {
                    style: default_udo_style,
                    after: add_anchor.map(str::to_owned),
                },
                Some(index),
            )
        }
        OpcodeCommand::Convert(id, style) => (
            ProjectOpcodeEdit::Convert {
                id: id.clone(),
                style: *style,
            },
            Some(slot(id)?),
        ),
        OpcodeCommand::Duplicate(id) => (
            ProjectOpcodeEdit::Duplicate { id: id.clone() },
            Some(slot(id)? + 1),
        ),
        OpcodeCommand::MoveUp(id) | OpcodeCommand::MoveDown(id) => {
            let from = slot(id)?;
            let to = if matches!(action, OpcodeCommand::MoveUp(_)) {
                from.checked_sub(1).ok_or(InvalidProjectOpcodePosition)?
            } else {
                (from + 1 < state.opcodes.len())
                    .then_some(from + 1)
                    .ok_or(InvalidProjectOpcodePosition)?
            };
            (ProjectOpcodeEdit::Move { id: id.clone(), to }, Some(to))
        }
        OpcodeCommand::MoveUpMany(ids) | OpcodeCommand::MoveDownMany(ids) => {
            use blue_data::project::ProjectOpcodeMoveDirection;
            let direction = if matches!(action, OpcodeCommand::MoveUpMany(_)) {
                ProjectOpcodeMoveDirection::Up
            } else {
                ProjectOpcodeMoveDirection::Down
            };
            (
                ProjectOpcodeEdit::MoveMany {
                    ids: ids.clone(),
                    direction,
                },
                None,
            )
        }
        OpcodeCommand::RemoveMany(ids) => {
            (ProjectOpcodeEdit::RemoveMany { ids: ids.clone() }, None)
        }
        OpcodeCommand::Cut(id) | OpcodeCommand::Remove(id) => {
            if matches!(action, OpcodeCommand::Cut(_)) {
                let definition = OpcodeDefinition::from(&state.opcodes[slot(id)?]);
                definition.validate()?;
                cut = Some(super::opcodes::Clipboard(definition));
            }
            (ProjectOpcodeEdit::Remove { id: id.clone() }, None)
        }
    };
    Ok(PreparedList { edit, select, cut })
}
