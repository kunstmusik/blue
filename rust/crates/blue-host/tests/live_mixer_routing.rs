//! Capture and verify a negotiated output switch in one paced null run.
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod live_mixer;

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
