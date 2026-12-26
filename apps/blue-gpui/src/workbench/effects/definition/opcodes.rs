//! The effect dialog settles opcode edits on its candidate and retains the
//! source scope of delayed list commands until their reply arrives.
use super::{Draft, STALE};
use crate::workbench::{
    opcode_drafts::{PreparedList, list_edit},
    opcodes::{OpcodeCommand, OpcodeEvent, OpcodePanel, OpcodeSelection},
};
use blue_data::project::{EffectEdit, MixerEdit, ProjectOperation};
use gpui_kit::*;

impl Draft {
    pub(super) fn can_edit_opcodes(&self, window: &Window, cx: &App) -> bool {
        !self.removing_opcode
            && self.current(window, cx)
            && self.content.as_ref().is_some_and(|content| {
                content.fields.read(cx).in_udo() && !content.opcodes.read(cx).preview_visible()
            })
    }

    pub(super) fn on_opcode_event(
        &mut self,
        view: &Entity<OpcodePanel>,
        event: &OpcodeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit_opcodes(window, cx)
            || !self
                .content
                .as_ref()
                .is_some_and(|content| &content.opcodes == view)
        {
            return;
        }
        match event {
            OpcodeEvent::Select { rows, from }
                if view.read(cx).accepts_selection(rows, from, window, cx)
                    && self.settle_opcode(window, cx) =>
            {
                view.update(cx, |view, cx| view.select_rows(rows, window, cx));
            }
            OpcodeEvent::Commit { from } if view.read(cx).accepts_commit(from, window, cx) => {
                self.settle_opcode(window, cx);
            }
            OpcodeEvent::Command { action, from }
                if view.read(cx).accepts_command(action, from, window, cx) =>
            {
                if matches!(
                    action,
                    OpcodeCommand::Remove(_) | OpcodeCommand::RemoveMany(_)
                ) {
                    self.confirm_opcode_removal(view, action, from, window, cx);
                } else {
                    self.apply_opcode_list(view, action, from, window, cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn settle_opcode(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.content.as_ref().map(|content| content.opcodes.clone()) else {
            return false;
        };
        let prepared = view.read(cx).prepare_draft(cx);
        let patch = match prepared {
            Ok(Some(patch)) => patch,
            Ok(None) => return true,
            Err(message) => {
                self.error(message, cx);
                return false;
            }
        };
        let op = self.candidate.mixer_patch(MixerEdit::EditEffect {
            target: self.target.clone(),
            edits: vec![],
        });
        if op.document != patch.document || op.revision != patch.revision {
            self.error(
                "The selected UDO changed. Copy your text or press Escape to reload it.",
                cx,
            );
            return false;
        }
        if !self.stage_effect_edits(
            &op,
            &[EffectEdit::Opcode {
                edit: patch.edit.clone(),
            }],
            cx,
        ) {
            return false;
        }
        let Ok(state) = self.candidate.effect_opcode_state(&self.target) else {
            self.error(STALE, cx);
            return false;
        };
        view.update(cx, |view, cx| view.finish_effect(&patch, state, window, cx));
        if view.read(cx).dirty(cx) {
            return false;
        }
        self.clear_opcode_error(cx);
        true
    }

    fn apply_opcode_list(
        &mut self,
        view: &Entity<OpcodePanel>,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, OpcodeCommand::Convert(..)) && view.read(cx).dirty(cx) {
            self.error(
                "Apply the pending UDO edit or press Escape before changing style.",
                cx,
            );
            return;
        }
        if !self.settle_opcode(window, cx) {
            return;
        }
        let Some(state) = view.read(cx).state() else {
            return;
        };
        let default_udo_style = crate::settings::default_udo_style(cx);
        let PreparedList { edit, select, cut } = match list_edit(
            state,
            action,
            from.add_anchor(state),
            &self.candidate,
            Some(&self.target),
            default_udo_style,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.error(error.to_string(), cx);
                return;
            }
        };
        let inserted = match &edit {
            blue_data::project::ProjectOpcodeEdit::Insert { definitions, .. } => definitions.len(),
            _ => 0,
        };
        let op = ProjectOperation::Mixer(self.candidate.mixer_patch(MixerEdit::EditEffect {
            target: self.target.clone(),
            edits: vec![EffectEdit::Opcode { edit }],
        }));
        if !self.edit(&op, window, cx) {
            return;
        }
        self.clear_opcode_error(cx);
        if action.moves_group() {
            view.update(cx, |view, cx| view.reset_group_anchor(cx));
        }
        if let Some(payload) = cut {
            payload.publish(cx);
        }
        if let Some(index) = select {
            let id = view
                .read(cx)
                .state()
                .and_then(|state| state.opcodes.get(index))
                .map(|row| row.id.clone());
            if let Some(id) = id {
                // The draft keys can differ on replay. Preserve the batch step
                // and every inserted row offset for later moves and text edits.
                let step = self.edits.len() - 1;
                if matches!(action, OpcodeCommand::Add | OpcodeCommand::Duplicate(_)) {
                    self.opcode_handles
                        .insert(id.clone(), format!("effect-opcode@{step}"));
                } else if inserted > 0
                    && let Some(state) = view.read(cx).state()
                {
                    for (offset, row) in state.opcodes.iter().skip(index).take(inserted).enumerate()
                    {
                        self.opcode_handles
                            .insert(row.id.clone(), format!("effect-opcode@{step}:{offset}"));
                    }
                }
                view.update(cx, |view, cx| {
                    view.select_edited_range(index, inserted, window, cx)
                });
            }
        }
    }

    fn clear_opcode_error(&self, cx: &mut App) {
        if let Some(content) = &self.content {
            content
                .fields
                .update(cx, |fields, cx| fields.clear_error(cx));
        }
    }

    fn confirm_opcode_removal(
        &mut self,
        view: &Entity<OpcodePanel>,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if view.read(cx).dirty(cx) {
            self.error(
                "Apply the pending UDO edit or press Escape before removing a definition.",
                cx,
            );
            return;
        }
        let Some(title) = view
            .read(cx)
            .state()
            .and_then(|state| action.removal_title(state))
        else {
            return;
        };
        self.removing_opcode = true;
        let reply = window.prompt(
            PromptLevel::Warning,
            &title,
            Some("Remove the selected definitions from the effect draft?"),
            &["Cancel", "Remove"],
            cx,
        );
        let reply = crate::file_dialog::panel_question(reply, window, cx);
        let host = window.window_handle();
        let view = view.downgrade();
        let action = action.clone();
        let from = from.clone();
        cx.spawn(async move |draft, cx| {
            let answer = reply.await;
            cx.update(|cx| {
                let _ = host.update(cx, |_, window, cx| {
                    let _ = draft.update(cx, |this, cx| {
                        this.removing_opcode = false;
                        let Some(view) = view.upgrade() else { return };
                        if matches!(answer, Ok(1))
                            && this.can_edit_opcodes(window, cx)
                            && view.read(cx).accepts_command(&action, &from, window, cx)
                        {
                            this.apply_opcode_list(&view, &action, &from, window, cx);
                        }
                    });
                });
            });
        })
        .detach();
    }
}
