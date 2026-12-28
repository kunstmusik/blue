use super::*;
use blue_data::project::{ArrangementEdit, ClipsEdit, ClipsSlot};

fn missing_binding(session: &mut EngineSession, score: &PreparedClipScore, id: &str) {
    let ticket = reserve(session, score, id);
    let refused = wait(session, |s| {
        s.results.into_iter().find(|r| {
            r.command_id == ticket.id()
                && !matches!(r.code, ClipResultCode::Reserved | ClipResultCode::Ready)
        })
    });
    assert_eq!(refused.code, ClipResultCode::Rejected);
    assert_eq!(refused.reason_code, 6); // RuntimeScoreProtocol MISSING_BINDING
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn moving_a_number_keeps_the_writer_and_rejects_departed_attacks_in_both_directions() {
    let xml = sparse_xml()
        .replace(
            "</clips>",
            r##"<scene id="spare" name="Spare" color="#abcdef">
        <clip id="fresh" groupId="launcher" trackId="second" mode="oneShot">
        <soundObject type="blue.soundObject.GenericScore">
        <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
        <name>Fresh</name><timeBehavior>2</timeBehavior><score>i1 0 1.75 440 0.12</score>
        </soundObject></clip></scene></clips>"##,
        )
        .replace("i7 0 .75 660", "i7 0 15.9 660")
        .replace(
            "<subjectiveDuration>1</subjectiveDuration>",
            "<subjectiveDuration>16</subjectiveDuration>",
        );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "move.blue", "move");
    assert!(loaded.ok, "{loaded:?}");
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_movable_shared_orchestra_bank(&score, &engine, &routing, 1, 8)
        .unwrap();
    let first = bank.voice(1).unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_orchestra_bank(
        root.config("move.pcm"),
        &score,
        &engine,
        &routing,
        &bank,
        1,
        None,
    )
    .unwrap();

    // A new literal note on the reserved number cannot enter before adoption.
    let mut early = score.clone();
    early
        .clips
        .iter_mut()
        .find(|c| c.clip_id == "fresh")
        .unwrap()
        .events[0]
        .pfields[0] = 8.;
    assert!(session.publish_clips_revision(early, None).is_err());

    let peer = frame(&launch(&mut session, &score, "short"));
    let start = frame(&launch(&mut session, &score, "low"));
    let initial = state_after(&mut session, start + 4800);
    revise(&mut doc, &first, "p5 * 0.5, p4 + 100");
    let revision = Arc::new(AtomicU32::new(doc.revision()));
    let (
        OrchestraApplied::Applied {
            request: applied, ..
        },
        _,
    ) = session
        .replace_shared_orchestra(first.prepare_replacement(&doc).unwrap(), revision)
        .unwrap()
    else {
        panic!("first body was not adopted")
    };
    // Renumber must move the confirmed sound without applying this draft.
    revise(&mut doc, &first, "p5 *");
    let edit = ArrangementEdit::Renumber {
        target: first.owner().to_opaque_id(),
        id: "8".into(),
    };
    let swapped = doc
        .submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
        .unwrap()
        .unwrap();
    let change = first.prepare_move(&doc).unwrap();
    let stale = Arc::new(AtomicU32::new(doc.revision() - 1));
    assert!(matches!(
        session.move_shared_orchestra(change.clone(), stale),
        Err(DeliveryError::Fenced)
    ));
    let version = Arc::new(AtomicU32::new(doc.revision()));
    let (
        OrchestraApplied::Applied {
            request: moved,
            frame: adopted,
            ..
        },
        sounding,
    ) = session
        .move_shared_orchestra(change.clone(), version)
        .unwrap()
    else {
        panic!("move declined")
    };
    assert_eq!(sounding, applied);
    assert!(session.shared_orchestra_voice_state(1).is_err());
    assert_eq!(
        session
            .shared_orchestra_voice_state(8)
            .unwrap()
            .owner_request,
        moved
    );
    assert_eq!(
        session
            .shared_orchestra_voice_state(7)
            .unwrap()
            .owner_request,
        0
    );
    missing_binding(&mut session, &score, "high");
    let patch = doc.clips_patch(ClipsEdit::SetClipText {
        slot: ClipsSlot {
            scene_id: "spare".into(),
            group_id: "launcher".into(),
            track_id: "second".into(),
        },
        clip_id: "fresh".into(),
        text: "i8 0 1.75 440 0.12".into(),
    });
    let changed = doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap();
    let update = first
        .prepare_moved_clip(&change, &doc, &changed.inverse)
        .unwrap();
    let mut next = score.clone();
    let bin = next
        .clips
        .iter_mut()
        .find(|bin| bin.clip_id == update.clip_id)
        .unwrap();
    assert_eq!(update.events[0].pfields[0], 8.);
    // A changed one-shot keeps its authored ID but needs a new runtime instance.
    bin.instance_id = score
        .clips
        .iter()
        .map(|clip| clip.instance_id)
        .max()
        .unwrap()
        + 1;
    bin.events = update.events;
    session.publish_clips_revision(next.clone(), None).unwrap();
    let fresh = frame(&launch(&mut session, &next, "fresh"));
    state_after(&mut session, fresh + 1536);

    doc.replay(&changed.inverse).unwrap();
    doc.replay(&swapped.inverse).unwrap();
    let change = first.prepare_move(&doc).unwrap();
    let version = Arc::new(AtomicU32::new(doc.revision()));
    let (
        OrchestraApplied::Applied {
            request: undo,
            frame: restored,
            ..
        },
        sounding,
    ) = session.move_shared_orchestra(change, version).unwrap()
    else {
        panic!("Undo declined")
    };
    assert_eq!(sounding, applied);
    assert!(session.shared_orchestra_voice_state(8).is_err());
    assert_eq!(
        session
            .shared_orchestra_voice_state(1)
            .unwrap()
            .owner_request,
        undo
    );
    assert!(start < adopted && adopted <= fresh && fresh < restored && restored < fresh + 20480);
    state_after(&mut session, fresh + 25088);
    missing_binding(&mut session, &next, "fresh");
    let high = frame(&launch(&mut session, &next, "high"));
    let end = high + 6400;
    let after = state_after(&mut session, end);
    assert_eq!(after.run_token, initial.run_token);
    assert!(end - peer < 3 * u64::from(RATE));
    session.stop().unwrap();

    let bytes = fs::read(root.0.join("move.pcm")).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let (pcm, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    let wave =
        |frames: u64, hz: f64| (std::f64::consts::TAU * hz * frames as f64 / f64::from(RATE)).sin();
    // Skip only the one-shot release boundary. Both 1 and 8 sustain
    // through withdrawal, and 7 remains on its own quieter strip.
    // At 240 bpm the 1.75-beat note lasts 21,000 nominal frames.
    // Keep checking the held pair in the gap before the restored attack.
    let release = fresh + 21_000;
    for at in (start..release - 2 * BLOCK).chain(release + 2 * BLOCK..end) {
        let mut mix =
            0.12 * wave(at - start, 220.) + 0.12 * wave(at - peer, 660.) * 10_f64.powf(-9. / 20.);
        if at >= high {
            mix += 0.06 * wave(at - high, 540.);
        } else if (fresh..release).contains(&at) {
            mix += 0.06 * wave(at - fresh, 540.);
        }
        let expected = mix * 10_f64.powf(-6. / 20.);
        for lane in pcm[at as usize].as_chunks::<8>().0 {
            let actual = f64::from_le_bytes(*lane);
            assert!(
                (actual - expected).abs() < 1e-5,
                "frame {at} at {peer}/{start}/{fresh}/{high}: {actual} vs {expected}"
            );
        }
    }
}
