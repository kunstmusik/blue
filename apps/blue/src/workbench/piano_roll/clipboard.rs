//! Focused commands for the project window's detached piano note clipboard.
use super::{
    EditGeometry, NoteEditRequest, NoteSelection, PendingEdit, PianoRollBinding, PianoRollChange,
    PianoRollEditor, Space,
};
use crate::{project::RollOwner, workbench::files};
use blue_data::project::{PianoNoteClipboard, PianoRollEdit};
use gpui_kit::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(super) enum NoteCommand {
    Copy,
    Cut,
    Paste,
    Remove,
    SelectAll,
}

#[derive(Clone, Copy)]
pub(super) struct NotePasteTarget {
    start: f64,
    octave: i64,
    scale_degree: i64,
}

impl Default for NotePasteTarget {
    fn default() -> Self {
        Self {
            start: 0.,
            octave: 8,
            scale_degree: 0,
        }
    }
}

impl NotePasteTarget {
    pub(super) fn at(space: Space, point: Point<Pixels>) -> Self {
        let note = space.new_note_at(point);
        Self {
            start: note.start,
            octave: note.octave,
            scale_degree: note.scale_degree,
        }
    }
}

#[derive(Clone)]
pub(super) struct NoteMenuScope {
    binding: Rc<PianoRollBinding>,
    selection: Rc<NoteSelection>,
    pub(super) geometry: EditGeometry,
    target: NotePasteTarget,
    owner: Option<EntityId>,
    window: AnyWindowHandle,
    prompt_epoch: Option<u64>,
}

pub(super) enum NoteEdit {
    Operation(PianoRollEdit),
    Copy,
    Cut(PianoRollEdit),
    Paste(NotePasteTarget),
}

impl NoteEdit {
    pub(super) fn is_mutation(&self) -> bool {
        !matches!(self, Self::Copy)
    }
}

pub(in crate::workbench) struct NoteSubmission {
    pub(in crate::workbench) change: PianoRollChange,
    pub(in crate::workbench) cut: Option<PianoNoteClipboard>,
}

impl PianoRollEditor {
    pub(super) fn capture_note_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteMenuScope> {
        self.cancel(cx);
        let geometry = self.measured_geometry(window, cx)?;
        let binding = self.binding.clone()?;
        if !geometry.space.contains_grid(position) || !self.binding_available(&binding, false, cx) {
            return None;
        }
        window.focus(&self.focus, cx);
        if !self.valid_target(&binding, false, window, cx) {
            return None;
        }
        let target = NotePasteTarget::at(geometry.space, position);
        self.paste_target = Some(target);
        Some(NoteMenuScope {
            binding,
            selection: self.selected.clone(),
            geometry,
            target,
            owner: crate::window_content_id(window, cx),
            window: window.window_handle(),
            prompt_epoch: self.prompt_epoch,
        })
    }

    pub(super) fn note_menu_is_current(
        &self,
        scope: &NoteMenuScope,
        window: &Window,
        cx: &App,
    ) -> bool {
        let project = self.project.read(cx);
        window.is_window_active()
            && window.window_handle() == scope.window
            && crate::window_content_id(window, cx) == scope.owner
            && self.binding_available(&scope.binding, false, cx)
            && project.can_read_piano_notes()
            && project.prompt_epoch() == scope.prompt_epoch
            && Rc::ptr_eq(&self.selected, &scope.selection)
            && self.valid_geometry(&scope.geometry, window, cx)
    }

    pub(super) fn execute_note_menu(
        &mut self,
        command: NoteCommand,
        scope: &NoteMenuScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focus.is_focused(window) && self.note_menu_is_current(scope, window, cx) {
            self.run_note_command(command, scope.target, window, cx);
        }
    }

    pub(super) fn editor_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if key.modifiers.alt {
            return;
        }
        let modified = key.modifiers.control || key.modifiers.platform;
        let command = match key.key.as_str() {
            "a" if modified && !key.modifiers.shift => NoteCommand::SelectAll,
            "c" if modified && !key.modifiers.shift => NoteCommand::Copy,
            "x" if modified && !key.modifiers.shift => NoteCommand::Cut,
            "v" if modified && !key.modifiers.shift => NoteCommand::Paste,
            "backspace" | "delete" if !modified => NoteCommand::Remove,
            _ => return,
        };
        self.focused_note_command(command, window, cx);
    }

    pub(super) fn focused_note_command(
        &mut self,
        command: NoteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focus.is_focused(window) {
            cx.stop_propagation();
            self.run_note_command(command, self.paste_target.unwrap_or_default(), window, cx);
        }
    }

    pub(super) fn run_note_command(
        &mut self,
        command: NoteCommand,
        target: NotePasteTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(request) = self.prepare_note_command(command, target, window, cx) {
            self.submit(request, window, cx);
        }
    }

    fn prepare_note_command(
        &mut self,
        command: NoteCommand,
        target: NotePasteTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteEditRequest> {
        self.cancel(cx);
        let binding = self.binding.clone()?;
        let requires_edit = matches!(
            command,
            NoteCommand::Cut | NoteCommand::Paste | NoteCommand::Remove
        );
        if !self.valid_target(&binding, requires_edit, window, cx) {
            return None;
        }
        let geometry = self.measured_geometry(window, cx)?;
        let selected = self.selected.order.as_slice();
        let action = match command {
            NoteCommand::SelectAll => {
                self.selected = NoteSelection::new(
                    (0..binding.roll.notes.len()).collect(),
                    &binding,
                    geometry.space.domain,
                );
                cx.notify();
                return None;
            }
            NoteCommand::Copy if !selected.is_empty() => NoteEdit::Copy,
            NoteCommand::Cut => NoteEdit::Cut(remove(selected)?),
            NoteCommand::Paste if self.project.read(cx).piano_note_clipboard().is_some() => {
                NoteEdit::Paste(target)
            }
            NoteCommand::Remove => NoteEdit::Operation(remove(selected)?),
            _ => return None,
        };
        Some(self.queue_pending(PendingEdit {
            action,
            binding,
            selection: self.selected.clone(),
            geometry,
            _guards: self.edit_guards(window, cx),
        }))
    }

    #[cfg(test)]
    pub(crate) fn removal_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteEditRequest> {
        self.prepare_note_command(NoteCommand::Remove, NotePasteTarget::default(), window, cx)
    }

    #[cfg(test)]
    pub(crate) fn copy_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteEditRequest> {
        self.prepare_note_command(NoteCommand::Copy, NotePasteTarget::default(), window, cx)
    }

    #[cfg(test)]
    pub(crate) fn cut_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteEditRequest> {
        self.prepare_note_command(NoteCommand::Cut, NotePasteTarget::default(), window, cx)
    }

    pub(in crate::workbench) fn take_request(
        &mut self,
        request: &NoteEditRequest,
        owns_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteSubmission> {
        if self.generation != request.generation {
            return None;
        }
        let valid = owns_window && self.request_is_current(request, window, cx);
        let pending = self.pending.take()?;
        if !valid {
            return None;
        }
        let mut cut = None;
        let op = match pending.action {
            NoteEdit::Operation(op) => op,
            NoteEdit::Copy | NoteEdit::Cut(_) => {
                let contents = {
                    let needs_edit = pending.action.is_mutation();
                    let document = self.project.read(cx).history()?.document();
                    let binding = &pending.binding;
                    let notes = &pending.selection.order;
                    match &binding.owner {
                        RollOwner::Resource => self
                            .item(binding, needs_edit, cx)?
                            .read(cx)
                            .current_roll(cx.entity_id(), binding, self.host, needs_edit, cx)?
                            .copy_piano_notes(notes),
                        RollOwner::Pattern(row) => {
                            document.copy_pattern_source_piano_notes(row, &binding.roll.id, notes)
                        }
                        RollOwner::Live(slot) => {
                            document.copy_blue_live_piano_notes(slot, &binding.roll.id, notes)
                        }
                        RollOwner::Clip(slot) => {
                            document.copy_clips_piano_notes(slot, &binding.roll.id, notes)
                        }
                        RollOwner::Placement => document.copy_piano_notes(&binding.roll.id, notes),
                    }
                };
                let contents = match contents {
                    Ok(contents) => contents,
                    Err(error) => {
                        files::alert(&error.to_string(), window, cx);
                        return None;
                    }
                };
                if let NoteEdit::Cut(op) = pending.action {
                    cut = Some(contents);
                    op
                } else {
                    self.project.update(cx, |project, cx| {
                        project.set_piano_note_clipboard(contents, cx)
                    });
                    return None;
                }
            }
            NoteEdit::Paste(target) => {
                let contents = self.project.read(cx).piano_note_clipboard()?;
                match contents.paste_at(
                    &pending.binding.roll,
                    target.start,
                    target.octave,
                    target.scale_degree,
                ) {
                    Ok(op) => op,
                    Err(error) => {
                        files::alert(&error.to_string(), window, cx);
                        return None;
                    }
                }
            }
        };
        if self.resource.is_some() {
            if self.change_resource(
                &pending.binding,
                super::ResourceChange::Edit(op),
                window,
                cx,
            ) && let Some(contents) = cut
            {
                self.project.update(cx, |project, cx| {
                    project.set_piano_note_clipboard(contents, cx)
                });
            }
            return None;
        }
        Some(NoteSubmission {
            change: pending.binding.patch(op),
            cut,
        })
    }
}

fn remove(selected: &[usize]) -> Option<PianoRollEdit> {
    match selected {
        [] => None,
        &[index] => Some(PianoRollEdit::RemoveNote { index }),
        indices => Some(PianoRollEdit::RemoveNotes {
            indices: indices.to_vec(),
        }),
    }
}
