use super::{
    Playback, Workbench,
    transport::{RuntimePauseAction, RuntimePauseOwner},
};
use crate::{engine::LauncherCommand, engine::OrdinaryPauseCommand, project::ProjectEditor};
use blue_data::project::{InstrumentEdit, ProjectEdit, ProjectOperation};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::Root,
};
use std::fs;

const SCHEDULED: &str = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");

fn open_project<'a>(
    cx: &'a mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    &'a mut VisualTestContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.blue");
    fs::write(&path, xml).unwrap();
    let input = ProjectEditor::open(path, true).into();
    cx.update(|cx| {
        gpui::init(cx);
        crate::csound::register();
        crate::bind_actions(cx);
    });
    let mut shell = None;
    let (_, view) = cx.add_window_view(|window, cx| {
        let workbench = cx.new(|cx| Workbench::new(input, window, cx));
        shell = Some(workbench.clone());
        Root::new(workbench, window, cx)
    });
    view.run_until_parked();
    (dir, shell.unwrap(), view)
}

#[gpui::test]
fn ordinary_pause_resume_stop_and_non_pausable_runs(cx: &mut TestAppContext) {
    let (_dir, shell, view) = open_project(cx, SCHEDULED);
    let player = view.update(|_, cx| shell.read(cx).player.clone());

    // Non-pausable run (e.g. raw START_QUALIFIED / CLI fallback) exposes no pause control.
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            assert!(p.install_test_ordinary_run(false).is_none());
        });
        assert!(shell.read(cx).runtime_pause_control(cx).is_none());
    });

    // Unadmitted PauseHandle (`available == false` after fallback) exposes no pause control.
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            let _ = p.install_test_ordinary_run_with_availability(true, false);
        });
        assert!(shell.read(cx).runtime_pause_control(cx).is_none());
    });

    // Pausable ordinary run routes Pause -> Resume -> Stop cleanly.
    let (rx, published) =
        view.update(|_, cx| player.update(cx, |p, _| p.install_test_ordinary_run(true).unwrap()));
    let pause_req = view.update(|_, cx| shell.read(cx).runtime_pause_control(cx).unwrap());
    assert_eq!(pause_req.owner, RuntimePauseOwner::Ordinary);
    assert_eq!(pause_req.action, RuntimePauseAction::Pause);
    assert!(!pause_req.pending);

    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.control_runtime_pause(pause_req, window, cx));
    });
    assert!(matches!(rx.recv().unwrap(), OrdinaryPauseCommand::Pause));
    view.update(|_, cx| {
        assert!(player.read(cx).transport_pending());
        assert!(shell.read(cx).runtime_pause_control(cx).unwrap().pending);
    });

    // Worker confirms pause.
    {
        let mut state = published.lock().unwrap();
        state.paused = true;
        state.pending = None;
    }
    let resume_req = view.update(|_, cx| {
        player.update(cx, |p, _| p.poll_test_server());
        assert!(!player.read(cx).transport_pending());
        shell.read(cx).runtime_pause_control(cx).unwrap()
    });
    assert_eq!(resume_req.owner, RuntimePauseOwner::Ordinary);
    assert_eq!(resume_req.action, RuntimePauseAction::Resume);
    assert!(!resume_req.pending);

    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.control_runtime_pause(resume_req, window, cx));
    });
    assert!(matches!(rx.recv().unwrap(), OrdinaryPauseCommand::Resume));

    // Stop works cleanly from Paused state.
    {
        let mut state = published.lock().unwrap();
        state.paused = true;
        state.pending = None;
    }
    view.update(|_, cx| {
        player.update(cx, |p, _| p.poll_test_server());
        shell.update(cx, |s, cx| s.stop_transport(cx));
        assert!(!player.read(cx).active());
    });
}

#[gpui::test]
fn transport_stop_revokes_a_parked_audition_yield_before_late_approval(cx: &mut TestAppContext) {
    let (_dir, shell, view) = open_project(cx, SCHEDULED);
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    let (player, jobs) = view.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let doc = project.read(cx).history().unwrap().document().clone();
        let (jobs, _) = player.update(cx, |p, _| {
            p.install_test_clips_launcher(&doc, false, false, 48_000., 64, vec![1])
        });
        // Without a reservation, Stop leaves parked Project Audio available.
        let fence = player.read(cx).audition_yield_fence().unwrap();
        shell.update(cx, |s, cx| s.stop_transport(cx));
        assert_eq!(player.read(cx).audition_yield_fence(), Some(fence));
        (player, jobs)
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    view.simulate_prompt_answer("Render separately");
    view.run_until_parked();
    let job = jobs
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    let LauncherCommand::YieldAudition { token, reply } = job.0 else {
        panic!("expected an audition handoff");
    };
    view.update(|_, cx| {
        assert!(player.read(cx).audition_handoff_active());
        assert!(!player.read(cx).transport_pending());
        shell.update(cx, |s, cx| s.stop_transport(cx));
        reply.try_send(true).unwrap();
        assert!(token.load(std::sync::atomic::Ordering::Acquire));
    });
    view.executor()
        .advance_clock(std::time::Duration::from_millis(50));
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(!player.read(cx).active());
        assert!(!player.read(cx).audition_handoff_active());
    });
}

#[gpui::test]
fn shared_audition_dispatches_in_engine_and_falls_back_when_ineligible(cx: &mut TestAppContext) {
    let (_dir, shell, view) = open_project(cx, SCHEDULED);
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();

    let (player, doc, rate, ksmps, instruments) = view.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let doc = project.read(cx).history().unwrap().document().clone();
        let score = doc.prepare_scheduled_score().unwrap();
        let (rate, ksmps) = crate::engine::parse_csd_layout(&score.startup.csd_text).unwrap();
        (player, doc, rate, ksmps, score.instrument_numbers)
    });

    // Eligible: sends LauncherCommand::Audition with zero confirmation prompt.
    let (rx, published) = view.update(|_, cx| {
        player.update(cx, |p, _| {
            p.install_test_clips_launcher(&doc, true, false, rate, ksmps, instruments.clone())
        })
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    assert!(view.pending_prompt().is_none());
    assert!(matches!(
        rx.recv_timeout(std::time::Duration::from_secs(2)),
        Ok(job) if matches!(job.0, LauncherCommand::Audition(_))
    ));

    // While audition_active: runtime_pause_control and joinable_run are None,
    // and Cmd+R / Play sends StopAudition while keeping Project Audio powered.
    view.update(|window, cx| {
        let mut status = published.lock().unwrap();
        status.audition_active = true;
        status.score_end = Some(16.);
        drop(status);
        player.update(cx, |p, _| p.poll_test_server());
        assert!(shell.read(cx).runtime_pause_control(cx).is_none());
        assert!(shell.read(cx).joinable_run(cx).is_none());
        shell.update(cx, |s, cx| s.toggle_csd(window, cx));
        assert!(player.read(cx).active());
    });
    assert!(matches!(
        rx.recv_timeout(std::time::Duration::from_secs(2)),
        Ok(job) if matches!(job.0, LauncherCommand::StopAudition)
    ));

    // Park while audition_active sets transport_pending() and settles cleanly on Applied.
    let (park_rx, park_published) = view.update(|_, cx| {
        player.update(cx, |p, _| {
            p.install_test_clips_launcher(&doc, true, true, rate, ksmps, instruments.clone())
        })
    });
    let park_id = view.update(|_, cx| {
        let run = player.read(cx).clips_status().unwrap().run;
        player.update(cx, |p, _| {
            p.command_clips_for(&doc, run, LauncherCommand::Park)
                .unwrap()
        })
    });
    assert!(matches!(
        park_rx.recv_timeout(std::time::Duration::from_secs(2)),
        Ok(job) if matches!(job.0, LauncherCommand::Park)
    ));
    view.update(|_, cx| {
        assert!(player.read(cx).transport_pending());
        let mut status = park_published.lock().unwrap();
        status.audition_active = false;
        status.results.push(crate::engine::LauncherResult {
            request: park_id,
            native_id: None,
            code: blue_host::engine::ClipResultCode::Applied,
            message: None,
        });
    });
    view.update(|_, cx| {
        player.update(cx, |p, _| p.poll_test_server());
        assert!(!player.read(cx).transport_pending());
    });

    // Ineligible (stale project revision after edit): falls back cleanly to yield prompt (no alert!).
    let mut older_doc = doc.clone();
    assert!(older_doc.load_xml(SCHEDULED, "older.blue", "stale-rev").ok);
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            let _ = p.install_test_clips_launcher(
                &older_doc,
                true,
                false,
                rate,
                ksmps,
                instruments.clone(),
            );
        });
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    assert_eq!(
        view.pending_prompt().unwrap().0,
        "Render selection separately?"
    );
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();

    // Ineligible (missing capability): falls back to yield confirmation prompt.
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            let _ = p.install_test_clips_launcher(&doc, false, false, rate, ksmps, instruments);
        });
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    assert_eq!(
        view.pending_prompt().unwrap().0,
        "Render selection separately?"
    );
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();

    // Ineligible (missing startup instrument): falls back to yield confirmation prompt.
    view.update(|_, cx| {
        player.update(cx, |p, _| {
            let _ = p.install_test_clips_launcher(&doc, true, false, rate, ksmps, vec![999]);
        });
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    assert_eq!(
        view.pending_prompt().unwrap().0,
        "Render selection separately?"
    );
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
}

#[gpui::test]
fn an_edited_project_is_not_auditioned_in_the_older_session(cx: &mut TestAppContext) {
    let (_dir, shell, view) = open_project(cx, SCHEDULED);
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    let (player, doc) = view.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let doc = project.read(cx).history().unwrap().document().clone();
        (shell.read(cx).player.clone(), doc)
    });
    let score = doc.prepare_scheduled_score().unwrap();
    let (rate, ksmps) = crate::engine::parse_csd_layout(&score.startup.csd_text).unwrap();
    let (rx, _published) = view.update(|_, cx| {
        player.update(cx, |p, _| {
            p.install_test_clips_launcher(&doc, true, false, rate, ksmps, score.instrument_numbers)
        })
    });
    // The instrument keeps its number, so only the edit tells the two apart.
    let voice = doc.instrument_targets().remove(0);
    let edit = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: voice.id,
            text: voice.text.unwrap().replace("p4\n", "p4 + 12\n"),
            global_orc: voice.global_orc,
            global_sco: voice.global_sco,
            ..Default::default()
        }),
        ..Default::default()
    };
    let operation = ProjectOperation::Text(doc.patch(None, edit));
    view.update(|window, cx| {
        assert!(shell.update(cx, |shell, cx| shell.script_edit(operation, window, cx)));
    });
    view.dispatch_action(crate::AuditionScoreObjects);
    view.run_until_parked();
    let job = rx.recv_timeout(std::time::Duration::from_secs(2));
    assert!(!matches!(job, Ok(job) if matches!(job.0, LauncherCommand::Audition(_))));
}
