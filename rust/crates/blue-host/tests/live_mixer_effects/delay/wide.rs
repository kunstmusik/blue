//! Startup ordinals do not consume the reusable installation bank.
//! Use two same-definition feedback delays near the end of a wide chain.
use super::*;
use blue_data::project::{EffectEdit, MixerChannelKind};
use blue_host::engine::DeliveryError;

// Distinct, non-unity scalar prefixes commute with the linear feedback
// reference. The asymmetric gain *between* delays does not.
fn study(width: usize) -> (ProjectDocument, f64) {
    let mut prefix = String::new();
    let mut gain = 1.;
    for index in 1..=width - 4 {
        let factor = 1. - index as f64 / 4096.;
        gain *= factor;
        prefix.push_str(&format!(
            r#"<effect><style>MODERN</style><name>Stage {index}</name>
<enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
<code>aout1 = ain1 * {factor}
aout2 = ain2 * {factor}</code></effect>"#
        ));
    }
    let mut xml = STUDY.to_owned();
    let at = xml.find("<effect>").unwrap();
    xml.insert_str(at, &prefix);
    let mut doc = load(&xml);
    add(&mut doc, 0.75);
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    (load(&saved), gain)
}

fn add(doc: &mut ProjectDocument, gain: f64) -> blue_data::project::ProjectChange {
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Output trim".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: format!("aout1 = ain1 * {gain}\naout2 = ain2 * {gain}"),
                comments: String::new(),
            }],
        },
    )
}

fn direct(
    doc: &ProjectDocument,
    engine: &std::path::Path,
    folder: &std::path::Path,
) -> Vec<Stereo> {
    let csd = folder.join("direct.csd");
    let raw = folder.join("direct.raw");
    fs::write(&csd, doc.to_disk_csd().unwrap()).unwrap();
    let output = Command::new(engine)
        .current_dir(folder)
        .args(["--run-csound", "--", "--format=raw:double", "-o"])
        .arg(&raw)
        .arg(csd)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stereo(&fs::read(raw).unwrap())
}

fn wait(run: &mut EngineSession, from: usize) -> usize {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = run.state().unwrap();
        assert!(state.running && Instant::now() < deadline, "{state:?}");
        if state.sample_frames as usize >= from + 8192 {
            return state.sample_frames as usize;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn wide_rack_study_keeps_independent_feedback_owners() {
    for width in [5, 48] {
        let (doc, _) = study(width);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let processors = &startup.initial().processors;
        assert_eq!(processors.len(), width);
        assert!(processors.iter().all(|p| p.enabled));
        let first = &processors[width - 4];
        let second = &processors[width - 2];
        assert!(first.stateful.is_some());
        assert_eq!(first.stateful, second.stateful);
        assert_ne!(first.key, second.key);
        assert_eq!(processors[width - 1].lanes[0].gain, 0.75);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null capture only"]
fn wide_rack_direct_and_indexed_stereo_survive_moves_bypass_and_pressure() {
    for width in [5, 48] {
        exercise(width);
    }
}

fn exercise(width: usize) {
    let (dir, capture, config) = capture_config("wide-rack");
    let (mut doc, prefix) = study(width);
    let stock = direct(&doc, &config.executable, &dir.0);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let initial = &startup.initial().processors;
    assert_eq!(initial.len(), width);
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        run.publish_mixer(doc.revision(), candidate)
    };
    let mut revision = 0;
    let mut applied = |run: &mut EngineSession, doc: &ProjectDocument| {
        let ack = publish(run, doc).unwrap().unwrap();
        revision += 1;
        assert_eq!(ack.audible_revision, revision);
        assert_eq!(ack.revision, doc.revision());
        assert_eq!(ack.order, 0);
        assert!(!ack.retained_rack);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        let frame = ack.sample_frame as usize;
        assert!(frame.is_multiple_of(BLOCK));
        wait(run, frame);
        frame
    };

    wait(&mut run, 0);
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: initial[width - 4].key.clone(),
            tap: MixerTap::Post,
            index: width - 2,
        },
    );
    let away = applied(&mut run, &doc);
    doc.replay(&moved.inverse).unwrap();
    let home = applied(&mut run, &doc);
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: initial[width - 1].key.clone(),
            enabled: false,
        },
    );
    let off = applied(&mut run, &doc);
    doc.replay(&bypass.inverse).unwrap();
    let on = applied(&mut run, &doc);
    let mut gains = vec![(off, 1.), (on, 0.75)];

    if width == 48 {
        // Install all sixteen in one transaction. A seventeenth cannot
        // overwrite a healthy owner or consume an audible revision.
        let trim = |index| 1. - index as f64 / 512.;
        let mut product = 0.75;
        for index in 1..=15 {
            add(&mut doc, trim(index));
            product *= trim(index);
        }
        let last = add(&mut doc, trim(16));
        let full = applied(&mut run, &doc);
        gains.push((full, product * trim(16)));
        let extra = add(&mut doc, 0.5);
        let error = publish(&mut run, &doc).unwrap_err();
        assert!(
            matches!(&error,DeliveryError::Rejected(reason) if reason.contains("racks") || reason.contains("capacity")),
            "{error:?}"
        );
        let after = run.state().unwrap().sample_frames as usize;
        wait(&mut run, after);
        doc.replay(&extra.inverse).unwrap();
        assert!(publish(&mut run, &doc).unwrap().is_none());
        doc.replay(&last.inverse).unwrap();
        let freed = applied(&mut run, &doc);
        assert!(freed >= after + 8192);
        gains.push((freed, product));
        add(&mut doc, 0.5);
        gains.push((applied(&mut run, &doc), product * 0.5));
    }
    let end = run.state().unwrap().sample_frames as usize;
    run.stop().unwrap();
    assert!(end < 4 * SR, "the held notes must cover every comparison");
    let bytes = fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let pcm = stereo(&bytes[16..]);
    let (frame, err) = peak_error(&pcm[..away], &stock[..away]);
    assert!(
        err < TOLERANCE,
        "{width} processors, direct vs indexed at {frame}: {err}"
    );

    // Include both move ramps. Check every sample after the short wet
    // fades on bypass, installation and removal, including the entire
    // interval of the refusal and the subsequent restored full graph.
    let expected = reference(end, false, &[away, home], Fault::None);
    let mut start = 0;
    let mut gain = 0.75;
    gains.push((end, 0.));
    for (boundary, next) in gains {
        assert!(boundary > start + 2048);
        for n in start..boundary {
            for lane in 0..2 {
                let want = expected[n][lane] * prefix * gain;
                let got = pcm[n][lane];
                assert!(
                    (got - want).abs() < TOLERANCE,
                    "{width} processors at {n} lane {lane}: {got} vs {want}"
                );
            }
        }
        start = boundary + LAST + 1;
        gain = next;
    }
}
