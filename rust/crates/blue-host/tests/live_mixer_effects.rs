//! Pace one null Csound performance and compare stereo samples across native
//! adoption frames. Requires a Csound 7 SDK-enabled Blue Engine.
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod live_mixer;

use live_mixer::*;

use blue_data::project::{
    CsdOptions, EffectEdit, MixerChannelKind, MixerEdit, MixerTap, ProjectDocument,
};
use blue_host::engine::{EngineConfig, EngineSession, ProjectOutput};
use std::{
    env, fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime},
};

fn capture_config(label: &str) -> (Scratch, PathBuf, EngineConfig) {
    let dir = Scratch(env::temp_dir().join(format!(
        "blue-live-{label}-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&dir.0).unwrap();
    let capture = dir.0.join("master.bin");
    let path = |key| PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("Supply {key}")));
    let mut config = EngineConfig::new(path("BLUE_ENGINE_PATH"), path("BLUE_ZMQ_LIBRARY"));
    config.capture_path = Some(capture.clone());
    config.paced_capture = true;
    config.working_directory = Some(dir.0.clone());
    config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
    (dir, capture, config)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn add_bypass_remove_and_history_change_pcm_in_one_null_performance() {
    let (_dir, capture, mut config) = capture_config("mix");

    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(STUDY, "study.blue", "live-effect-study").ok);
    let plan = blue_host::compile_playback_observed(
        &doc,
        &Default::default(),
        CsdOptions {
            emit_metering: true,
        },
    )
    .0
    .unwrap();
    let layout = plan.playback.meter_binding_map.as_ref().unwrap();
    let keys = layout
        .entries
        .iter()
        .map(|entry| entry.csd_key.as_str())
        .collect::<Vec<_>>();
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:2:{}", keys.join(","))),
    });
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let pass_id = run.state().unwrap().pass_id.unwrap();

    let mut windows = vec![(master_windows(&mut run, 0), [1., 1.])];
    let mut last_applied = 0;
    let mut record = |run: &mut EngineSession, doc: &ProjectDocument, ratios| {
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        let applied = run
            .publish_mixer(doc.revision(), candidate)
            .unwrap()
            .unwrap();
        eprintln!("Live Mixer adoption {applied:?}");
        assert_eq!(applied.revision, doc.revision());
        assert_eq!(applied.sample_frame % QUANTUM, 0);
        assert_eq!(applied.order, 0);
        assert!(applied.sample_frame > last_applied);
        assert_eq!(applied.audible_revision, windows.len() as u64);
        last_applied = applied.sample_frame;
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.pass().id, 1);
        assert_eq!(run.state().unwrap().pass_id, Some(pass_id));
        windows.push((master_windows(run, applied.sample_frame), ratios));
    };

    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let definition = |code: &str| EffectEdit::Definition {
        name: "Fixed stereo gain".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    };
    let add = |effect| MixerEdit::AddEffect {
        channel: master.clone(),
        tap: MixerTap::Post,
        edits: vec![effect],
    };
    let unsupported = edit(
        &mut doc,
        add(definition("aout1 = ain1 + ain2 * 0.5\naout2 = ain2")),
    );
    assert!(doc.live_mixer_candidate(&startup).is_err());
    assert!(run.state().unwrap().running);
    doc.replay(&unsupported.inverse).unwrap();
    edit(
        &mut doc,
        add(definition("aout1 = ain1 * 0.25\naout2 = ain2 * 0.5")),
    );
    record(&mut run, &doc, [0.25, 0.5]);
    let target = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.id == master)
        .unwrap()
        .post[0]
        .id
        .clone();
    let mid_side = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![definition(
                "aout1 = (ain1 + ain2) * 0.5\naout2 = (ain1 - ain2) * 0.5",
            )],
        },
    );
    // The right input is an in-phase half-amplitude copy of the left.
    record(&mut run, &doc, [0.75, 0.5]);
    doc.replay(&mid_side.inverse).unwrap();
    record(&mut run, &doc, [0.25, 0.5]);
    let replace = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![definition("aout1 = ain1 * 0.625\naout2 = ain2 * 0.75")],
        },
    );
    record(&mut run, &doc, [0.625, 0.75]);
    doc.replay(&replace.inverse).unwrap();
    record(&mut run, &doc, [0.25, 0.5]);
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    record(&mut run, &doc, [1., 1.]);
    doc.replay(&bypass.inverse).unwrap();
    record(&mut run, &doc, [0.25, 0.5]);
    let remove = edit(&mut doc, MixerEdit::RemoveEntry { target });
    record(&mut run, &doc, [1., 1.]);
    let redo_remove = doc.replay(&remove.inverse).unwrap();
    record(&mut run, &doc, [0.25, 0.5]);
    doc.replay(&redo_remove.inverse).unwrap();
    record(&mut run, &doc, [1., 1.]);
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let state = run.state().unwrap();
        if state.meters.is_some() {
            break;
        }
        assert!(state.running && !state.meters_unavailable && Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    run.stop().unwrap();

    let bytes = fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let baseline = stereo_rms(&bytes, windows[0].0);
    assert!(baseline[0] > 0.04 && (baseline[1] / baseline[0] - 0.5).abs() < 0.001);
    for (frame, expected) in windows {
        let rms = stereo_rms(&bytes, frame);
        eprintln!("frame {frame}, rms {rms:?}, expected ratios {expected:?}");
        for lane in 0..2 {
            assert!((rms[lane] / baseline[lane] - expected[lane]).abs() < 0.005);
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn initial_serial_chain_reorders_and_adopts_multiple_cold_processors_atomically() {
    let (_dir, capture, config) = capture_config("chain");

    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(STUDY, "study.blue", "live-chain-study").ok);
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let definition = |code: &str| EffectEdit::Definition {
        name: "Stereo effect".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    };
    let add = |code| MixerEdit::AddEffect {
        channel: master.clone(),
        tap: MixerTap::Post,
        edits: vec![definition(code)],
    };
    edit(&mut doc, add("aout1 = ain1 * 0.25\naout2 = ain2 * 0.5"));
    edit(&mut doc, add("aout1 = ain2\naout2 = ain1"));
    edit(&mut doc, add("aout1 = ain1 * 0.5\naout2 = ain2 * 0.25"));
    let mixer = doc.mixer_snapshot();
    let [gain, swap, extra] = mixer
        .channels
        .iter()
        .find(|strip| strip.id == master)
        .unwrap()
        .post
        .as_slice()
    else {
        panic!("expected three independently identified effects")
    };
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: extra.id.clone(),
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let fader = plan
        .controls
        .iter()
        .find(|control| control.owner == master && !control.manual_locked)
        .unwrap();
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let pass_id = run.state().unwrap().pass_id.unwrap();
    let initial = master_windows(&mut run, 0);

    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_mixer(doc.revision(), doc.live_mixer_candidate(&startup).unwrap())
            .unwrap()
            .unwrap()
    };
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: swap.id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let reorder = publish(&mut run, &doc);
    assert_eq!(reorder.audible_revision, 1);
    let reordered = master_windows(&mut run, reorder.sample_frame);
    let stale = doc.revision();

    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: extra.id.clone(),
            enabled: true,
        },
    );
    edit(&mut doc, add("aout1 = 0.5 * ain1\naout2 = 0.5 * ain2"));
    let both = publish(&mut run, &doc);
    assert_eq!(both.audible_revision, 2);
    let extended = master_windows(&mut run, both.sample_frame);
    assert!(matches!(
        run.publish_mixer(stale, startup.initial().clone()),
        Err(blue_host::engine::DeliveryError::InvalidInput(_))
    ));

    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: gain.id.clone(),
            edits: vec![definition("aout1 = ain1 + ain2 * 0.5\naout2 = ain2")],
        },
    );
    assert!(doc.live_mixer_candidate(&startup).is_err());
    let level = fader.value - 20.0 * 2.0_f64.log10();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.clone(),
            level,
        },
    );
    let before = plan.live_state(&doc).unwrap();
    run.write_controls(vec![(fader.channel.clone(), level)])
        .unwrap();
    let still_playing = run.state().unwrap().sample_frames;
    let quiet = master_windows(&mut run, still_playing);
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: gain.id.clone(),
            edits: vec![definition("aout1 = ain1 * 0.25\naout2 = ain2 * 0.5")],
        },
    );
    assert!(
        before
            .update_to(&plan.live_state(&doc).unwrap())
            .unwrap()
            .values
            .is_empty()
    );
    assert!(
        run.publish_mixer(doc.revision(), doc.live_mixer_candidate(&startup).unwrap())
            .unwrap()
            .is_none()
    );

    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: swap.id.clone(),
            enabled: false,
        },
    );
    let bypassed = publish(&mut run, &doc);
    let dry_swap = master_windows(&mut run, bypassed.sample_frame);
    doc.replay(&bypass.inverse).unwrap();
    let restored = publish(&mut run, &doc);
    let wet_swap = master_windows(&mut run, restored.sample_frame);
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: extra.id.clone(),
        },
    );
    let removed = publish(&mut run, &doc);
    let shorter = master_windows(&mut run, removed.sample_frame);
    doc.replay(&removal.inverse).unwrap();
    let undo = publish(&mut run, &doc);
    let longer = master_windows(&mut run, undo.sample_frame);
    assert_eq!(run.state().unwrap().pass_id, Some(pass_id));
    run.stop().unwrap();

    let bytes = fs::read(capture).unwrap();
    let baseline = stereo_rms(&bytes, initial);
    let expected_start = 0.16 * 10_f64.powf(fader.value / 20.0) * 0.25 / 2_f64.sqrt();
    assert!(
        baseline
            .iter()
            .all(|rms| (rms - expected_start).abs() < 0.0001)
    );
    for (frame, expected) in [
        (reordered, [0.5, 2.0]),
        (extended, [0.125, 0.25]),
        (quiet, [0.0625, 0.125]),
        (dry_swap, [0.125, 0.0625]),
        (wet_swap, [0.0625, 0.125]),
        (shorter, [0.125, 0.5]),
        (longer, [0.0625, 0.125]),
    ] {
        let rms = stereo_rms(&bytes, frame);
        let actual = [rms[0] / baseline[0], rms[1] / baseline[1]];
        eprintln!("Master Post frame {frame}: relative RMS {actual:?}, expected {expected:?}");
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(actual, expected)| (actual - expected).abs() < 0.005)
        );
    }
    let sample = |frame: u64, lane: usize| {
        let i = 16 + frame as usize * 16 + lane * 8;
        f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap())
    };
    for lane in 0..2 {
        let frame = reorder.sample_frame;
        assert!((sample(frame, lane) - sample(frame - 1, lane)).abs() < 1e-7);
    }
}
