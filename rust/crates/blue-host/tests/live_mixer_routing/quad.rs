//! Fixed ordinary routing keeps all four compiled outputs in one null pass.
use super::super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn four_lane_score_mute_and_undo_preserve_compiled_outputs() {
    let (_dir, mut config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let mut doc = ProjectDocument::default();
    // At 48 kHz the ten millisecond processor ramp spans exactly 480 frames.
    const SR: usize = 48_000;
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
    let plan = blue_host::compile_playback_observed(
        &doc,
        &Default::default(),
        CsdOptions {
            emit_metering: true,
        },
    )
    .0
    .unwrap();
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
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
    };

    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let dry = master_windows(&mut run, 0);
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
    let routed = publish(&mut run, &doc).unwrap();
    let wet = master_windows(&mut run, routed.sample_frame);

    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );

    let muted = publish(&mut run, &doc).unwrap();
    let quiet = master_windows(&mut run, muted.sample_frame);
    doc.replay(&mute.inverse).unwrap();
    let restored = publish(&mut run, &doc).unwrap();
    let audible = master_windows(&mut run, restored.sample_frame);
    doc.replay(&route.inverse).unwrap();
    let direct = publish(&mut run, &doc).unwrap();
    let dry_again = master_windows(&mut run, direct.sample_frame);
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
    let gain = |inputs, outputs, code: &str| MixerEdit::AddEffect {
        channel: master.clone(),
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Lane gain".into(),
            inputs,
            outputs,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    };
    let expanded = format!("{stereo}\naout3 = ain1\naout4 = ain2");
    for invalid in [
        gain(2, 2, stereo),
        gain(2, 4, &expanded),
        gain(4, 2, stereo),
    ] {
        let mismatch = edit(&mut doc, invalid);
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        let frame = run.state().unwrap().sample_frames;
        master_windows(&mut run, frame);
        doc.replay(&mismatch.inverse).unwrap();
    }

    let insert = edit(&mut doc, gain(4, 4, &quad));
    let applied = publish(&mut run, &doc).unwrap();
    master_windows(&mut run, applied.sample_frame);
    doc.replay(&insert.inverse).unwrap();
    let removed = publish(&mut run, &doc).unwrap();
    let final_dry = master_windows(&mut run, removed.sample_frame);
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
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 4);

    // Each independent sinusoid completes whole periods in 50 ms.
    let base = 0.16 * 10_f64.powf(-6.0 / 20.0);
    let routed_gain = base * 10_f64.powf(-12.0 / 20.0);
    // Check every frame from the rejected candidates through both ramps and
    // retirement. Processor-only edits leave the topology correction idle.
    let on = applied.sample_frame as usize;
    let off = removed.sample_frame as usize;
    const FADE: usize = SR / 100;
    let ramp = |elapsed: usize| (elapsed as f64 / (FADE - 1) as f64).min(1.);
    assert!(off > on + FADE);
    for (frame, end, scale) in [
        (dry, dry + SR / 20, base),
        (wet, wet + SR / 20, routed_gain),
        (quiet, quiet + SR / 20, 0.),
        (audible, audible + SR / 20, routed_gain),
        (dry_again, final_dry + SR / 20, base),
    ] {
        let start = 16 + frame * 32;
        let window = &pcm[start..16 + end * 32];
        for (lane, gain) in [1., 0.75, 0.5, 0.25].into_iter().enumerate() {
            let offset = lane * 8;
            let hz = [440., 560., 680., 800.][lane];
            for (i, row) in window.chunks_exact(32).enumerate() {
                let heard = f64::from_le_bytes(row[offset..offset + 8].try_into().unwrap());
                let phase = std::f64::consts::TAU * hz * (frame + i) as f64 / SR as f64;
                let wet =
                    ramp((frame + i).saturating_sub(on)) - ramp((frame + i).saturating_sub(off));
                let processor = [0.25, 0.5, 0.75, -0.25][lane];
                let expected = scale * gain * phase.sin() * (1. + wet * (processor - 1.));
                assert!(
                    (heard - expected).abs() < 1e-5,
                    "frame {} lane {lane}: heard {heard}, expected {expected}",
                    frame + i
                );
            }
        }
    }
}
