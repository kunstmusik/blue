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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn paired_saved_sends_follow_seek_wrap_release_and_relaunch_from_the_first_block() {
    paired_clock(false, None);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn compiled_subchannel_and_two_sends_share_the_clock_through_refresh() {
    paired_clock(true, None);
}

fn parked_note(session: &mut EngineSession) -> u64 {
    use blue_host::engine::{ManagedInputDisposition, ManagedInputField::Number, ManagedInputNote};
    let token = session
        .submit_managed_input(
            1,
            vec![ManagedInputNote {
                instrument: Number(1.06),
                onset_seconds: 0.,
                duration_seconds: 0.12,
                pfields: vec![Number(220.), Number(0.12)],
            }],
        )
        .unwrap()[0];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut start = None;
    loop {
        for receipt in session.managed_input_receipts().unwrap() {
            assert_eq!(receipt.token, token);
            match receipt.disposition {
                ManagedInputDisposition::Started => start = receipt.frame,
                ManagedInputDisposition::Finished => return start.unwrap(),
                other => panic!("unexpected parked note receipt: {other:?}"),
            }
        }
        assert!(Instant::now() < deadline, "parked note did not finish");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn mixed_saved_sends_keep_the_post_writer_and_restore_pre_on_the_held_clip() {
    paired_clock(false, Some(MixerTap::Pre));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn mixed_saved_sends_keep_the_compiled_subchannel_level_on_its_clock() {
    paired_clock(true, Some(MixerTap::Pre));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn mixed_saved_sends_keep_pre_and_level_curves_through_manual_post_and_undo() {
    paired_clock(true, Some(MixerTap::Post));
}

fn paired_clock(with_level: bool, manual_tap: Option<MixerTap>) {
    use blue_host::engine::Curve;
    let mut doc = automated_document();
    add_path(&mut doc, MixerTap::Pre);
    let pre = doc.mixer_snapshot().channels[0].pre[0].clone();
    let id = pre.send.unwrap().parameter_id;
    apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: pre.id.clone(),
            amount: 0.625,
        },
    );
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    let sub = doc.mixer_snapshot().channels[1].id.clone();
    let level_id = doc
        .mixer_control_parameter_id(&sub, None)
        .unwrap()
        .to_owned();
    let mut edit = |change| {
        let patch = doc.automation_patch(layer.clone(), change);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
    };
    edit(AutomationEdit::Assign {
        owner: pre.id.clone(),
        id: id.clone(),
        enable: true,
    });
    edit(AutomationEdit::MovePoint {
        owner: pre.id.clone(),
        id: id.clone(),
        index: 0,
        time: 0.,
        value: 0.5,
    });
    for (index, time, value) in [(1, 1., 0.5), (2, 2., 0.25)] {
        edit(AutomationEdit::InsertPoint {
            owner: pre.id.clone(),
            id: id.clone(),
            index,
            time,
            value,
        });
    }
    if with_level {
        edit(AutomationEdit::Assign {
            owner: sub.clone(),
            id: level_id.clone(),
            enable: true,
        });
        edit(AutomationEdit::MovePoint {
            owner: sub.clone(),
            id: level_id.clone(),
            index: 0,
            time: 0.,
            value: -3.,
        });
        for (index, time, value) in [(1, 1., -3.), (2, 2., -12.)] {
            edit(AutomationEdit::InsertPoint {
                owner: sub.clone(),
                id: level_id.clone(),
                index,
                time,
                value,
            });
        }
    }
    let original = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    // Release one assignment, reopen its saved mix as a fresh owner and
    // retain the original history owner for the inverse, never the copy.
    let index = usize::from(matches!(manual_tap, Some(MixerTap::Post)));
    let released_assignment = manual_tap.map(|_| {
        let target = &original.targets()[index];
        let patch = doc.automation_patch(
            layer,
            AutomationEdit::Remove {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
            },
        );
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    });
    let mut history = doc;
    let doc = reopen(&history);
    let prepared = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    let root = Capture::new();
    let path = "pair.pcm";
    let mut session =
        EngineSession::prepare_automated_launcher(root.config(path), &prepared, 1, Some((0., 6.)))
            .unwrap();
    let level = prepared.score().saved_subchannel_level();
    assert_eq!(level.is_some(), with_level);
    if let Some(c) = level {
        assert_eq!(c.value, -6.);
        assert_eq!(c.parameter_id, level_id);
        assert!(
            session
                .write_controls(vec![(c.channel.clone(), 0.)])
                .is_err()
        );
        assert!(session.delete_automation(c.channel.clone()).is_err());
        assert!(!session.supports_shared_audition().unwrap());
    }
    let controls = session.confirmed_dynamic_routes().unwrap();
    let [first, second] = &*controls else {
        panic!("expected two Send receipts")
    };
    assert_eq!(first.target().parameter_id, id);
    assert_eq!(first.target(), &prepared.targets()[0]);
    assert_eq!(second.target(), &prepared.targets()[1]);
    assert_eq!(
        prepared.curves().len(),
        if manual_tap.is_some() { 1 } else { 2 }
    );
    let edited = &controls[index];
    let protected = &controls[1 - index];
    assert!(
        prepared
            .curves()
            .iter()
            .any(|(target, _)| target == protected.target())
    );
    let low = prepared
        .score()
        .clips
        .iter()
        .find(|c| c.clip_id == "low")
        .unwrap();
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
        let played = applied(session, ticket);
        assert_eq!(played.receipt.crossing.unwrap().beat, 0.);
        (frame(&played), played.receipt.run_token)
    };
    let before_launch = with_level.then(|| parked_note(&mut session));
    let (start, run) = launch(&mut session);
    // Both launches must cross beat two with no Score participant.
    let solo_frames = if with_level { 30_000 } else { 4800 };
    assert!(!state_after(&mut session, start + solo_frames).score_participating);
    let join = session.play_shared_score().unwrap();
    assert_eq!(applied(&mut session, join).receipt.run_token, run);
    if with_level {
        // Replacing an unused Clip must carry the same compiled writer.
        let mut next = prepared.score().clone();
        next.compiled_graph = None;
        next.clips
            .iter_mut()
            .find(|clip| clip.clip_id == "high")
            .unwrap()
            .events[0]
            .pfields[3] = 880.;
        let other = doc
            .prepare_automated_launcher(false, Default::default())
            .unwrap();
        let mut stale = next.clone();
        stale.startup = other.score().startup.clone();
        assert!(matches!(
            session.publish_clips_revision(stale, Some((0., 6.))),
            Err(DeliveryError::InvalidInput(_))
        ));
        session
            .publish_clips_revision(next, Some((0., 6.)))
            .unwrap();
    }
    let seek = session.seek_shared_score(4.).unwrap();
    let sought = frame(&applied(&mut session, seek));
    let wrap = sought + 24_000;
    let after = state_after(&mut session, wrap + 30_000);
    assert_eq!(after.run_token, run);
    assert_eq!(after.tracks[0].source, ClipSource::Clip(low.instance_id));
    assert!((after.beat - (after.frame - wrap) as f64 / 12_000.).abs() < 0.0001);

    // Only the released Send accepts manual input. The other remains
    // on the project clock, even after a rejected write.
    if manual_tap.is_none() {
        session.set_dynamic_mixer_automation(edited, None).unwrap();
    }
    let manual = if manual_tap.is_some() {
        0.875
    } else {
        edited.target().amount
    };
    session.write_dynamic_mixer_control(edited, manual).unwrap();
    assert!(matches!(
        session.write_dynamic_mixer_control(protected, 0.0),
        Err(DeliveryError::Rejected(_))
    ));
    let released = session.clips_state().unwrap().frame + 2400;
    state_after(&mut session, released + 4800);
    if let Some(change) = released_assignment {
        history.replay(&change.inverse).unwrap();
    }
    let undone = history
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert_eq!(undone.curves(), original.curves());
    assert_eq!(
        undone.curves()[index].0.parameter_id,
        edited.target().parameter_id
    );
    let curve = &undone.curves()[index].1;
    session
        .set_dynamic_mixer_automation(edited, Some(Curve::projected(curve, "-1")))
        .unwrap();
    assert!(matches!(
        session.write_dynamic_mixer_control(edited, 0.0),
        Err(DeliveryError::Rejected(_))
    ));
    let restored = session.clips_state().unwrap().frame + 2400;
    assert!(restored + 4800 < wrap + 72_000);
    state_after(&mut session, restored + 4800);
    let park = session.park_shared_score(run).unwrap();
    let quiet = frame(&applied(&mut session, park));
    state_after(&mut session, quiet + 4800);
    let after_park = with_level.then(|| parked_note(&mut session));
    let (again, new_run) = launch(&mut session);
    assert_ne!(new_run, run);
    assert!(!state_after(&mut session, again + solo_frames).score_participating);
    session.stop().unwrap();

    let bytes = fs::read(root.0.join(path)).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (pcm, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    let db = |value: f64| 10_f64.powf(value / 20.);
    let measure = |origin: u64, at: u64, pre: f64, post: f64| {
        let room = if !with_level {
            -6.
        } else if at == start || at == again || at == wrap + 2 * BLOCK {
            -3.
        } else {
            -12.
        };
        let level = 0.12 * db(-6.) * (db(-3.) + db(room) * (pre + db(-3.) * post));
        for i in at..at + 2400 {
            let phase = std::f64::consts::TAU * 220. * (i - origin) as f64 / f64::from(RATE);
            for (lane, scale) in pcm[i as usize].as_chunks::<8>().0.iter().zip([1., 0.5]) {
                let sample = f64::from_le_bytes(*lane);
                let expected = phase.sin() * level * scale;
                assert!(
                    (sample - expected).abs() < 1e-5,
                    "frame {i} from {at}: {sample} vs {expected}"
                );
            }
        }
    };
    let (early, late) = match manual_tap {
        Some(MixerTap::Pre) => ([0.625, 0.125], [0.625, 0.75]),
        Some(MixerTap::Post) => ([0.5, 0.375], [0.25, 0.375]),
        None => ([0.5, 0.125], [0.25, 0.75]),
    };
    let mut changed = late;
    changed[index] = manual;
    if let (Some(first), Some(last)) = (before_launch, after_park) {
        // Eleven periods of the isolated input voice. Input receipts locate
        // the block but do not assert oscillator phase.
        for (onset, room, pre, post) in [(first, -3., early[0], early[1]), (last, -12., 0.25, 0.75)]
        {
            let level = 0.12 * db(-6.) * (db(-3.) + db(room) * (pre + db(-3.) * post));
            let from = (onset + 2 * BLOCK) as usize;
            for (lane, scale) in [(0, 1.), (8, 0.5)] {
                let energy = pcm[from..from + 2400]
                    .iter()
                    .map(|frame| {
                        f64::from_le_bytes(frame[lane..lane + 8].try_into().unwrap()).powi(2)
                    })
                    .sum::<f64>();
                let amplitude = (energy / 1200.).sqrt();
                assert!(
                    (amplitude - level * scale).abs() < 1e-5,
                    "parked input at {onset}, lane {lane}: {amplitude} vs {}",
                    level * scale
                );
            }
        }
    }
    measure(start, start, early[0], early[1]);
    measure(start, sought + 2 * BLOCK, late[0], late[1]);
    measure(start, wrap + 2 * BLOCK, early[0], early[1]);
    measure(start, wrap + 26_000, late[0], late[1]);
    measure(start, released, changed[0], changed[1]);
    measure(start, restored, 0.25, 0.75);
    assert!(
        pcm[(quiet + 2 * BLOCK) as usize..(quiet + 4800) as usize]
            .iter()
            .all(|frame| frame
                .as_chunks::<8>()
                .0
                .iter()
                .all(|lane| f64::from_le_bytes(*lane).abs() < 1e-6))
    );
    measure(again, again, 0.5, 0.125);
    if with_level {
        measure(start, start + 26_000, late[0], late[1]);
        measure(again, again + 26_000, 0.25, 0.75);
    }
}
