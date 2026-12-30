//! Opt-in desktop performance of reviewed Electron originals. Read the
//! examples only at test time so ordinary desktop builds remain independent.
use super::{
    Entity, ProjectDocument, ProjectEditor, ProjectOperation, TestAppContext, VisualTestContext,
    Workbench, Workers, capture, click, drive, fs, gpui, read, render, submit, test_support,
    wait_for_render_worker, wait_until, welcome, workbench,
};
use blue_data::project::{
    MarkerEdit, MarkerPatch, MixerChannel, MixerChannelKind, MixerEdit, ScriptKind,
};
use std::{
    env,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
enum Edit {
    MasterGain,
    Marker,
}

struct Case {
    edit: Edit,
    source: &'static str,
    digest: &'static str,
    realtime_rate: u32,
    configured_output: Option<&'static str>,
}

#[gpui::test]
#[ignore = "requires full checkout, BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null and temporary WAV only"]
fn reviewed_mixer(cx: &mut TestAppContext) {
    exercise(
        cx,
        Case {
            edit: Edit::MasterGain,
            source: "packages/blue-app/assets/examples/features/mixer.blue",
            digest: "23c69812998a56980badba939078ad1cd9c234f5372ff8b0608fea6fef63fd9e",
            realtime_rate: 48_000,
            configured_output: Some("mixer.wav"),
        },
    );
}

#[gpui::test]
#[ignore = "requires full checkout, BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; Score only, no MIDI, paced null and temporary WAV only"]
fn reviewed_blue_live_midi(cx: &mut TestAppContext) {
    exercise(
        cx,
        Case {
            edit: Edit::MasterGain,
            source: "packages/blue-app/assets/examples/features/blueLiveMidi.blue",
            digest: "cddcbf3ef832c5705f98f02a425908a2650929780bde4a39cb5d7a2d8c2f405d",
            realtime_rate: 44_100,
            configured_output: None,
        },
    );
}

// These projects retain legacy Blue Live command lines. Exercise only
// Score through the same paced null server and temporary disk destination.
#[gpui::test]
#[ignore = "requires full checkout, BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; Score only, paced null and temporary WAV only"]
fn reviewed_piano_roll(cx: &mut TestAppContext) {
    exercise(
        cx,
        Case {
            edit: Edit::Marker,
            source: "packages/blue-app/assets/examples/soundObjects/pianoRoll.blue",
            digest: "d80f15a9a1587513a6bbc6b9963415528f60f8beebacb5e81e359e6a362e8975",
            realtime_rate: 44_100,
            configured_output: Some("pianoRoll.wav"),
        },
    );
}

#[gpui::test]
#[ignore = "requires full checkout, BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; Score only, paced null and temporary WAV only"]
fn reviewed_line_object_two(cx: &mut TestAppContext) {
    exercise(
        cx,
        Case {
            edit: Edit::Marker,
            source: "packages/blue-app/assets/examples/soundObjects/lineObject2.blue",
            digest: "9b99964e292befb3d70dffd6f98602ed3775f73e0be60d2347ac9ae33b3487f6",
            realtime_rate: 44_100,
            configured_output: Some("lineObject2.wav"),
        },
    );
}

#[gpui::test]
#[ignore = "requires full checkout, BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; Score only, paced null and temporary WAV only"]
fn reviewed_tracker(cx: &mut TestAppContext) {
    exercise(
        cx,
        Case {
            edit: Edit::MasterGain,
            source: "packages/blue-app/assets/examples/soundObjects/tracker.blue",
            digest: "1f6c91599eeca633260e0af84f9da3bdf18077e0e7712b7a97be26a5cb34f1fa",
            realtime_rate: 48_000,
            configured_output: None,
        },
    );
}

impl Case {
    fn reviewed_bytes(&self) -> Vec<u8> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = self.source;
        let manifest = fs::read(root.join("rust/parity/generation-manifest.json")).unwrap();
        let entries: Vec<serde_json::Value> = serde_json::from_slice(&manifest).unwrap();
        let bytes = fs::read(root.join(source)).unwrap();
        check_review(&entries, source, self.digest, &bytes)
            .unwrap_or_else(|reason| panic!("{source}: {reason}"));
        eprintln!("{source} verified {}", self.digest);
        bytes
    }
}

// Profile contents are checked by generation-policy.mjs. Here we require
// a successful record for exactly this path and independently pinned input.
fn check_review(
    entries: &[serde_json::Value],
    source: &str,
    digest: &str,
    bytes: &[u8],
) -> Result<(), &'static str> {
    let mut matches = entries.iter().flat_map(|entry| {
        entry["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(move |p| p.as_str() == Some(source))
            .map(move |_| entry)
    });
    let entry = matches.next().ok_or("missing reviewed path")?;
    if matches.next().is_some() {
        return Err("duplicate reviewed path");
    }
    if entry["sha256"] != digest || blue_host::sha256_hex(bytes) != digest {
        return Err("source digest mismatch");
    }
    if entry.get("diagnostic").is_some()
        || !["realtime", "disk"].iter().all(|&key| {
            entry[key]
                .as_str()
                .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    {
        return Err("expected a successful generation record");
    }
    Ok(())
}

#[test]
fn review_rejects_changed_sources_paths_and_unsuccessful_records() {
    let path = "packages/blue-app/assets/examples/features/mixer.blue";
    let bytes = b"synthetic project";
    let digest = blue_host::sha256_hex(bytes);
    let valid = serde_json::json!({
        "paths": [path], "sha256": digest, "realtime": "a".repeat(64), "disk": "b".repeat(64)
    });
    let check =
        |entry: &serde_json::Value| check_review(std::slice::from_ref(entry), path, &digest, bytes);
    check(&valid).unwrap();
    assert!(check_review(std::slice::from_ref(&valid), path, &digest, b"changed").is_err());
    for (key, value) in [
        ("paths", serde_json::json!(["examples/features/mixer.blue"])),
        ("paths", serde_json::json!([path, path])),
        ("sha256", serde_json::json!("c".repeat(64))),
        ("diagnostic", serde_json::json!("failed")),
        ("realtime", serde_json::Value::Null),
        ("disk", serde_json::json!("invalid")),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = value;
        assert!(check(&invalid).is_err(), "{key}");
    }
}

fn master(doc: &ProjectDocument) -> MixerChannel {
    let mixer = doc.mixer_snapshot();
    assert!(mixer.enabled);
    mixer
        .channels
        .into_iter()
        .find(|c| c.kind == MixerChannelKind::Master)
        .unwrap()
}

impl Edit {
    fn operation(self, doc: &ProjectDocument) -> ProjectOperation {
        match self {
            Self::MasterGain => {
                ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
                    target: master(doc).id,
                    level: -6.,
                }))
            }
            Self::Marker => ProjectOperation::Marker(MarkerPatch {
                document: doc.document_id().into(),
                revision: doc.revision(),
                op: MarkerEdit::Add {
                    beat: 4.,
                    name: Some("Study cue".into()),
                },
            }),
        }
    }

    fn verify(self, doc: &ProjectDocument, edited: bool) {
        match self {
            Self::MasterGain => assert_eq!(master(doc).level, if edited { -6. } else { 0. }),
            Self::Marker => {
                assert!(!doc.mixer_snapshot().enabled);
                let markers = doc.marker_state().unwrap().markers;
                assert_eq!(markers.len(), usize::from(edited));
                if edited {
                    assert_eq!(markers[0].name, "Study cue");
                    assert_eq!(markers[0].beat, Some(4.));
                }
            }
        }
    }
}

fn open(
    cx: &mut TestAppContext,
    path: &Path,
    case: &Case,
    edited: bool,
) -> (VisualTestContext, Entity<Workbench>, Entity<ProjectEditor>) {
    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.to_owned()]));
    view.run_until_parked();
    let (shell, project) = workbench(&mut view);
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(same_file::is_same_file(p.path().unwrap(), path).unwrap());
        let history = p.history().unwrap();
        assert!(
            !history.dirty() && history.undo_label().is_none() && history.redo_label().is_none()
        );
        let doc = history.document();
        case.edit.verify(doc, edited);
        let props = p.project_properties().unwrap();
        assert_eq!(props.filename, case.configured_output.unwrap_or_default());
        assert!(!props.audio_in && !props.midi_in && !props.midi_out);
        assert!(!props.complete_override && !props.disk_complete_override);
        assert!(props.advanced.is_empty() && props.disk_advanced.is_empty());
        assert!(p.audio_grant().is_none() && p.clojure_libraries_grant().is_none());
        assert!(
            ScriptKind::ALL
                .into_iter()
                .all(|kind| p.grant(kind).is_none())
        );
        assert!(
            doc.render_script_needs(false).is_empty() && doc.render_script_needs(true).is_empty()
        );
        let csd = p
            .csd()
            .unwrap_or_else(|| panic!("desktop generation failed: {:?}", p.diagnostics()));
        assert!(!csd.is_empty());
        eprintln!("Opened edited={edited}, generated {} bytes", csd.len());
    });
    (view, shell, project)
}

fn play_stop(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    path: &Path,
    expected_rate: u32,
) {
    eprintln!("Compiling and playing to paced null {path:?}");
    assert!(!path.exists());
    let player = capture(shell, view, path);
    assert!(view.update(|_, cx| player.read(cx).test_capture_path.as_deref() == Some(path)));
    click(view, "blue-play");
    // Stop both passes before the authored loop in mixer.blue. Initial
    // progress alone would not establish that either channel made sound.
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let ready = view.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                player.active() && Instant::now() < deadline,
                "waiting for performance at {:?}: {}: {}",
                player.elapsed(),
                player.status(),
                player.messages()
            );
            player.elapsed().is_some_and(|t| t >= 0.75)
        });
        if ready {
            break;
        }
        drive(view);
    }
    click(view, "blue-stop");
    let retired = view.update(|_, cx| {
        let player = player.read(cx);
        assert!(!player.active());
        assert_eq!(player.status(), "Stopped");
        player.generation.clone()
    });
    wait_until(view, "stopped engine did not retire", || {
        assert!(!retired.is_poisoned());
        retired.try_lock().is_ok()
    });
    let pcm = fs::read(path).expect("no managed master capture after Stop");
    assert_eq!(&pcm[..8], b"BLUEMAST");
    let hz = u32::from_le_bytes(pcm[8..12].try_into().unwrap());
    assert_eq!(hz, expected_rate, "managed master capture rate");
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    let (frames, tail) = pcm[16..].as_chunks::<16>();
    assert!(tail.is_empty() && frames.len() >= hz as usize / 2);
    let mut peaks = [0_f64; 2];
    for frame in frames {
        for (peak, bytes) in peaks.iter_mut().zip(frame.as_chunks::<8>().0) {
            let sample = f64::from_le_bytes(*bytes);
            assert!(sample.is_finite());
            *peak = peak.max(sample.abs());
        }
    }
    eprintln!(
        "Stopped at {} captured frames, {hz} Hz, stereo peaks {peaks:?}",
        frames.len()
    );
    assert!(peaks.iter().all(|v| *v > 0.001));
}

struct Measurement {
    frames: usize,
    rms: [f64; 2],
}

fn perform(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    dir: &Path,
    case: &Case,
) -> Measurement {
    for name in ["first.pcm", "replay.pcm"] {
        play_stop(view, shell, &dir.join(name), case.realtime_rate);
    }

    let output = dir.join(case.configured_output.unwrap_or("picked.wav"));
    eprintln!("Render to Disk {output:?}");
    assert!(!output.exists());
    if case.configured_output.is_some() {
        view.dispatch_action(crate::RenderToDisk);
        view.run_until_parked();
        assert!(!cx.did_prompt_for_new_path());
        assert!(view.debug_bounds("offline-status").is_some());
    } else {
        render(cx, view, &output);
    }
    wait_for_render_worker(cx, view);
    cx.read(|cx| assert_eq!(cx.global::<Workers>().failed, None, "disk render failed"));
    let wave = fs::read(output).expect("WAV not published");
    let (rate, samples) = test_support::interleaved_pcm16(&wave);
    assert_eq!(rate, 44_100);
    let frames = samples.len() / 2;
    assert!(frames >= rate as usize);
    let mut power = [0_f64; 2];
    for pair in samples.as_chunks::<2>().0 {
        for (sum, sample) in power.iter_mut().zip(pair) {
            *sum += f64::from(*sample).powi(2);
        }
    }
    let rms = power.map(|sum| (sum / frames as f64).sqrt());
    eprintln!("Disk PCM16 {rate} Hz, {frames} frames, stereo RMS {rms:?}");
    assert!(
        rms.iter().all(|v| *v > 1.),
        "expected signal above one PCM count"
    );
    click(view, "offline-dismiss");
    Measurement { frames, rms }
}

fn exercise(cx: &mut TestAppContext, case: Case) {
    let original = case.reviewed_bytes();
    for key in ["BLUE_ENGINE_PATH", "BLUE_ZMQ_LIBRARY"] {
        let tool = PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("set {key}")));
        assert!(tool.is_absolute() && tool.is_file(), "invalid {key}");
        eprintln!("{key} {tool:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    let filename = Path::new(case.source).file_name().unwrap();
    let path = dir.path().join(filename);
    fs::write(&path, &original).unwrap();
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));

    eprintln!("Unedited example");
    let (mut view, shell, project) = open(cx, &path, &case, false);
    let before = perform(cx, &mut view, &shell, dir.path(), &case);
    assert_eq!(fs::read(&path).unwrap(), original);
    let edited = dir.path().join("edited");
    fs::create_dir(&edited).unwrap();
    let copy = edited.join(filename);

    eprintln!("Edit {:?}, undo, redo and Save As", case.edit);
    let initial = read(&mut view, &project, |doc| match case.edit {
        Edit::MasterGain => Some(master(doc).id),
        Edit::Marker => None,
    });
    submit(&mut view, &shell, |doc| case.edit.operation(doc));
    let check = |cx: &gpui::App, edited| {
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        if let Some(id) = &initial {
            assert_eq!(&master(doc).id, id);
        }
        case.edit.verify(doc, edited);
        assert_eq!(history.dirty(), edited);
        assert_eq!(history.undo_label().is_some(), edited);
        assert_eq!(history.redo_label().is_some(), !edited);
    };
    cx.read(|cx| check(cx, true));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| check(cx, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| check(cx, true));
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    view.run_until_parked();
    let saved = fs::read_to_string(&copy).unwrap();
    assert_eq!(
        read(&mut view, &project, |doc| doc.project().unwrap().save_xml()),
        saved
    );
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((shell, project));

    eprintln!(
        "Edited example on fresh reopen {}",
        blue_host::sha256_hex(saved.as_bytes())
    );
    let (mut view, shell, project) = open(cx, &copy, &case, true);
    let after = perform(cx, &mut view, &shell, &edited, &case);
    assert_eq!(after.frames, before.frames);
    let expected_db = match case.edit {
        Edit::MasterGain => -6.,
        Edit::Marker => 0.,
    };
    for (raw, changed) in before.rms.into_iter().zip(after.rms) {
        let db = 20. * (changed / raw).log10();
        eprintln!("Measured disk level change {db:.3} dB");
        assert!(
            (db - expected_db).abs() < 0.25,
            "expected {expected_db} dB, measured {db} dB"
        );
    }
    assert_eq!(fs::read_to_string(&copy).unwrap(), saved);
    assert_eq!(fs::read(&path).unwrap(), original);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
}
