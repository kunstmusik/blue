//! Explicit native-only audio checks. Never request a physical audio device.
use blue_data::project::{
    ArrangementEdit, AutomationEdit, BsbEdit, EffectEdit, EngineLiveState, EnginePlan, LiveEdit,
    MixerEdit, ProjectChange, ProjectDocument, ProjectOperation,
};
use blue_host::engine::{EngineConfig, EngineError, EngineSession, Pass};
use std::{
    env, fs,
    path::PathBuf,
    process::Command,
    time::{Duration, SystemTime},
};

const RATE: usize = 44100;
const STUDY: &str = include_str!("../../../../fixtures/automation-gain.blue");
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

struct LivePcm<'a> {
    pass: EngineSession,
    plan: &'a EnginePlan,
    authored: EngineLiveState,
    capture: PathBuf,
    windows: Vec<(usize, [f64; 2])>,
}

impl<'a> LivePcm<'a> {
    fn start(run: &Run, plan: &'a EnginePlan, doc: &ProjectDocument) -> Self {
        let capture = run.0.join("live-delivery.master");
        let mut config = run.config();
        config.capture_path = Some(capture.clone());
        config.paced_capture = true;
        let pass = EngineSession::start_plan(config, plan, 1).unwrap();
        Self {
            pass,
            plan,
            authored: plan.live_state(doc).unwrap(),
            capture,
            windows: vec![],
        }
    }

    fn preview(&mut self, changes: &[(&str, f64)]) {
        let entries = changes
            .iter()
            .map(|&(id, value)| {
                let binding = self
                    .plan
                    .controls
                    .iter()
                    .find(|c| c.parameter_id == id)
                    .unwrap();
                let preview = self
                    .authored
                    .manual_preview(&binding.owner, id, value)
                    .unwrap_or_else(|error| panic!("preview for {id}: {error}"));
                (preview.channel, preview.value)
            })
            .collect();
        self.pass.write_controls(entries).unwrap();
    }

    fn reconcile(&mut self, doc: &ProjectDocument, change: &ProjectChange, kind: LiveEdit) {
        assert_eq!(change.inverse.live_edit(), Some(kind));
        let authored = self.plan.live_state(doc).unwrap();
        let update = self.authored.update_to(&authored).unwrap();
        match kind {
            LiveEdit::Compiled
            | LiveEdit::MixerStructure
            | LiveEdit::Stored
            | LiveEdit::Preference => {
                panic!("No write to reconcile")
            }
            LiveEdit::Manual | LiveEdit::MixerSendAmount => {
                assert!(update.gates.is_none());
                assert!(!update.values.is_empty());
                self.pass
                    .write_controls(
                        update
                            .values
                            .into_iter()
                            .map(|value| {
                                let preview = self
                                    .authored
                                    .manual_preview(&value.owner, &value.parameter_id, value.value)
                                    .unwrap();
                                assert_eq!(preview.channel, value.channel);
                                (value.channel, value.value)
                            })
                            .collect(),
                    )
                    .unwrap();
            }
            LiveEdit::Gates | LiveEdit::Bypass => {
                assert!(update.values.is_empty());
                let signature = &self
                    .plan
                    .playback
                    .mixer_gate_bindings
                    .as_ref()
                    .unwrap()
                    .signature;
                self.pass
                    .publish_gates(signature.clone(), update.gates.unwrap())
                    .unwrap();
            }
            LiveEdit::Automation => {
                unreachable!("use the automation projection for definition updates")
            }
            LiveEdit::ManagedInput => panic!("Input edits require the Project Audio owner"),
            LiveEdit::MixerRouting | LiveEdit::MixerSendEnabled => {
                panic!("Route edits require the live routing owner")
            }
            LiveEdit::MixerEffects => panic!("Effect edits require the live mixer owner"),
            LiveEdit::Mixed { .. } => panic!("A step of several kinds needs each live owner"),
            LiveEdit::Clips => {
                assert!(update.gates.is_none());
                assert!(update.values.is_empty());
            }
            LiveEdit::ScheduledNoteMove | LiveEdit::Orchestra => {
                unreachable!("Score and Orchestra edits use a separate shared pass")
            }
        }
        self.authored = authored;
    }

    fn reconcile_automation(
        &mut self,
        doc: &ProjectDocument,
        change: &ProjectChange,
        lines: usize,
        first_transition: f64,
    ) {
        use blue_data::project::EngineCurve;
        use blue_host::engine::{AutomationUpdate, Curve, CurveKind};

        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Automation));
        let authored = self.plan.live_state(doc).unwrap();
        let updates = self.authored.automation_updates_to(&authored).unwrap();
        assert_eq!(updates.len(), lines);
        let entries = updates
            .into_iter()
            .map(|entry| {
                assert_eq!(entry.resolution, "0.250");
                let automation = entry.automation.expect("an installed definition");
                assert_eq!(automation.curve, EngineCurve::Step);
                assert_eq!(automation.points[1].0, first_transition);

                AutomationUpdate {
                    channel: entry.channel,
                    curve: Curve {
                        kind: CurveKind::Step,
                        resolution: entry.resolution,
                        points: automation.points,
                    },
                }
            })
            .collect();
        self.pass.update_automations(entries).unwrap();
        self.authored = authored;
    }

    fn mixer(
        &mut self,
        doc: &mut ProjectDocument,
        edit: MixerEdit,
        kind: LiveEdit,
    ) -> ProjectChange {
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        self.reconcile(doc, &change, kind);
        change
    }

    fn observe(&mut self, expected: [f64; 2]) {
        self.observe_after(0, expected);
    }

    fn observe_after(&mut self, first_frame: u64, expected: [f64; 2]) {
        let state = self.pass.state().unwrap();
        assert!(state.running);
        assert_eq!(self.pass.pass(), &pass(self.plan, 1));
        let target = first_frame.max(state.sample_frames) + RATE as u64 / 8;
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let state = self.pass.state().unwrap();
            assert!(state.running && std::time::Instant::now() < deadline);
            if state.sample_frames >= target {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.windows
            .push(((target - (RATE as u64 / 20)) as usize, expected));
    }

    fn check(self) {
        self.pass.stop().unwrap();
        let pcm = Run::read_capture(self.capture);
        for (frame, expected) in self.windows {
            for (channel, expected) in expected.into_iter().enumerate() {
                let peak = pcm[frame * 2..(frame + RATE / 100) * 2]
                    .chunks_exact(2)
                    .map(|pair| pair[channel].abs())
                    .fold(0., f64::max);
                assert!(
                    (peak - expected).abs() < 0.001,
                    "frame {frame}, lane {channel}: {peak} vs {expected}"
                );
            }
        }
    }
}

fn live_fixture(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(xml, "live-delivery.blue", "live");
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    doc
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn ordered_fader_and_master_gate_change_pcm_on_one_held_note() {
    use blue_host::engine::DeliveryError;

    let run = Run::new();
    let mut doc = live_fixture(STUDY);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let peak = |db: f64| {
        let left = 0.16 * 10f64.powf(db / 20.);
        [left, left * 0.5]
    };
    live.observe(peak(-6.));
    let gain = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "study-gain")
        .unwrap();
    for channel in ["missing", gain.channel.as_str()] {
        assert!(matches!(
            live.pass.set_channel(channel, -12.),
            Err(EngineError::InvalidInput(message)) if message.contains("ordered delivery")
        ));
    }
    assert!(matches!(
        live.pass
            .write_controls(vec![(gain.channel.clone(), -12.), ("missing".into(), 1.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    live.observe(peak(-6.));
    live.preview(&[("study-gain", -9.)]);
    live.observe(peak(-9.));
    live.preview(&[("study-gain", -6.)]);
    live.observe(peak(-6.));

    let level = |level| MixerEdit::SetChannelLevel {
        target: gain.owner.clone(),
        level,
    };
    live.mixer(&mut doc, level(-12.), LiveEdit::Manual);
    live.observe(peak(-12.));

    let muted = live.mixer(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: gain.owner.clone(),
            muted: Some(true),
            solo: None,
        },
        LiveEdit::Gates,
    );
    live.observe([0.; 2]);
    let redo = doc.replay(&muted.inverse).unwrap();
    live.reconcile(&doc, &redo, LiveEdit::Gates);
    live.observe(peak(-12.));
    let undo = doc.replay(&redo.inverse).unwrap();
    live.reconcile(&doc, &undo, LiveEdit::Gates);
    live.observe([0.; 2]);
    let restored = doc.replay(&undo.inverse).unwrap();
    live.reconcile(&doc, &restored, LiveEdit::Gates);
    live.mixer(&mut doc, level(-6.), LiveEdit::Manual);
    live.observe(peak(-6.));
    live.check();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn ordered_same_name_effects_and_bsb_instrument_change_independent_lanes() {
    const INSERTS: &str = include_str!("../../../../fixtures/mixer-insert-study.blue");
    const BSB: &str = include_str!("../../../../fixtures/bsb-controls.blue");

    let run = Run::new();
    let effects = INSERTS
        .replace(
            "; Master Pre gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "; Master Pre gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2",
        )
        .replace(
            "; Master Post gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "; Master Post gain\naout1 = ain1\naout2 = ain2 * &lt;gain&gt;",
        )
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>3</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 3");
    let mut doc = live_fixture(&effects);
    let mixer = doc.mixer_snapshot();
    let master = mixer.channels.last().unwrap();
    assert_eq!(master.pre[0].name, master.post[0].name);
    let pre = &master.pre[0].id;
    let post = &master.post[0].id;
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let effect_gain = |target: &str, widget: &str, value| MixerEdit::EditEffect {
        target: target.into(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: widget.into(),
                value,
            },
        }],
    };
    live.observe([0.04, 0.12]);
    // The two processors have the same display name. A crossed identity
    // must fail before writing either control or updating authored values.
    let control = |id: &str| plan.controls.iter().find(|c| c.parameter_id == id).unwrap();
    let pre_gain = control("master-pre-gain");
    let post_gain = control("master-post-gain");
    assert_ne!(pre_gain.owner, post_gain.owner);
    assert!(
        live.authored
            .manual_preview(&post_gain.owner, &pre_gain.parameter_id, 0.375)
            .is_err()
    );
    assert!(matches!(
        live.pass.write_controls(vec![
            (pre_gain.channel.clone(), 0.375),
            ("uninstalled".into(), 0.)
        ]),
        Err(blue_host::engine::DeliveryError::InvalidInput(_))
    ));
    live.observe([0.04, 0.12]);
    live.preview(&[("master-pre-gain", 0.375)]);
    live.observe([0.06, 0.12]);
    let left = live.mixer(
        &mut doc,
        effect_gain(pre, "pre-knob", 0.5),
        LiveEdit::Manual,
    );
    live.observe([0.08, 0.12]);
    let right = live.mixer(
        &mut doc,
        effect_gain(post, "post-knob", 0.25),
        LiveEdit::Manual,
    );
    live.observe([0.08, 0.04]);
    let restore_right = doc.replay(&right.inverse).unwrap();
    live.reconcile(&doc, &restore_right, LiveEdit::Manual);
    let restore_left = doc.replay(&left.inverse).unwrap();
    live.reconcile(&doc, &restore_left, LiveEdit::Manual);
    live.observe([0.04, 0.12]);
    live.check();

    let run = Run::new();
    let bsb = BSB
        .replace(
            "outs aTone, aTone",
            "aReference poscil 0.16, 440\nouts aTone, aReference",
        )
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>3</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 3");
    let mut doc = live_fixture(&bsb);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    live.observe([0.04, 0.16]);
    live.preview(&[("gain-id", 0.5)]);
    live.observe([0.08, 0.16]);
    let edit = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: doc.instrument_targets()[0].id.clone(),
        edit: BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.75,
        },
    });
    let change = doc
        .submit(ProjectOperation::Arrangement(edit))
        .unwrap()
        .unwrap();
    live.reconcile(&doc, &change, LiveEdit::Manual);
    live.observe([0.12, 0.16]);
    live.check();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn ordered_pan_send_and_solo_preserve_exact_audible_routes() {
    use blue_data::project::MixerPanControl;

    let xml = STUDY
        .replace("<mixer>", "<mixer panningEnabled=\"true\">")
        .replacen(r#"<effectsChain bin="pre"/>"#, r#"
          <parameter name="Pan" uniqueId="source-pan" value="0.5"/>
          <effectsChain bin="pre">
            <send><sendChannel>Room</sendChannel><level>0</level><parameter name="Send Amount" uniqueId="room-send"/></send>
            <send><sendChannel>Delay</sendChannel><level>0</level><parameter name="Send Amount" uniqueId="delay-send"/></send>
          </effectsChain>"#, 1)
        .replace("</channelList>", r#"</channelList>
          <channelList list="subChannels">
            <channel><name>Room</name><outChannel>Master</outChannel></channel>
            <channel><name>Delay</name><outChannel>Master</outChannel></channel>
          </channelList>"#);
    let run = Run::new();
    let mut doc = live_fixture(&xml);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let full = 0.16 * 10f64.powf(-6. / 20.);
    let stereo = |scale| [full * scale, full * 0.5 * scale];
    let mixer = doc.mixer_snapshot();
    let source = mixer
        .channels
        .iter()
        .find(|strip| strip.name == "1")
        .unwrap();
    let pan = |value| MixerEdit::SetPanValue {
        target: source.id.clone(),
        control: MixerPanControl::Position,
        value,
    };
    let send = |destination, amount| MixerEdit::SetSendAmount {
        target: source
            .pre
            .iter()
            .find(|send| send.name == destination)
            .unwrap()
            .id
            .clone(),
        amount,
    };
    live.observe(stereo(1.));
    live.preview(&[("source-pan", 0.)]);
    live.observe([full, 0.]);
    live.mixer(&mut doc, pan(0.), LiveEdit::Manual);
    live.observe([full, 0.]);
    live.mixer(&mut doc, pan(0.5), LiveEdit::Manual);
    live.preview(&[("room-send", 0.25)]);
    live.observe(stereo(1.25));
    live.mixer(&mut doc, send("Room", 0.5), LiveEdit::MixerSendAmount);
    live.observe(stereo(1.5));
    live.mixer(&mut doc, send("Delay", 0.25), LiveEdit::MixerSendAmount);
    live.observe(stereo(1.75));

    let gates = |strip, muted, solo| MixerEdit::SetChannelGates {
        target: mixer
            .channels
            .iter()
            .find(|c| c.name == strip)
            .unwrap()
            .id
            .clone(),
        muted,
        solo,
    };
    let solo = live.mixer(&mut doc, gates("Room", None, Some(true)), LiveEdit::Gates);
    live.observe(stereo(0.5)); // no dry output or Delay send
    let mute = live.mixer(&mut doc, gates("1", Some(true), None), LiveEdit::Gates);
    live.observe([0.; 2]);
    let restored = doc.replay(&mute.inverse).unwrap();
    live.reconcile(&doc, &restored, LiveEdit::Gates);
    live.observe(stereo(0.5));
    let restored = doc.replay(&solo.inverse).unwrap();
    live.reconcile(&doc, &restored, LiveEdit::Gates);
    live.observe(stereo(1.75));
    live.check();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn ordered_linked_audio_gates_follow_header_and_history_keep_event_flags() {
    use blue_data::project::{CsdOptions, LayerEdit, LayerMuteSoloAuthority};

    const TRACK: &str = include_str!("../../../../fixtures/mixer-track-audio.blue");
    let track = TRACK
        .replace(
            r#"name="Mono" uniqueId="mono-track""#,
            r#"name="Mono" uniqueId="mono-track" muted="true""#,
        )
        .replace("<duration>1</duration>", "<duration>3</duration>");
    let run = Run::new();
    for (name, lanes) in [("mono.wav", 1_u16), ("stereo.wav", 2)] {
        let sample_count = RATE * 3 * usize::from(lanes);
        let length = (sample_count * 2) as u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&(36 + length).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0");
        wav.extend_from_slice(&lanes.to_le_bytes());
        wav.extend_from_slice(&(RATE as u32).to_le_bytes());
        wav.extend_from_slice(&(RATE as u32 * 2 * u32::from(lanes)).to_le_bytes());
        wav.extend_from_slice(&(lanes * 2).to_le_bytes());
        wav.extend_from_slice(b"\x10\0data");
        wav.extend_from_slice(&length.to_le_bytes());
        for _ in 0..sample_count {
            wav.extend_from_slice(&8192_i16.to_le_bytes());
        }
        fs::write(run.0.join(name), wav).unwrap();
    }
    let mut doc = live_fixture(&track);
    let beginning = doc.history_state();
    let plan = blue_host::compile_playback_observed(
        &doc,
        &blue_host::Options {
            audio_root: Some(run.0.canonicalize().unwrap()),
            ..Default::default()
        },
        CsdOptions::default(),
    )
    .0
    .unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let peak = [0.25 * std::f64::consts::FRAC_1_SQRT_2; 2];
    live.observe(peak);
    let header = doc
        .score_layer_targets()
        .into_iter()
        .find(|layer| layer.name == "Mono")
        .unwrap();
    assert_eq!(header.mute_solo_authority, LayerMuteSoloAuthority::Audio);
    let op = doc.layer_patch(header.id.clone(), LayerEdit::SetMuted { muted: true });
    let muted = doc.submit(ProjectOperation::Layer(op)).unwrap().unwrap();
    let assert_link = |doc: &ProjectDocument, muted| {
        assert_eq!(
            doc.mixer_snapshot()
                .channels
                .iter()
                .find(|c| c.association == "mono-track")
                .unwrap()
                .muted,
            muted
        );
        assert_eq!(
            doc.score_layer_targets()
                .iter()
                .find(|layer| layer.id == header.id)
                .unwrap()
                .muted,
            muted
        );
        assert!(doc.score_timeline()[0].layers[0].muted); // authored Event flag
    };
    assert_link(&doc, true);
    live.reconcile(&doc, &muted, LiveEdit::Gates);
    live.observe([0.; 2]);
    let redo = doc.replay(&muted.inverse).unwrap();
    assert_eq!(doc.history_state(), beginning);
    assert_link(&doc, false);
    live.reconcile(&doc, &redo, LiveEdit::Gates);
    live.observe(peak);
    let reapplied = doc.replay(&redo.inverse).unwrap();
    assert_link(&doc, true);
    live.reconcile(&doc, &reapplied, LiveEdit::Gates);
    live.observe([0.; 2]);
    live.check();
}

const LOOP_SEGMENT_FRAMES: usize = RATE / 10;

/// Four 100 ms PCM16 plateaus in a 400 ms file. Repeats are the reader's work.
fn write_short_loop<const CHANNELS: usize>(path: &std::path::Path, segments: [[i16; CHANNELS]; 4]) {
    let channels = CHANNELS as u16;
    let length = (LOOP_SEGMENT_FRAMES * 4 * CHANNELS * 2) as u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(36 + length).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&(RATE as u32).to_le_bytes());
    wav.extend_from_slice(&(RATE as u32 * 2 * u32::from(channels)).to_le_bytes());
    wav.extend_from_slice(&(channels * 2).to_le_bytes());
    wav.extend_from_slice(b"\x10\0data");
    wav.extend_from_slice(&length.to_le_bytes());
    for samples in segments {
        for _ in 0..LOOP_SEGMENT_FRAMES {
            for sample in samples {
                wav.extend_from_slice(&sample.to_le_bytes());
            }
        }
    }
    fs::write(path, wav).unwrap();
}

fn looping_linked_tracks() -> String {
    include_str!("../../../../fixtures/mixer-track-audio.blue")
        .replace("<looping>false</looping>", "<looping>true</looping>")
        .replace(
            r#"name="Mono" uniqueId="mono-track""#,
            r#"name="Mono" uniqueId="mono-track" muted="true""#,
        )
        .replace(
            r#"name="Stereo" uniqueId="stereo-track""#,
            r#"name="Stereo" uniqueId="stereo-track" solo="true""#,
        )
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn short_looped_track_audio_wraps_a_seek_and_respects_both_clip_boundaries() {
    use blue_data::project::CsdOptions;

    const MONO: [[i16; 1]; 4] = [[8192], [-4096], [2048], [-6144]];
    const STEREO: [[i16; 2]; 4] = [[2048, 0], [0, 6144], [-8192, 2048], [4096, -4096]];
    // 1.15 seconds enters the already sounding mono clip past two wraps,
    // 50 ms before the next wrap. Stereo enters later and outlasts its cut.
    const START: f64 = 1.15;
    const END: f64 = 2.8;
    const MONO_END: f64 = 2.65;
    const STEREO_START: f64 = 1.37;
    const EDGE_FRAMES: usize = 64 + 4;

    let run = Run::new();
    let mono_path = run.0.join("mono.wav");
    let stereo_path = run.0.join("stereo.wav");
    write_short_loop(&mono_path, MONO);
    write_short_loop(&stereo_path, STEREO);
    let sources = [
        fs::read(&mono_path).unwrap(),
        fs::read(&stereo_path).unwrap(),
    ];
    assert_eq!(sources[0].len(), 44 + 4 * LOOP_SEGMENT_FRAMES * 2);
    assert_eq!(sources[1].len(), 44 + 4 * LOOP_SEGMENT_FRAMES * 4);

    let track = looping_linked_tracks()
        .replace(
            "<startTime>0</startTime><duration>1</duration>",
            &format!("<startTime>0</startTime><duration>{MONO_END}</duration>"),
        )
        .replace(
            "<startTime>2</startTime><duration>1</duration>",
            &format!("<startTime>{STEREO_START}</startTime><duration>2.15</duration>"),
        )
        .replace(
            "</blueData>",
            &format!("<renderStartTime>{START}</renderStartTime><renderEndTime>{END}</renderEndTime></blueData>"),
        );
    let doc = live_fixture(&track);
    let options = blue_host::Options {
        audio_root: Some(run.0.canonicalize().unwrap()),
        ..Default::default()
    };
    let disk = blue_host::compile(&doc, true, &options).unwrap();
    let (plan, _) = blue_host::compile_playback_observed(&doc, &options, CsdOptions::default());
    let plan = plan.unwrap();
    assert_eq!(plan.render_start, START);

    let expected_frames = ((END - START) * RATE as f64).round() as usize;
    let mono_duration = (MONO_END * RATE as f64).round() as usize;
    let stereo_start = (STEREO_START * RATE as f64).round() as usize;
    let start_frame = (START * RATE as f64).round() as usize;
    let file_frames = LOOP_SEGMENT_FRAMES * 4;
    for (mode, pcm) in [
        ("disk", run.render(&disk)),
        ("server", run.capture(&plan, 1).1),
    ] {
        let total = pcm.len() / 2;
        // The mixer can keep its regular 100 ms tail after the render cut.
        // The clip must be silent once its own scheduled interval ends.
        assert!(
            (expected_frames - EDGE_FRAMES..=expected_frames + RATE / 10 + EDGE_FRAMES)
                .contains(&total),
            "{mode}: expected {expected_frames} frames plus any mixer tail, got {total}"
        );
        assert!(
            pcm.chunks_exact(2)
                .skip(expected_frames + EDGE_FRAMES)
                .flatten()
                .all(|sample| sample.abs() < 0.0005),
            "{mode}: loop continued past the selected range"
        );
        let mut compared = 0;
        for (frame, pair) in pcm.chunks_exact(2).take(expected_frames).enumerate() {
            let absolute = start_frame + frame;
            let mono_offset = absolute % file_frames;
            let stereo_offset = absolute.saturating_sub(stereo_start) % file_frames;
            let near_plateau_edge = |offset| {
                let within = offset % LOOP_SEGMENT_FRAMES;
                within < EDGE_FRAMES || LOOP_SEGMENT_FRAMES - within < EDGE_FRAMES
            };
            // Csound schedules at a control boundary. Exclude only edges
            // where realtime quantization and interpolation are permitted.
            if frame < EDGE_FRAMES
                || expected_frames - frame < EDGE_FRAMES
                || absolute.abs_diff(mono_duration) < EDGE_FRAMES
                || absolute.abs_diff(stereo_start) < EDGE_FRAMES
                || (absolute < mono_duration && near_plateau_edge(mono_offset))
                || (absolute >= stereo_start && near_plateau_edge(stereo_offset))
            {
                continue;
            }
            let mono = if absolute < mono_duration {
                f64::from(MONO[mono_offset / LOOP_SEGMENT_FRAMES][0])
                    * std::f64::consts::FRAC_1_SQRT_2
            } else {
                0.
            };
            let stereo = if absolute >= stereo_start {
                STEREO[stereo_offset / LOOP_SEGMENT_FRAMES]
            } else {
                [0; 2]
            };
            for (lane, (&actual, stereo)) in pair.iter().zip(stereo).enumerate() {
                let expected = (mono + f64::from(stereo)) / 32768.;
                assert!(
                    (actual - expected).abs() < 0.0005,
                    "{mode} frame {frame} lane {lane}: expected {expected}, got {actual}"
                );
            }
            compared += 1;
        }
        assert!(
            compared > expected_frames * 9 / 10,
            "{mode}: only {compared} compared frames"
        );
        eprintln!(
            "{mode}: compared both signed lanes over {compared}/{expected_frames} frames; source is only {file_frames} frames"
        );
    }
    assert_eq!(
        [fs::read(mono_path).unwrap(), fs::read(stereo_path).unwrap()],
        sources
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn short_looped_track_audio_reconciles_header_mute_and_solo_on_one_pass() {
    use blue_data::project::{CsdOptions, LayerEdit, LayerMuteSoloAuthority};

    let run = Run::new();
    write_short_loop(&run.0.join("mono.wav"), [[4096]; 4]);
    write_short_loop(&run.0.join("stereo.wav"), [[2048, 6144]; 4]);
    let track = looping_linked_tracks()
        .replace("<duration>1</duration>", "<duration>3.4</duration>")
        .replace("<startTime>2</startTime>", "<startTime>0</startTime>")
        .replace(
            "</blueData>",
            "<renderStartTime>0.95</renderStartTime></blueData>",
        );
    let mut doc = live_fixture(&track);
    let beginning = doc.history_state();
    let plan = blue_host::compile_playback_observed(
        &doc,
        &blue_host::Options {
            audio_root: Some(run.0.canonicalize().unwrap()),
            ..Default::default()
        },
        CsdOptions::default(),
    )
    .0
    .unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let mono = 0.125 * std::f64::consts::FRAC_1_SQRT_2;
    let stereo = [0.0625, 0.1875];
    let both = [mono + stereo[0], mono + stereo[1]];
    let headers = doc.score_layer_targets();
    let linked = |name| {
        let layer = headers.iter().find(|layer| layer.name == name).unwrap();
        assert_eq!(layer.mute_solo_authority, LayerMuteSoloAuthority::Audio);
        layer.id.clone()
    };
    let mono_header = linked("Mono");
    let stereo_header = linked("Stereo");
    let assert_link = |doc: &ProjectDocument, id: &str, association, muted, solo| {
        let strips = doc.mixer_snapshot();
        let strip = strips
            .channels
            .iter()
            .find(|strip| strip.association == association)
            .unwrap();
        let layers = doc.score_layer_targets();
        let layer = layers.iter().find(|layer| layer.id == id).unwrap();
        assert_eq!((layer.muted, layer.solo), (muted, solo));
        assert_eq!((strip.muted, strip.solo), (muted, solo));
        assert!(doc.score_timeline()[0].layers[0].muted);
        assert!(doc.score_timeline()[0].layers[1].solo);
    };

    live.observe(both);
    let solo_patch = doc.layer_patch(stereo_header.clone(), LayerEdit::SetSolo { solo: true });
    let solo = doc
        .submit(ProjectOperation::Layer(solo_patch))
        .unwrap()
        .unwrap();
    assert_link(&doc, &stereo_header, "stereo-track", false, true);
    live.reconcile(&doc, &solo, LiveEdit::Gates);
    live.observe(stereo);
    let redo_solo = doc.replay(&solo.inverse).unwrap();
    assert_eq!(doc.history_state(), beginning);
    assert_link(&doc, &stereo_header, "stereo-track", false, false);
    live.reconcile(&doc, &redo_solo, LiveEdit::Gates);
    live.observe(both);
    let solo_again = doc.replay(&redo_solo.inverse).unwrap();
    live.reconcile(&doc, &solo_again, LiveEdit::Gates);
    live.observe(stereo);
    let no_solo = doc.replay(&solo_again.inverse).unwrap();
    live.reconcile(&doc, &no_solo, LiveEdit::Gates);
    live.observe(both);

    let mute_patch = doc.layer_patch(mono_header.clone(), LayerEdit::SetMuted { muted: true });
    let mute = doc
        .submit(ProjectOperation::Layer(mute_patch))
        .unwrap()
        .unwrap();
    assert_link(&doc, &mono_header, "mono-track", true, false);
    live.reconcile(&doc, &mute, LiveEdit::Gates);
    live.observe(stereo);
    let no_mute = doc.replay(&mute.inverse).unwrap();
    assert_eq!(doc.history_state(), beginning);
    assert_link(&doc, &mono_header, "mono-track", false, false);
    live.reconcile(&doc, &no_mute, LiveEdit::Gates);
    live.observe(both);
    live.check();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn ordered_bsb_i_rate_consumption_preserves_old_voice_and_changes_next_voice() {
    const BSB: &str = include_str!("../../../../fixtures/bsb-controls.blue");
    let bsb = BSB
        .replace(
            "aTone poscil 0.16 * &lt;gain&gt;, 440\nouts aTone, aTone",
            "aTone poscil 0.16 * i(&lt;gain&gt;), 440\nouts aTone * (1 - p4), aTone * p4",
        )
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>3</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 3 0\ni1 1 1 1");
    let run = Run::new();
    let mut doc = live_fixture(&bsb);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut live = LivePcm::start(&run, &plan, &doc);
    let gain = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "gain-id")
        .unwrap();
    assert!(
        live.authored
            .manual_preview(&gain.owner, &gain.parameter_id, 0.75)
            .is_ok()
    );
    let edit = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: gain.owner.clone(),
        edit: BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.75,
        },
    });
    let change = doc
        .submit(ProjectOperation::Arrangement(edit))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    let update = live
        .authored
        .update_to(&plan.live_state(&doc).unwrap())
        .unwrap();
    assert_eq!(update.deferred, None);
    let writes: Vec<_> = update
        .values
        .iter()
        .map(|value| (value.channel.clone(), value.value))
        .collect();
    assert_eq!(writes, [(gain.channel.clone(), 0.75)]);
    live.observe([0.04, 0.]);
    live.pass.write_controls(writes).unwrap();
    live.observe([0.04, 0.]);
    live.observe_after(RATE as u64, [0.04, 0.12]);
    live.check();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound"]
fn live_automation_reconciles_single_and_grouped_edits_on_nonzero_tempo_run() {
    use blue_data::project::{AutomationRangeLine, AutomationRangeRow, AutomationRangeTransform};
    use blue_host::engine::{AutomationUpdate, Curve, CurveKind, DeliveryError};

    const INSERTS: &str = include_str!("../../../../fixtures/mixer-insert-study.blue");
    let xml = INSERTS
        .replace(
            "; Master Pre gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "; Master Pre gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2",
        )
        .replace(
            "; Master Post gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "; Master Post gain\naout1 = ain1\naout2 = ain2 * &lt;gain&gt;",
        )
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>22</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 2 20")
        .replace(
            "<arrangement>",
            "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco><arrangement>",
        )
        .replace(
            "</blueData>",
            "<renderStartTime>2</renderStartTime></blueData>",
        );
    let line = |start, step| {
        format!(
            r#"value="{start}" bdresolution="0.250" automationEnabled="false" curve="STEP">
          <line version="2" min="0" max="1" bdresolution="0.250">
            <linePoint x="0" y="{start}"/><linePoint x="10" y="{step}"/><linePoint x="20" y="{step}"/>
          </line></parameter>"#
        )
    };
    let xml = xml
        .replace(r#"value="0.25" bdresolution="-1"/>"#, &line(0.25, 0.75))
        .replace(r#"value="0.75" bdresolution="-1"/>"#, &line(0.75, 0.25));
    let mut doc = live_fixture(&xml);
    let state = doc.automation_snapshot();
    let layer = state.layers[0].id.clone();
    let line_id = |id: &str| {
        let parameter = state.parameters.iter().find(|p| p.id == id).unwrap();
        AutomationRangeLine {
            owner: parameter.owner.clone(),
            id: parameter.id.clone(),
        }
    };
    let left = line_id("master-pre-gain");
    let right = line_id("master-post-gain");
    for line in [&right, &left] {
        let edit = doc.automation_patch(
            layer.clone(),
            AutomationEdit::Assign {
                owner: line.owner.clone(),
                id: line.id.clone(),
                enable: true,
            },
        );
        doc.submit(ProjectOperation::Automation(edit))
            .unwrap()
            .unwrap();
    }
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(plan.render_start, 2.);
    assert_eq!(plan.playhead(1.5), 5.);
    let run = Run::new();
    let mut live = LivePcm::start(&run, &plan, &doc);
    live.observe([0.04, 0.12]);
    let bound = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == left.id)
        .unwrap();
    let replacement = |channel: String| AutomationUpdate {
        channel,
        curve: Curve {
            kind: CurveKind::Step,
            resolution: "0.250".into(),
            points: vec![(0., 1.), (4., 1.)],
        },
    };
    assert!(matches!(
        live.pass.update_automations(vec![
            replacement(bound.channel.clone()),
            replacement("missing".into())
        ]),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(matches!(
        live.pass.write_controls(vec![(bound.channel.clone(), 0.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    live.observe([0.04, 0.12]);

    let move_point = doc.automation_patch(
        layer.clone(),
        AutomationEdit::MovePoint {
            owner: left.owner.clone(),
            id: left.id.clone(),
            index: 0,
            time: 0.,
            value: 0.5,
        },
    );
    let single = doc
        .submit(ProjectOperation::Automation(move_point))
        .unwrap()
        .unwrap();
    live.reconcile_automation(&doc, &single, 1, 4.);
    live.observe([0.08, 0.12]);
    let redo_single = doc.replay(&single.inverse).unwrap();
    live.reconcile_automation(&doc, &redo_single, 1, 4.);
    live.observe([0.04, 0.12]);
    let single = doc.replay(&redo_single.inverse).unwrap();
    live.reconcile_automation(&doc, &single, 1, 4.);
    live.observe([0.08, 0.12]);

    let batch = doc.automation_range_patch(
        10.,
        12.,
        vec![AutomationRangeRow {
            layer,
            lines: vec![left, right],
        }],
        vec![],
        AutomationRangeTransform::Move { delta: -5. },
    );
    let batch = doc
        .submit(ProjectOperation::AutomationRange(batch))
        .unwrap()
        .unwrap();
    live.reconcile_automation(&doc, &batch, 2, 1.5);
    live.observe([0.08, 0.12]);
    live.observe_after((1.5 * RATE as f64) as u64, [0.12, 0.04]);
    let redo_batch = doc.replay(&batch.inverse).unwrap();
    live.reconcile_automation(&doc, &redo_batch, 2, 4.);
    live.observe([0.08, 0.12]);
    let batch = doc.replay(&redo_batch.inverse).unwrap();
    live.reconcile_automation(&doc, &batch, 2, 1.5);
    live.observe([0.12, 0.04]);
    live.check();
}
