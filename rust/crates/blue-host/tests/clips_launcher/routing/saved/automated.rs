use super::*;
use blue_data::project::{AutomationEdit, PreparedAutomatedLauncher};

fn automated_document() -> ProjectDocument {
    // A late Score note gives a real second participant without changing
    // the expected waveform during the first three beats.
    let xml = study_xml()
        .replacen(
            "<score>",
            r#"<score><soundObject type="blue.soundObject.PolyObject">
        <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
        <name>Automation</name><timeBehavior>2</timeBehavior><soundLayer name="Lines"/>
        </soundObject>"#,
            1,
        )
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
        <soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>i1 8 2 550 0.12</score>
        </soundObject></track>"#,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "clock.blue", "clock").ok);
    let mut doc = save_mix(doc, MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let owners = routing.dynamic_owners().unwrap();
    let [send] = owners.controls() else {
        panic!("one saved Send")
    };
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    let mut edit = |change| {
        let patch = doc.automation_patch(layer.clone(), change);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
    };
    edit(AutomationEdit::Assign {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        enable: true,
    });
    edit(AutomationEdit::MovePoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: 0.125,
    });
    for (index, time, value) in [(1, 1., 0.125), (2, 2., 0.75)] {
        edit(AutomationEdit::InsertPoint {
            owner: send.owner.clone(),
            id: send.parameter_id.clone(),
            index,
            time,
            value,
        });
    }
    reopen(&doc)
}

fn automated() -> PreparedAutomatedLauncher {
    let doc = automated_document();
    let ready = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert!(ready.matches(&doc));
    assert_eq!(ready.target().amount, 0.375);
    assert_eq!(ready.curve().points, [(0., 0.125), (1., 0.125), (2., 0.75)]);
    ready
}

#[test]
fn a_saved_curve_cannot_launch_as_a_manual_mix_even_with_matching_parts() {
    let ready = automated();
    let score = ready.score();
    let plan = ready.plan().as_ref();
    let config = || EngineConfig::new(PathBuf::new(), PathBuf::new());
    let refuse = |result| assert!(matches!(result, Err(EngineError::InvalidInput(_))));
    refuse(EngineSession::prepare_clips(config(), score, 1));
    refuse(EngineSession::prepare_clips_with_plan(
        config(),
        score,
        Some(plan),
        1,
        None,
    ));
    refuse(EngineSession::prepare_clips_with_routing(
        config(),
        score,
        plan,
        ready.routing(),
        1,
        None,
    ));
    refuse(EngineSession::start_plan(config(), plan, 1));
    let manual = saved_mix(MixerTap::Post);
    let (other, writer) = manual.prepare_clips(false, Default::default()).unwrap();
    refuse(EngineSession::prepare_clips_with_routing(
        config(),
        &other,
        &writer,
        ready.routing(),
        1,
        None,
    ));
    let mut swapped = score.clone();
    swapped.startup = other.startup.clone();
    refuse(EngineSession::prepare_clips(config(), &swapped, 1));
    swapped.compiled_graph = other.compiled_graph.clone();
    refuse(EngineSession::prepare_clips(config(), &swapped, 1));
    swapped.compiled_graph = None;
    refuse(EngineSession::prepare_clips(config(), &swapped, 1));
    let mut wrong = plan.clone();
    wrong.playback = writer.playback;
    refuse(EngineSession::start_plan(config(), &wrong, 1));
    let cancelled = config();
    cancelled.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        EngineSession::prepare_automated_launcher(cancelled, &ready, 1, None),
        Err(EngineError::Cancelled)
    ));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn first_block_and_score_join_use_the_reopened_send_curve_with_a_fresh_receipt() {
    let ready = automated();
    let root = Capture::new();
    let score = ready.score();
    assert_eq!(score.tempo[0].bpm, 240.);
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let path = "automated.pcm";
    let mut session =
        EngineSession::prepare_automated_launcher(root.config(path), &ready, 1, None).unwrap();
    let controls = session.confirmed_dynamic_routes().unwrap();
    let [send] = &*controls else {
        panic!("one saved Send")
    };
    assert_eq!(send.target(), ready.target());
    assert!(matches!(
        session.write_dynamic_mixer_control(send, 0.5),
        Err(DeliveryError::Rejected(_))
    ));
    let parked = session.clips_state().unwrap();
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    assert_eq!(state_after(&mut session, parked.frame + 30_000).beat, 0.);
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
    let initial = applied(&mut session, ticket);
    let start = frame(&initial);
    assert_eq!(initial.receipt.crossing.unwrap().beat, 0.);
    assert!(!state_after(&mut session, start + 6_000).score_participating);
    let ticket = session.play_shared_score().unwrap();
    let join = applied(&mut session, ticket);
    assert_eq!(join.releases, 0);
    assert_eq!(join.receipt.run_token, initial.receipt.run_token);
    let joined = state_after(&mut session, start + 36_000);
    assert!(joined.score_participating);
    check_held(&joined, &initial, low);
    assert!(matches!(
        session.write_dynamic_mixer_control(send, 0.5),
        Err(DeliveryError::Rejected(_))
    ));
    session.stop().unwrap();
    let pcm = mono(&root.0.join(path));
    let db = |value: f64| 10_f64.powf(value / 20.);
    let amplitude = |amount: f64| 0.12 * db(-6.) * db(-3.) * (1. + amount * db(-6.));
    assert!(pcm[..start as usize].iter().all(|&sample| sample == 0.));
    for i in 0..BLOCK {
        let expected =
            amplitude(0.125) * (std::f64::consts::TAU * 220. * i as f64 / f64::from(RATE)).sin();
        let actual = pcm[(start + i) as usize];
        assert!(
            (actual - expected).abs() < 1e-4,
            "first block sample {i}: {actual} vs {expected}"
        );
    }
    for (offset, amount) in [(4800, 0.125), (28_800, 0.75)] {
        let actual = gain(&pcm, start + offset, 220.);
        assert!(
            (actual - amplitude(amount)).abs() < 1e-5,
            "at {offset}: {actual} vs {}",
            amplitude(amount)
        );
    }
    let mut replay =
        EngineSession::prepare_automated_launcher(root.config("again.pcm"), &ready, 2, None)
            .unwrap();
    assert!(matches!(
        replay.set_dynamic_mixer_automation(send, None),
        Err(DeliveryError::Fenced)
    ));
    let fresh = replay.confirmed_dynamic_routes().unwrap();
    assert_eq!(fresh[0].target(), send.target());
    replay
        .set_dynamic_mixer_automation(&fresh[0], None)
        .unwrap();
    replay.write_dynamic_mixer_control(&fresh[0], 0.5).unwrap();
    replay.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_sounding_loop_accepts_only_its_own_refresh_before_and_after_release() {
    let doc = automated_document();
    let prepare = || {
        doc.prepare_automated_launcher(false, Default::default())
            .unwrap()
    };
    let ready = prepare();
    let root = Capture::new();
    let mut session =
        EngineSession::prepare_automated_launcher(root.config("refresh.pcm"), &ready, 1, None)
            .unwrap();
    let low = ready
        .score()
        .clips
        .iter()
        .find(|c| c.clip_id == "low")
        .unwrap();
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
    let initial = applied(&mut session, ticket);
    let controls = session.confirmed_dynamic_routes().unwrap();
    let send = &controls[0];
    let mut revision = wait(&mut session, |state| {
        (!state.commands_in_flight).then_some(state.applied_wire_revision)
    });
    let refresh = |source: &PreparedAutomatedLauncher, hz| {
        let mut score = source.score().clone();
        score.startup.csd_text.clear();
        score.compiled_graph = None;
        score
            .clips
            .iter_mut()
            .find(|c| c.clip_id == "low")
            .unwrap()
            .events[0]
            .pfields[3] = hz;
        score
    };
    let foreign = prepare();
    let (plain, writer) = saved_mix(MixerTap::Post)
        .prepare_clips(false, Default::default())
        .unwrap();
    for hz in [330., 440.] {
        let mut swapped = refresh(&ready, hz);
        swapped.startup = foreign.score().startup.clone();
        for wrong in [swapped, refresh(&foreign, hz), plain.clone()] {
            assert!(matches!(
                session.publish_clips_revision(wrong, None),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        revision += 1;
        assert_eq!(
            session
                .publish_clips_revision(refresh(&ready, hz), None)
                .unwrap(),
            revision
        );
        let state = session.clips_state().unwrap();
        assert_eq!(state.applied_wire_revision, revision);
        check_held(&state, &initial, low);
        if hz == 330. {
            assert!(matches!(
                session.write_dynamic_mixer_control(send, 0.5),
                Err(DeliveryError::Rejected(_))
            ));
            session.set_dynamic_mixer_automation(send, None).unwrap();
        } else {
            session.write_dynamic_mixer_control(send, 0.5).unwrap();
        }
    }
    session.stop().unwrap();
    let mut ordinary = EngineSession::prepare_clips_with_plan(
        root.config("manual.pcm"),
        &plain,
        Some(&writer),
        2,
        None,
    )
    .unwrap();
    assert!(matches!(
        ordinary.publish_clips_revision(refresh(&ready, 330.), None),
        Err(DeliveryError::InvalidInput(_))
    ));
    ordinary.stop().unwrap();
}
