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
                        && let Some(view) = owner.opcode_panel(key, cx)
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
                if owner.opcode_panel(key, cx).as_ref() != Some(view)
                    || !owner.active_panel(panel, cx)
                {
                    return;
                }
                match event {
                    OpcodeEvent::Select { rows, from }
                        if view.read(cx).accepts_selection(rows, from, window, cx)
                            && owner.settle_opcode_view(view, window, cx)
                            && owner.active_panel(panel, cx)
                            && owner.panel_window(panel, cx) == window.window_handle() =>
                    {
                        view.update(cx, |view, cx| view.select_rows(rows, window, cx));
                    }
                    OpcodeEvent::Commit { from }
                        if view.read(cx).accepts_commit(from, window, cx) =>
                    {
                        owner.settle_opcode_view(view, window, cx);
                    }
                    OpcodeEvent::Command { action, from }
                        if view.read(cx).accepts_command(action, from, window, cx) =>
                    {
                        if matches!(
                            action,
                            OpcodeCommand::Remove(_) | OpcodeCommand::RemoveMany(_)
                        ) {
                            owner.confirm_opcode_removal(key, action, from, window, cx);
                        } else {
                            owner.apply_opcode_list(view, action, from, window, cx);
                        }
                    }
                    _ => {}
                }
            }),
            Self::subscribe_main(cx, view, window, move |owner, view, event, window, cx| {
                if !matches!(event, OpcodeEvent::Changed)
                    || owner.opcode_panel(key, cx).as_ref() != Some(view)
                {
                    return;
                }
                let next = view.read(cx).dirty(cx);
                if pending != next {
                    pending = next;
                    if !next {
                        owner.sync_opcodes(window, cx);
                    }
                    owner.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    fn confirm_opcode_removal(
        &self,
        key: PanelKey,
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
            files::alert(
                "Apply or discard the pending UDO edit before removing a definition.",
                window,
                cx,
            );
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
        let host = window.window_handle();
        let project = project.downgrade();
        let view = view.downgrade();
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
                        let Some(pane) = owner.pane_for(key, cx) else {
                            return;
                        };
                        let panel = pane.entity_id().into();
                        if owner.opcode_panel(key, cx).as_ref() == Some(&view)
                            && owner.owns_project_window(window, cx)
                            && owner.active_panel(panel, cx)
                            && owner.panel_window(panel, cx) == host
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
            files::alert(
                "Apply or discard the pending UDO edit before changing the list or style.",
                window,
                cx,
            );
            return;
        }
        let Some(state) = view.read(cx).state() else {
            return;
        };
        let panel = view.read(cx);
        let Some(doc) = panel.document(cx) else {
            return;
        };
        let PreparedList { edit, select, cut } = match list_edit(
            state,
            action,
            from.add_anchor(state),
            doc,
            panel.instrument_target(),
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

    fn opcode_panel(&self, key: PanelKey, cx: &App) -> Option<Entity<OpcodePanel>> {
        match key {
            PanelKey::Opcodes => self.opcodes.clone(),
            PanelKey::Orchestra => Some(self.orchestra.as_ref()?.read(cx).opcodes.clone()),
            _ => None,
        }
    }

    fn opcode_views(
        &self,
        cx: &App,
    ) -> impl Iterator<Item = (PanelKey, Entity<OpcodePanel>)> + use<> {
        [PanelKey::Opcodes, PanelKey::Orchestra]
            .map(|key| self.opcode_panel(key, cx).map(|view| (key, view)))
            .into_iter()
            .flatten()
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
            .any(|(_, view)| view.read(cx).dirty(cx))
    }

    pub(super) fn sync_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, view) in self.opcode_views(cx) {
            self.in_view_window(key, window, cx, |window, cx| {
                view.update(cx, |view, cx| view.refresh(window, cx));
            });
        }
    }

    pub(super) fn cancel_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut drafts = self
            .opcode_views(cx)
            .filter(|(_, view)| view.read(cx).dirty(cx));
        let Some((key, view)) = drafts.next() else {
            return false;
        };
        if drafts.next().is_some() || view.read(cx).composing(cx) {
            return false;
        }
        self.in_view_window(key, window, cx, |window, cx| {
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
            .any(|(_, view)| &view != source && view.read(cx).dirty(cx))
        {
            files::alert(PENDING, window, cx);
            return false;
        }
        self.settle_opcodes(window, cx)
    }

    pub(super) fn settle_opcodes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut drafts = self
            .opcode_views(cx)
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
        let Some(pane) = self.pane_for(key, cx) else {
            return false;
        };
        let panel = pane.entity_id().into();
        let Some(operation) = self.opcode_operation(&view, patch.clone(), cx) else {
            return false;
        };
        if !self.run_prepared_project_command(operation.into(), EditOwner::Opcode, window, cx) {
            return false;
        }
        self.in_panel_window(panel, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.finish(&patch, window, cx));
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
                    style: ProjectOpcodeStyle::Modern,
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
