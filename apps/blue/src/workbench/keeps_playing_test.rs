//! Edits made while Play is being prepared, through the window.
use super::{Playback, Workbench};
use crate::{
    csound,
    engine::{Player, TestPerformance},
    project::{Command, PlaybackCompletion, ProjectEditor},
};
use blue_data::project::{
    ArrangementEdit, AudioClipEdit, ClipSoundType, ClipsEdit, ClipsExpected, ClipsSlot, MarkerEdit,
    MarkerPatch, MixerEdit, ProjectDocument, ProjectOperation, ScoreGroupType, ScriptKind,
    StructureEdit,
};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, InputEvent as _, MouseButton, MouseDownEvent,
    MouseUpEvent, TestAppContext, VisualTestContext, component::Root,
};
use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering};
use std::{sync::mpsc::RecvTimeoutError, time::Duration};

struct Opened<'a> {
    _directory: tempfile::TempDir,
    shell: Entity<Workbench>,
    preview: Entity<ProjectEditor>,
    player: Entity<Player>,
    cx: &'a mut VisualTestContext,
}

fn open<'a>(cx: &'a mut TestAppContext, xml: &str, flags: &[&str]) -> Opened<'a> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("edit.blue");
    std::fs::write(&path, xml).unwrap();
    let mut args: Vec<std::ffi::OsString> = flags.iter().map(Into::into).collect();
    args.extend(["--edit-project".into(), path.into_os_string()]);
    let input = crate::parse_input(args.into_iter()).unwrap();
    Opened {
        _directory: directory,
        ..open_input(cx, input)
    }
}

fn open_input<'a>(cx: &'a mut TestAppContext, input: crate::Input) -> Opened<'a> {
    let directory = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        gpui::init(cx);
        csound::register();
        crate::bind_actions(cx);
    });
    let mut shell = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workbench = cx.new(|cx| Workbench::new(input, window, cx));
        shell = Some(workbench.clone());
        Root::new(workbench, window, cx)
    });
    let shell: Entity<Workbench> = shell.unwrap();
    cx.run_until_parked();
    let (preview, player) = cx.update(|_, cx| {
        let shell = shell.read(cx);
        let Playback::Project(preview) = &shell.playback else {
            panic!("a project")
        };
        (preview.clone(), shell.player.clone())
    });
    Opened {
        _directory: directory,
        shell,
        preview,
        player,
        cx,
    }
}

impl Opened<'_> {
    fn document(&mut self) -> ProjectDocument {
        let preview = self.preview.clone();
        self.cx
            .update(|_, cx| preview.read(cx).history().unwrap().document().clone())
    }

    fn edit(&mut self, make: impl FnOnce(&ProjectDocument) -> ProjectOperation) {
        let operation = make(&self.document());
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            assert!(shell.update(cx, |shell, cx| shell.script_edit(operation, window, cx)));
        });
    }

    fn command(&mut self, command: Command<'_>) {
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.run_project_command(command, window, cx);
            });
        });
        self.cx.run_until_parked();
    }

    fn log(&mut self) -> String {
        let player = self.player.clone();
        (self.cx).update(|_, cx| player.update(cx, |player, _| player.test_log().to_string()))
    }

    /// What Play does before the compiler runs.
    fn prepare(&mut self) -> (Arc<AtomicBool>, PlaybackCompletion, ProjectDocument) {
        let (preview, player) = (self.preview.clone(), self.player.clone());
        self.cx.update(|_, cx| {
            let token = player.update(cx, |player, _| player.prepare_score());
            let snapshot = preview.read(cx).playback_snapshot().unwrap();
            let compiled = snapshot.document().clone();
            let runtime =
                crate::engine::runtime::Runtime::capture(crate::settings::runtime_preferences(cx));
            let completion = snapshot.compile_with_runtime(token.clone(), Arc::default(), &runtime);
            (token, completion, compiled)
        })
    }

    /// Deliver the compiled pass. Returns whether it started.
    fn finish(
        &mut self,
        (token, completion, compiled): (Arc<AtomicBool>, PlaybackCompletion, ProjectDocument),
    ) -> bool {
        let shell = self.shell.clone();
        let directory = self._directory.path().to_owned();
        let mut started = false;
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.finish_project_playback(
                    &token,
                    completion,
                    window,
                    cx,
                    |player, _, _, _, _| {
                        started = true;
                        let kind = TestPerformance::Ordinary;
                        player.install_test_performance(kind, &compiled, &directory);
                    },
                );
            });
        });
        started
    }
}

const STUDY: &str = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");

fn level(document: &ProjectDocument) -> ProjectOperation {
    let target = document.mixer_snapshot().channels[0].id.clone();
    let edit = MixerEdit::SetChannelLevel {
        target,
        level: -11.,
    };
    ProjectOperation::Mixer(document.mixer_patch(edit))
}

fn add_instrument(document: &ProjectDocument) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(ArrangementEdit::Add {}))
}

fn add_marker(document: &ProjectDocument) -> ProjectOperation {
    ProjectOperation::Marker(MarkerPatch {
        document: document.document_id().into(),
        revision: document.revision(),
        op: MarkerEdit::Add {
            beat: 8.,
            name: None,
        },
    })
}

const NOTICE: &str = "heard on the next Play";

#[gpui::test]
fn a_pass_prepared_during_edits_starts_and_follows_them(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    let prepared = opened.prepare();
    opened.edit(add_instrument);
    opened.edit(level);
    let token = prepared.0.clone();
    assert!(!token.load(Ordering::Acquire));
    assert!(opened.finish(prepared));

    let player = opened.player.clone();
    let parameters = opened.document().automation_snapshot().parameters;
    let level = parameters
        .into_iter()
        .find(|p| p.id == "source-level")
        .unwrap();
    let channel = opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            assert!(player.active());
            assert!(player.test_log().contains(NOTICE));
            player.test_written();
            player.test_channel(&level.owner, &level.id).unwrap()
        })
    });
    // A control the pass compiled still reaches it.
    opened.edit(|d| {
        let target = d.mixer_snapshot().channels[0].id.clone();
        let edit = MixerEdit::SetChannelLevel { target, level: -5. };
        ProjectOperation::Mixer(d.mixer_patch(edit))
    });
    let written = opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.test_written().0));
    assert!(
        written.iter().any(|(name, _)| *name == channel),
        "{written:?}"
    );

    // The next Play compiles the saved project.
    opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.stop()));
    let (_, completion, _) = opened.prepare();
    assert!(completion.result.unwrap().compiled_from(&opened.document()));
}

#[gpui::test]
fn a_silent_edit_during_preparation_says_nothing(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    let prepared = opened.prepare();
    opened.edit(add_marker);
    assert!(opened.finish(prepared));
    let player = opened.player.clone();
    opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            assert!(player.active());
            assert!(!player.test_log().contains(NOTICE));
        })
    });
}

#[gpui::test]
fn stop_after_an_edit_cancels_the_preparation(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    let prepared = opened.prepare();
    opened.edit(add_instrument);
    let shell = opened.shell.clone();
    opened
        .cx
        .update(|_, cx| shell.update(cx, |shell, cx| shell.stop_playback(cx)));
    assert!(prepared.0.load(Ordering::Acquire));
    assert!(!opened.finish(prepared));
}

/// Press Play on a scripted project, and do `then` before the compiler runs.
fn play_scripted(cx: &mut TestAppContext, then: fn(&mut ProjectEditor)) -> (String, String, bool) {
    let xml = include_str!("../../../../rust/fixtures/scripted.blue");
    let opened = open(cx, xml, &["--javascript"]);
    let (shell, preview, player) = (
        opened.shell.clone(),
        opened.preview.clone(),
        opened.player.clone(),
    );
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.play_or_join(window, cx));
        assert_eq!(player.read(cx).status(), "Generating CSD…");
        preview.update(cx, |preview, _| then(preview));
    });
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            let log = player.test_log().to_string();
            (player.status(), log, player.active())
        })
    })
}

#[gpui::test]
fn a_withdrawn_permission_cancels_the_preparation_and_says_why(cx: &mut TestAppContext) {
    let (status, log, active) = play_scripted(cx, |preview| preview.revoke(ScriptKind::JavaScript));
    assert!(!active);
    assert_eq!(status, "Failed");
    assert!(log.contains(crate::script_permission::REVOKED), "{log}");
}

#[gpui::test]
fn the_withdraw_button_cancels_the_preparation(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/scripted.blue");
    let opened = open(cx, xml, &["--javascript"]);
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    let panel = crate::workbench::PanelKey::ProjectProperties;
    (opened.cx).simulate_keystrokes(panel.shortcut().unwrap());
    opened.cx.run_until_parked();
    let button = (opened.cx.debug_bounds("scripts-withdraw-javascript")).expect("the button");
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.play_or_join(window, cx));
        assert_eq!(player.read(cx).status(), "Generating CSD…");
        // Both halves of the click, before the compiler's result is delivered.
        let position = button.center();
        window.dispatch_event(
            MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    });
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            assert!(!player.active());
            let log = player.test_log().to_string();
            assert!(log.contains(crate::script_permission::REVOKED), "{log}");
        })
    });
}

/// Only the clip needs JavaScript, so Play does not ask for it.
const SCRIPTED_CLIP: &str = r##"<blueData version="3.0.0">
    <score><trackLayerGroup name="Tracks" uniqueId="group"><tracks>
        <track name="One" uniqueId="one"/></tracks></trackLayerGroup></score>
    <clips version="1"><scene id="scene" name="Scene" color="#404040">
        <clip id="script" groupId="group" trackId="one" mode="loop">
            <soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="false">
                <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
                <name>Script</name><javaScriptCode>score = 'i1 0 1';</javaScriptCode>
            </soundObject></clip>
    </scene></clips>
</blueData>"##;

#[gpui::test]
fn a_permission_withdrawn_during_preparation_does_not_reach_the_clips(cx: &mut TestAppContext) {
    let opened = open(cx, SCRIPTED_CLIP, &["--javascript"]);
    let (shell, preview, player) = (
        opened.shell.clone(),
        opened.preview.clone(),
        opened.player.clone(),
    );
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.play_or_join(window, cx));
        assert_eq!(player.read(cx).status(), "Generating CSD…");
        preview.update(cx, |preview, _| preview.revoke(ScriptKind::JavaScript));
    });
    opened.cx.run_until_parked();
    // The session compiles the clips on its own thread.
    for _ in 0..500 {
        let log = opened
            .cx
            .update(|_, cx| player.update(cx, |player, _| player.test_log().to_string()));
        if log.contains("Shared Clips unavailable") {
            assert!(log.contains("javascript"), "{log}");
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the clip was compiled");
}

#[gpui::test]
fn an_edit_that_a_compiling_session_cannot_take_waits(cx: &mut TestAppContext) {
    use blue_data::project::LiveEdit;
    let mut opened = open(cx, STUDY, &[]);
    let compiled = opened.document();
    opened.edit(add_marker);
    let latest = opened.document();
    let player = opened.player.clone();
    for kind in [
        LiveEdit::Clips,
        LiveEdit::MixerRouting,
        LiveEdit::MixerEffects,
        LiveEdit::Bypass,
    ] {
        opened.cx.update(|_, cx| {
            player.update(cx, |player, _| {
                player.stop();
                player.install_test_clips_launcher(&compiled, true, false, 48_000., 64, vec![]);
                player.set_test_compiling();
                let notice = player.reconcile(Some((&latest, kind)));
                assert!(notice.is_some(), "{kind:?}");
                assert!(player.out_of_date(None), "{kind:?}");
            })
        });
    }
    // A control value is delivered once the session starts.
    opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            player.stop();
            player.install_test_clips_launcher(&compiled, true, false, 48_000., 64, vec![]);
            player.set_test_compiling();
            assert!((player.reconcile(Some((&latest, LiveEdit::Manual)))).is_none());
            assert!(!player.out_of_date(None));
        })
    });
}

#[gpui::test]
fn project_audio_restored_after_save_as_uses_the_new_folder(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");
    let mut opened = open(cx, xml, &[]);
    let block = opened.cx.debug_bounds("timeline-block-0-0-0").unwrap();
    opened.cx.simulate_click(block.center(), Default::default());
    opened.cx.run_until_parked();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    let now = opened.document();
    let jobs = opened.cx.update(|window, cx| {
        let jobs = player.update(cx, |player, _| {
            player.test_without_shared_audition = true;
            (player.install_test_clips_launcher(&now, true, false, 48_000., 64, vec![])).0
        });
        shell.update(cx, |shell, cx| shell.script_audition(window, cx));
        jobs
    });
    opened.cx.run_until_parked();
    if opened.cx.has_pending_prompt() {
        opened.cx.simulate_prompt_answer("Render separately");
        opened.cx.run_until_parked();
    }
    let job = jobs.recv_timeout(Duration::from_secs(5)).unwrap();
    let crate::engine::LauncherCommand::YieldAudition { reply, .. } = job.0 else {
        panic!("a yield, not {:?}", job.0);
    };
    let elsewhere = tempfile::tempdir().unwrap();
    opened.command(Command::SaveAs(&elsewhere.path().join("moved.blue")));
    // The selection goes, so the audition is no longer wanted once it yields.
    opened.cx.simulate_keystrokes("backspace");
    opened.cx.run_until_parked();
    reply.send(true).unwrap();
    opened
        .cx
        .executor()
        .advance_clock(Duration::from_millis(50));
    opened.cx.run_until_parked();
    let preview = opened.preview.clone();
    opened.cx.update(|_, cx| {
        let directory = preview.read(cx).directory().map(std::path::Path::to_owned);
        assert!(player.read(cx).clips_status().is_some(), "restored");
        assert!(!player.read(cx).out_of_date(directory.as_deref()));
    });
}

#[gpui::test]
fn play_after_an_edit_does_not_ask_for_what_only_clips_run(cx: &mut TestAppContext) {
    let mut opened = open(cx, SCRIPTED_CLIP, &[]);
    let document = opened.document();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    opened.cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            let (_, status) =
                player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            cx.notify();
        })
    });
    opened.edit(add_instrument);
    let run = opened.cx.update(|window, cx| {
        let run = player.read(cx).clips_status().unwrap().run;
        shell.update(cx, |shell, cx| shell.play_or_join(window, cx));
        run
    });
    opened.cx.update(|_, cx| {
        let status = player.read(cx).clips_status().expect("Project Audio");
        assert_ne!(status.run, run, "compiled again without asking");
    });
}

#[gpui::test]
fn a_changed_script_ends_the_grant_and_leaves_the_preparation(cx: &mut TestAppContext) {
    // What an edit of a script does, unlike the user's own withdrawal.
    let (status, log, _) = play_scripted(cx, |preview| preview.withdraw(ScriptKind::JavaScript));
    assert_ne!(status, "Stopped");
    assert!(!log.contains(crate::script_permission::REVOKED), "{log}");
}

#[gpui::test]
fn an_edit_leaves_an_audition_to_finish(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");
    let mut opened = open(cx, xml, &[]);
    let block = opened.cx.debug_bounds("timeline-block-0-0-0").unwrap();
    opened.cx.simulate_click(block.center(), Default::default());
    opened.cx.run_until_parked();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    let marker = add_marker(&opened.document());
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.script_audition(window, cx);
            assert!(shell.player.read(cx).preparing());
            assert!(shell.script_edit(marker, window, cx));
        });
    });
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        // It started, rather than being dropped as stale.
        assert_ne!(player.read(cx).status(), "Stopped");
    });
}

/// Whether Play, asked of a waiting Project Audio session, compiled it again
/// rather than handing the request to it.
fn play_of_waiting_audio(
    cx: &mut TestAppContext,
    before: fn(&mut Opened),
    osc: bool,
    sounding: bool,
) -> (bool, String) {
    let mut opened = open(cx, STUDY, &[]);
    let document = opened.document();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    let (jobs, _status) = opened.cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            let (jobs, status) =
                player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
            let mut latest = status.lock().unwrap();
            latest.score_end = Some(16.);
            if sounding {
                latest.state = Some(Arc::new(playing(document.revision())));
            }
            drop(latest);
            player.poll_test_server();
            cx.notify();
            (jobs, status)
        })
    });
    // Keep a restarted session from launching the engine; these tests only check
    // whether Play replaced the waiting launcher.
    let generation = opened.cx.update(|_, cx| player.read(cx).generation.clone());
    let held = generation.lock().unwrap();
    before(&mut opened);
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            if osc {
                shell.osc_command(blue_host::osc::Command::ScorePlay, window, cx);
            } else {
                shell.play_or_join(window, cx);
            }
        });
        // The new session is Project Audio too.
        assert!(player.read(cx).clips_status().is_some_and(|s| s.powered));
    });
    let again = match jobs.recv_timeout(Duration::from_secs(5)) {
        Ok(_) => false,
        Err(RecvTimeoutError::Disconnected) => true,
        Err(RecvTimeoutError::Timeout) => panic!("Play did nothing"),
    };
    let log = opened.log();
    // Cancel before releasing generation so the worker never opens audio.
    opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.stop()));
    drop(held);
    (again, log)
}

#[gpui::test]
fn play_compiles_waiting_audio_again_after_an_edit(cx: &mut TestAppContext) {
    assert!(play_of_waiting_audio(cx, |o| o.edit(add_instrument), false, false).0);
}

#[gpui::test]
fn osc_play_compiles_waiting_audio_again_after_an_edit(cx: &mut TestAppContext) {
    assert!(play_of_waiting_audio(cx, |o| o.edit(add_instrument), true, false).0);
}

#[gpui::test]
fn play_beside_sounding_clips_joins_what_they_compiled(cx: &mut TestAppContext) {
    let (again, log) = play_of_waiting_audio(cx, |o| o.edit(add_instrument), false, true);
    assert!(!again);
    assert!(log.contains(NOTICE), "{log}");
}

/// Play on waiting Project Audio that was compiled again and cannot take the
/// Score, with `then` before the workbench hears of it.
fn refused_after_restart(
    cx: &mut TestAppContext,
    then: fn(&mut Workbench, &mut gpui_kit::Context<Workbench>),
) -> (bool, bool, String) {
    let mut opened = open(cx, STUDY, &[]);
    let document = opened.document();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    opened.cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            let (_, status) =
                player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            cx.notify();
        })
    });
    opened.edit(add_instrument);
    // GPUI does not control the launcher's OS thread. Keep the worker
    // from exiting and disconnecting its queue before Play is pending.
    let generation = opened.cx.update(|_, cx| player.read(cx).generation.clone());
    let held = generation.lock().unwrap();
    let run = opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.play_or_join(window, cx);
            let status = player.read(cx).clips_status().unwrap();
            assert!(status.powered && status.state.is_none());
            let run = status.run;
            assert!(player.read(cx).transport_pending());
            then(shell, cx);
            player.update(cx, |player, cx| {
                player.refuse_test_score("No events.");
                cx.notify();
            });
            run
        })
    });
    // The refusal observer ran during update. A fallback Score compile
    // also takes generation, so release it before driving the executor.
    drop(held);
    opened.cx.run_until_parked();
    let (kept, replaced) = opened.cx.update(|_, cx| {
        let player = player.read(cx);
        let kept = player
            .clips_status()
            .is_some_and(|status| status.run == run);
        (kept, player.replaced_by(run).is_some())
    });
    let log = opened.log();
    // Stop before returning so any fallback worker is cancelled cleanly; the
    // Endpoint::open test guard prevents real audio even if it runs.
    opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.stop()));
    (kept, replaced, log)
}

#[gpui::test]
fn a_score_that_cannot_share_after_a_restart_plays_without_project_audio(cx: &mut TestAppContext) {
    let (kept, replaced, log) = refused_after_restart(cx, |_, _| {});
    assert!(!kept && replaced);
    assert!(log.contains("Project Audio was turned off"), "{log}");
}

#[gpui::test]
fn stop_holds_when_the_refusal_and_its_results_arrive_together(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    let document = opened.document();
    let (shell, player) = (opened.shell.clone(), opened.player.clone());
    opened.cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            let (_, status) =
                player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            cx.notify();
        })
    });
    opened.edit(add_instrument);
    // Keep the new session's worker from publishing anything of its own.
    let generation = opened.cx.update(|_, cx| player.read(cx).generation.clone());
    let held = generation.lock().unwrap();
    let run = opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.play_or_join(window, cx);
            let run = player.read(cx).clips_status().unwrap().run;
            shell.stop_transport(cx);
            player.update(cx, |player, cx| {
                player.publish_test_refusal("No events.", &document);
                player.poll_test_server();
                cx.notify();
            });
            run
        })
    });
    // Whatever Play then compiles takes this too.
    drop(held);
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        let player = player.read(cx);
        assert_eq!(player.clips_status().map(|status| status.run), Some(run));
        assert!(player.replaced_by(run).is_none());
    });
    opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.stop()));
}

/// Start a session that runs the clip's script, take the permission back
/// with the button before it has run, and check that the session ends.
fn withdrawn_while_compiling(cx: &mut TestAppContext, start: fn(&mut Opened)) {
    let mut opened = open(cx, SCRIPTED_CLIP, &["--javascript"]);
    let player = opened.player.clone();
    let generation = opened.cx.update(|_, cx| player.read(cx).generation.clone());
    // The session's worker waits for this before it compiles.
    let held = generation.lock().unwrap();
    start(&mut opened);
    opened
        .cx
        .update(|_, cx| assert!(player.read(cx).clips_active()));
    // Starting may have brought another panel to the front.
    let shell = opened.shell.clone();
    opened.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(crate::workbench::PanelKey::ProjectProperties, window, cx)
        });
    });
    opened.cx.run_until_parked();
    let button = (opened.cx.debug_bounds("scripts-withdraw-javascript")).expect("the button");
    opened
        .cx
        .simulate_click(button.center(), Default::default());
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(!player.active() && !player.clips_active());
        assert_eq!(player.failure(), Some(crate::script_permission::REVOKED));
    });
    drop(held);
}

fn power_on(opened: &mut Opened) {
    let document = opened.document();
    let (preview, player) = (opened.preview.clone(), opened.player.clone());
    opened.cx.update(|_, cx| {
        let host = preview.read(cx).host_options().unwrap();
        player.update(cx, |player, cx| {
            let first = crate::engine::LauncherCommand::Power;
            (player.start_clips(document, None, host, None, first, cx)).unwrap();
        });
    });
}

#[gpui::test]
fn withdraw_ends_project_audio_that_is_still_compiling(cx: &mut TestAppContext) {
    withdrawn_while_compiling(cx, power_on);
}

#[gpui::test]
fn withdraw_ends_a_clip_launch_that_is_still_compiling(cx: &mut TestAppContext) {
    withdrawn_while_compiling(cx, |opened| {
        let shell = opened.shell.clone();
        opened.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.activate_panel(crate::workbench::PanelKey::Clips, window, cx)
            });
        });
        opened.cx.run_until_parked();
        let launch = (opened.cx.debug_bounds("clips-launch-scene-0")).expect("the scene");
        opened
            .cx
            .simulate_click(launch.center(), Default::default());
        opened.cx.run_until_parked();
    });
}

#[gpui::test]
fn withdraw_ends_a_restart_for_play_that_is_still_compiling(cx: &mut TestAppContext) {
    withdrawn_while_compiling(cx, |opened| {
        let document = opened.document();
        let (shell, player) = (opened.shell.clone(), opened.player.clone());
        opened.cx.update(|_, cx| {
            player.update(cx, |player, cx| {
                let (_, status) =
                    player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
                status.lock().unwrap().score_end = Some(16.);
                player.poll_test_server();
                cx.notify();
            })
        });
        opened.edit(add_instrument);
        opened.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.play_or_join(window, cx));
        });
    });
}

#[gpui::test]
fn a_changed_script_leaves_a_session_that_is_compiling(cx: &mut TestAppContext) {
    let mut opened = open(cx, SCRIPTED_CLIP, &["--javascript"]);
    let (preview, player) = (opened.preview.clone(), opened.player.clone());
    let generation = opened.cx.update(|_, cx| player.read(cx).generation.clone());
    let held = generation.lock().unwrap();
    power_on(&mut opened);
    opened.cx.update(|_, cx| {
        preview.update(cx, |preview, cx| {
            preview.withdraw(ScriptKind::JavaScript);
            cx.notify();
        });
    });
    opened.cx.run_until_parked();
    opened
        .cx
        .update(|_, cx| assert!(player.read(cx).clips_active()));
    opened
        .cx
        .update(|_, cx| player.update(cx, |player, _| player.stop()));
    drop(held);
}

#[gpui::test]
fn stop_just_after_a_restart_parks_and_keeps_project_audio(cx: &mut TestAppContext) {
    // Before the new session has said anything about its transport.
    let (kept, replaced, log) = refused_after_restart(cx, |shell, cx| shell.stop_transport(cx));
    assert!(kept && !replaced);
    assert!(!log.contains("Project Audio was turned off"), "{log}");
}

#[gpui::test]
fn play_keeps_waiting_audio_that_is_current(cx: &mut TestAppContext) {
    assert!(!play_of_waiting_audio(cx, |_| {}, false, false).0);
}

#[gpui::test]
fn play_keeps_waiting_audio_after_a_silent_edit(cx: &mut TestAppContext) {
    assert!(!play_of_waiting_audio(cx, |o| o.edit(add_marker), false, false).0);
}

#[gpui::test]
fn play_keeps_waiting_audio_after_an_edit_is_undone(cx: &mut TestAppContext) {
    let edit_and_undo = |opened: &mut Opened| {
        opened.edit(add_instrument);
        opened.command(Command::Undo);
    };
    assert!(!play_of_waiting_audio(cx, edit_and_undo, false, false).0);
}

#[gpui::test]
fn an_undone_edit_leaves_no_notice(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    let prepared = opened.prepare();
    opened.edit(add_instrument);
    opened.command(Command::Undo);
    assert!(opened.finish(prepared));
    assert!(!opened.log().contains(NOTICE), "{}", opened.log());
    // Nor one that was written before anything showed it.
    opened.edit(add_instrument);
    opened.command(Command::Undo);
    assert!(!opened.log().contains(NOTICE), "{}", opened.log());
}

#[gpui::test]
fn a_clip_edit_without_a_clip_performance_says_nothing(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    opened.edit(|d| {
        let edit = StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        };
        ProjectOperation::Structure(d.structure_patch(edit))
    });
    opened.edit(|d| ProjectOperation::Clips(d.clips_patch(ClipsEdit::CreateScene {})));
    let prepared = opened.prepare();
    opened.edit(|d| {
        let clips = d.clips_snapshot().unwrap();
        let edit = ClipsEdit::CreateClip {
            slot: ClipsSlot {
                scene_id: clips.scenes[0].id.clone(),
                group_id: clips.tracks[0].group_id.clone(),
                track_id: clips.tracks[0].track_id.clone(),
            },
            expected: ClipsExpected::Keep,
            object_type: ClipSoundType::GenericScore,
        };
        ProjectOperation::Clips(d.clips_patch(edit))
    });
    assert!(opened.finish(prepared));
    assert!(!opened.log().contains(NOTICE), "{}", opened.log());
}

#[gpui::test]
fn media_repaired_in_place_is_reported_and_compiled_again(cx: &mut TestAppContext) {
    let mut opened = open(cx, STUDY, &[]);
    opened.edit(|d| {
        let edit = StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        };
        ProjectOperation::Structure(d.structure_patch(edit))
    });
    let track = |d: &ProjectDocument| {
        let groups = d.keyed_score_timeline().into_iter();
        let group = { groups }.rfind(|g| g.kind == "tracks").unwrap();
        group.layers[0].key.to_opaque_id()
    };
    opened.edit(|d| {
        let edit = AudioClipEdit::Create {
            name: "Take".into(),
            path: "take.wav".into(),
            channels: 2,
            duration_seconds: 4.,
            start_beat: 0.,
        };
        ProjectOperation::AudioClip(d.audio_clip_patch(track(d), edit))
    });
    let document = opened.document();
    let (player, directory) = (opened.player.clone(), opened._directory.path().to_owned());
    write_silence(&directory.join("take.wav"));
    let _performer = opened.cx.update(|_, cx| {
        player.update(cx, |player, _| {
            let kind = TestPerformance::Ordinary;
            player.install_test_performance(kind, &document, &directory)
        })
    });
    opened.edit(|d| {
        let clips = d.keyed_score_timeline().into_iter();
        let group = { clips }.rfind(|g| g.kind == "tracks").unwrap();
        let clip = group.layers[0].clips[0].key.to_opaque_id();
        let edit = AudioClipEdit::Relink {
            path: "take.wav".into(),
            channels: 2,
            duration_seconds: 4.,
        };
        ProjectOperation::AudioClip(d.audio_clip_patch(clip, edit))
    });
    assert_eq!(opened.document().revision(), document.revision());
    assert!(opened.log().contains(NOTICE), "{}", opened.log());
    opened.cx.update(|_, cx| {
        assert!(player.read(cx).out_of_date(Some(&directory)));
    });
}

/// Project Audio with Clips sounding and no Score.
fn playing(applied_revision: u32) -> blue_host::engine::ClipSessionState {
    blue_host::engine::ClipSessionState {
        frame: 0,
        run_token: 1,
        beat: 0.,
        pass: 0,
        applied_revision,
        applied_wire_revision: u64::from(applied_revision) + 1,
        limits: blue_host::engine::ClipLimits::default(),
        retained_clips: vec![],
        commands_in_flight: false,
        sample_rate: 48_000.,
        ksmps: 64,
        transport: blue_host::engine::ScheduledTransport::Playing,
        score_participating: false,
        audition_active: false,
        loop_range: None,
        tracks: vec![],
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }
}

fn write_silence(path: &std::path::Path) {
    let bytes = 4 * 4 * 48_000u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 2, 0]);
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(192_000u32.to_le_bytes());
    wav.extend([4, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.resize(wav.len() + bytes as usize, 0);
    std::fs::write(path, wav).unwrap();
}

/// Save under another folder while a pass is prepared and while it sounds.
fn save_elsewhere(mut opened: Opened) {
    let prepared = opened.prepare();
    let token = prepared.0.clone();
    let elsewhere = tempfile::tempdir().unwrap();
    opened.command(Command::SaveAs(&elsewhere.path().join("first.blue")));
    assert!(!token.load(Ordering::Acquire));
    assert!(opened.finish(prepared));
    opened.command(Command::SaveAs(&elsewhere.path().join("second.blue")));
    let player = opened.player.clone();
    opened.cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active());
        assert_eq!(player.failure(), None);
    });
    assert!(elsewhere.path().join("second.blue").exists());
    assert!(!opened.log().contains(NOTICE), "{}", opened.log());
}

#[gpui::test]
fn save_as_never_stops_playback(cx: &mut TestAppContext) {
    save_elsewhere(open(cx, STUDY, &[]));
}

#[gpui::test]
fn the_first_save_of_an_untitled_project_never_stops_playback(cx: &mut TestAppContext) {
    let opened = open_input(cx, crate::project::ProjectEditor::untitled().into());
    save_elsewhere(opened);
}
