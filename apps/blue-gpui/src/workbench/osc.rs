//! Route local OSC through the same guarded transport operations as the toolbar.
use super::{Playback, Workbench, transport::Cue};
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
        if !Self::owns_window(window, cx)
            || window.has_active_dialog(cx)
            || project.read(cx).prompt_active()
            || self.picking
            || self.clips_modal.active()
        {
            return;
        }

        let editor = project.read(cx);
        let player = self.player.read(cx);
        match command {
            Command::ScorePlay => {
                if self.offline.is_none() && editor.transport().is_some() {
                    // Play is a fresh request for ordinary Score playback. An
                    // active launcher stays owned by its existing shared run.
                    if player.active() && self.joinable_run(cx).is_none() {
                        if player.clips_status().is_some() {
                            return;
                        }
                        self.stop_playback(cx);
                    }
                    self.play_or_join(window, cx);
                }
            }
            Command::ScoreStop => {
                if player.active() {
                    self.stop_transport(cx);
                }
            }
            Command::ScoreRewind | Command::ScoreMarkerNext | Command::ScoreMarkerPrevious => {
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
                let run = player.clips_status().map(|status| status.run);
                if run.is_some() || (editor.history().is_some() && !player.active()) {
                    self.power(run, window, cx);
                }
            }
            Command::BlueLiveAllNotesOff => {
                if let Some(port) = editor
                    .history()
                    .and_then(|history| player.input_port(history.document()))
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
                shell.osc_command(Command::ScoreStop, window, cx);
                assert!(token.load(Ordering::Acquire));
                assert!(!shell.player.read(cx).active());
            });
        });
    }
}
