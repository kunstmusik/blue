use super::*;

#[test]
fn pause_admission_observes_worker_state_before_dispatch() {
    let mut player = Player::default();
    let (requests, published) = player.install_test_ordinary_run(true).unwrap();
    let run = player.ordinary_pause_status().unwrap().run;
    set_pause_available(&published, false);
    assert!(
        player
            .command_ordinary_pause(run, OrdinaryPauseCommand::Pause)
            .is_err()
    );
    assert!(requests.try_recv().is_err());
    set_pause_available(&published, true);
    let worker = std::thread::spawn(move || {
        assert_eq!(requests.recv().unwrap(), OrdinaryPauseCommand::Pause);
        finish_pause_state(&published, true);
    });
    player
        .command_ordinary_pause(run, OrdinaryPauseCommand::Pause)
        .unwrap();
    worker.join().unwrap();
    player.poll_server();
    let state = player.ordinary_pause_status().unwrap();
    assert!(state.paused);
    assert!(state.pending.is_none());
}

#[test]
fn errors_that_come_with_the_end_of_a_pass_are_logged_once() {
    let message = "Csound reported 1 performance error(s)\nshown\nPERF ERROR at the end\n";
    assert_eq!(
        unshown(b"earlier\nshown\n", message),
        "Csound reported 1 performance error(s)\nPERF ERROR at the end\n"
    );
    assert_eq!(unshown(b"", message), message);
    assert_eq!(
        unshown(b"shown\nPERF ERROR at the end\n", message),
        "Csound reported 1 performance error(s)\n"
    );
}

#[test]
fn only_matching_counts_are_explained_until_an_apply() {
    let mut failed = FailedEffects::default();
    assert!(!failed.account_for(3, false));
    assert!(failed.account_for(3, true));
    assert!(!failed.account_for(0, true));
    assert!(failed.observe(blue_data::project::EFFECT_FAILED.as_bytes()));
    assert!(failed.account_for(1, false));
    assert!(!failed.account_for(2, false));
    assert!(failed.account_for(2, true));
    assert!(!FailedEffects::default().account_for(1, false));
}

#[test]
fn score_follow_requires_confirmed_playback_and_excludes_audition() {
    let mut player = Player::default();
    assert!(player.score_follow_session().is_none());
    player.prepare();
    assert!(player.score_follow_session().is_none());
    player.stop();
    let cancelled = Arc::default();
    player.server = Some(Run {
        audition: None,
        schedule: None,
        launcher: None,
        pause: None,
        cancelled: Arc::clone(&cancelled),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let (identity, confirmed) = player.score_follow_session().unwrap();
    assert!(Arc::ptr_eq(&identity, &cancelled));
    assert!(!confirmed);
    player.set_test_elapsed(Some(0.));
    assert!(player.score_follow_session().unwrap().1);

    assert!(player.machine_clock_active("placement:A"));
    player.server.as_mut().unwrap().audition = Some(AuditionClock {
        transport: crate::project::ProjectEditor::untitled()
            .transport()
            .unwrap()
            .clone(),
        targets: vec!["placement:B".into()],
    });
    assert!(!player.machine_clock_active("placement:A"));
    assert!(player.machine_clock_active("placement:B"));
    assert!(player.score_follow_session().is_none());
    player.stop();
    assert!(player.score_follow_session().is_none());
}

use blue_data::project::ProjectDocument;

#[test]
fn managed_transport_is_checked_before_endpoint_discovery() {
    let result = Endpoint::discover(false, || panic!("unexpected engine discovery"));
    assert_eq!(
        result.err(),
        Some(EngineError::UnsupportedPlatform.to_string())
    );
    let lookup = Endpoint::discover(true, || Err("missing executable".into()));
    assert_eq!(lookup.err().as_deref(), Some("missing executable"));
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    assert_eq!(
        Endpoint::open(&Runtime::default(), &Arc::default(), true).err(),
        Some(EngineError::UnsupportedPlatform.to_string())
    );
}

#[test]
fn packaged_libraries_use_the_executable_directory_and_target_soname() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("Blue");
    for (os, name) in [("macos", "libzmq.5.dylib"), ("linux", "libzmq.so.5")] {
        let path = dir.path().join(name);
        assert_eq!(super::packaged_zmq(&exe, os), None);
        std::fs::write(&path, b"fixture").unwrap();
        assert_eq!(super::packaged_zmq(&exe, os), Some(path));
    }
    assert_eq!(super::packaged_zmq(&exe, "other"), None);
}

#[test]
fn windows_zmq_library_discovery_checks_exe_and_engine_dirs_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let exe_dir = dir.path().join("exe");
    let engine_dir = dir.path().join("engine");
    std::fs::create_dir(&exe_dir).unwrap();
    std::fs::create_dir(&engine_dir).unwrap();

    assert_eq!(
        find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
        None
    );

    let engine_zmq = engine_dir.join("zmq.dll");
    std::fs::write(&engine_zmq, b"").unwrap();
    assert_eq!(
        find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
        Some(engine_zmq.clone())
    );

    let engine_v143 = engine_dir.join("libzmq-v143-mt-4_3_5.dll");
    std::fs::write(&engine_v143, b"").unwrap();
    assert_eq!(
        find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
        Some(engine_v143.clone())
    );

    let exe_mt = exe_dir.join("libzmq-mt-4_3_5.dll");
    std::fs::write(&exe_mt, b"").unwrap();
    assert_eq!(
        find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
        Some(exe_mt.clone())
    );

    let exe_plain = exe_dir.join("libzmq.dll");
    std::fs::write(&exe_plain, b"").unwrap();
    assert_eq!(
        find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
        Some(exe_plain)
    );
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
#[test]
fn endpoint_open_resolves_engine_before_refusing_realtime_audio_in_tests() {
    let dir = tempfile::tempdir().unwrap();
    let missing = Runtime::capture(crate::engine::runtime::RuntimePreferences {
        engine: dir.path().join("no-engine").display().to_string(),
        ..Default::default()
    });
    assert!(
        Endpoint::open(&missing, &Arc::default(), false)
            .err()
            .expect("missing engine should fail")
            .contains("no-engine")
    );

    let fake_engine = dir.path().join("fake-engine");
    std::fs::write(&fake_engine, b"").unwrap();
    let present = Runtime::capture(crate::engine::runtime::RuntimePreferences {
        engine: fake_engine.display().to_string(),
        ..Default::default()
    });
    assert_eq!(
        Endpoint::open(&present, &Arc::default(), false)
            .err()
            .expect("realtime audio without capture should be refused")
            .as_str(),
        "Refusing to open a real audio device in a test without capture_path."
    );
}

#[test]
fn unavailable_live_state_blocks_start_before_engine_discovery() {
    let request = playback(FIXED);
    let reason = request.queue.fail();
    assert_eq!(
        request.perform(Arc::default(), None, Arc::default()),
        Err(reason)
    );
}

fn playback(xml: &str) -> Request {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "play.blue", "engine").ok);
    let plan = blue_host::compile_playback_observed(&doc, &Default::default(), Default::default())
        .0
        .unwrap();
    Request {
        runtime: Runtime::default(),
        shared: None,
        mixer: None,
        sample_audio: None,
        shared_writer: false,
        queue: Default::default(),
        plan: Arc::new(plan),
        directory: None,
        looping: false,
        meters: None,
        log: Log::default(),
        capture_path: None,
    }
}

const FIXED: &str = include_str!("../../../../../rust/fixtures/sine.blue");
const AUTOMATED: &str = include_str!("../../../../../rust/fixtures/automation-gain.blue");

#[test]
fn scheduled_admission_requires_the_catalog_for_live_controls() {
    const NOTES: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");
    const MIXER: &str = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
    let prepare = |xml: &str| {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "schedule.blue", "admission").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let score = doc.prepare_scheduled_score().unwrap();
        let state = plan.live_state(&doc).unwrap();
        (plan, score, state)
    };
    let (fixed, mut score, state) = prepare(NOTES);
    assert!(schedule_matches(&score, None, &fixed, Some(&state)));
    score.revision += 1;
    assert!(!schedule_matches(&score, None, &fixed, Some(&state)));

    // Direct output can share a single knob with the live Orchestra,
    // but only on the original compiled plan.
    let frozen_voice = MIXER
        .replace(
            "<enabled>true</enabled><extraRenderTime>",
            "<enabled>false</enabled><extraRenderTime>",
        )
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone");
    let (plan, score, state) = prepare(&frozen_voice);
    assert_eq!(score.startup.parameters.len(), 1);
    assert!(schedule_matches(&score, None, &plan, Some(&state)));

    let manual = frozen_voice.replace(
            "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5 * &lt;gain&gt;, p4",
            "aTone poscil 0.12 * &lt;gain&gt;, 440",
        );
    let (plan, score, state) = prepare(&manual);
    let gain = &plan.controls[0];
    assert_eq!(gain.parameter_id, "voice-gain");
    assert!(
        state
            .manual_preview(&gain.owner, &gain.parameter_id, 0.25)
            .is_ok()
    );
    assert!(schedule_matches(&score, None, &plan, Some(&state)));
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&frozen_voice, "schedule.blue", "admission").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    let startup = doc.prepare_writable_live_orchestra(&plan, false).unwrap();
    let score = startup.score();
    assert!(schedule_matches(score, Some(&startup), &plan, Some(&state)));
    assert!(!schedule_matches(score, Some(&startup), &plan, None));
    let frozen = doc.prepare_live_orchestra().unwrap();
    assert!(!schedule_matches(score, Some(&frozen), &plan, Some(&state)));
    let other = doc.to_realtime_engine_plan().unwrap();
    assert!(!schedule_matches(
        score,
        Some(&startup),
        &other,
        Some(&state)
    ));

    let (plan, score, state) = prepare(MIXER);
    assert!(!schedule_matches(&score, None, &fixed, None));
    assert!(schedule_matches(&score, None, &plan, None));
    let level = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "master-level")
        .unwrap();
    assert!(
        state
            .manual_preview(&level.owner, &level.parameter_id, -12.)
            .is_ok()
    );
    assert!(state.requires_ordinary_writer());
    assert!(schedule_matches(&score, None, &plan, Some(&state)));
    let mut stale = score.clone();
    stale.startup.mixer_gate_bindings = None;
    assert!(!schedule_matches(&stale, None, &plan, Some(&state)));
}

#[test]
fn stock_admission_requires_current_fixed_playback() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(FIXED, "stock.blue", "stock").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let score = doc.prepare_stock_score(&plan).unwrap();
    let select = |score, looping, meters| {
        select_shared(
            Some(SharedScore::Stock(score)),
            &plan,
            None,
            looping,
            meters,
        )
    };
    assert!(matches!(
        select(score.clone(), false, false),
        Some(SharedRequest::Stock(_))
    ));
    let other = doc.to_realtime_engine_plan().unwrap();
    assert!(select(doc.prepare_stock_score(&other).unwrap(), false, false).is_none());
    assert!(select(score.clone(), true, false).is_none());
    assert!(matches!(
        select(score.clone(), false, true),
        Some(SharedRequest::Stock(_))
    ));
    assert!(select(score.clone(), true, true).is_none());
    let mut stale = score.clone();
    stale.plan.revision += 1;
    assert!(select(stale, false, false).is_none());
    let mut wrong_start = score.clone();
    wrong_start.plan.render_start += 0.5;
    assert!(select(wrong_start, false, false).is_none());

    // Match the owner and revision of an ordinary pass with controls.
    // The player must reject even an accidentally attached candidate.
    let bound = playback(AUTOMATED);
    let controlled_score = blue_data::project::StockScore {
        plan: bound.plan.as_ref().clone(),
        ..score
    };
    assert!(
        select_shared(
            Some(SharedScore::Stock(controlled_score)),
            &bound.plan,
            None,
            false,
            false,
        )
        .is_none()
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared stock Score support; paced null audio only"]
fn stock_worker_finishes_and_replays_the_intact_score() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(FIXED, "stock.blue", "stock-worker").ok);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let stock = doc.prepare_stock_score(&plan).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let run = |name| {
        let path = dir.path().join(name);
        let log = Log::default();
        let observation = Arc::new(Mutex::new(Observation::default()));
        let request = Request {
            runtime: Runtime::default(),
            shared: Some(SharedRequest::Stock(stock.clone())),
            mixer: None,
            sample_audio: None,
            shared_writer: false,
            queue: Default::default(),
            plan: plan.clone(),
            directory: Some(dir.path().to_owned()),
            looping: false,
            meters: None,
            log: log.clone(),
            capture_path: Some(path.clone()),
        };
        request
            .perform(Arc::default(), None, observation.clone())
            .unwrap();
        let messages = log.lock().unwrap().snapshot().unwrap_or_default();
        assert!(!messages.contains("unavailable"), "{messages}");
        assert!(observation.lock().unwrap().elapsed.unwrap() > 1.9);
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        assert!(
            bytes[16..]
                .as_chunks::<8>()
                .0
                .iter()
                .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
        );
        bytes
    };
    assert_eq!(run("first.pcm"), run("replay.pcm"));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared Track support; paced null audio only"]
fn track_media_worker_rejects_replaced_source_then_completes_fresh_play() {
    use crate::test_support::{TRACK_MEDIA, write_track_wave};

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.wav");
    let options = blue_host::Options {
        audio_root: Some(dir.path().canonicalize().unwrap()),
        ..Default::default()
    };
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(TRACK_MEDIA, "track.blue", "track-worker").ok);
    write_track_wave(&source, 8192, -4096);
    let plan = Arc::new(
        blue_host::compile_playback_observed(&doc, &options, Default::default())
            .0
            .unwrap(),
    );
    let state = plan.live_state(&doc).unwrap();
    let media = blue_host::prepare_track_media(&doc, &options).unwrap();
    let select = |media, owner: &Arc<EnginePlan>, plan: &EnginePlan| {
        select_shared(
            Some(SharedScore::TrackMedia(media, owner.clone())),
            plan,
            Some(&state),
            false,
            false,
        )
    };
    let mut stale_plan = plan.as_ref().clone();
    stale_plan.revision += 1;
    assert!(select(media.clone(), &plan, &stale_plan).is_none());
    let second = tempfile::tempdir().unwrap();
    write_track_wave(&second.path().join("source.wav"), -8192, 4096);
    let other = blue_host::Options {
        audio_root: Some(second.path().canonicalize().unwrap()),
        ..Default::default()
    };
    let foreign = blue_host::compile_playback_observed(&doc, &other, Default::default())
        .0
        .unwrap();
    assert_eq!(foreign.document, plan.document);
    assert_eq!(foreign.revision, plan.revision);
    assert!(select(media.clone(), &plan, &foreign).is_none());
    let run = |media, plan: &Arc<EnginePlan>, path: &Path, observation: Arc<Mutex<Observation>>| {
        let shared = select(media, plan, plan);
        let log = Log::default();
        assert!(matches!(&shared, Some(SharedRequest::TrackMedia(_))));
        let request = Request {
            runtime: Runtime::default(),
            shared,
            mixer: None,
            sample_audio: None,
            shared_writer: false,
            queue: Default::default(),
            plan: plan.clone(),
            directory: Some(dir.path().to_owned()),
            looping: false,
            meters: None,
            log: log.clone(),
            capture_path: Some(path.to_owned()),
        };
        let result = request.perform(Arc::default(), None, observation);
        let messages = log.lock().unwrap().snapshot().unwrap_or_default();
        assert!(!messages.contains("unavailable"), "{messages}");
        result
    };
    write_track_wave(&source, -8192, 4096);
    let captured = dir.path().join("current.pcm");
    let stale = run(media, &plan, &captured, Arc::default()).unwrap_err();
    assert!(stale.contains("changed during preparation"), "{stale}");
    assert!(!captured.exists(), "a stale recording reached a performer");

    let observed = Arc::new(Mutex::new(Observation::default()));
    let media = blue_host::prepare_track_media(&doc, &options).unwrap();
    let fresh = Arc::new(
        blue_host::compile_playback_observed(&doc, &options, Default::default())
            .0
            .unwrap(),
    );
    run(media, &fresh, &captured, observed.clone()).unwrap();
    let elapsed = observed.lock().unwrap().elapsed.unwrap();
    assert!((0.35..0.45).contains(&elapsed), "terminal clock {elapsed}");
    let first = std::fs::read(&captured).unwrap();
    assert_eq!(&first[..8], b"BLUEMAST");
    assert!(
        first[16..]
            .as_chunks::<16>()
            .0
            .iter()
            .skip(256)
            .take(1024)
            .any(|frame| {
                let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
                let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
                left < -0.2 && right > 0.1
            })
    );
}

#[test]
fn standalone_fallback_excludes_loops_and_bound_projects() {
    let mut request = playback(FIXED);
    assert!(request.compatible());
    request.looping = true;
    assert!(!request.compatible());
    assert!(!playback(AUTOMATED).compatible());
}

#[test]
#[ignore = "requires pre-71 Blue Engine at BLUE_ENGINE_PATH and ZeroMQ, null audio only"]
fn old_server_cannot_retry_standalone_without_owner_protection() {
    let dir = tempfile::tempdir().unwrap();
    let play = |xml| {
        let mut request = playback(xml);
        request.capture_path = Some(dir.path().join("fallback.pcm"));
        let log = request.log.clone();
        let result = request.perform(Arc::default(), None, Arc::default());
        (result, log)
    };
    let (result, log) = play(FIXED);
    assert!(result.unwrap_err().contains("Blue Engine exited"));
    let mut player = Player::default();
    player.log = log;
    player.refresh_messages();
    assert!(
        player.messages().contains("standalone CSD")
            && player.messages().contains("--csound-owner-pid"),
        "{}",
        player.messages()
    );
    let (result, _) = play(AUTOMATED);
    assert!(result.unwrap_err().contains("ordinary-terminal-v1"));
}

#[test]
#[ignore = "requires ownership-aware Blue Engine and ZeroMQ, null audio only"]
fn equivalent_fixed_score_fallback_runs_with_an_owned_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut request = playback(FIXED);
    request.capture_path = Some(dir.path().join("fallback.pcm"));
    assert!(request.compatible());
    let cancelled = Arc::default();
    let endpoint = Endpoint::open(&request.runtime, &cancelled, true).unwrap();
    request
        .fallback(&endpoint, &cancelled, Arc::default())
        .unwrap();
}

#[test]
fn an_unmetered_mixer_off_score_stays_shared_until_it_loops() {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue"),
            "scheduled.blue",
            "unmetered-shared"
        )
        .ok
    );
    assert!(doc.realtime_meter_dimensions().is_none());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let score = doc.prepare_scheduled_score().unwrap();
    let select = |looping| {
        let candidate = Some(SharedScore::Scheduled(score.clone(), None));
        select_shared(candidate, &plan, None, looping, false)
    };
    let Some(SharedRequest::Scheduled(_, queue, _)) = select(false) else {
        panic!("expected shared playback");
    };
    assert!(!queue.metering());
    assert!(select(true).is_none());
}

#[test]
fn publish_meters_delivers_valid_windows_and_retires_defects() {
    let layout = MeterLayout::new(
        "doc".into(),
        1,
        2,
        vec![crate::engine::MeterStrip {
            csd_key: "0".into(),
            strip_id: "master".into(),
        }],
    )
    .unwrap();
    let pass = MeterPass::new(layout, 1);
    let log = Log::default();
    let valid = blue_host::engine::MeterWindow {
        sequence: 1,
        lanes: vec![[0.25, 0.5, 0.5], [0.1, 0.2, 0.2]],
    };
    publish_meters(&pass, Some(&valid), false, &log);
    assert!(matches!(
        pass.consume(),
        MeterObservation::Data(frame) if frame.sequence == 1
    ));
    // Unavailability flag retires readings without failing.
    publish_meters(&pass, None, true, &log);
    assert!(matches!(
        pass.consume(),
        MeterObservation::Unavailable { .. }
    ));
    // Mismatched lane count invalidates and logs the refusal.
    let bad = blue_host::engine::MeterWindow {
        sequence: 2,
        lanes: vec![[0.1, 0.2, 0.2]],
    };
    publish_meters(&pass, Some(&bad), false, &log);
    assert!(matches!(
        pass.consume(),
        MeterObservation::Unavailable { .. }
    ));
    assert!(
        log.lock()
            .unwrap()
            .snapshot()
            .unwrap_or_default()
            .contains("mismatched")
    );
}
