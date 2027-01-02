//! Coordinate competing editor drafts before a project command or change of host.
pub(super) mod discard;
use super::{
    Command, EditOwner, PanelKey, Playback, ProjectEditor, ProjectOperation, Workbench, files,
};
use crate::project::TextChanged;
use gpui_kit::{component::WindowExt, *};

pub(super) struct TextGroup {
    source: EntityId,
    revision: u64,
    prompt_epoch: Option<u64>,
    frame: AnyWindowHandle,
    _timer: Task<()>,
}

const MANAGER_PENDING: &str = "Finish the Score Manager rename or press Escape in its field first.";

// Kit commits a marked range on blur. Reject the request in place while
// the issuing window still owns the IME, before showing any modal.
pub(super) fn warn_if_composing(message: &str, window: &mut Window, cx: &mut App) -> bool {
    use crate::style::{BlueTypography, TextRole};
    use gpui_kit::component::{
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
    // Main-frame subscriptions validate that root before calling us. A
    // detached input must still belong to this project when an event runs.
    pub(super) fn check_text_frame(
        &self,
        frame: AnyWindowHandle,
        window: &Window,
        cx: &mut App,
        check: impl FnOnce(&Window) -> bool,
    ) -> bool {
        if frame == window.window_handle() {
            return check(window);
        }
        frame
            .update(cx, |_, host, cx| {
                (self.frames.owns_content(host, cx) || self.owns_track_window(host, cx))
                    && check(host)
            })
            .unwrap_or(false)
    }

    // Keep one timer for the whole shared draft. The editor paints and
    // groups local undo immediately. Rebuild project projections only once
    // the composer pauses, leaves this input or invokes a dependent command.
    pub(super) fn project_text_changed(
        &mut self,
        project: &Entity<ProjectEditor>,
        change: &TextChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.retired
            || !matches!(&self.playback, Playback::Project(current) if current == project)
            || project.read(cx).editor_revision() != change.revision
        {
            return;
        }
        let source = change.source.entity_id();
        if change.blurred {
            if self.text_group.as_ref().is_some_and(|group| {
                group.source == source
                    && group.revision == change.revision
                    && group.prompt_epoch == project.read(cx).prompt_epoch()
                    && cx.active_window() == Some(group.frame)
                    && self.check_text_frame(group.frame, window, cx, |_| true)
            }) {
                self.text_group.take();
                self.finish_text_group(window, cx);
            }
            return;
        }
        self.text_group.take();
        let Some(frame) = cx.active_window() else {
            return;
        };
        let focus = change.source.focus_handle(cx);
        if !self.check_text_frame(frame, window, cx, |host| focus.is_focused(host)) {
            return;
        }
        let project = project.clone();
        let revision = change.revision;
        let epoch = project.read(cx).prompt_epoch();
        use blue_data::project::ProjectCodeField::{GlobalOrchestra, GlobalScore};
        let code = [GlobalOrchestra, GlobalScore]
            .into_iter()
            .find_map(|field| {
                project
                    .read(cx)
                    .project_code_editor(field)
                    .filter(|editor| **editor == change.source)
                    .map(Entity::downgrade)
            });
        let interval = std::time::Duration::from_millis(500);
        let mut timer = cx.background_executor().timer(interval);
        self.text_group = Some(TextGroup {
            source,
            revision,
            prompt_epoch: epoch,
            frame,
            _timer: cx.spawn_in(window, async move |weak, cx| {
                loop {
                    timer.await;
                    let waiting = weak.update_in(cx, |owner, window, cx| {
                        if !Self::owns_window(window, cx)
                            || !matches!(&owner.playback, Playback::Project(current) if *current == project)
                            || project.read(cx).editor_revision() != revision
                            || project.read(cx).prompt_epoch() != epoch
                            || cx.active_window() != Some(frame)
                            || !owner.check_text_frame(frame, window, cx, |host| focus.is_focused(host))
                        {
                            return false;
                        }
                        // Resetting local history would lose the highlighted
                        // completion. Kit dismisses the menu before inserting
                        // its choice, so avoid settling on the dismissal event.
                        if code.as_ref().and_then(WeakEntity::upgrade)
                            .is_some_and(|e| e.read(cx).completion_menu_state().open)
                        {
                            return true;
                        }
                        owner.text_group.take();
                        owner.finish_text_group(window, cx);
                        false
                    });
                    if !matches!(waiting, Ok(true)) {
                        break;
                    }
                    timer = cx.background_executor().timer(interval);
                }
            }),
        });
    }

    fn finish_text_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let editor = project.read(cx);
        if self.retired
            || !editor.can_prepare_edit()
            || !editor.pending(cx)
            || editor.project_code_composing(cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
            || self.frame_prompt_active(cx)
            || window.has_active_prompt()
            || self.project_has_modal(window, cx)
        {
            return;
        }
        self.run_project_command(Command::SettleText, window, cx);
    }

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
        self.settle_project_text_with(Command::Apply, window, cx)
    }

    fn settle_project_text_with(
        &mut self,
        command: Command<'_>,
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
        let reversible = matches!(command, Command::SettleText);
        let success = self.run_project_command(command, window, cx);
        // Automatic settlement stays quiet while typing. A failed Undo
        // needs an explanation, without offering to clear history.
        if reversible
            && !success
            && let Playback::Project(project) = &self.playback
        {
            let message = project.read(cx).message.clone();
            report_draft_error(&message, window, cx);
        }
        success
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

    // Kit has exhausted local history. Only the clean owner of the next
    // project edit can continue into history from a focused text input.
    pub(super) fn focused_text_history(&self, redo: bool, window: &Window, cx: &App) -> bool {
        use crate::history::ProjectTextField;
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let editor = project.read(cx);
        if !editor.can_set_range(cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
        {
            return false;
        }
        let input = match editor
            .history()
            .and_then(|history| history.next_text_field(redo))
        {
            Some(ProjectTextField::Title) => editor.draft.as_ref().map(|draft| &draft.title),
            Some(ProjectTextField::Code(field)) => editor.project_code_editor(field),
            None => return self.focused_object_history(editor, redo, window, cx),
        };
        input.is_some_and(|input| {
            input.focus_handle(cx).is_focused(window)
                && input.read(cx).is_editable()
                && !input.read(cx).is_composing()
        })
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
        let Some(history) = project.and_then(ProjectEditor::history) else {
            return (false, false);
        };
        if let Some(editor) = project
            && editor.pending(cx)
        {
            return (
                editor.can_prepare_edit()
                    && !editor.project_code_composing(cx)
                    && !self.redo_blocked_by_draft(cx),
                false,
            );
        }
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
        if (matches!(cmd, Command::Redo)
            && (self.redo_blocked_by_draft(cx) || preview.read(cx).pending(cx)))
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
        ) {
            // Panel settlement can issue one or more typed operations.
            // None may redeem permission to clear the stack during Undo.
            self.settling_for_undo = matches!(cmd, Command::Undo);
            let settled = self.settle_timeline_edits(window, cx);
            self.settling_for_undo = false;
            if !settled {
                return false;
            }
        }
        // Undo may only publish a group it can immediately reverse. In
        // particular, never redeem an outstanding Apply permission from Play.
        if matches!(cmd, Command::Undo)
            && !self.settle_project_text_with(Command::SettleText, window, cx)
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
        let conflict = self.publication_conflict(owner, cx);
        if let Some(message) = conflict {
            files::alert(message, window, cx);
            return false;
        }
        true
    }

    pub(super) fn publication_conflict(
        &self,
        owner: EditOwner<'_>,
        cx: &App,
    ) -> Option<&'static str> {
        let effect = match owner {
            EditOwner::Effect(target) => Some(target),
            _ => None,
        };
        if self.manager_rename_pending(cx) {
            Some(MANAGER_PENDING)
        } else if self.other_effect_dirty(effect, cx) {
            Some(
                "Finish the edit in the effect window or press Escape there before applying another change.",
            )
        } else if !matches!(owner, EditOwner::Opcode) && self.opcode_draft(cx) {
            Some(super::opcode_drafts::PENDING)
        } else if !matches!(owner, EditOwner::BlueLive) && self.live_dirty(cx) {
            Some("Finish editing the current Blue Live field first.")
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
        }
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
                    "Project text and an instrument field both have edits. Press Escape in the instrument field to cancel that edit before continuing."
                } else {
                    "Finish editing the project text before changing this field."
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
        if !self.settle_live_text(window, cx) {
            return false;
        }
        if self.live_dirty(cx) {
            files::alert(
                "Finish the current Blue Live field or press Escape.",
                window,
                cx,
            );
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
