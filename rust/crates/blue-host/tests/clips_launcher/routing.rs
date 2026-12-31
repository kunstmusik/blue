//! A routed launcher must keep its original Score clock and oscillator.
use super::super::*;
use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};
use blue_host::engine::EngineError;
use std::sync::{Arc, atomic::AtomicU32};

fn study_xml() -> String {
    let mixer = include_str!("../../../../fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    include_str!("../fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone * 0.5")
        .replace(
            "</arrangement>",
            &format!("</arrangement><mixer panningEnabled=\"false\">{mixer}</mixer>"),
        )
        .replace("3.9 220 0.12", "15.9 220 0.12")
        .replacen("<subjectiveDuration>4", "<subjectiveDuration>16", 1)
}

fn study() -> ProjectDocument {
    let xml = study_xml();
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

fn apply_edit(doc: &mut ProjectDocument, edit: MixerEdit) -> blue_data::project::ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn insert(channel: &str, code: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: channel.into(),
        tap: MixerTap::Post,
        edits: vec![blue_data::project::EffectEdit::Definition {
            name: "Stereo trim".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    }
}

const TRIM: &str = "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25";

#[test]
fn shared_insert_candidates_cannot_bind_the_parallel_send_only_companion() {
    let mut doc = study();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let plain = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    apply_edit(&mut doc, insert(&source, TRIM));
    assert!(doc.live_mixer_routing_update(&plain).is_err());
    let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(
        candidate
            .resolve_dynamic(&plain.dynamic_owners().unwrap(), 8, 8)
            .is_err()
    );
    let owners = candidate
        .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    assert_eq!(
        owners.cold_placements(),
        [(doc.mixer_snapshot().channels[0].post[0].id.clone(), 1, 0)]
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn held_clip_stereo_insert_follows_send_order_bypass_and_removal_history() {
    let mut doc = study();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_routing(
        root.config("inserts.pcm"),
        &score,
        &plan,
        &startup,
        1,
        None,
    )
    .unwrap();
    let owner = session.launch_name().to_owned();
    let low = score
        .clips
        .iter()
        .find(|clip| clip.clip_id == "low")
        .unwrap();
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
    let stable = |session: &mut EngineSession, after: u64| {
        let state = state_after(session, after + u64::from(RATE) / 5);
        assert_eq!(session.launch_name(), owner);
        assert_eq!(state.run_token, initial.receipt.run_token);
        let track = state
            .tracks
            .iter()
            .find(|track| track.track_key == low.track_key)
            .unwrap();
        assert_eq!(track.source, ClipSource::Clip(low.instance_id));
        let (phase, period) = track.phase_frames.unwrap();
        let elapsed = (state.frame - start) as f64;
        assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
        after + u64::from(RATE) / 10
    };
    let dry = stable(&mut session, start);
    let publish = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        let after = adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        stable(session, after)
    };

    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    publish(&mut session, &doc, 1);
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let wet = 10_f64.powf(room.level / 20.);
    apply_edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            destination: room.id,
        },
    );
    let parallel = publish(&mut session, &doc, 2);
    apply_edit(&mut doc, insert(&source.id, TRIM));
    let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
    let after_send = publish(&mut session, &doc, 3);
    apply_edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let before_send = publish(&mut session, &doc, 4);

    // An unavailable input dependency cannot replace the installed trim or
    // consume an audible revision. Keep measuring the same Clip on refusal.
    let rejected = apply_edit(
        &mut doc,
        insert(
            &source.id,
            "kGain chnget \"other\"\naout1 = ain1 * kGain\naout2 = ain2",
        ),
    );
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    let now = session.clips_state().unwrap().frame;
    let held = stable(&mut session, now);
    doc.replay(&rejected.inverse).unwrap();
    let bypass = apply_edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let bypassed = publish(&mut session, &doc, 5);
    doc.replay(&bypass.inverse).unwrap();
    let enabled = publish(&mut session, &doc, 6);
    let removal = apply_edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let retired = publish(&mut session, &doc, 7);
    let undo = doc.replay(&removal.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[0].post[0].id, target);
    let restored = publish(&mut session, &doc, 8);
    doc.replay(&undo.inverse).unwrap();
    let removed_again = publish(&mut session, &doc, 9);
    session.stop().unwrap();

    let bytes = fs::read(root.0.join("inserts.pcm")).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let width = RATE as usize / 20;
    for (lane, trim) in [0.5, 0.25].into_iter().enumerate() {
        let pcm = bytes[16..]
            .chunks_exact(16)
            .map(|frame| {
                let i = lane * 8;
                f64::from_le_bytes(frame[i..i + 8].try_into().unwrap())
            })
            .collect::<Vec<_>>();
        let amplitude = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
        assert!((gain(&pcm, dry, 220.) - amplitude).abs() < 1e-4);
        let both = 1. + wet;
        let mut from = dry as usize;
        let mut previous = 1.;
        for (first, scale) in [
            (parallel, both),
            (after_send, trim + wet),
            (before_send, trim * both),
            (held, trim * both),
            (bypassed, both),
            (enabled, trim * both),
            (retired, both),
            (restored, trim * both),
            (removed_again, both),
        ] {
            // Eleven cycles give the dry phase at every intervening frame.
            // stable() samples 100 ms after each reported change.
            let settled = first as usize;
            let edge = settled - RATE as usize / 10;
            let reference = |i: usize| pcm[dry as usize + (i - dry as usize) % width];
            let last = RATE as usize / 100 - 1;
            let offset = reference(edge - 1) * previous - reference(edge) * scale;
            for (j, &sample) in pcm[from..settled + width].iter().enumerate() {
                let i = from + j;
                let old = reference(i) * previous;
                let new = reference(i) * scale;
                let expected = if i < edge {
                    old
                } else if i >= edge + last {
                    new
                } else if first == parallel {
                    // The Send has its own gate ramp. It stays between the
                    // endpoints while the dry path continues at full level.
                    sample.clamp(old.min(new), old.max(new))
                } else {
                    let t = (i - edge) as f64 / last as f64;
                    if first == before_send {
                        // Moving a live processor corrects the step at Master
                        // using the last sample, then decays that offset.
                        new + offset * (1. - t)
                    } else {
                        old + (new - old) * t
                    }
                };
                assert!(
                    (sample - expected).abs() < 1e-5,
                    "lane {lane}, frame {i}, change {edge}: {} expected {expected}",
                    sample
                );
            }
            previous = scale;
            from = settled + width;
        }
    }
}

mod beat_gain;

fn shared_clock_study() -> ProjectDocument {
    clock_study_from(study_xml())
}

fn clock_study_from(xml: String) -> ProjectDocument {
    // A later Score event permits a real join without adding a second
    // oscillator inside the measurement windows.
    let xml = xml.replace("t 0 240", "t 0 120").replace(
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second">
        <soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>i1 8 2 550 0.12</score>
        </soundObject></track>"#,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "clock.blue", "clock").ok);
    doc
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_send_follows_project_beats_through_score_join_park_relaunch_and_handback() {
    use blue_data::project::DynamicMixerKind;
    use blue_host::engine::{Curve, CurveKind};

    let mut doc = shared_clock_study();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert_eq!(score.tempo[0].bpm, 120.);
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_routing(
        root.config("clock.pcm"),
        &score,
        &plan,
        &startup,
        1,
        None,
    )
    .unwrap();
    let owner = session.launch_name().to_owned();
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let launch = |session: &mut EngineSession| {
        let ticket = session
            .reserve_clips(
                &[ClipLaunch {
                    track_key: low.track_key,
                    instance_id: low.instance_id,
                    entry: ClipEntry::FromStart,
                }],
                ClipGrid::Immediate,
                true,
            )
            .unwrap();
        let effect = applied(session, ticket);
        assert_eq!(effect.receipt.crossing.unwrap().beat, 0.);
        frame(&effect)
    };

    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    let original = session.confirmed_dynamic_routes().unwrap();
    let [old_level] = &*original else {
        panic!("expected a single Subchannel level")
    };
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id,
        },
    );
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    let controls = session.confirmed_dynamic_routes().unwrap();
    let control = |kind| controls.iter().find(|c| c.target().kind == kind).unwrap();
    let send = control(DynamicMixerKind::Send);
    let level = control(DynamicMixerKind::Level);
    let curve = |points| Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        points,
    };
    assert_eq!(old_level.target(), level.target());
    assert!(matches!(
        session.set_dynamic_mixer_automation(old_level, Some(curve(vec![(0., -6.), (1., -6.)]))),
        Err(DeliveryError::Fenced)
    ));
    session
        .set_dynamic_mixer_automation(
            send,
            Some(curve(vec![
                (0., 0.125),
                (0.5, 0.75),
                (1.25, 0.375),
                (2., 0.625),
            ])),
        )
        .unwrap();
    // Beat zero lasts many blocks while parked. Playback must advance
    // from the first point to the last duplicate on its first positive beat.
    session
        .set_dynamic_mixer_automation(level, Some(curve(vec![(0., -18.), (0., -6.)])))
        .unwrap();
    let parked = session.clips_state().unwrap();
    assert_eq!(parked.beat, 0.);
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    // Let elapsed engine time diverge from the transport before launching.
    let still = state_after(&mut session, parked.frame + 16_000);
    assert_eq!(still.beat, parked.beat);
    let start = launch(&mut session);
    let before = state_after(&mut session, start + 18_000);
    assert!(!before.score_participating);
    let ticket = session.play_shared_score().unwrap();
    let join = applied(&mut session, ticket);
    assert_eq!(join.releases, 0);
    assert_eq!(join.receipt.run_token, before.run_token);
    let joined = state_after(&mut session, start + 58_000);
    assert!(joined.score_participating);
    let track = joined
        .tracks
        .iter()
        .find(|t| t.track_key == low.track_key)
        .unwrap();
    assert_eq!(track.source, ClipSource::Clip(low.instance_id));
    let (phase, _) = track.phase_frames.unwrap();
    assert!((phase - (joined.frame - start) as f64).abs() <= BLOCK as f64);

    let pause = session.pause_shared_score(joined.run_token).unwrap();
    let paused = applied(&mut session, pause);
    let quiet = frame(&paused);
    let frozen = state_after(&mut session, quiet + 8_000);
    assert_eq!(frozen.transport, ScheduledTransport::Paused);
    assert_eq!(frozen.beat, paused.receipt.crossing.unwrap().beat);
    let park = session.park_shared_score(frozen.run_token).unwrap();
    let parked = frame(&applied(&mut session, park));
    assert_eq!(
        state_after(&mut session, parked + 8_000).transport,
        ScheduledTransport::Parked
    );

    // Parking retains the stopped position. Relaunch rewinds through
    // zero, then holds the new final value on positive beats.
    session
        .set_dynamic_mixer_automation(
            level,
            Some(Curve {
                kind: CurveKind::Exponential,
                resolution: "-1".into(),
                points: vec![(0., -18.), (0., -3.)],
            }),
        )
        .unwrap();
    let installed = session.clips_state().unwrap();
    assert_eq!(
        state_after(&mut session, installed.frame + 8_000).beat,
        installed.beat
    );
    let again = launch(&mut session);
    state_after(&mut session, again + 18_000);
    session
        .set_dynamic_mixer_automation(send, Some(curve(vec![(0., 0.25), (1., 0.25)])))
        .unwrap();
    let edited = session.clips_state().unwrap().frame;
    state_after(&mut session, edited + 8_000);
    session.set_dynamic_mixer_automation(send, None).unwrap();
    let released = session.clips_state().unwrap().frame;
    state_after(&mut session, released + 8_000);
    session.set_dynamic_mixer_automation(level, None).unwrap();
    let manual = session.clips_state().unwrap().frame;
    state_after(&mut session, manual + 8_000);
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();

    let pcm = mono(&root.0.join("clock.pcm"));
    let db = |d: f64| 10_f64.powf(d / 20.);
    let check = |frame, expected: f64| {
        let actual = gain(&pcm, frame, 220.) / (0.12 * db(-6.));
        assert!(
            (actual - expected).abs() < 1e-4,
            "frame {frame}: {actual} expected {expected}"
        );
    };
    // At 120 BPM the boundaries are 12000, 30000 and 48000 frames.
    for (offset, amount) in [
        (4_800, 0.125),
        (14_400, 0.75),
        (24_000, 0.75),
        (36_000, 0.375),
        (52_800, 0.625),
    ] {
        check(start + offset, 1. + amount * db(-6.));
        if offset < 18_000 {
            check(again + offset, 1. + amount * db(-3.));
        }
    }
    check(quiet + 4_800, 0.);
    check(parked + 4_800, 0.);
    check(edited + 4_800, 1. + 0.25 * db(-3.));
    check(released + 4_800, 1. + send.target().amount * db(-3.));
    check(
        manual + 4_800,
        1. + send.target().amount * db(level.target().amount),
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_parallel_route_needs_both_writers_and_retires_the_old_handle() {
    use blue_data::project::{AutomationEdit, DynamicMixerKind};
    use blue_host::engine::{Curve, CurveKind};

    let xml = study_xml().replacen(
        "<score>",
        r#"<score><soundObject type="blue.soundObject.PolyObject">
        <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
        <name>Automation</name><timeBehavior>2</timeBehavior><soundLayer name="Lines"/>
        </soundObject>"#,
        1,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "parallel.blue", "shared").ok);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_routing(
        root.config("parallel.pcm"),
        &score,
        &plan,
        &startup,
        1,
        None,
    )
    .unwrap();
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
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id,
        },
    );
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    let controls = session.confirmed_dynamic_routes().unwrap();
    assert_eq!(controls.len(), 2);
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    for control in &*controls {
        let target = control.target();
        let patch = doc.automation_patch(
            layer.clone(),
            AutomationEdit::Assign {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
                enable: true,
            },
        );
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        let patch = doc.automation_patch(
            layer.clone(),
            AutomationEdit::MovePoint {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
                index: 0,
                time: 0.,
                value: if target.kind == DynamicMixerKind::Send {
                    0.25
                } else {
                    -6.
                },
            },
        );
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        if target.kind == DynamicMixerKind::Send {
            let point = doc.automation_patch(
                layer.clone(),
                AutomationEdit::InsertPoint {
                    owner: target.owner.clone(),
                    id: target.parameter_id.clone(),
                    index: 1,
                    time: 8.,
                    value: 0.75,
                },
            );
            doc.submit(ProjectOperation::Automation(point))
                .unwrap()
                .unwrap();
        }
    }
    let installed = startup.installed_controls(&plan, &doc).unwrap();
    let extra = apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let publish = |session: &mut EngineSession, doc: &ProjectDocument| {
        let candidate = doc
            .shared_live_mixer_routing_with_automation(&startup, &plan)
            .unwrap();
        session
            .publish_current_routing_and_effect(candidate, Arc::new(AtomicU32::new(doc.revision())))
    };

    // A complete topology and one native lock still cannot stand in for
    // both installed curves. Rejection must not rotate the live handles.
    for control in &*controls {
        assert!(matches!(
            publish(&mut session, &doc),
            Err(DeliveryError::Rejected(_))
        ));
        let lane = installed
            .enabled_dynamic_automation(control.target())
            .unwrap();
        assert_eq!(lane.curve, blue_data::project::EngineCurve::Linear);
        session
            .set_dynamic_mixer_automation(
                control,
                Some(Curve {
                    kind: CurveKind::Linear,
                    resolution: "-1".into(),
                    points: lane.points,
                }),
            )
            .unwrap();
    }
    let start = frame(&initial);
    // Offset the first adoption from launch to distinguish a restarted clock.
    let ready = session.clips_state().unwrap().frame;
    state_after(&mut session, ready + 12_000);
    let added = publish(&mut session, &doc).unwrap().unwrap();
    assert_eq!(added.audible_revision, 2);
    assert_eq!(session.confirmed_dynamic_routes().unwrap().len(), 3);
    for control in &*controls {
        assert!(matches!(
            session.set_dynamic_mixer_automation(control, None),
            Err(DeliveryError::Fenced)
        ));
    }
    state_after(&mut session, added.sample_frame + 12_000);
    doc.replay(&extra.inverse).unwrap();
    let removed = publish(&mut session, &doc).unwrap().unwrap();
    assert_eq!(removed.audible_revision, 3);
    let still = state_after(&mut session, removed.sample_frame + 12_000);
    assert_eq!(still.run_token, initial.receipt.run_token);
    let track = still
        .tracks
        .iter()
        .find(|t| t.track_key == low.track_key)
        .unwrap();
    assert_eq!(track.source, ClipSource::Clip(low.instance_id));
    let (phase, period) = track.phase_frames.unwrap();
    let elapsed = (still.frame - start) as f64;
    assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
    let fresh = session.confirmed_dynamic_routes().unwrap();
    assert_eq!(fresh.len(), 2);
    for control in &*fresh {
        assert!(controls.iter().any(|old| old.target() == control.target()));
        session.set_dynamic_mixer_automation(control, None).unwrap();
    }
    session.stop().unwrap();
    let pcm = mono(&root.0.join("parallel.pcm"));
    let trim = 10_f64.powf(-6. / 20.);
    let dry = 0.12 * trim;
    for at in [ready, added.sample_frame, removed.sample_frame] {
        // At 240 BPM, eight beats span 96,000 frames. Sample the
        // midpoint of a 2,400-frame window, allowing one control block.
        let position = (at + 6000 - start) as f64 / 96_000.;
        assert!(
            position < 1.,
            "capture must measure the moving part of the curve"
        );
        let amount = 0.25 + 0.5 * position;
        let measured = gain(&pcm, at + 4800, 220.) / dry;
        assert!(
            (measured - (1. + amount * trim)).abs() < 0.0005,
            "{at}: {measured} at Send amount {amount}"
        );
    }
}

mod orchestra;
mod saved;
mod sources;
