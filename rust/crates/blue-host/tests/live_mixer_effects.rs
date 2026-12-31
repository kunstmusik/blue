//! Pace one null Csound performance and compare stereo samples across native
//! adoption frames. Requires a Csound 7 SDK-enabled Blue Engine.
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod live_mixer;
mod live_mixer_effects {
    pub(super) use super::{capture_config, edit};
    mod delay;
    mod private_gain;
}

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

fn bound_gain_study() -> ProjectDocument {
    // Keep the insert study's Post knob and remove the unrelated private UDO.
    // The six-second tone has unequal lanes, so the two literal processors
    // make their order observable even though the scalar gain commutes.
    let inserts = include_str!("../../../fixtures/mixer-insert-study.blue");
    let post = inserts
        .split_once(r#"<effectsChain bin="post">"#)
        .unwrap()
        .1;
    let mut post = post.split_once("</effectsChain>").unwrap().0.to_owned();
    post.replace_range(
        post.find("<opcodeList>").unwrap()
            ..post.find("</opcodeList>").unwrap() + "</opcodeList>".len(),
        "",
    );
    let xml = STUDY
        .replace(
            "<channel>\n      <name>Master</name>",
            r#"<channelList list="subChannels"><channel><name>Warm Return</name>
        <outChannel>Master</outChannel><level>-6</level></channel></channelList>
        <channel><name>Master</name>"#,
        )
        .replace(
            r#"<effectsChain bin="post"/>
      <parameter name="Volume""#,
            &format!(
                r#"<effectsChain bin="post">{post}</effectsChain>
      <parameter name="Volume""#
            ),
        );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "study.blue", "live-bound-gain");
    assert!(report.ok, "{report:?}");
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![gain_definition("aout1 = ain1 * 0.5\naout2 = ain2")],
        },
    );
    doc
}

fn gain_definition(code: &str) -> EffectEdit {
    EffectEdit::Definition {
        name: "Gain".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }
}

fn reorder_gain(doc: &mut ProjectDocument, gain: &str) {
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        doc,
        MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![gain_definition("aout1 = ain2\naout2 = ain1")],
        },
    );
    let swap = doc.mixer_snapshot().channels.last().unwrap().post[2]
        .id
        .clone();
    edit(
        doc,
        MixerEdit::MoveEntry {
            target: swap,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    edit(
        doc,
        MixerEdit::MoveEntry {
            target: gain.into(),
            tap: MixerTap::Post,
            index: 3,
        },
    );
}

fn route_through_return(doc: &mut ProjectDocument) -> blue_data::project::ProjectChange {
    let target = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let destination = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    edit(
        doc,
        MixerEdit::SetOutput {
            target,
            destination,
        },
    )
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn a_fenced_removal_cannot_hide_a_later_cross_strip_move_from_the_route_owner() {
    use std::sync::{Arc, atomic::AtomicU32};
    let (_dir, capture, config) = capture_config("relocated-gain");
    let mut doc = bound_gain_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id;
    let mut windows = vec![(master_windows(&mut run, 0), [0.375, 0.375])];
    let literal = startup.initial().processors[1].key.clone();
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: literal.clone(),
        },
    );
    let proposal = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!proposal.retain_effect());
    assert_eq!(proposal.effect().processors.len(), 1);
    assert!(matches!(
        run.publish_current_routing_and_effect(
            proposal,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(blue_host::engine::DeliveryError::Fenced)
    ));
    // The engine never saw the deletion or its Undo. Projection alone now
    // has no record of the second owner still running in Master Post.
    doc.replay(&removal.inverse).unwrap();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: literal,
            channel,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
    };
    assert!(publish(&mut run, &doc).is_none());
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: startup.initial().processors[0].key.clone(),
            enabled: false,
        },
    );
    assert!(publish(&mut run, &doc).is_none());
    let now = run.state().unwrap().sample_frames;
    windows.push((master_windows(&mut run, now), [0.375, 0.375]));
    doc.replay(&bypass.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert!(publish(&mut run, &doc).is_none());
    let _route = route_through_return(&mut doc);
    let applied = publish(&mut run, &doc).unwrap();
    assert_eq!(applied.audible_revision, 1);
    windows.push((
        master_windows(&mut run, applied.sample_frame),
        [0.375 * 10_f64.powf(-6. / 20.); 2],
    ));
    assert_eq!(run.state().unwrap().pass_id, pass);
    run.stop().unwrap();
    verify_held_gain(&fs::read(capture).unwrap(), windows);
}

#[test]
fn bound_master_gain_study_qualifies_for_fixed_and_routed_reordering() {
    let mut doc = bound_gain_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let gain = &fixed.initial().processors[0];
    assert!(gain.binding.is_some());
    reorder_gain(&mut doc, &gain.key);
    let ordered = doc.live_mixer_candidate(&fixed).unwrap();
    assert_eq!(&ordered.processors[2], gain);
    let direct = doc.live_mixer_routing_update(&routed).unwrap();
    assert_eq!(direct.effect(), &ordered);
    let change = route_through_return(&mut doc);
    let wet = doc.live_mixer_routing_update(&routed).unwrap();
    assert_ne!(wet.graph(), direct.graph());
    assert_eq!(wet.effect(), &ordered);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_update(&routed).unwrap().graph(),
        direct.graph()
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn bound_master_gain_keeps_its_control_and_voice_across_live_rack_changes() {
    use blue_data::project::BsbEdit;
    use std::sync::{Arc, atomic::AtomicU32};

    let (_dir, capture, config) = capture_config("bound-gain");
    let mut doc = bound_gain_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let control = plan
        .controls
        .iter()
        .find(|entry| entry.parameter_id == "master-post-gain")
        .unwrap();
    assert!(!control.manual_locked);
    assert_eq!(control.owner, startup.initial().processors[0].key);
    assert!(startup.initial().processors[0].binding.is_some());

    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let mut windows = vec![(master_windows(&mut run, 0), [0.375, 0.375])];
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
    };
    let mut audible = 0;
    let mut record = |run: &mut EngineSession, doc: &ProjectDocument, adoption: bool, expected| {
        let frame = if adoption {
            let applied = publish(run, doc).unwrap();
            audible += 1;
            assert_eq!(applied.revision, doc.revision());
            assert_eq!(applied.audible_revision, audible);
            assert_eq!(applied.sample_frame % QUANTUM, 0);
            applied.sample_frame
        } else {
            assert!(publish(run, doc).is_none());
            run.state().unwrap().sample_frames
        };
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        windows.push((master_windows(run, frame), expected));
    };

    let set_gain = |run: &mut EngineSession, doc: &mut ProjectDocument, value| {
        let before = startup.live_state(&plan, doc).unwrap();
        edit(
            doc,
            MixerEdit::EditEffect {
                target: control.owner.clone(),
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "post-knob".into(),
                        value,
                    },
                }],
            },
        );
        let change = before
            .update_to(&startup.live_state(&plan, doc).unwrap())
            .unwrap();
        assert!(change.deferred.is_none());
        let [write] = change.values.as_slice() else {
            panic!("{change:?}")
        };
        assert_eq!(write.owner, control.owner);
        assert_eq!(write.channel, control.channel);
        assert_eq!(write.value, value);
        run.write_controls(vec![(write.channel.clone(), write.value)])
            .unwrap();
    };

    set_gain(&mut run, &mut doc, 0.5);
    record(&mut run, &doc, false, [0.25, 0.25]);
    reorder_gain(&mut doc, &control.owner);
    record(&mut run, &doc, true, [0.125, 0.5]);

    let routed = route_through_return(&mut doc);
    let return_gain = 10_f64.powf(-6. / 20.);
    record(
        &mut run,
        &doc,
        true,
        [0.125 * return_gain, 0.5 * return_gain],
    );
    doc.replay(&routed.inverse).unwrap();
    record(&mut run, &doc, true, [0.125, 0.5]);

    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: control.owner.clone(),
            enabled: false,
        },
    );
    record(&mut run, &doc, true, [0.25, 1.]);
    doc.replay(&bypass.inverse).unwrap();
    record(&mut run, &doc, true, [0.125, 0.5]);

    // Project a bypass but fence it before adoption. The following unsupported
    // code must not silently resubmit that bypass, even on a route change.
    let fenced = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: control.owner.clone(),
            enabled: false,
        },
    );
    let queued = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!queued.retain_effect());
    assert!(matches!(
        run.publish_current_routing_and_effect(
            queued,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(blue_host::engine::DeliveryError::Fenced)
    ));
    let unsupported = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: control.owner.clone(),
            edits: vec![gain_definition(
                "aout1 = ain1 + ain2 * <gain>\naout2 = ain2",
            )],
        },
    );
    assert!(startup.live_state(&plan, &doc).is_err());
    record(&mut run, &doc, false, [0.125, 0.5]);
    let reroute = route_through_return(&mut doc);
    record(
        &mut run,
        &doc,
        true,
        [0.125 * return_gain, 0.5 * return_gain],
    );
    doc.replay(&reroute.inverse).unwrap();
    record(&mut run, &doc, true, [0.125, 0.5]);
    doc.replay(&unsupported.inverse).unwrap();
    doc.replay(&fenced.inverse).unwrap();
    set_gain(&mut run, &mut doc, 0.25);
    record(&mut run, &doc, false, [0.0625, 0.25]);
    run.stop().unwrap();

    verify_held_gain(&fs::read(capture).unwrap(), windows);
}

fn verify_held_gain(bytes: &[u8], windows: Vec<(usize, [f64; 2])>) {
    let dry = 0.16 * 10_f64.powf(-6. / 20.) / 2_f64.sqrt();
    // 22 periods fit in 50 ms. Rotate the startup samples by elapsed frames
    // and check phase as well as RMS to catch a tone restarted at equal level.
    let (start, initial) = windows[0];
    let period = RATE / 20;
    let sample = |frame: usize, lane: usize| {
        let offset = 16 + frame * 16 + lane * 8;
        f64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
    };
    // Scan across the transitions as well. Even at the quietest expected
    // gain, a 440 Hz sine clears 0.001 within 32 samples of every zero.
    let end = windows.last().unwrap().0 + period;
    for lane in 0..2 {
        let mut quiet = 0;
        for frame in start..end {
            let value = sample(frame, lane);
            assert!(value.is_finite());
            quiet = if value.abs() < 0.001 { quiet + 1 } else { 0 };
            assert!(quiet < 32, "dropout ending at {frame}:{lane}");
        }
    }
    for (frame, expected) in windows {
        let actual = stereo_rms(bytes, frame).map(|value| value / dry);
        eprintln!("Bound gain frame {frame}: relative RMS {actual:?}, expected {expected:?}");
        for lane in 0..2 {
            assert!((actual[lane] - expected[lane]).abs() < 0.005);
            for i in 0..period {
                let reference = start + (frame + i - start) % period;
                let held = sample(reference, lane) / initial[lane];
                let observed = sample(frame + i, lane) / expected[lane];
                assert!(
                    (held - observed).abs() < 0.001,
                    "phase at {}:{lane}",
                    frame + i
                );
            }
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn master_pre_writer_and_gate_survive_post_changes_on_one_held_voice() {
    let (_dir, capture, config) = capture_config("pre-gain");
    let mut doc = bound_gain_study();
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    let pre = master.post[0].id.clone();
    let half = master.post[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: pre.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    let writer = plan.controls.iter().find(|c| c.owner == pre).unwrap();
    let signature = &plan
        .playback
        .mixer_gate_bindings
        .as_ref()
        .unwrap()
        .signature;
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let mut windows = vec![(master_windows(&mut run, 0), [0.375, 0.375])];
    let mut state = plan.running_state(&doc).unwrap();
    let mut record = |run: &mut EngineSession, doc: &ProjectDocument, expected, adopt: bool| {
        let next = plan.running_state(doc).unwrap();
        let update = state.update_to(&next).unwrap();
        state = next;
        if let [value] = update.values.as_slice() {
            assert_eq!(value.owner, pre);
            assert_eq!(value.channel, writer.channel);
            run.write_controls(vec![(value.channel.clone(), value.value)])
                .unwrap();
        } else {
            assert!(update.values.is_empty());
        }
        if let Some(gates) = update.gates {
            run.publish_gates(signature.clone(), gates).unwrap();
        }
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        let receipt = run.publish_mixer(doc.revision(), candidate).unwrap();
        assert_eq!(receipt.is_some(), adopt);
        if let Some(applied) = receipt {
            assert_eq!(applied.revision, doc.revision());
            assert_eq!(applied.sample_frame % QUANTUM, 0);
        }
        let current = run.state().unwrap();
        assert_eq!(current.pass_id, Some(pass));
        (master_windows(run, current.sample_frames), expected)
    };
    let turn = |value| MixerEdit::EditEffect {
        target: pre.clone(),
        edits: vec![EffectEdit::Widget {
            edit: blue_data::project::BsbEdit::SetValue {
                widget: "post-knob".into(),
                value,
            },
        }],
    };
    // Deliberately bypass the pass-aware projection. A literal Post slot
    // with the key of the still compiled Pre gain would process it twice.
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: pre.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let rewritten = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: pre.clone(),
            edits: vec![
                gain_definition("aout1 = ain1 * 0.5\naout2 = ain2 * 0.5"),
                EffectEdit::Widget {
                    edit: blue_data::project::BsbEdit::RemoveWidgets {
                        widgets: vec!["post-knob".into()],
                    },
                },
            ],
        },
    );
    let raw = doc.live_master_rack().unwrap();
    assert!(doc.live_mixer_candidate(&startup).is_err());
    assert!(matches!(
        run.publish_mixer(doc.revision(), raw),
        Err(blue_host::engine::DeliveryError::InvalidInput(reason))
            if reason.contains("already runs in Master Pre")
    ));
    doc.replay(&rewritten.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    let now = run.state().unwrap().sample_frames;
    windows.push((master_windows(&mut run, now), [0.375, 0.375]));
    edit(&mut doc, turn(0.5));
    windows.push(record(&mut run, &doc, [0.25, 0.25], false));
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pre.clone(),
            enabled: false,
        },
    );
    windows.push(record(&mut run, &doc, [0.5, 0.5], false));
    doc.replay(&bypass.inverse).unwrap();
    windows.push(record(&mut run, &doc, [0.25, 0.25], false));

    // The inputs differ by 2:1. Swap before left attenuation, then move
    // the attenuation before the swap, leaving the Pre control untouched.
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Post,
            edits: vec![gain_definition("aout1 = ain2\naout2 = ain1")],
        },
    );
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: half.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    windows.push(record(&mut run, &doc, [0.125, 0.5], true));
    let unsupported = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: half.clone(),
            edits: vec![gain_definition("aout1 = tanh(ain1)\naout2 = ain2")],
        },
    );
    assert!(doc.live_mixer_candidate(&startup).is_err());
    let now = run.state().unwrap().sample_frames;
    windows.push((master_windows(&mut run, now), [0.125, 0.5]));
    doc.replay(&unsupported.inverse).unwrap();
    edit(&mut doc, turn(0.25));
    windows.push(record(&mut run, &doc, [0.0625, 0.25], false));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: half,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    windows.push(record(&mut run, &doc, [0.125, 0.125], true));
    run.stop().unwrap();
    verify_held_gain(&fs::read(capture).unwrap(), windows);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn an_adopted_cold_delay_keeps_sounding_after_an_edit_without_blocking_master_mute() {
    use std::sync::{Arc, atomic::AtomicU32};
    let (_dir, capture, config) = capture_config("deferred-delay");
    let mut doc = ProjectDocument::default();
    let xml = STUDY.replace(
        "<channel>\n      <name>Master</name>",
        r#"<channelList list="subChannels"><channel><name>Room</name><outChannel>Master</outChannel></channel></channelList><channel><name>Master</name>"#,
    );
    assert!(doc.load_xml(&xml, "delay.blue", "cold-delay").ok);
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id;
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
    };
    let dry = master_windows(&mut run, 0);
    let code = include_str!("../../../fixtures/live-delay.blue")
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.clone(),
            tap: MixerTap::Post,
            edits: vec![gain_definition(&code.replace("0.04", "0.01"))],
        },
    );
    let applied = publish(&mut run, &doc).unwrap();
    let wet = master_windows(&mut run, applied.sample_frame);
    let target = doc.live_master_rack().unwrap().processors[0].key.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![gain_definition(&code.replace("0.04", "0.02"))],
        },
    );
    assert!(publish(&mut run, &doc).is_none());
    let now = run.state().unwrap().sample_frames;
    let retained = master_windows(&mut run, now);
    let mut windows = Vec::new();
    for muted in [true, false] {
        edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: master.clone(),
                muted: Some(muted),
                solo: None,
            },
        );
        let gate = publish(&mut run, &doc).unwrap();
        assert_eq!(
            gate.audible_revision,
            applied.audible_revision + 1 + windows.len() as u64
        );
        windows.push(master_windows(&mut run, gate.sample_frame));
    }
    assert_eq!(run.state().unwrap().pass_id, pass);
    run.stop().unwrap();
    let bytes = fs::read(capture).unwrap();
    let original = stereo_rms(&bytes, wet);
    assert!((original[0] - stereo_rms(&bytes, dry)[0]).abs() > 0.001);
    for (lane, expected) in original.into_iter().enumerate() {
        assert!(stereo_rms(&bytes, windows[0])[lane] < 1e-8);
        for frame in [retained, windows[1]] {
            assert!((stereo_rms(&bytes, frame)[lane] - expected).abs() < 0.001);
        }
    }
}
