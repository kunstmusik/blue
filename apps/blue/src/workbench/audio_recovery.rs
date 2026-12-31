//! A restart answers the original, still waiting worker. It never invokes Play.
use super::*;
use blue_host::engine::{StartupFailure, StartupPrompt};

fn reason(failure: StartupFailure) -> &'static str {
    match failure {
        StartupFailure::Configuration => {
            "Check the engine, Csound library and audio output settings."
        }
        StartupFailure::Transport => "Blue could not open the private engine connection.",
        StartupFailure::Launch => "Blue could not launch the engine executable.",
        StartupFailure::Exited => "The engine exited before its private connection was ready.",
        StartupFailure::EndpointTimeout => {
            "The engine did not open its private connection in time."
        }
    }
}

// Construct the whole report from known values. Child output, environment
// variables, file names and project content never enter this clipboard path.
fn diagnostics(prompt: &StartupPrompt) -> String {
    let recovery = if prompt.automatic_attempted {
        "One automatic retry after an endpoint timeout failed."
    } else {
        "No automatic retry was safe."
    };
    format!(
        "Operation: Project Play\nSession: Private Blue Engine owned by this project window\nFailure: {}\nCommunication: Not ready. No project commands sent.\nCleanup: No child remains for this attempt.\nRecovery: {recovery}\nOutcome: Playback did not start.",
        reason(prompt.failure)
    )
}

impl Workbench {
    pub(super) fn recovery_label(&self, cx: &App) -> Option<&'static str> {
        let player = self.player.read(cx);
        if player.active() && player.startup_recovery().is_some_and(|s| s.recovering()) {
            Some("RECOVERING")
        } else if self
            .audio_recovered
            .as_ref()
            .is_some_and(|(epoch, _)| *epoch == player.transport_epoch())
        {
            Some("RECOVERED")
        } else {
            None
        }
    }

    fn report_recovered(&mut self, epoch: u64, cx: &mut Context<Self>) {
        let clear = cx.spawn(async move |owner, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(3))
                .await;
            let _ = owner.update(cx, |shell, cx| {
                if shell
                    .audio_recovered
                    .as_ref()
                    .is_some_and(|(run, _)| *run == epoch)
                {
                    shell.audio_recovered = None;
                    cx.notify();
                }
            });
        });
        self.audio_recovered = Some((epoch, clear));
        cx.notify();
    }

    pub(super) fn recover_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let player = self.player.read(cx);
        let Some(startup) = player.startup_recovery().cloned() else {
            return;
        };
        if startup.take_recovered() && !player.failed {
            self.report_recovered(player.transport_epoch(), cx);
            return;
        }
        if self.retired
            || !player.active()
            || !startup.recovering()
            || self.frame_prompt_active(cx)
            || self.picking
            || self.close_prompt_busy(window, cx)
            || self.project_has_modal(window, cx)
        {
            return;
        }
        let Some(prompt) = startup.take_prompt() else {
            return;
        };
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let Some(lease) = crate::recovery::claim_project_question(project.entity_id(), cx) else {
            return;
        };
        let Some(scope) = project.read(cx).playback_scope() else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Critical,
            "Audio Engine Recovery Failed",
            Some(reason(prompt.failure)),
            &["Restart Audio Engine", "Show Diagnostics", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let Ok(answer) = answer.await else { return };
            let _ = cx.update(|window, cx| {
                let _ = owner.update(cx, |shell, cx| {
                    let player = shell.player.read(cx);
                    if !Self::owns_window(window, cx)
                        || shell.retired
                        || !player.active()
                        || !matches!(&shell.playback, Playback::Project(p) if p.read(cx).playback_scope().as_ref() == Some(&scope))
                        || !player
                            .startup_recovery()
                            .is_some_and(|s| Arc::ptr_eq(s, &startup) && s.recovering())
                    {
                        return;
                    }
                    match answer {
                        0 => prompt.restart(),
                        1 => shell.show_audio_diagnostics(&prompt, lease, window, cx),
                        _ => {}
                    }
                });
            });
        })
        .detach();
    }

    fn show_audio_diagnostics(
        &self,
        prompt: &StartupPrompt,
        lease: std::rc::Rc<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let report = diagnostics(prompt);
        let epoch = self.player.read(cx).transport_epoch();
        let answer = window.prompt(
            PromptLevel::Info,
            "Audio Engine Diagnostics",
            Some(&report),
            &[
                PromptButton::cancel("Close"),
                PromptButton::new("Copy Diagnostics"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let _lease = lease;
            if let Ok(1) = answer.await {
                let _ = cx.update(|window, cx| {
                    let _ = owner.update(cx, |shell, cx| {
                        if Self::owns_window(window, cx)
                            && !shell.retired
                            && shell.player.read(cx).transport_epoch() == epoch
                        {
                            cx.write_to_clipboard(ClipboardItem::new_string(report));
                        }
                    });
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::StartupFailure;
    use crate::test_support::{SINE, open_score};
    use gpui_kit::{self as gpui, TestAppContext};
    use std::{
        sync::atomic::AtomicBool,
        thread,
        time::{Duration, Instant},
    };

    #[gpui::test]
    fn audio_recovery_requires_a_current_play_and_copies_only_the_report(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        let player = cx.read(|cx| shell.read(cx).player.clone());
        for (answer, stale) in [
            ("Cancel", false),
            ("Show Diagnostics", false),
            ("Restart Audio Engine", true),
            ("Restart Audio Engine", false),
        ] {
            let startup = view.update(|_, cx| {
                player.update(cx, |p, cx| {
                    p.prepare_score_request(true);
                    p.report_input("/private/project.blue: authored text".into(), cx);
                    p.startup_recovery().unwrap().clone()
                })
            });
            let request = startup.clone();
            let worker = thread::spawn(move || {
                request.retry(StartupFailure::Exited, &AtomicBool::default())
            });
            let start = Instant::now();
            while !startup.recovering() {
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::yield_now();
            }
            let competing = view.update(|_, cx| {
                let super::Playback::Project(project) = &shell.read(cx).playback else {
                    panic!()
                };
                crate::recovery::claim_project_question(project.entity_id(), cx).unwrap()
            });
            view.update(|_, cx| player.update(cx, |_, cx| cx.notify()));
            view.run_until_parked();
            drop(competing);
            assert!(!cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
            view.update(|_, cx| {
                player.update(cx, |p, cx| {
                    assert_eq!(p.status(), "Recovering Audio Engine…");
                    cx.notify();
                })
            });
            view.run_until_parked();
            assert!(cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
            assert!(view.debug_bounds("audio-recovery-status").is_some());
            if stale {
                view.update(|_, cx| {
                    player.update(cx, |p, _| {
                        p.prepare_score();
                    })
                });
            }
            cx.simulate_prompt_answer(answer);
            view.run_until_parked();
            if answer == "Show Diagnostics" {
                assert!(cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
                cx.simulate_prompt_answer("Copy Diagnostics");
                view.run_until_parked();
                let report = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
                for field in [
                    "Operation:",
                    "Session:",
                    "Failure:",
                    "Communication:",
                    "Cleanup:",
                    "Recovery:",
                    "Outcome:",
                ] {
                    assert!(report.contains(field));
                }
                assert!(!report.contains("private/project") && !report.contains("authored text"));
            }
            assert!(!cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
            assert_eq!(
                worker.join().unwrap(),
                !stale && answer == "Restart Audio Engine"
            );
        }
    }

    #[gpui::test]
    fn audio_recovery_does_not_displace_the_editor_or_resize_the_toolbar(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        view.dispatch_action(crate::ShowScoreEditor);
        view.run_until_parked();
        let toolbar = view.debug_bounds("blue-toolbar").unwrap();
        view.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.report_recovered(shell.player.read(cx).transport_epoch(), cx);
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("audio-recovery-status").is_some());
        assert!(view.debug_bounds("output-copy").is_none());
        assert_eq!(view.debug_bounds("blue-toolbar"), Some(toolbar));
        cx.executor().advance_clock(Duration::from_secs(4));
        view.run_until_parked();
        assert!(view.debug_bounds("audio-recovery-status").is_none());
    }
}
