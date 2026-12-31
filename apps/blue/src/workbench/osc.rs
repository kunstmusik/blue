//! Route local OSC through the same guarded transport operations as the toolbar.
use super::{Playback, Workbench, transport::Cue};
use crate::script_permission::{permitted_unattended, play_needs, ready_helper};
use blue_host::osc::Command;
use gpui_kit::{Context, Window, component::WindowExt};

impl Workbench {
    pub(crate) fn osc_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        // Stop reaches past the permission prompt, to end what waits on it.
        let answers_prompt =
            matches!(command, Command::ScoreStop) && project.read(cx).script_prompt_open();
        if !Self::owns_window(window, cx)
            || (window.has_active_dialog(cx) && !answers_prompt)
            || project.read(cx).prompt_active()
            || self.picking
            || self.clips_modal.active()
        {
            return;
        }

        // Remote transport must not settle a draft, display a history-reset
        // prompt or act on permission to discard a local undo chain.
        if !matches!(command, Command::ScoreStop | Command::BlueLiveAllNotesOff)
            && (project.read(cx).pending(cx)
                || self.competing_project_draft(cx)
                || self.timeline_renaming(cx))
        {
            return;
        }

        match command {
            Command::ScorePlay => {
                if self.offline.is_some() || project.read(cx).transport().is_none() {
                    return;
                }
                let joinable = self.joinable_run(cx).is_some();
                // An active launcher stays owned by its existing shared run.
                let player = self.player.read(cx);
                if player.active() && !joinable && player.clips_status().is_some() {
                    return;
                }
                // Nobody is here to answer, so refuse before anything stops.
                if (!joinable || self.restarts_audio(cx))
                    && (!self.settle_timeline_edits(window, cx)
                        || !permitted_unattended(&project, play_needs, cx))
                {
                    return;
                }
                if self.player.read(cx).active() && !joinable {
                    self.stop_playback(cx);
                }
                self.play_or_join(window, cx);
            }
            Command::ScoreStop => {
                self.cancel_script_prompt(cx);
                if self.player.read(cx).active() {
                    self.stop_transport(cx);
                }
            }
            Command::ScoreRewind | Command::ScoreMarkerNext | Command::ScoreMarkerPrevious => {
                let editor = project.read(cx);
                if editor.transport().is_some() && editor.can_set_range(cx) {
                    let cue = match command {
                        Command::ScoreRewind => Cue::Rewind,
                        Command::ScoreMarkerNext => Cue::Next,
                        _ => Cue::Previous,
                    };
                    self.cue(cue, window, cx);
                }
            }
            Command::BlueLiveOnOff => {
                let player = self.player.read(cx);
                let run = player.clips_status().map(|status| status.run);
                if run.is_none() && (project.read(cx).history().is_none() || player.active()) {
                    return;
                }
                if run.is_some() {
                    self.power(run, window, cx);
                } else {
                    // Without permission this starts the input alone.
                    let _ = ready_helper(&project, cx);
                    self.start_project_audio(window, cx);
                }
            }
            Command::BlueLiveAllNotesOff => {
                if let Some(port) = project
                    .read(cx)
                    .history()
                    .and_then(|history| self.player.read(cx).input_port(history.document()))
                {
                    self.all_notes_off(&port, cx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TARGETS, open_score};
    use gpui_kit::{self as gpui, TestAppContext};
    use std::sync::atomic::Ordering;

    #[gpui::test]
    fn rewind_uses_history_and_respects_dialogs(cx: &mut TestAppContext) {
        let xml = TARGETS.replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime></blueData>",
        );
        let (_dir, shell, mut view) = open_score(cx, &xml, true);
        view.update(|window, cx| {
            window.open_dialog(cx, |dialog, _, _| dialog.title("Project settings"));
            shell.update(cx, |shell, cx| {
                shell.osc_command(Command::ScoreRewind, window, cx)
            });
            window.close_dialog(cx);
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected a project");
            };
            let project = project.clone();
            assert_eq!(project.read(cx).transport().unwrap().patch.range.start, 1.);
            shell.update(cx, |shell, cx| {
                shell.osc_command(Command::ScoreRewind, window, cx)
            });
            let editor = project.read(cx);
            assert_eq!(editor.transport().unwrap().patch.range.start, 0.);
            assert_eq!(
                editor.history().unwrap().undo_label(),
                Some("Rewind to start")
            );
        });
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        cx.read(|cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected a project");
            };
            assert_eq!(project.read(cx).transport().unwrap().patch.range.start, 1.);
        });
    }

    #[gpui::test]
    fn repeated_play_replaces_preparation_and_stop_cancels_it(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let token = shell.player.update(cx, |player, _| player.prepare());
                shell.osc_command(Command::ScorePlay, window, cx);
                assert!(token.load(Ordering::Acquire));
                assert!(shell.player.read(cx).active());
                assert!(shell.player.read(cx).startup_recovery().is_none());
                shell.osc_command(Command::ScoreStop, window, cx);
                assert!(token.load(Ordering::Acquire));
                assert!(!shell.player.read(cx).active());
            });
        });
    }
}
