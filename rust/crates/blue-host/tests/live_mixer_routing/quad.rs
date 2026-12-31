//! Fixed ordinary routing keeps all four compiled outputs in one null pass.
use super::super::*;

const SR: usize = 48_000;
const FADE: usize = SR / 100;

fn quad_window(run: &mut EngineSession, frame: u64) -> usize {
    master_windows_at_rate(run, frame, SR)
}

fn master_peak() -> f64 {
    0.16 * 10_f64.powf(-6.0 / 20.0)
}

fn project() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    // At 48 kHz the ten millisecond processor ramp spans exactly 480 frames.
    let fixture = STUDY
        .replace("44100", "48000")
        .replace("<channels>2</channels>", "<channels>4</channels>")
        .replace(
            "blueMixerOut aTone, aTone * 0.5",
            "aSecond poscil 0.12, 560\naThird poscil 0.08, 680\naFourth poscil 0.04, 800\nblueMixerOut aTone, aSecond, aThird, aFourth",
        )
        .replace(
        "<channel>\n      <name>Master</name>",
        "<channelList list=\"subChannels\"><channel><name>Room</name>\
         <outChannel>Master</outChannel><level>-12</level></channel></channelList>\n\
         <channel><name>Master</name>",
    );

    assert!(doc.load_xml(&fixture, "quad.blue", "quad-routing").ok);
    doc
}

fn compile(doc: &ProjectDocument) -> blue_data::project::EnginePlan {
    blue_host::compile_playback_observed(
        doc,
        &Default::default(),
        CsdOptions {
            emit_metering: true,
        },
    )
    .0
    .unwrap()
}

fn gain(master: String, inputs: i64, outputs: i64, code: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: master,
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Lane gain".into(),
            inputs,
            outputs,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    }
}

fn publish(
    run: &mut EngineSession,
    doc: &ProjectDocument,
    startup: &blue_data::project::LiveMixerRoutingStartup,
) -> blue_host::engine::MixerApplied {
    run.publish_current_routing_and_effect(
        doc.live_mixer_routing_update(startup).unwrap(),
        Arc::new(AtomicU32::new(doc.revision())),
    )
    .unwrap()
    .unwrap()
}

fn ramp(elapsed: usize) -> f64 {
    (elapsed as f64 / (FADE - 1) as f64).min(1.)
}

fn check_header(pcm: &[u8]) {
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 4);
}

fn check_tones(
    pcm: &[u8],
    frames: std::ops::Range<usize>,
    scale: f64,
    processor: impl Fn(usize, usize) -> f64,
) {
    let frame = frames.start;
    let window = &pcm[16 + frame * 32..16 + frames.end * 32];
    for (lane, gain) in [1., 0.75, 0.5, 0.25].into_iter().enumerate() {
        let offset = lane * 8;
        let hz = [440., 560., 680., 800.][lane];
        for (i, row) in window.chunks_exact(32).enumerate() {
            let heard = f64::from_le_bytes(row[offset..offset + 8].try_into().unwrap());
            let phase = std::f64::consts::TAU * hz * (frame + i) as f64 / SR as f64;
            let expected = scale * gain * phase.sin() * processor(frame + i, lane);
            assert!(
                (heard - expected).abs() < 1e-5,
                "frame {} lane {lane}: heard {heard}, expected {expected}",
                frame + i
            );
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn four_lane_score_mute_and_undo_preserve_compiled_outputs() {
    let (_dir, mut config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let mut doc = project();
    let plan = compile(&doc);
    let meters = plan.playback.meter_binding_map.as_ref().unwrap();
    let keys = meters
        .entries
        .iter()
        .map(|entry| entry.csd_key.as_str())
        .collect::<Vec<_>>();

    assert_eq!(meters.nchnls, 4);
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.output_channels(), 4);
    assert!(!startup.is_dynamic());
    assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());

    // Both observation paths must refuse a stale stereo request before launch.
    let mut shared = config.clone();
    shared.project = None;
    shared.shared_meters = Some(format!("1:2:{}", keys.join(",")));
    assert!(matches!(
        EngineSession::start_live_routing(shared, &plan, &startup, 1),
        Err(blue_host::engine::EngineError::InvalidInput(reason)) if reason.contains("Meter width")
    ));
    assert!(!capture.exists());
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:2:{}", keys.join(","))),
    });
    assert!(matches!(
        EngineSession::start_live_routing(config.clone(), &plan, &startup, 1),
        Err(blue_host::engine::EngineError::InvalidInput(reason)) if reason.contains("Meter width")
    ));
    assert!(!capture.exists());
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:4:{}", keys.join(","))),
    });
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let dry = quad_window(&mut run, 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let state = run.state().unwrap();
        assert!(
            state.running && std::time::Instant::now() < deadline,
            "{state:?}"
        );
        assert!(state.dynamic_meters.is_none());
        assert!(!state.meters_unavailable);
        if let Some(window) = state.meters {
            assert_eq!(window.lanes.len(), keys.len() * 4);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let room = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    let route = edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.clone(),
            destination: room,
        },
    );
    let routed = publish(&mut run, &doc, &startup);
    let wet = quad_window(&mut run, routed.sample_frame);

    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );

    let muted = publish(&mut run, &doc, &startup);
    let quiet = quad_window(&mut run, muted.sample_frame);
    doc.replay(&mute.inverse).unwrap();
    let restored = publish(&mut run, &doc, &startup);
    let audible = quad_window(&mut run, restored.sample_frame);
    doc.replay(&route.inverse).unwrap();
    let direct = publish(&mut run, &doc, &startup);
    let dry_again = quad_window(&mut run, direct.sample_frame);
    let mut previous = 0;
    for (index, receipt) in [routed, muted, restored, direct].into_iter().enumerate() {
        assert_eq!(receipt.audible_revision, index as u64 + 1);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > previous);
        previous = receipt.sample_frame;
    }

    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let stereo = "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5";
    let quad = format!("{stereo}\naout3 = ain3 * 0.75\naout4 = ain4 * -0.25");
    let expanded = format!("{stereo}\naout3 = ain1\naout4 = ain2");
    for invalid in [
        gain(master.clone(), 2, 2, stereo),
        gain(master.clone(), 2, 4, &expanded),
        gain(master.clone(), 4, 2, stereo),
    ] {
        let mismatch = edit(&mut doc, invalid);
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        let frame = run.state().unwrap().sample_frames;
        quad_window(&mut run, frame);
        doc.replay(&mismatch.inverse).unwrap();
    }

    let insert = edit(&mut doc, gain(master, 4, 4, &quad));
    let applied = publish(&mut run, &doc, &startup);
    quad_window(&mut run, applied.sample_frame);
    doc.replay(&insert.inverse).unwrap();
    let removed = publish(&mut run, &doc, &startup);
    let final_dry = quad_window(&mut run, removed.sample_frame);
    for receipt in [&applied, &removed] {
        assert!(!receipt.retained_rack);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > previous);
        previous = receipt.sample_frame;
    }
    assert_eq!(applied.audible_revision, 5);
    assert_eq!(removed.audible_revision, 6);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    assert_eq!(run.launch_name(), launch);
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    check_header(&pcm);
    // Each independent sinusoid completes whole periods in 50 ms.
    let base = master_peak();
    let routed_gain = base * 10_f64.powf(-12.0 / 20.0);
    // Check every frame from the rejected candidates through both ramps and
    // retirement. Processor-only edits leave the topology correction idle.
    let on = applied.sample_frame as usize;
    let off = removed.sample_frame as usize;
    assert!(off > on + FADE);
    for (frame, end, scale) in [
        (dry, dry + SR / 20, base),
        (wet, wet + SR / 20, routed_gain),
        (quiet, quiet + SR / 20, 0.),
        (audible, audible + SR / 20, routed_gain),
        (dry_again, final_dry + SR / 20, base),
    ] {
        check_tones(&pcm, frame..end, scale, |n, lane| {
            let wet = ramp(n.saturating_sub(on)) - ramp(n.saturating_sub(off));
            let processor = [0.25, 0.5, 0.75, -0.25][lane];
            1. + wet * (processor - 1.)
        });
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn four_lane_saved_master_post_gains_survive_bypass_insertion_and_undo() {
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let mut authored = project();
    let first = [0.25, 0.5, 0.75, -0.25];
    let second = [0.75, -0.5, 0.25, 0.625];
    let third = [-0.5, 0.75, 0.375, 0.5];
    let insert = |doc: &mut ProjectDocument, gains: [f64; 4]| {
        let master = doc
            .mixer_channel_id_at(MixerChannelKind::Master, None)
            .unwrap();
        let code = gains
            .into_iter()
            .enumerate()
            .map(|(i, gain)| format!("aout{0} = ain{0} * {gain}", i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        edit(doc, gain(master, 4, 4, &code))
    };
    insert(&mut authored, first);
    insert(&mut authored, second);
    let xml = authored.project().unwrap().checked_save_xml().unwrap();
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "quad.blue", "reopened-quad").ok);
    let [_, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let [owner, other] = master.post.try_into().unwrap();
    assert_ne!(owner.id, other.id);
    assert!(owner.enabled && other.enabled);

    let plan = compile(&doc);
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.output_channels(), 4);
    assert!(!startup.is_dynamic());
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let start = quad_window(&mut run, 0);
    let mut previous = start as u64;
    let mut adopt = |doc: &ProjectDocument, revision| {
        let receipt = publish(&mut run, doc, &startup);
        assert!(!receipt.retained_rack);
        assert_eq!(receipt.audible_revision, revision);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > previous + FADE as u64);
        previous = receipt.sample_frame;
        let settled = quad_window(&mut run, receipt.sample_frame);
        (receipt.sample_frame as usize, settled)
    };

    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: owner.id,
            enabled: false,
        },
    );
    let (off, _) = adopt(&doc, 1);
    doc.replay(&bypass.inverse).unwrap();
    let (on, _) = adopt(&doc, 2);
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
    let inserted = insert(&mut doc, third);
    let (added, _) = adopt(&doc, 3);
    doc.replay(&inserted.inverse).unwrap();
    let (removed, settled) = adopt(&doc, 4);
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    assert_eq!(run.launch_name(), launch);
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    check_header(&pcm);
    // The second saved owner stays wet throughout. Include every frame
    // across all four ramps, using only the engine's adoption frames.
    check_tones(&pcm, 0..settled + SR / 20, master_peak(), |n, lane| {
        let bypass = ramp(n.saturating_sub(off)) - ramp(n.saturating_sub(on));
        let cold = ramp(n.saturating_sub(added)) - ramp(n.saturating_sub(removed));
        let saved = first[lane] + bypass * (1. - first[lane]);
        saved * second[lane] * (1. + cold * (third[lane] - 1.))
    });
}
