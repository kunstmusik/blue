//! Explicit native-only audio checks. Never request a physical audio device.
use blue_data::project::{AutomationEdit, EnginePlan, ProjectDocument, ProjectOperation};
use blue_host::engine::{EngineConfig, EngineError, EngineSession, Pass};
use std::{
    env, fs,
    path::PathBuf,
    process::Command,
    time::{Duration, SystemTime},
};

const RATE: usize = 44100;
const STUDY: &str = include_str!("../../../fixtures/automation-gain.blue");
struct Run(PathBuf);
impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Run {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("blue-gain-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn config(&self) -> EngineConfig {
        let path = |key| PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("Supply {key}")));
        let mut c = EngineConfig::new(path("BLUE_ENGINE_PATH"), path("BLUE_ZMQ_LIBRARY"));
        c.working_directory = Some(self.0.clone());
        c.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        c
    }
    fn render(&self, csd: &str) -> Vec<f64> {
        let input = self.0.join("in.csd");
        let output = self.0.join("out.raw");
        fs::write(&input, csd).unwrap();
        let result = Command::new(self.config().executable)
            .current_dir(&self.0)
            .args(["--run-csound", "--", "-h", "-s", "-o"])
            .arg(&output)
            .arg(input)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let bytes = fs::read(output).unwrap();
        assert_eq!(bytes.len() % 4, 0);
        bytes
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes(b.try_into().unwrap()) as f64 / 32768.)
            .collect()
    }
    fn capture(&self, plan: &EnginePlan, id: u64) -> (String, Vec<f64>) {
        let path = self.0.join(format!("{id}.master"));
        let mut config = self.config();
        config.capture_path = Some(path.clone());
        let pass = pass(plan, id);
        let mut session = EngineSession::start_plan(config, plan, id).unwrap();
        assert_eq!(session.pass(), &pass);
        let launch = session.launch_name().to_owned();
        let state = session
            .wait_for_completion(Duration::from_secs(12))
            .unwrap();
        eprintln!("pass {id}: {state:?}");
        session.stop().unwrap();
        assert_eq!(state.sample_rate, RATE as f64);
        assert_eq!(state.ksmps, 64);
        (launch, Self::read_capture(path))
    }
    fn read_capture(path: PathBuf) -> Vec<f64> {
        let bytes = fs::read(path).unwrap();
        assert!(bytes.len() > 16, "missing audio blocks");
        assert_eq!(&bytes[..8], b"BLUEMAST");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            RATE as u32
        );
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
        assert_eq!(bytes.len() % 16, 0);
        bytes[16..]
            .chunks_exact(8)
            .map(|b| f64::from_le_bytes(b.try_into().unwrap()))
            .collect()
    }
}
fn study(start: f64) -> ProjectDocument {
    build_study(start, STUDY)
}
fn build_study(start: f64, input: &str) -> ProjectDocument {
    // Ordinary Score playback skips a note whose onset precedes the cut.
    // Rearticulate the same sine exactly at the new origin.
    let xml = input
        .replace("i1 0 6", &format!("i1 {start} {}", 6. - start))
        .replace(
            "</blueData>",
            &format!("<renderStartTime>{start}</renderStartTime></blueData>"),
        );
    let mut d = ProjectDocument::default();
    assert!(d.load_xml(&xml, "study.blue", "study").ok);
    let state = d.automation_snapshot();
    let gain = state
        .parameters
        .into_iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let patch = d.automation_patch(
        state.layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: gain.owner,
            id: gain.id,
            enable: true,
        },
    );
    d.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    d
}
fn pass(plan: &EnginePlan, id: u64) -> Pass {
    Pass {
        document: plan.document.clone(),
        revision: plan.revision.into(),
        id,
    }
}

// Each 100 ms window spans 44 complete periods. A 64-sample block delays a
// 6 dB/s ramp by under .009 dB. Allow .12 dB including smoothing and PCM16.
fn gains(samples: &[f64], start: f64) -> Vec<f64> {
    assert!(samples.iter().all(|s| s.is_finite()));
    [1., 2.5, 3., 3.5, 5.]
        .into_iter()
        .filter(|t| *t >= start + 0.2)
        .map(|t| {
            let offset = ((t - start - 0.05) * RATE as f64).round() as usize;
            let window = &samples[offset * 2..(offset + RATE / 10) * 2];
            let rms = |ch: usize| {
                (window
                    .chunks_exact(2)
                    .map(|pair| pair[ch].powi(2))
                    .sum::<f64>()
                    / (RATE / 10) as f64)
                    .sqrt()
            };
            let left = rms(0);
            assert!(
                left > 0.005 && (rms(1) / left - 0.5).abs() < 0.002,
                "silent or wrong channel balance at {t}"
            );
            20. * (left * 2f64.sqrt() / 0.16).log10()
        })
        .collect()
}
fn matches(actual: &[f64], expected: &[f64]) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.12)
}
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn compare_automation_to_disk_and_frozen_playback() {
    let run = Run::new();
    let d = study(0.);
    let plan = d.to_realtime_engine_plan().unwrap();
    let expected = [-6., -9., -12., -15., -18.];
    let frozen = gains(&run.render(&d.to_csd().unwrap()), 0.);
    eprintln!("one shot {frozen:?}");
    assert!(matches(&frozen, &[-6.; 5]) && !matches(&frozen, &expected));
    let disk = gains(&run.render(&d.to_disk_csd().unwrap()), 0.);
    eprintln!("disk {disk:?}");
    assert!(matches(&disk, &expected));
    let (first, pcm) = run.capture(&plan, 1);
    let live = gains(&pcm, 0.);
    eprintln!("server {live:?}");
    assert!(matches(&live, &expected) && matches(&live, &disk));
    let (next, pcm) = run.capture(&plan, 2);
    assert_ne!(first, next);
    assert!(matches(&gains(&pcm, 0.), &live));
    let cut = study(2.5);
    let (_, pcm) = run.capture(&cut.to_realtime_engine_plan().unwrap(), 3);
    let partial = gains(&pcm, 2.5);
    eprintln!("cut {partial:?}");
    assert!(matches(&partial, &expected[2..]));
    assert!(matches(
        &partial,
        &gains(&run.render(&cut.to_disk_csd().unwrap()), 2.5)
    ));
}
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn running_curve_refuses_a_manual_write() {
    let run = Run::new();
    let plan = study(0.).to_realtime_engine_plan().unwrap();
    let gain = plan
        .controls
        .iter()
        .find(|p| p.parameter_id == "study-gain")
        .unwrap();
    let path = run.0.join("paced.master");
    let mut config = run.config();
    config.capture_path = Some(path.clone());
    config.paced_capture = true;
    let mut session = EngineSession::start_plan(config, &plan, 4).unwrap();
    assert!(session.state().unwrap().running);
    let result = session.set_channel(&gain.channel, 0.).unwrap_err();
    eprintln!("rejection {result}");
    assert!(
        matches!(result,EngineError::Rejected {ref message,..} if message.to_lowercase().contains("automat"))
    );
    assert!(session.state().unwrap().running);
    session
        .wait_for_completion(Duration::from_secs(12))
        .unwrap();
    session.stop().unwrap();
    let audible = gains(&Run::read_capture(path), 0.);
    eprintln!("after rejection {audible:?}");
    assert!(matches(&audible, &[-6., -9., -12., -15., -18.]));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn seeded_and_ended_lines_keep_their_manual_lock() {
    let run = Run::new();
    let (head, rest) = STUDY.split_once("<linePoint").unwrap();
    let (_, tail) = rest.split_once("</line>").unwrap();
    for (n, points) in ["", r#"<linePoint x="1" y="-6"/>"#].iter().enumerate() {
        let xml = format!(r#"{head}<linePoint x="0" y="-6"/>{points}</line>{tail}"#);
        let plan = build_study(2., &xml).to_realtime_engine_plan().unwrap();
        let gain = plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        assert!(gain.manual_locked && gain.automation.is_none());
        let mut session = EngineSession::start_plan(run.config(), &plan, 5 + n as u64).unwrap();
        assert!(
            matches!(session.set_channel(&gain.channel,0.), Err(EngineError::InvalidInput(message)) if message.contains("owned by automation"))
        );
        assert!(session.state().unwrap().running);
        session.stop().unwrap();
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn replay_an_edited_point_and_its_inverse_from_fresh_preparations() {
    let run = Run::new();
    let mut doc = study(0.);
    let state = doc.automation_snapshot();
    let gain = state
        .parameters
        .into_iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let op = doc.automation_patch(
        state.layers[0].id.clone(),
        AutomationEdit::MovePoint {
            owner: gain.owner,
            id: gain.id,
            index: 2,
            time: 4.,
            value: -12.,
        },
    );
    let edit = doc
        .submit(ProjectOperation::Automation(op))
        .unwrap()
        .unwrap();
    let edited = [-6., -7.5, -9., -10.5, -15.];
    let original = [-6., -9., -12., -15., -18.];
    let check = |doc: &ProjectDocument, id, expected: &[f64]| {
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert_eq!(plan.revision, doc.revision());
        let live = gains(&run.capture(&plan, id).1, 0.);
        let disk = gains(&run.render(&doc.to_disk_csd().unwrap()), 0.);
        eprintln!("edit pass {id} server {live:?} disk {disk:?}");
        assert!(matches(&live, expected) && matches(&disk, expected));
    };
    check(&doc, 1, &edited);
    let redo = doc.replay(&edit.inverse).unwrap();
    check(&doc, 2, &original);
    doc.replay(&redo.inverse).unwrap();
    check(&doc, 3, &edited);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn replay_joint_range_repositions_attack_and_gain_together() {
    use blue_data::project::{AutomationRangeLine, AutomationRangeRow, AutomationRangeTransform};
    let mut doc = study(0.);
    let snapshot = doc.automation_snapshot();
    let gain = snapshot
        .parameters
        .into_iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let target = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let patch = doc.automation_range_patch(
        0.,
        6.,
        vec![AutomationRangeRow {
            layer: snapshot.layers[0].id.clone(),
            lines: vec![AutomationRangeLine {
                owner: gain.owner,
                id: gain.id,
            }],
        }],
        vec![target],
        AutomationRangeTransform::Move { delta: 1. },
    );
    let original = doc.to_disk_csd().unwrap();
    let edit = doc
        .submit(ProjectOperation::AutomationRange(patch))
        .unwrap()
        .unwrap();
    let run = Run::new();
    let changed = doc.to_disk_csd().unwrap();
    assert_ne!(changed, original);
    let check = |doc: &ProjectDocument, id, start: usize| {
        let plan = doc.to_realtime_engine_plan().unwrap();
        let (_, capture) = run.capture(&plan, id);
        for pcm in [capture, run.render(&doc.to_disk_csd().unwrap())] {
            let offset = start * RATE * 2;
            assert!(
                pcm[..offset.saturating_sub(128)]
                    .iter()
                    .all(|s| s.abs() < 0.0001)
            );
            let levels = gains(&pcm[offset..], 0.);
            eprintln!("joint pass {id} onset {start} {levels:?}");
            assert!(matches(&levels, &[-6., -9., -12., -15., -18.]));
        }
    };
    check(&doc, 1, 1);
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), original);
    check(&doc, 2, 0);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), changed);
    check(&doc, 3, 1);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn qualified_meter_pass_preserves_early_master_peak_and_terminal_count() {
    use blue_data::project::CsdOptions;
    use blue_host::engine::{Lifecycle, ProjectOutput, StopReason};
    let run = Run::new();
    let doc = study(0.);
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
    let master = keys.iter().position(|&key| key == "sub_Master").unwrap() * 2;
    let mut config = run.config();
    config.capture_path = Some(run.0.join("meter.master"));
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:2:{}", keys.join(","))),
    });
    let mut session = EngineSession::start_plan(config, &plan, 1).unwrap();
    let end = session
        .wait_for_completion(Duration::from_secs(12))
        .unwrap();
    assert_eq!(end.lifecycle, Lifecycle::Stopped);
    assert_eq!(end.stop_reason, StopReason::Completed);
    assert_eq!(end.csound_errors, Some(0));
    assert!(end.sample_frames > 0);
    let observed = session.state().unwrap();
    assert_eq!(observed.pass_id, end.pass_id);
    let window = observed.meters.unwrap();
    eprintln!("meter window {window:?}");
    assert_eq!(window.lanes.len(), keys.len() * 2);
    let expected = 0.16 * 10f32.powf(-6. / 20.);
    assert!((window.lanes[master][2] - expected).abs() < 0.001);
    assert!((window.lanes[master + 1][2] - expected * 0.5).abs() < 0.001);
    assert!(session.state().unwrap().meters.is_none());
    session.stop().unwrap();
}
