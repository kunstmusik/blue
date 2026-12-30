//! Coordinate competing editor drafts before a project command or change of host.
pub(super) mod discard;
use super::{
    Command, EditOwner, PanelKey, Playback, ProjectEditor, ProjectOperation, Workbench, files,
};
use gpui_kit::*;

const MANAGER_PENDING: &str = "Finish the Score Manager rename or press Escape in its field first.";

// Kit commits a marked range on blur. Reject the request in place while
// the issuing window still owns the IME, before showing any modal.
pub(super) fn warn_if_composing(message: &str, window: &mut Window, cx: &mut App) -> bool {
    use crate::style::{BlueTypography, TextRole};
    use gpui_kit::component::{
        WindowExt,
        input::AnyInputState,
        notification::{Notification, NotificationType},
    };
    let composing = match window.focused_input(cx) {
        Some(AnyInputState::Input(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Textarea(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Editor(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Otp(_)) | None => false,
    };
    if !composing {
        return false;
    }
    struct CompositionWarning;
    let message = SharedString::from(message.to_owned());
    window.push_notification(
        Notification::new()
            .id::<CompositionWarning>()
            .with_type(NotificationType::Warning)
            .content(move |_, _, _| {
                div()
                    .debug_selector(|| "score-composition-warning".into())
                    .blue_text(TextRole::Body)
                    .child(crate::style::measured(message.clone()))
                    .into_any_element()
            }),
        cx,
    );
    true
}

pub(super) fn report_draft_error(message: &str, window: &mut Window, cx: &mut App) {
    if !warn_if_composing(message, window, cx) {
        files::alert(message, window, cx);
    }
}

impl Workbench {
    fn live_dirty(&self, cx: &App) -> bool {
        self.blue_live
            .as_ref()
            .is_some_and(|panel| panel.read(cx).has_draft(cx))
    }

    pub(super) fn performance_dirty(&self, cx: &App) -> bool {
        self.live_dirty(cx) || self.midi_dirty(cx)
    }

    pub(super) fn midi_dirty(&self, cx: &App) -> bool {
        self.midi
            .as_ref()
            .is_some_and(|panel| panel.read(cx).dirty(cx))
    }

    fn settle_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.midi.clone() else {
            return true;
        };
        match panel.read(cx).prepare(cx) {
            Ok(Some(patch)) => {
                if !self.run_prepared_project_command(
                    ProjectOperation::MidiInput(patch).into(),
                    EditOwner::MidiInput,
                    window,
                    cx,
                ) {
                    return false;
                }
            }
            Ok(None) => {}
            Err(error) => {
                panel.update(cx, |panel, cx| panel.report(error, cx));
                return false;
            }
        }
        panel.update(cx, |panel, cx| panel.finish(cx));
        true
    }

    fn manager_rename_pending(&self, cx: &App) -> bool {
        self.timeline
            .as_ref()
            .is_some_and(|t| t.read(cx).manager_rename_pending(cx))
    }

    pub(super) fn warn_pending_manager_rename(&self, window: &mut Window, cx: &mut App) -> bool {
        let pending = self.manager_rename_pending(cx);
        if pending {
            files::alert(MANAGER_PENDING, window, cx);
        }
        pending
    }

    pub(super) fn prepare_mixer_control(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Reject competing text before settling any editor.
        // A pristine editor still needs to release its old revision.
        self.allow_publication(EditOwner::MixerControl, window, cx)
            && self.settle_timeline_edits(window, cx)
    }

    /// Called before taking a new transport snapshot or arming a Score
    /// gesture. Never rebase an operation that has already been prepared.
    pub(super) fn settle_project_text(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Playback::Project(project) = &self.playback else {
            return true;
        };
        if project.read(cx).project_code_composing(cx) {
            report_draft_error("Finish composing text before continuing.", window, cx);
            return false;
        }
        if !project.read(cx).pending(cx) {
            return true;
        }
        if !self.owns_project_window(window, cx) || !project.read(cx).can_prepare_edit() {
            return false;
        }
        if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            files::alert(
                "Finish the pending panel edit or cancel it with Escape before applying project text.",
                window,
                cx,
            );
            return false;
        }
        self.run_project_command(Command::Apply, window, cx)
    }

    // Take a snapshot outside Timeline's update so the document command can
    // complete synchronously before a pending save, history move or close.
    pub(super) fn settle_timeline_edits(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.warn_pending_manager_rename(window, cx)
            || self
                .timeline
                .as_ref()
                .is_some_and(|timeline| !timeline.read(cx).header_draft_valid(cx))
        {
            return false;
        }
        if self
            .timeline
            .as_ref()
            .is_some_and(|timeline| !timeline.read(cx).marker_draft_valid(cx))
        {
            files::alert(
                "Finish entering a marker name or press Escape in the field first.",
                window,
                cx,
            );
            return false;
        }
        if !self.settle_editor_drafts(window, cx) {
            return false;
        }
        let Some(timeline) = self.timeline.clone() else {
            return true;
        };
        let edit = timeline
            .read(cx)
            .marker_rename_patch(cx)
            .map(ProjectOperation::Marker)
            .or_else(|| {
                timeline
                    .read(cx)
                    .layer_draft_patch(cx)
                    .map(ProjectOperation::Layer)
            });
        if let Some(edit) = edit
            && !self.run_project_command(edit.into(), window, cx)
        {
            return false;
        }
        self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
            timeline.update(cx, |t, cx| {
                t.finish_marker_rename(window, cx);
                t.finish_layer_activity(window, cx);
            });
        })
        .is_some()
    }

    pub(super) fn timeline_renaming(&self, cx: &App) -> bool {
        self.timeline.as_ref().is_some_and(|timeline| {
            let timeline = timeline.read(cx);
            timeline.marker_renaming()
                || timeline.layer_renaming()
                || timeline.manager_rename_pending(cx)
        })
    }

    pub(super) fn pending_score_field(&self, cx: &App) -> bool {
        self.property_draft(cx) || self.score_editor_draft(cx) || self.timeline_renaming(cx)
    }

    pub(super) fn auxiliary_draft(&self, cx: &App) -> bool {
        self.project_properties_dirty(cx) || self.scratch_pad_dirty(cx) || self.markers_dirty(cx)
    }

    pub(super) fn competing_project_draft(&self, cx: &App) -> bool {
        self.mixer_editing(cx)
            || self.property_draft(cx)
            || self.performance_dirty(cx)
            || self.auxiliary_draft(cx)
            || self.score_editor_draft(cx)
            || self.arrangement_dirty(cx)
            || self.effect_dirty(cx)
            || self.opcode_draft(cx)
    }

    fn redo_blocked_by_draft(&self, cx: &App) -> bool {
        self.competing_project_draft(cx) || self.timeline_renaming(cx)
    }

    pub(super) fn history_actions(
        &self,
        project: Option<&ProjectEditor>,
        cx: &App,
    ) -> (bool, bool) {
        // Kit handles undo within the focused text buffer. Project history
        // must leave both that buffer and the existing redo branch intact.
        if self.opcode_draft(cx) || self.performance_dirty(cx) || self.auxiliary_draft(cx) {
            return (false, false);
        }
        let Some(history) = project
            .filter(|p| !p.pending(cx))
            .and_then(ProjectEditor::history)
        else {
            return (false, false);
        };
        let blocks_redo = self.redo_blocked_by_draft(cx);
        let can_undo = blocks_redo || history.undo_label().is_some();
        let can_redo = !blocks_redo && history.redo_label().is_some();
        (can_undo, can_redo)
    }

    pub(crate) fn project_command(
        &mut self,
        cmd: Command<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_project_command(cmd, window, cx);
    }

    // Clips forms hold a revision across windows. Block bin edits before
    // settling competing drafts and again at the prepared command boundary.
    // The form's own Clips operation must still be able to publish.
    pub(super) fn clips_form_conflict(&self, cmd: &Command<'_>) -> Option<&'static str> {
        if !self.clips_modal.active() {
            return None;
        }
        match cmd {
            Command::Undo | Command::Redo => Some(
                "Save or cancel the open Clips dialog before undoing or redoing a project edit.",
            ),
            Command::Operation(op, _)
                if matches!(op.as_ref(), ProjectOperation::ClipsPianoRoll(_)) =>
            {
                Some("Save or cancel the open Clips dialog before editing this Piano Roll.")
            }
            _ => None,
        }
    }

    pub(super) fn apply_project_command(
        &mut self,
        cmd: Command<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.owns_project_window(window, cx) {
            return false;
        }
        if let Some(message) = self.clips_form_conflict(&cmd) {
            files::alert(message, window, cx);
            return false;
        }
        if self.warn_pending_manager_rename(window, cx) {
            return false;
        }
        let Playback::Project(preview) = &self.playback else {
            return false;
        };
        if matches!(cmd, Command::Discard)
            && !preview.read(cx).pending(cx)
            && self.midi_dirty(cx)
            && let Some(panel) = &self.midi
        {
            panel.update(cx, |panel, cx| panel.finish(cx));
            return true;
        }
        if matches!(cmd, Command::Discard)
            && !preview.read(cx).pending(cx)
            && self.sound_object_draft(cx)
        {
            return self.discard_sound_object(window, cx);
        }
        if matches!(cmd, Command::Discard)
            && !preview.read(cx).pending(cx)
            && self.project_properties_dirty(cx)
        {
            return self.discard_project_properties(cx);
        }
        if matches!(cmd, Command::Discard) && !preview.read(cx).pending(cx) {
            if self.markers_dirty(cx) {
                return self.discard_markers(window, cx);
            }
            if self.scratch_pad_dirty(cx) {
                return self.discard_scratch_pad(window, cx);
            }
        }
        if matches!(cmd, Command::Discard) && !preview.read(cx).pending(cx) && self.opcode_draft(cx)
        {
            return self.cancel_opcodes(window, cx);
        }
        if !matches!(cmd, Command::Operation(..))
            && let Some(timeline) = &self.timeline
        {
            timeline.update(cx, |timeline, cx| {
                timeline.cancel_curve_gesture(cx);
                timeline.cancel_multi_line(cx);
            });
        }
        if !matches!(cmd, Command::Operation(..))
            && let Some(panel) = self.score_panel()
        {
            panel.cancel_preview(cx);
        }
        // The Project Properties and Orchestra buffer can temporarily disable
        // inspector and roll inputs. Discard must leave their drafts intact.
        if matches!(cmd, Command::Discard)
            && preview.read(cx).pending(cx)
            && (self.score_editor_draft(cx)
                || self.property_draft(cx)
                || self.performance_dirty(cx)
                || self.auxiliary_draft(cx)
                || self.arrangement_editing(cx)
                || self.mixer_editing(cx)
                || self.effect_editing(cx)
                || self.opcode_draft(cx))
        {
            return self.run_project_command(cmd, window, cx);
        }
        // Publishing an editor draft would drop the redo branch before we
        // could replay it. Leave both intact for an explicit choice.
        if (matches!(cmd, Command::Redo) && self.redo_blocked_by_draft(cx))
            || (matches!(cmd, Command::Undo)
                && (self.opcode_draft(cx)
                    || self.performance_dirty(cx)
                    || self.auxiliary_draft(cx)))
        {
            return false;
        }
        if matches!(cmd, Command::Operation(..)) && self.opcode_draft(cx) {
            self.allow_publication(EditOwner::Project, window, cx);
            return false;
        }
        // Publishing a property changes the revision. A previously prepared
        // gesture must then wait for a new press on the current geometry.
        if matches!(
            &cmd,
            Command::Operation(op, _) if matches!(op.as_ref(),
                ProjectOperation::PatternGrid(_) | ProjectOperation::BlueLivePatternGrid(_) | ProjectOperation::PatternSourceGrid(_) | ProjectOperation::PianoRoll(_) | ProjectOperation::PatternSourcePianoRoll(_) | ProjectOperation::ClipsPianoRoll(_) | ProjectOperation::BlueLivePianoRoll(_)
            )
        ) && self.timeline_renaming(cx)
        {
            self.settle_timeline_edits(window, cx);
            return false;
        }
        if matches!(cmd, Command::Operation(..)) && self.competing_project_draft(cx) {
            let automation = matches!(
                &cmd,
                Command::Operation(op, _) if matches!(op.as_ref(), ProjectOperation::Automation(_))
            );
            if self.settle_editor_drafts(window, cx) && automation {
                files::alert(
                    "The pending edit was applied. Reopen Automation and choose again.",
                    window,
                    cx,
                );
            }
            return false;
        }
        if matches!(cmd, Command::Save) {
            if self.picking {
                return false;
            }
            if preview.read(cx).path().is_none() {
                self.save_as(window, cx);
                return false;
            }
        }
        // Project history cancels a transient color or resize preview. A
        // newly committed preview here would discard the pending redo branch.
        if matches!(cmd, Command::Undo | Command::Redo)
            && let Some(timeline) = &self.timeline
            && !timeline.read(cx).layer_renaming()
        {
            self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
                timeline.update(cx, |t, cx| t.finish_layer_activity(window, cx));
            });
        }
        if matches!(
            cmd,
            Command::Save
                | Command::SaveAs(_)
                | Command::Undo
                | Command::Redo
                | Command::Apply
                | Command::Discard
        ) && !self.settle_timeline_edits(window, cx)
        {
            return false;
        }
        self.run_project_command(cmd, window, cx)
    }

    pub(super) fn run_project_command(
        &mut self,
        cmd: Command<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.run_prepared_project_command(cmd, EditOwner::Project, window, cx)
    }

    // A conflicting owner must be caught before validation that may close
    // a field, and again at publication when the prepared command arrives.
    pub(super) fn allow_publication(
        &self,
        owner: EditOwner<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let effect = match owner {
            EditOwner::Effect(target) => Some(target),
            _ => None,
        };
        let conflict = if self.manager_rename_pending(cx) {
            Some(MANAGER_PENDING)
        } else if self.other_effect_dirty(effect, cx) {
            Some(
                "Finish the edit in the effect window or press Escape there before applying another change.",
            )
        } else if !matches!(owner, EditOwner::Opcode) && self.opcode_draft(cx) {
            Some(super::opcode_drafts::PENDING)
        } else if !matches!(owner, EditOwner::BlueLive) && self.live_dirty(cx) {
            Some("Apply or discard the text in Blue Live first.")
        } else if !matches!(owner, EditOwner::MidiInput) && self.midi_dirty(cx) {
            Some("Finish the MIDI Mapping edit or press Escape in its field first.")
        } else if !matches!(owner, EditOwner::Markers) && self.markers_dirty(cx) {
            Some("Finish the edit in Markers or press Escape in its field first.")
        } else if !matches!(owner, EditOwner::ScratchPad) && self.scratch_pad_dirty(cx) {
            Some(super::scratch_pad::PENDING)
        } else if !matches!(owner, EditOwner::ProjectProperties)
            && self.project_properties_dirty(cx)
        {
            Some("Finish the Project Properties edit or press Escape in its field first.")
        } else if self.mixer_editing(cx) && !matches!(owner, EditOwner::MixerField) {
            Some("Finish the pending Mixer edit or press Escape in its field first.")
        } else if !matches!(owner, EditOwner::Orchestra) && self.arrangement_dirty(cx) {
            Some(
                "Finish the edit in Orchestra or press Escape in its field before applying another change.",
            )
        } else if !matches!(owner, EditOwner::Project) && self.pending_score_field(cx) {
            Some("Finish the pending score edit or press Escape in its field first.")
        } else {
            None
        };
        if let Some(message) = conflict {
            files::alert(message, window, cx);
            return false;
        }
        true
    }

    pub(super) fn project_accepts_editor_edits(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.opcode_draft(cx) {
            files::alert(super::opcode_drafts::PENDING, window, cx);
            return false;
        }
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let p = project.read(cx);
        if !p.prompt_active() && p.pending(cx) {
            files::alert(
                if self.arrangement_dirty(cx) {
                    "Two edits are pending. Click the edited instrument field and press Escape to cancel that edit. To keep the instrument edit and discard pending project text, choose Edit → Discard Draft."
                } else {
                    "Apply or discard pending project edits first."
                },
                window,
                cx,
            );
            return false;
        }
        if !p.prompt_active() && self.arrangement_dirty(cx) && self.pending_score_field(cx) {
            files::alert(
                "A score field and an instrument field are both being edited. Press Escape in the field you want to cancel before applying the other.",
                window,
                cx,
            );
            return false;
        }
        p.can_set_range(cx)
    }

    pub(super) fn project_code_composing(&self, cx: &App) -> bool {
        matches!(&self.playback, Playback::Project(project) if project.read(cx).project_code_composing(cx))
    }

    pub(super) fn settle_editor_drafts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.live_dirty(cx) {
            files::alert("Apply or discard the text in Blue Live first.", window, cx);
            return false;
        }
        if (self.markers_dirty(cx) || self.scratch_pad_dirty(cx))
            && matches!(&self.playback, Playback::Project(p) if p.read(cx).pending(cx))
        {
            files::alert(
                "Project text and a panel field both have edits. Copy your changes or press Escape in Markers or Scratch Pad before applying the project text.",
                window,
                cx,
            );
            return false;
        }
        !self.project_code_composing(cx)
            && self.settle_midi(window, cx)
            && self.settle_markers(window, cx)
            && self.settle_scratch_pad(window, cx)
            && self.settle_project_properties(window, cx)
            && self.settle_opcodes(window, cx)
            && self.settle_mixer(None, window, cx)
            && self.settle_effects(window, cx)
            && self.settle_arrangement(window, cx)
            && self.settle_score_editor(window, cx)
            && self.settle_properties(window, cx)
    }
}
