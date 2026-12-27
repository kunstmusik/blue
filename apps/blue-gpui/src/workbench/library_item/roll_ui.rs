//! An Item owns the editable resource. A mount owns only display state,
//! pointer capture and focus. Reopening a parked draft creates a new mount.
#[cfg(test)]
mod tests;

use super::{Item, Origin};
use crate::{
    project::{PianoRollBinding, RollOwner},
    workbench::piano_roll::{PianoRollEditor, ResourceChange},
};
use blue_data::project::ResourcePianoRoll;
use gpui_kit::*;
use std::rc::Rc;

pub(super) use crate::workbench::piano_roll::ResourceView as RollView;

pub(super) struct RollUi {
    editor: Entity<PianoRollEditor>,
    request: u64,
}

impl super::LibraryPanels {
    pub(in crate::workbench) fn roll_layout_changed(&self, cx: &mut App) {
        // A tab can be hidden and restored before the next paint or focus change.
        if let Some(editor) = self.item.read(cx).knob_editor() {
            editor.update(cx, |editor, cx| editor.cancel(cx));
        }
        if let Some(editor) = self.item.read(cx).roll_editor() {
            editor.update(cx, |editor, cx| editor.cancel_if_dock_changed(cx));
        }
    }
}

impl Item {
    pub(super) fn cancel_roll_ui(&mut self, cx: &mut Context<Self>) {
        if let Some(previous) = self.roll_ui.take() {
            let view = previous.editor.update(cx, |editor, cx| {
                editor.cancel(cx);
                editor.resource_view()
            });
            if let Some(draft) = &mut self.draft
                && draft.roll.is_some()
            {
                draft.roll_view = view;
            }
        }
    }

    pub(super) fn sync_roll_ui(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let restore_focus = self
            .roll_editor()
            .is_some_and(|previous| previous.read(cx).focus_handle().is_focused(window));
        self.cancel_roll_ui(cx);
        let Some(draft) = &mut self.draft else { return };
        let Some(roll) = &mut draft.roll else { return };
        let Some(content) = &self.content else { return };
        let document = match &content.origin {
            Origin::Project { document, .. } => {
                // Also update parked definitions restored behind another tab.
                if let Some(model) = &content.model {
                    roll.refresh_project_ruler(&model.resource);
                }
                document.as_str()
            }
            // Standalone rolls use the resource clock and their own namespace.
            Origin::User { .. } => roll.target(),
        };
        let Some((source, panel)) = &self.roll_host else {
            return;
        };
        if draft.index != 0 || draft.host != window.window_handle() {
            return;
        }
        let item = cx.weak_entity();
        let previous = draft.roll_view.take();
        let editor = cx.new(|cx| {
            PianoRollEditor::for_item(
                (source, *panel),
                item,
                projection(document, roll),
                previous,
                matches!(content.origin, Origin::User { .. }),
                window,
                cx,
            )
        });
        if restore_focus {
            let focus = editor.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
        self.roll_ui = Some(RollUi {
            editor,
            request: self.request,
        });
    }

    pub(in crate::workbench) fn roll_editor(&self) -> Option<Entity<PianoRollEditor>> {
        Some(self.roll_ui.as_ref()?.editor.clone())
    }

    pub(super) fn roll_focus(&self, window: &Window, cx: &App) -> Option<FocusHandle> {
        if self.draft.as_ref()?.host != window.window_handle() {
            return None;
        }
        Some(self.roll_editor()?.read(cx).focus_handle().clone())
    }

    pub(in crate::workbench) fn holds_roll_history(&self, cx: &App) -> bool {
        // Only a clean project definition may delegate to ProjectHistory.
        self.content
            .as_ref()
            .and_then(super::Content::user_id)
            .is_some()
            || self.dirty(cx)
            || self
                .draft
                .as_ref()
                .and_then(|draft| draft.roll.as_ref())
                .is_some_and(|roll| roll.can_undo() || roll.can_redo())
    }

    pub(in crate::workbench) fn current_roll(
        &self,
        editor: EntityId,
        binding: &PianoRollBinding,
        host: AnyWindowHandle,
        needs_edit: bool,
        cx: &App,
    ) -> Option<&ResourcePianoRoll> {
        match &self.content.as_ref()?.origin {
            Origin::Project {
                document, revision, ..
            } => {
                let doc = self.project.read(cx).history()?.document();
                // A competing replacement freezes writes, but not copy.
                if doc.document_id() != document
                    || (needs_edit && doc.revision() != *revision)
                    || document != &binding.document
                {
                    return None;
                }
            }
            Origin::User { .. } if binding.document != binding.roll.id => return None,
            Origin::User { .. } => {}
        }
        let ui = self.roll_ui.as_ref()?;
        let draft = self.draft.as_ref()?;
        let roll = draft.roll.as_ref()?;
        (ui.editor.entity_id() == editor
            && ui.request == self.request
            && !self.busy
            && draft.host == host
            && draft.index == 0
            && roll.target() == binding.roll.id
            && roll.generation() == binding.revision
            && !draft.composing(cx))
        .then_some(roll)
    }

    pub(in crate::workbench) fn submit_roll(
        &mut self,
        binding: &PianoRollBinding,
        change: ResourceChange,
        cx: &mut Context<Self>,
    ) -> Option<Rc<PianoRollBinding>> {
        let changed = match change {
            ResourceChange::Edit(edit) => self.edit_roll(
                self.roll_ui.as_ref()?.request,
                &binding.roll.id,
                binding.revision,
                edit,
                cx,
            ),
            ResourceChange::Replay { redo } => self.replay_roll(
                self.roll_ui.as_ref()?.request,
                &binding.roll.id,
                binding.revision,
                redo,
                cx,
            ),
        };
        if !changed {
            return None;
        }
        Some(projection(
            &binding.document,
            self.draft.as_ref()?.roll.as_ref()?,
        ))
    }
}

fn projection(document: &str, roll: &ResourcePianoRoll) -> Rc<PianoRollBinding> {
    Rc::new(PianoRollBinding {
        document: document.to_owned(),
        owner: RollOwner::Resource,
        revision: roll.generation(),
        roll: roll.projection(),
        keys: roll.note_keys(),
    })
}
