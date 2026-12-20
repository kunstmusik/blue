//! Workbench coordinates the UDO definition draft with the owning project's history.
use super::{
    EditOwner, Pane, PaneActivity, PanelKey, Playback, ProjectOperation, Workbench, files,
    opcodes::{OpcodeCommand, OpcodeEvent, OpcodePanel, OpcodeSelection},
};
use blue_data::project::{
    ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit, ProjectOpcodeState, ProjectOpcodeStyle,
};
use gpui_kit::{component::dock::PanelId, *};

pub(super) const PENDING: &str =
    "Finish the UDO edit or press Escape in its editor before applying another change.";

impl Workbench {
    pub(super) fn bind_opcodes(
        view: &Entity<OpcodePanel>,
        pane: &Entity<Pane>,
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
                |owner, _, active: &PaneActivity, window, cx| {
                    if !active.0
                        && let Some(view) = &owner.opcodes
                    {
                        owner.in_view_window(PanelKey::Opcodes, window, cx, |window, cx| {
                            view.update(cx, |panel, cx| {
                                panel.deactivate(cx);
                                panel.dismiss_preview(window, cx);
                            });
                        });
                    }
                },
            ),
            Self::subscribe_panel(view, panel, cx, move |owner, view, event, window, cx| {
                if owner.opcodes.as_ref() != Some(view) || !owner.active_panel(panel, cx) {
                    return;
                }
                match event {
                    OpcodeEvent::Select { id, from }
                        if view.read(cx).accepts_selection(id, from, window, cx)
                            && owner.settle_opcodes(window, cx)
                            && owner.active_panel(panel, cx)
                            && owner.panel_window(panel, cx) == window.window_handle() =>
                    {
                        view.update(cx, |view, cx| view.select(id, window, cx));
                    }
                    OpcodeEvent::Commit { from }
                        if view.read(cx).accepts_commit(from, window, cx) =>
                    {
                        owner.settle_opcodes(window, cx);
                    }
                    OpcodeEvent::Command { action, from }
                        if view.read(cx).accepts_command(action, from, window, cx) =>
                    {
                        if matches!(action, OpcodeCommand::Remove(_)) {
                            owner.confirm_opcode_removal(action, from, window, cx);
                        } else {
                            owner.apply_opcode_list(view, action, from, window, cx);
                        }
                    }
                    _ => {}
                }
            }),
            Self::subscribe_main(cx, view, window, move |owner, view, event, window, cx| {
                if !matches!(event, OpcodeEvent::Changed) || owner.opcodes.as_ref() != Some(view) {
                    return;
                }
                let next = owner.opcode_draft(cx);
                if pending != next {
                    pending = next;
                    owner.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    fn confirm_opcode_removal(
        &self,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Playback::Project(project), Some(view), OpcodeCommand::Remove(id)) =
            (&self.playback, &self.opcodes, action)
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
        let Some(row) = state.opcodes.iter().find(|item| &item.id == id) else {
            return;
        };
        let title = format!(
            "Remove {} ({}, {} → {})?",
            row.name, row.style, row.inputs, row.out_types
        );
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &title,
            Some("Remove this definition from the project?"),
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
                        let Some(pane) = owner.pane_for(PanelKey::Opcodes, cx) else {
                            return;
                        };
                        let panel = pane.entity_id().into();
                        if owner.opcodes.as_ref() == Some(&view)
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
        // Converting replaces both the body and the declaration. Keep an
        // unapplied draft and the redo branch intact if conversion is unsafe.
        if matches!(action, OpcodeCommand::Convert(..)) && self.opcode_draft(cx) {
            files::alert(
                "Apply or discard the pending UDO edit before changing style.",
                window,
                cx,
            );
            return;
        }
        if !self.settle_opcodes(window, cx) || self.opcode_draft(cx) {
            return;
        }
        let Some(state) = view.read(cx).state() else {
            return;
        };
        let Some((edit, select)) = list_edit(state, action, from.selected_key()) else {
            return;
        };
        let patch = ProjectOpcodeDefinitionPatch {
            document: state.document.clone(),
            revision: state.revision,
            edit,
        };
        if self.run_prepared_project_command(
            ProjectOperation::ProjectOpcodeDefinition(patch).into(),
            EditOwner::Opcode,
            window,
            cx,
        ) && let Some(index) = select
        {
            // Resolve an insertion's newly allocated key from the committed list.
            view.update(cx, |view, cx| {
                if let Some(row) = view.state().and_then(|s| s.opcodes.get(index)) {
                    let id = row.id.clone();
                    view.select(&id, window, cx);
                }
            });
        }
    }

    pub(super) fn opcode_draft(&self, cx: &App) -> bool {
        self.opcodes
            .as_ref()
            .is_some_and(|view| view.read(cx).dirty(cx))
    }

    pub(super) fn sync_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.opcodes {
            self.in_view_window(PanelKey::Opcodes, window, cx, |window, cx| {
                view.update(cx, |view, cx| view.refresh(window, cx));
            });
        }
    }

    pub(super) fn cancel_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = &self.opcodes else {
            return false;
        };
        if view.read(cx).composing(cx) {
            return false;
        }
        self.in_view_window(PanelKey::Opcodes, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.cancel(window, cx))
        })
        .unwrap_or(false)
    }

    pub(super) fn settle_opcodes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.opcodes.clone().filter(|_| self.opcode_draft(cx)) else {
            return true;
        };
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
        let Some(pane) = self.pane_for(PanelKey::Opcodes, cx) else {
            return false;
        };
        let panel = pane.entity_id().into();
        if !self.run_prepared_project_command(
            ProjectOperation::ProjectOpcodeDefinition(patch.clone()).into(),
            EditOwner::Opcode,
            window,
            cx,
        ) {
            return false;
        }
        self.in_panel_window(panel, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.finish(&patch, window, cx));
        })
        .is_some()
    }
}

fn list_edit(
    state: &ProjectOpcodeState,
    action: &OpcodeCommand,
    selected: Option<&str>,
) -> Option<(ProjectOpcodeEdit, Option<usize>)> {
    let slot = |id: &str| state.opcodes.iter().position(|row| row.id == id);
    Some(match action {
        OpcodeCommand::Add => {
            let index = match selected {
                Some(id) => slot(id)? + 1,
                None => state.opcodes.len(),
            };
            (
                ProjectOpcodeEdit::Add {
                    style: ProjectOpcodeStyle::Modern,
                    after: selected.map(str::to_owned),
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
                from.checked_sub(1)?
            } else {
                (from + 1 < state.opcodes.len()).then_some(from + 1)?
            };
            (ProjectOpcodeEdit::Move { id: id.clone(), to }, Some(to))
        }
        OpcodeCommand::Remove(id) => (ProjectOpcodeEdit::Remove { id: id.clone() }, None),
    })
}
