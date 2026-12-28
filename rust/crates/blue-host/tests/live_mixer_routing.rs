//! Capture and verify a negotiated output switch in one paced null run.
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod live_mixer;
mod live_mixer_routing {
    mod dynamic;
    mod quad;
    mod returns;
    mod strip_lifecycle;
}

use blue_data::project::{
    CsdOptions, EffectEdit, MixerChannelKind, MixerEdit, MixerTap, ProjectDocument,
};
use blue_host::engine::{DeliveryError, EngineConfig, EngineSession, ProjectOutput};
use live_mixer::*;
use std::{
    env, fs,
    path::PathBuf,
    sync::{Arc, atomic::AtomicU32},
    time::SystemTime,
};

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn output_route_adopts_in_one_null_pass_with_faders_and_smoothing() {
    let dir = Scratch(env::temp_dir().join(format!(
        "blue-live-routing-{}-{}",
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
    let fixture = STUDY.replace(
        "<channel>\n      <name>Master</name>",
        "<channelList list=\"subChannels\"><channel><name>Warm Return</name>\
         <outChannel>Master</outChannel><level>-12</level></channel></channelList>\n\
         <channel><name>Master</name>",
    );
    assert!(
        doc.load_xml(&fixture, "study.blue", "live-routing-study")
            .ok
    );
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
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:2:{}", keys.join(","))),
    });
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let foreign_startup = doc.prepare_live_mixer_routing(&plan).unwrap();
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
    let return_bus = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let level = plan
        .controls
        .iter()
        .find(|entry| entry.owner == master && !entry.manual_locked)
        .unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let native_pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let dry = master_windows(&mut run, 0);

    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Stereo gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let change = edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source,
            destination: return_bus,
        },
    );
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&foreign_startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        ),
        Err(DeliveryError::InvalidInput(_))
    ));
    let first = publish(&mut run, &doc).unwrap();
    let wet = master_windows(&mut run, first.sample_frame);
    let level_db = -12.0;
    let level_change = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master,
            level: level_db,
        },
    );
    run.write_controls(vec![(level.channel.clone(), level_db)])
        .unwrap();
    assert!(publish(&mut run, &doc).is_none());
    let quiet_start = run.state().unwrap().sample_frames;
    let quiet = master_windows(&mut run, quiet_start);
    let undo_level = doc.replay(&level_change.inverse).unwrap();
    assert!(undo_level.inverse.live_edit().is_some());
    run.write_controls(vec![(level.channel.clone(), level.value)])
        .unwrap();

    let redo = doc.replay(&change.inverse).unwrap();
    let second = publish(&mut run, &doc).unwrap();
    let restored = master_windows(&mut run, second.sample_frame);
    doc.replay(&redo.inverse).unwrap();
    let third = publish(&mut run, &doc).unwrap();
    let wet_again = master_windows(&mut run, third.sample_frame);
    let gain = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.id == level.owner)
        .unwrap()
        .post[0]
        .id
        .clone();
    let restore_gain = edit(&mut doc, MixerEdit::RemoveEntry { target: gain });
    let removed = publish(&mut run, &doc).unwrap();
    let route_without_gain = master_windows(&mut run, removed.sample_frame);
    doc.replay(&restore_gain.inverse).unwrap();
    let reapplied = publish(&mut run, &doc).unwrap();
    let gain_restored = master_windows(&mut run, reapplied.sample_frame);
    assert_eq!(run.state().unwrap().pass_id, Some(native_pass));
    assert_eq!(run.launch_name(), launch);
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    let baseline = stereo_rms(&pcm, dry);
    assert!(baseline[0] > 0.04 && (baseline[1] / baseline[0] - 0.5).abs() < 0.001);
    let return_gain = 10_f64.powf(-12.0 / 20.0);
    let wet_gain = [0.25, 0.5];
    for (frame, expected) in [
        (wet, wet_gain.map(|gain| gain * return_gain)),
        (
            quiet,
            wet_gain.map(|gain| gain * return_gain * 10_f64.powf((level_db - level.value) / 20.0)),
        ),
        (restored, wet_gain),
        (wet_again, wet_gain.map(|gain| gain * return_gain)),
        (route_without_gain, [return_gain; 2]),
        (gain_restored, wet_gain.map(|gain| gain * return_gain)),
    ] {
        let rms = stereo_rms(&pcm, frame);
        eprintln!("routing frame {frame}: rms {rms:?}, expected ratios {expected:?}");
        for channel in 0..2 {
            assert!((rms[channel] / baseline[channel] - expected[channel]).abs() < 0.005);
        }
    }
    let sample = |frame: u64, lane: usize| {
        let i = 16 + frame as usize * 16 + lane * 8;
        f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
    };
    let mut previous = 0;
    for (index, receipt) in [first, second, third, removed, reapplied]
        .into_iter()
        .enumerate()
    {
        eprintln!("Live route adoption {receipt:?}");
        assert_eq!(receipt.audible_revision, index as u64 + 1);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > previous);
        if index < 3 {
            for lane in 0..2 {
                let frame = receipt.sample_frame;
                assert!((sample(frame, lane) - sample(frame - 1, lane)).abs() < 1e-7);
            }
        }
        previous = receipt.sample_frame;
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn mixed_routes_and_gate_edits_keep_one_native_pass() {
    let dir = Scratch(env::temp_dir().join(format!(
        "blue-mixed-routing-{}-{}",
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

    let fixture = STUDY
        .replace("blueMixerOut aTone, aTone * 0.5", "blueMixerOut aTone, aTone * 0")
        .replace(
            "  </arrangement>",
            r#"<instrumentAssignment arrangementId="2" isEnabled="true">
              <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                <name>Right tone</name><instrumentText>aTone poscil 0.16, 880
blueMixerOut aTone * 0, aTone</instrumentText>
              </instrument>
            </instrumentAssignment></arrangement>"#,
        )
        .replace(
            "    </channelList>",
            "<channel><name>2</name><outChannel>Warm</outChannel><level>0</level></channel></channelList>             <channelList list=\"subChannels\">              <channel><name>Far</name><outChannel>Master</outChannel><level>-6</level></channel>              <channel><name>Warm</name><outChannel>Far</outChannel><level>-12</level></channel>             </channelList>",
        )
        .replace("<score>i1 0 6</score>", "<score>i1 0 6\ni2 0 6</score>");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&fixture, "mixed.blue", "mixed-routing").ok);
    let channel = |kind, slot| doc.mixer_channel_id_at(kind, slot).unwrap();
    let right = channel(MixerChannelKind::Source, Some(1));
    let far = channel(MixerChannelKind::Submix, Some(0));
    let warm = channel(MixerChannelKind::Submix, Some(1));
    let master = channel(MixerChannelKind::Master, None);
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Startup gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.75".into(),
                comments: String::new(),
            }],
        },
    );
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
    let keys: Vec<_> = meters
        .entries
        .iter()
        .map(|entry| entry.csd_key.as_str())
        .collect();
    config.project = Some(ProjectOutput {
        meter_manifest: Some(format!("1:2:{}", keys.join(","))),
    });
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.post_site, 9);
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
        .unwrap()
    };
    let start = master_windows(&mut run, 0);
    let route = |target: &str, destination: &str| MixerEdit::SetOutput {
        target: target.into(),
        destination: destination.into(),
    };
    edit(&mut doc, route(&warm, &master));
    let direct = publish(&mut run, &doc);
    let direct_right = master_windows(&mut run, direct.sample_frame);

    // Reverse the return dependency and move the right-hand source. The new
    // image adopts both authored operations with one block boundary receipt.
    edit(&mut doc, route(&far, &warm));
    edit(&mut doc, route(&right, &far));
    let nested = publish(&mut run, &doc);
    let nested_right = master_windows(&mut run, nested.sample_frame);
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        ),
        Err(DeliveryError::InvalidInput(_))
    ));
    let revision = doc.revision();
    let xml = doc.project().unwrap().save_xml();
    let feedback = doc.mixer_patch(route(&warm, &far));
    assert!(matches!(
        doc.submit(blue_data::project::ProjectOperation::Mixer(feedback)),
        Err(blue_data::project::EditError::MixerRouting(
            blue_data::project::MixerRoutingIssue::Feedback
        ))
    ));
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.project().unwrap().save_xml(), xml);

    let solo = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: far,
            muted: None,
            solo: Some(true),
        },
    );
    let soloed = publish(&mut run, &doc);
    let solo_window = master_windows(&mut run, soloed.sample_frame);
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: warm,
            muted: Some(true),
            solo: None,
        },
    );
    let muted = publish(&mut run, &doc);
    let mute_window = master_windows(&mut run, muted.sample_frame);
    doc.replay(&mute.inverse).unwrap();
    let unmuted = publish(&mut run, &doc);
    let unmute_window = master_windows(&mut run, unmuted.sample_frame);
    doc.replay(&solo.inverse).unwrap();
    let all = publish(&mut run, &doc);
    let all_window = master_windows(&mut run, all.sample_frame);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    assert_eq!(run.launch_name(), launch);
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    let base = 0.16 / 2_f64.sqrt() * 10_f64.powf(-6.0 / 20.0);
    let far_gain = 10_f64.powf(-6.0 / 20.0);
    let warm_gain = 10_f64.powf(-12.0 / 20.0);
    let left = base * 0.5;
    let right = base * 0.75 * warm_gain;
    for (window, expected) in [
        (start, [left, right * far_gain]),
        (direct_right, [left, right]),
        (nested_right, [left, right * far_gain]),
        (solo_window, [0.0, right * far_gain]),
        (mute_window, [0.0, 0.0]),
        (unmute_window, [0.0, right * far_gain]),
        (all_window, [left, right * far_gain]),
    ] {
        let rms = stereo_rms(&pcm, window);
        eprintln!("Mixed routing frame {window}: RMS {rms:?}, expected {expected:?}");
        for lane in 0..2 {
            assert!((rms[lane] - expected[lane]).abs() < 0.0005);
        }
    }
    let mut prior_frame = 0;
    for (i, receipt) in [direct, nested, soloed, muted, unmuted, all]
        .into_iter()
        .enumerate()
    {
        assert_eq!(receipt.audible_revision, i as u64 + 1);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > prior_frame);
        prior_frame = receipt.sample_frame;
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn fixed_post_send_level_bypass_and_retarget_change_pcm_in_one_pass() {
    use blue_data::project::{EditError, LiveEdit, MixerRoutingIssue, ProjectOperation};

    let dir = Scratch(env::temp_dir().join(format!(
        "blue-live-send-{}-{}",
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

    let fixture = include_str!("../../../fixtures/live-send-study.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "sends.blue", "routed-sends").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let foreign_startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let native_pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let initial = master_windows(&mut run, 0);
    let [source, room, delay, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let target = source.post[0].id.clone();
    let send = plan.controls.iter().find(|c| c.owner == target).unwrap();
    let master = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == "study-gain")
        .unwrap();
    assert!(matches!(
        run.write_controls(vec![
            (master.channel.clone(), -36.),
            (send.channel.clone(), 0.75)
        ]),
        Err(blue_host::engine::DeliveryError::InvalidInput(_))
    ));
    let run_frame_after_rejection = run.state().unwrap().sample_frames;
    let rejected = master_windows(&mut run, run_frame_after_rejection);

    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
        .unwrap()
    };
    let louder = edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: target.clone(),
            amount: 0.5,
        },
    );
    assert_eq!(louder.inverse.live_edit(), Some(LiveEdit::MixerSendAmount));
    let foreign = doc.live_mixer_routing_update(&foreign_startup).unwrap();
    assert!(matches!(
        run.publish_current_routing_and_effect(foreign, Arc::new(AtomicU32::new(doc.revision()))),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision() + 1)),
        ),
        Err(DeliveryError::Fenced)
    ));
    let louder = publish(&mut run, &doc);
    let loud = master_windows(&mut run, louder.sample_frame);

    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    assert_eq!(bypass.inverse.live_edit(), Some(LiveEdit::MixerSendEnabled));
    let off = publish(&mut run, &doc);
    let dry = master_windows(&mut run, off.sample_frame);
    let redo_bypass = doc.replay(&bypass.inverse).unwrap();
    assert_eq!(
        redo_bypass.inverse.live_edit(),
        Some(LiveEdit::MixerSendEnabled)
    );
    let on = publish(&mut run, &doc);
    let restored = master_windows(&mut run, on.sample_frame);

    // Reject a feedback destination before anything can be published.
    let revision = doc.revision();
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetSendDestination {
                target: room.post[0].id.clone(),
                destination: delay.id.clone(),
            }
        )))
        .unwrap_err(),
        EditError::MixerRouting(MixerRoutingIssue::Feedback),
    );
    assert_eq!(doc.revision(), revision);
    assert!(run.state().unwrap().running);
    let route = edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target,
            destination: delay.id,
        },
    );
    assert_eq!(route.inverse.live_edit(), Some(LiveEdit::MixerRouting));
    let switched = publish(&mut run, &doc);
    let quiet = master_windows(&mut run, switched.sample_frame);
    let redo = doc.replay(&route.inverse).unwrap();
    let returned = publish(&mut run, &doc);
    let warm_again = master_windows(&mut run, returned.sample_frame);
    doc.replay(&redo.inverse).unwrap();
    let switched_again = publish(&mut run, &doc);
    let quiet_again = master_windows(&mut run, switched_again.sample_frame);

    assert_eq!(run.state().unwrap().pass_id, Some(native_pass));
    assert_eq!(run.launch_name(), launch);
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    let baseline = stereo_rms(&pcm, dry);
    assert!(baseline[0] > 0.04 && (baseline[1] / baseline[0] - 0.5).abs() < 0.001);
    let quiet_ratio = 1.0 + 0.5 * 10_f64.powf(-12.0 / 20.0);
    for (frame, expected) in [
        (initial, 1.25),
        (rejected, 1.25),
        (loud, 1.5),
        (restored, 1.5),
        (quiet, quiet_ratio),
        (warm_again, 1.5),
        (quiet_again, quiet_ratio),
    ] {
        let rms = stereo_rms(&pcm, frame);
        eprintln!("Live Send frame {frame}: rms {rms:?}, expected ratio {expected}");
        for lane in 0..2 {
            assert!((rms[lane] / baseline[lane] - expected).abs() < 0.005);
        }
    }
    let mut previous = 0;
    for (index, receipt) in [louder, off, on, switched, returned, switched_again]
        .into_iter()
        .enumerate()
    {
        eprintln!("Live Send adoption {receipt:?}");
        assert_eq!(receipt.audible_revision, index as u64 + 1);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        assert!(receipt.sample_frame > previous);
        previous = receipt.sample_frame;
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn two_taps_follow_their_own_gain_and_gates_before_and_after_replay() {
    use blue_host::engine::MixerRouteControlKind;
    let (dir, mut config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let fixture = include_str!("../../../fixtures/live-two-tap.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "sends.blue", "routed-sends").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config.clone(), &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let [source, room, delay, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let pre = &source.pre[0].id;
    let post = &source.post[0].id;
    let level = doc.mixer_control_parameter_id(&source.id, None).unwrap();
    let fader = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == level)
        .unwrap();
    let token = startup.send_token(pre).unwrap();
    let preview = |run: &mut EngineSession, amount| {
        run.write_mixer_routing_control(token, MixerRouteControlKind::Send, amount)
            .unwrap();
        let frame = run.state().unwrap().sample_frames;
        master_windows(run, frame)
    };
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        let receipt = run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .unwrap();
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        master_windows(run, receipt.sample_frame)
    };
    let enable = |target: &String, enabled| MixerEdit::SetEntryEnabled {
        target: target.clone(),
        enabled,
    };
    let pre_control = plan.controls.iter().find(|c| c.owner == *pre).unwrap();
    assert!(matches!(
        run.write_controls(vec![(pre_control.channel.clone(), 0.1)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(matches!(
        run.write_mixer_routing_control(token, MixerRouteControlKind::Send, 1.1),
        Err(DeliveryError::InvalidInput(_))
    ));
    let frame = run.state().unwrap().sample_frames;
    let initial = master_windows(&mut run, frame);
    let louder = preview(&mut run, 0.75);
    let cancel = preview(&mut run, 0.5);
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: room.id.clone(),
            muted: None,
            solo: Some(true),
        },
    );
    let sends_only = publish(&mut run, &doc);
    edit(&mut doc, enable(pre, false));
    let post_only = publish(&mut run, &doc);
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: room.id,
            muted: None,
            solo: Some(false),
        },
    );
    let direct_post = publish(&mut run, &doc);
    let bypass_post = edit(&mut doc, enable(post, false));
    let dry = publish(&mut run, &doc);
    doc.replay(&bypass_post.inverse).unwrap();
    edit(&mut doc, enable(pre, true));
    let restored = publish(&mut run, &doc);

    // The ordinary fader affects dry and Post only.
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -96.,
        },
    );
    run.write_controls(vec![(fader.channel.clone(), -96.)])
        .unwrap();
    let frame = run.state().unwrap().sample_frames;
    let pre_only = master_windows(&mut run, frame);
    let amount = edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: pre.clone(),
            amount: 0.375,
        },
    );
    let committed = publish(&mut run, &doc);
    doc.replay(&amount.inverse).unwrap();
    let undone_amount = publish(&mut run, &doc);
    let route = edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: pre.clone(),
            destination: delay.id,
        },
    );
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision() + 1)),
        ),
        Err(DeliveryError::Fenced)
    ));
    let frame = run.state().unwrap().sample_frames;
    let stale = master_windows(&mut run, frame);
    let switched = publish(&mut run, &doc);
    let bypass = edit(&mut doc, enable(pre, false));
    let silent = publish(&mut run, &doc);
    doc.replay(&bypass.inverse).unwrap();
    let recovered = publish(&mut run, &doc);
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source.id,
            muted: Some(true),
            solo: None,
        },
    );
    let muted = publish(&mut run, &doc);
    doc.replay(&mute.inverse).unwrap();
    let redo = doc.replay(&route.inverse).unwrap();
    let returned = publish(&mut run, &doc);
    doc.replay(&redo.inverse).unwrap();
    let switched_again = publish(&mut run, &doc);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    let baseline = stereo_rms(&pcm, dry);
    let expected_dry = 0.16 * 10_f64.powf(-6.0 / 20.) / std::f64::consts::SQRT_2;
    assert!(
        (baseline[0] - expected_dry).abs() < 0.0001
            && (baseline[1] - expected_dry / 2.).abs() < 0.0001
    );
    let via_delay = 0.5 * 10_f64.powf(-12.0 / 20.);
    let check = |pcm: &[u8], frame, expected: f64| {
        let rms = stereo_rms(pcm, frame);
        eprintln!("Two taps frame {frame}: rms {rms:?}, expected ratio {expected}");
        for lane in 0..2 {
            assert!((rms[lane] / baseline[lane] - expected).abs() < 0.001);
        }
    };
    for (frame, expected) in [
        (initial, 1.75),
        (louder, 2.),
        (cancel, 1.75),
        (sends_only, 0.75),
        (post_only, 0.25),
        (direct_post, 1.25),
        (restored, 1.75),
        (pre_only, 0.5),
        (committed, 0.375),
        (undone_amount, 0.5),
        (stale, 0.5),
        (switched, via_delay),
        (silent, 0.),
        (recovered, via_delay),
        (muted, 0.),
        (returned, 0.5),
        (switched_again, via_delay),
    ] {
        check(&pcm, frame, expected);
    }

    let second = dir.0.join("second.bin");
    config.capture_path = Some(second.clone());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fresh = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &fresh, 2).unwrap();
    let replayed = master_windows(&mut run, 0);
    run.stop().unwrap();
    check(&fs::read(second).unwrap(), replayed, via_delay);
}

fn two_tap_config() -> (Scratch, EngineConfig) {
    let dir = Scratch(env::temp_dir().join(format!(
        "blue-live-taps-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir(&dir.0).unwrap();
    let capture = dir.0.join("master.bin");
    let path = |key| PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("Supply {key}")));
    let mut config = EngineConfig::new(path("BLUE_ENGINE_PATH"), path("BLUE_ZMQ_LIBRARY"));
    config.capture_path = Some(capture);
    config.paced_capture = true;
    config.working_directory = Some(dir.0.clone());
    config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);

    (dir, config)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn two_taps_with_balance_fall_back_to_ordinary_playback() {
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let xml = include_str!("../../../fixtures/live-two-tap.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="true">"#)
        .replacen(
            "<level>0</level>",
            "<level>0</level><pan>0.25</pan><stereoPanMode>balance</stereoPanMode>",
            1,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "balance.blue", "balance").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(plan.playback.panner_bindings.is_some());
    assert!(!plan.playback.csd_text.contains("blueMixerRouteSend"));
    let mut run = EngineSession::start_plan(config, &plan, 1).unwrap();
    let first = master_windows(&mut run, 0);
    run.stop().unwrap();
    let rms = stereo_rms(&fs::read(capture).unwrap(), first);
    // Balance halves only the right dry signal. Both sends precede pan.
    let dry = 0.16 * 10_f64.powf(-6.0 / 20.) / std::f64::consts::SQRT_2;
    eprintln!("Balance stereo RMS {rms:?}");
    assert!((rms[0] / dry - 1.75).abs() < 0.001);
    assert!((rms[1] / (dry * 0.5) - 1.25).abs() < 0.001);
}

#[test]
fn two_taps_keep_shared_transport_outside_the_live_routing_profile() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "sends.blue", "two-taps").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(
        doc.prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("dry source strip")
    );
    assert!(
        doc.prepare_stock_score(&plan)
            .unwrap_err()
            .message
            .contains("live bindings")
    );
    let (shared, parked) = doc.prepare_live_input_plan().unwrap();
    assert!(doc.prepare_live_mixer_routing(&parked).is_err());
    assert!(doc.prepare_live_mixer_startup(&parked).is_err());
    assert!(!shared.startup.csd_text.contains("blueMixerRouteSend"));
    assert_eq!(
        shared
            .startup
            .csd_text
            .matches("ga_bluesub_Room_0\t+=\tga_bluemix_0_0 * kMixSendGain")
            .count(),
        2
    );
    assert!(doc.prepare_live_mixer_routing(&plan).is_ok());
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn paired_pre_sends_remain_independent_through_refusal_and_retarget() {
    use blue_host::engine::MixerRouteControlKind;
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let fixture = include_str!("../../../fixtures/live-two-tap.blue").replacen(
        "</send>",
        "</send><send><sendChannel>Delay</sendChannel><level>0.375</level><enabled>true</enabled></send>",
        1,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&fixture, "paired.blue", "paired").ok);
    let [source, room, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    // Isolate the two additive contributions. Dry and Post fall together.
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id,
            level: -96.,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let second = &source.pre[1].id;
    let token = startup.send_token(second).unwrap();
    let measure = |run: &mut EngineSession| {
        let frame = run.state().unwrap().sample_frames;
        master_windows(run, frame)
    };
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        let receipt = run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .unwrap();
        master_windows(run, receipt.sample_frame)
    };
    let initial = measure(&mut run);
    run.write_mixer_routing_control(token, MixerRouteControlKind::Send, 0.75)
        .unwrap();
    let preview = measure(&mut run);
    run.write_mixer_routing_control(token, MixerRouteControlKind::Send, 0.375)
        .unwrap();
    let cancel = measure(&mut run);
    let route = edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: second.clone(),
            destination: room.id,
        },
    );
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision() + 1)),
        ),
        Err(DeliveryError::Fenced)
    ));
    let rejected = measure(&mut run);
    let together = publish(&mut run, &doc);
    let disable = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: source.pre[0].id.clone(),
            enabled: false,
        },
    );
    let isolated = publish(&mut run, &doc);
    doc.replay(&disable.inverse).unwrap();
    let restored = publish(&mut run, &doc);
    let redo = doc.replay(&route.inverse).unwrap();
    let separate = publish(&mut run, &doc);
    doc.replay(&redo.inverse).unwrap();
    let again = publish(&mut run, &doc);
    // The latest accepted path differs from startup. Neither a refused
    // replacement nor the initial destination can stand in for that path.
    let delay_id = doc.mixer_snapshot().channels[2].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: second.clone(),
            destination: delay_id,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: second.clone(),
            amount: 0.875,
        },
    );
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision() + 1)),
        ),
        Err(DeliveryError::Fenced)
    ));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: second.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.pre[0].id.clone(),
            amount: 0.25,
        },
    );
    let retained = publish(&mut run, &doc);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    let unit = 0.16 * 10_f64.powf(-6. / 20.) / std::f64::consts::SQRT_2;
    let delay = 10_f64.powf(-12. / 20.);
    for (frame, ratio) in [
        (initial, 0.5 + 0.375 * delay),
        (preview, 0.5 + 0.75 * delay),
        (cancel, 0.5 + 0.375 * delay),
        (rejected, 0.5 + 0.375 * delay),
        (together, 0.875),
        (isolated, 0.375),
        (restored, 0.875),
        (separate, 0.5 + 0.375 * delay),
        (again, 0.875),
        (retained, 0.625),
    ] {
        let rms = stereo_rms(&pcm, frame);
        eprintln!("Paired Pre frame {frame}: rms {rms:?}, expected ratio {ratio}");
        assert!((rms[0] / unit - ratio).abs() < 0.001);
        assert!((rms[1] * 2. / unit - ratio).abs() < 0.001);
    }
    // Every control block must still contain the sustained note, including
    // the intervals between settled RMS windows.
    for block in pcm[16 + initial * 16..16 + retained * 16].chunks_exact(QUANTUM as usize * 16) {
        for lane in [0, 8] {
            assert!(block.chunks_exact(16).any(|pair| {
                f64::from_le_bytes(pair[lane..lane + 8].try_into().unwrap()).abs() > 0.001
            }));
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn one_send_changes_taps_without_restarting_or_doubling_the_return() {
    use blue_host::engine::MixerRouteControlKind;
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let fixture = include_str!("../../../fixtures/live-send-study.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "tap.blue", "tap").ok);
    let [source, _, delay, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let target = source.post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -9.,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let token = startup.send_token(&target).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        let receipt = run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .unwrap();
        let window = master_windows(run, receipt.sample_frame);
        (receipt, window)
    };
    let first = master_windows(&mut run, 0);
    let moved = edit(
        &mut doc,
        MixerEdit::MoveSend {
            target: target.clone(),
            channel: source.id,
            tap: MixerTap::Pre,
        },
    );
    let (a, pre) = publish(&mut run, &doc);
    // The compiled preview writer still addresses this Send at its new tap.
    let preview = |run: &mut EngineSession, amount| {
        run.write_mixer_routing_control(token, MixerRouteControlKind::Send, amount)
            .unwrap();
        let start = run.state().unwrap().sample_frames;
        master_windows(run, start)
    };
    let louder = preview(&mut run, 0.75);
    let restored = preview(&mut run, 0.25);
    let redo = doc.replay(&moved.inverse).unwrap();
    let (b, post) = publish(&mut run, &doc);
    doc.replay(&redo.inverse).unwrap();
    let (c, again) = publish(&mut run, &doc);
    edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: target.clone(),
            destination: delay.id,
        },
    );
    let (d, nested) = publish(&mut run, &doc);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let (e, dry) = publish(&mut run, &doc);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    run.stop().unwrap();
    let pcm = fs::read(capture).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    // Distinguish Pre into Delay from the original Post into Room.
    let gain = 10_f64.powf(-9. / 20.);
    let delay_gain = 10_f64.powf(-12. / 20.);
    let master = 10_f64.powf(-6. / 20.);
    for (window, scale) in [
        (first, gain * 1.25),
        (pre, gain + 0.25),
        (louder, gain + 0.75),
        (restored, gain + 0.25),
        (post, gain * 1.25),
        (again, gain + 0.25),
        (nested, gain + 0.25 * delay_gain),
        (dry, gain),
    ] {
        let measured = stereo_rms(&pcm, window);
        for (lane, amplitude) in [0.16, 0.08].into_iter().enumerate() {
            let expected = amplitude * scale * master / std::f64::consts::SQRT_2;
            assert!(
                (measured[lane] - expected).abs() < 0.0001,
                "frame {window}, lane {lane}: {measured:?}, expected {expected}"
            );
        }
    }
    let sample = |frame: u64, lane: usize| {
        let i = 16 + frame as usize * 16 + lane * 8;
        f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
    };
    // Compare all 441 samples of each correction to the same phase 22
    // periods earlier. Neither a retrigger nor a second ramp will fit.
    let mut previous = 0;
    let mut prior_scale = gain * 1.25;
    let scales = [
        gain + 0.25,
        gain * 1.25,
        gain + 0.25,
        gain + 0.25 * delay_gain,
        gain,
    ];
    for (index, (receipt, scale)) in [a, b, c, d, e].into_iter().zip(scales).enumerate() {
        assert_eq!(receipt.audible_revision, index as u64 + 1);
        let frame = receipt.sample_frame;
        assert!(frame > previous + RATE as u64 / 20);
        assert_eq!(frame % QUANTUM, 0);
        for lane in 0..2 {
            let raw = |n| sample(frame + n - RATE as u64 / 20, lane) * scale / prior_scale;
            let correction = sample(frame - 1, lane) - raw(0);
            let last = RATE as u64 / 100 - 1;
            for n in 0..=last + QUANTUM {
                let expected = raw(n) + correction * last.saturating_sub(n) as f64 / last as f64;
                assert!(
                    (sample(frame + n, lane) - expected).abs() < 0.00001,
                    "{receipt:?}, lane {lane}, offset {n}"
                );
            }
        }
        previous = frame;
        prior_scale = scale;
    }
}
