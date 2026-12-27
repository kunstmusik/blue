//! A routed launcher must keep its original Score clock and oscillator.
use super::super::*;
use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};
use blue_host::engine::EngineError;
use std::sync::{Arc, atomic::AtomicU32};

fn study() -> ProjectDocument {
    let mixer = include_str!("../../../../fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let xml = include_str!("../fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone * 0.5")
        .replace(
            "</arrangement>",
            &format!("</arrangement><mixer panningEnabled=\"false\">{mixer}</mixer>"),
        )
        .replace("3.9 220 0.12", "15.9 220 0.12")
        .replacen("<subjectiveDuration>4", "<subjectiveDuration>16", 1);
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "launcher.blue", "routing");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

#[test]
fn shared_routing_requires_the_exact_launcher_and_writer_before_spawn() {
    let doc = study();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let refuse = |score, plan| {
        let config = EngineConfig::new(PathBuf::new(), PathBuf::new());
        assert!(matches!(
            EngineSession::prepare_clips_with_routing(config, score, plan, &routing, 1, None),
            Err(EngineError::InvalidInput(_))
        ));
    };
    let (_, foreign) = doc.prepare_clips(false, Default::default()).unwrap();
    refuse(&score, &foreign);
    let mut changed = score.clone();
    changed.clips[0].events[0].pfields[3] += 100.;
    refuse(&changed, &plan);
}

#[test]
fn shared_meter_layout_must_match_the_original_stereo_keys_before_spawn() {
    let doc = study();
    for metered in [true, false] {
        let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
        let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        for manifest in ["1:1:0,sub_Master", "1:2:sub_Master,0", "1:2:0,route_2_1"] {
            let mut config = EngineConfig::new(PathBuf::new(), PathBuf::new());
            config.shared_meters = Some(manifest.into());
            assert!(matches!(
                EngineSession::prepare_clips_with_routing(config, &score, &plan, &startup, 1, None),
                Err(EngineError::InvalidInput(_))
            ));
        }
    }
}

fn adopt(
    session: &mut EngineSession,
    doc: &ProjectDocument,
    candidate: blue_data::project::LiveMixerRoutingCandidate,
    revision: u64,
) -> u64 {
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    let applied = session
        .publish_current_routing_and_effect(candidate, desired)
        .unwrap()
        .unwrap();
    assert_eq!(applied.revision, doc.revision());
    assert_eq!(applied.audible_revision, revision);
    applied.sample_frame
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn held_clip_send_and_undo_keep_phase_then_audition_uses_the_confirmed_mixer() {
    capture_routes(false);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn metered_held_clip_keeps_compiled_meters_through_routing_and_gate_changes() {
    capture_routes(true);
}

fn capture_routes(metered: bool) {
    let mut doc = study();
    let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let root = Capture::new();
    let mut config = root.config("held.pcm");
    if metered {
        let meters = score.startup.meter_binding_map.as_ref().unwrap();
        let keys = meters
            .entries
            .iter()
            .map(|entry| entry.csd_key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), 2);
        config.shared_meters = Some(format!("1:2:{}", keys.join(",")));
    }
    let mut session =
        EngineSession::prepare_clips_with_routing(config, &score, &plan, &startup, 1, None)
            .unwrap();
    let owner = session.launch_name().to_owned();
    let mut other = ProjectDocument::default();
    assert!(
        other
            .load_xml(
                include_str!("../../../../fixtures/scheduled-piano-roll.blue"),
                "score.blue",
                "audition"
            )
            .ok
    );
    let audition = other.prepare_scheduled_score().unwrap();
    let check_audition = |session: &mut EngineSession| {
        session.start_shared_audition(&audition).unwrap();
        assert!(session.clips_state().unwrap().audition_active);
        session.stop_shared_audition().unwrap();
        assert!(!session.clips_state().unwrap().audition_active);
        assert_eq!(session.launch_name(), owner);
    };
    check_audition(&mut session);
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let launch = ClipLaunch {
        track_key: low.track_key,
        instance_id: low.instance_id,
        entry: ClipEntry::FromStart,
    };
    let ticket = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let initial = applied(&mut session, ticket);
    let start = frame(&initial);
    let stable = |s: &mut EngineSession, after: u64| {
        let state = state_after(s, after + u64::from(RATE) / 5);
        assert_eq!(s.launch_name(), owner);
        assert_eq!(state.run_token, initial.receipt.run_token);
        let track = state
            .tracks
            .iter()
            .find(|t| t.track_key == low.track_key)
            .unwrap();
        assert_eq!(track.source, ClipSource::Clip(low.instance_id));
        let (phase, period) = track.phase_frames.unwrap();
        let elapsed = (state.frame - start) as f64;
        assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
        after + u64::from(RATE) / 10
    };
    let dry = stable(&mut session, start);
    let stock = plan.playback.mixer_gate_bindings.as_ref().unwrap();
    assert!(matches!(
        session.publish_gates(stock.signature.clone(), vec![0; stock.gates.len()]),
        Err(DeliveryError::Unsupported)
    ));
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let scale = 10_f64.powf(room.level / 20.);
    let patch = doc.mixer_patch(MixerEdit::AddSend {
        channel: source.id.clone(),
        tap: MixerTap::Post,
        destination: room.id.clone(),
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let changed = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    let wet = stable(&mut session, changed);
    let measured = if metered {
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            let (state, extra) = session.observe_clips_with_meters().unwrap();
            let extra = extra.expect("shared return observer");
            assert_eq!(extra.bindings.len(), 1);
            assert_eq!(extra.bindings[0].owner, room.id);
            if let (Some(stock), Some(window)) = (&state.meters, extra.window) {
                assert_eq!(stock.lanes.len(), 4);
                assert_eq!(window.lanes.len(), 2);
                if stock
                    .lanes
                    .iter()
                    .chain(&window.lanes)
                    .all(|lane| lane[1] > 0.)
                {
                    assert_eq!(window.sequence, stock.sequence);
                    break Some((extra.bindings[0].clone(), window));
                }
            }
            assert!(Instant::now() < until, "missing measured shared return");
            thread::sleep(Duration::from_millis(5));
        }
    } else {
        assert!(session.observe_clips_with_meters().unwrap().1.is_none());
        None
    };
    doc.replay(&change.inverse).unwrap();
    let restored = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        3,
    );
    let again = stable(&mut session, restored);

    let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
        target: source.id,
        muted: Some(true),
        solo: None,
    });
    let mute = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let closed = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_gates(&startup).unwrap(),
        4,
    );
    let silent = stable(&mut session, closed);
    doc.replay(&mute.inverse).unwrap();
    let opened = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_gates(&startup).unwrap(),
        5,
    );
    let recovered = stable(&mut session, opened);

    if let Some((original, _)) = &measured {
        let patch = doc.mixer_patch(MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        });
        let removed = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        adopt(
            &mut session,
            &doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            6,
        );
        let (_, extra) = session.observe_clips_with_meters().unwrap();
        let extra = extra.unwrap();
        assert!(extra.bindings.is_empty() && extra.window.is_none());
        doc.replay(&removed.inverse).unwrap();
        adopt(
            &mut session,
            &doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            7,
        );
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            let (state, extra) = session.observe_clips_with_meters().unwrap();
            let extra = extra.unwrap();
            assert_eq!(extra.bindings[0].owner, original.owner);
            assert_ne!(extra.bindings[0].incarnation, original.incarnation);
            if let Some(window) = extra.window {
                assert!(window.lanes.iter().all(|lane| *lane == [0.; 3]));
                if state
                    .meters
                    .as_ref()
                    .is_some_and(|stock| stock.lanes.iter().all(|lane| lane[1] > 0.))
                {
                    break;
                }
            }
            assert!(Instant::now() < until, "missing restored meters");
            thread::sleep(Duration::from_millis(5));
        }
    }

    // Both transaction stage and adoption check completedRevision(). The
    // stable ingress epoch and the original zero are now both stale.
    check_audition(&mut session);
    session.stop().unwrap();

    let bytes = fs::read(root.0.join("held.pcm")).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    // Every 50 ms contains eleven periods, so compare every sample at
    // identical phase to the original voice, including the quieter right.
    let width = RATE as usize / 20;
    for lane in 0..2 {
        let pcm = bytes[16..]
            .chunks_exact(16)
            .map(|frame| {
                let i = lane * 8;
                f64::from_le_bytes(frame[i..i + 8].try_into().unwrap())
            })
            .collect::<Vec<_>>();
        let amplitude = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
        assert!((gain(&pcm, dry, 220.) - amplitude).abs() < 1e-4);
        if let Some((_, window)) = &measured {
            let signal = (gain(&pcm, wet, 220.) - gain(&pcm, dry, 220.)) / 10_f64.powf(-6. / 20.);
            let [rms, peak, _] = window.lanes[lane];
            assert!(
                (f64::from(peak) - signal).abs() < signal * 0.02,
                "{peak} vs {signal}"
            );
            assert!(
                (f64::from(rms) - signal / 2f64.sqrt()).abs() < signal * 0.08,
                "{rms} vs {signal}"
            );
        }
        for (first, level) in [
            (wet, 1. + scale),
            (again, 1.),
            (silent, 0.),
            (recovered, 1.),
        ] {
            for index in first as usize..first as usize + width {
                let reference = dry as usize + (index - dry as usize) % width;
                assert!(
                    (pcm[index] - pcm[reference] * level).abs() < 1e-5,
                    "lane {lane} frame {index} at gain {level}"
                );
            }
        }
    }
}
