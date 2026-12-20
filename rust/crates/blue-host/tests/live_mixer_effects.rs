//! Pace one null Csound performance and compare stereo samples across native
//! adoption frames. Requires a Csound 7 SDK-enabled Blue Engine.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use blue_data::project::{
    CsdOptions, EffectEdit, MixerChannelKind, MixerEdit, MixerTap, ProjectChange, ProjectDocument,
    ProjectOperation,
};
use blue_host::engine::{EngineConfig, EngineSession, ProjectOutput};
use std::{
    env, fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime},
};

const RATE: usize = 44_100;
const QUANTUM: u64 = 64;
const STUDY: &str = include_str!("../../../fixtures/automation-gain.blue");

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn master_windows(run: &mut EngineSession, frame: u64) -> usize {
    let target = frame + RATE as u64 / 8;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = run.state().unwrap();
        assert!(state.running && Instant::now() < deadline, "{state:?}");
        if state.sample_frames >= target {
            return target as usize - RATE / 20;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn stereo_rms(bytes: &[u8], frame: usize) -> [f64; 2] {
    let count = RATE / 20; // 22 periods at 440 Hz.
    let start = 16 + frame * 16;
    let window = &bytes[start..start + count * 16];
    [0, 8].map(|lane| {
        (window
            .chunks_exact(16)
            .map(|pair| f64::from_le_bytes(pair[lane..lane + 8].try_into().unwrap()).powi(2))
            .sum::<f64>()
            / count as f64)
            .sqrt()
    })
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn add_bypass_remove_and_history_change_pcm_in_one_null_performance() {
    let dir = Scratch(env::temp_dir().join(format!(
        "blue-live-mix-{}-{}",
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
        add(definition("aout1 = ain1 + ain2\naout2 = ain2")),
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
