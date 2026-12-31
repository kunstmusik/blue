use super::*;
use blue_data::project::ArrangementEdit;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn withdrawal_and_restore_keep_held_and_other_voices_in_their_original_strips() {
    for remove in [false, true] {
        let mut doc = sparse_project();
        let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
        let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
        let bank = doc
            .prepare_shared_orchestra_bank(&score, &engine, &routing)
            .unwrap();
        let first = bank.voice(1).unwrap();
        let root = Capture::new();
        let mut session = EngineSession::prepare_clips_with_orchestra_bank(
            root.config("owners.pcm"),
            &score,
            &engine,
            &routing,
            &bank,
            1,
            None,
        )
        .unwrap();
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
        // This second version is unfinished and must never reach Csound.
        revise(&mut doc, &first, "p5 *");
        let target = first.owner().to_opaque_id();
        let action = if remove {
            ArrangementEdit::Remove { target }
        } else {
            ArrangementEdit::SetEnabled {
                target,
                enabled: false,
            }
        };
        let off = doc
            .submit(ProjectOperation::Arrangement(doc.arrangement_patch(action)))
            .unwrap()
            .unwrap();
        let change = first.prepare_owner_change(&doc).unwrap();
        assert!(!change.active());
        let stale = Arc::new(AtomicU32::new(doc.revision() - 1));
        assert!(matches!(
            session.set_shared_orchestra_owner(change.clone(), stale),
            Err(DeliveryError::Fenced)
        ));
        let version = Arc::new(AtomicU32::new(doc.revision()));
        let (
            OrchestraApplied::Applied {
                request: off_id,
                frame: disabled,
                ..
            },
            sounding,
        ) = session.set_shared_orchestra_owner(change, version).unwrap()
        else {
            panic!("withdrawal declined")
        };
        assert_eq!(sounding, applied);
        let status = session.shared_orchestra_voice_state(1).unwrap();
        assert!(!status.active);
        assert_eq!(status.owner_request, off_id);
        assert!(session.shared_orchestra_voice_state(7).unwrap().active);
        // Trying to claim a withdrawn voice cannot start a Clip.
        let ticket = reserve(&mut session, &score, "high");
        let refused = wait(&mut session, |s| {
            s.results.into_iter().find(|r| {
                r.command_id == ticket.id()
                    && !matches!(r.code, ClipResultCode::Reserved | ClipResultCode::Ready)
            })
        });
        assert_eq!(refused.code, ClipResultCode::Rejected);
        assert_eq!(refused.reason_code, 6); // RuntimeScoreProtocol MISSING_BINDING
        let short = frame(&launch(&mut session, &score, "short"));
        state_after(&mut session, short + 10240);
        doc.replay(&off.inverse).unwrap();
        let change = first.prepare_owner_change(&doc).unwrap();
        assert!(change.active());
        let version = Arc::new(AtomicU32::new(doc.revision()));
        let (
            OrchestraApplied::Applied {
                request: on_id,
                frame: restored,
                ..
            },
            sounding,
        ) = session.set_shared_orchestra_owner(change, version).unwrap()
        else {
            panic!("restoration declined")
        };
        assert_eq!(sounding, applied);
        let status = session.shared_orchestra_voice_state(1).unwrap();
        assert!(status.active);
        assert_eq!(status.owner_request, on_id);
        let high = frame(&launch(&mut session, &score, "high"));
        assert!(start < disabled && disabled <= short && short < restored && restored <= high);
        let end = high + 6400;
        let after = state_after(&mut session, end);
        assert_eq!(after.run_token, initial.run_token);
        assert!(end - start < 3 * u64::from(RATE));
        session.stop().unwrap();

        let bytes = fs::read(root.0.join("owners.pcm")).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        let (pcm, tail) = bytes[16..].as_chunks::<16>();
        assert!(tail.is_empty());
        let wave = |frames: u64, hz: f64| {
            (std::f64::consts::TAU * hz * frames as f64 / f64::from(RATE)).sin()
        };
        for at in (start..short + 6400).chain(short + 10240..end) {
            let mut mix = 0.12 * wave(at - start, 220.);
            if at >= high {
                mix += 0.06 * wave(at - high, 540.);
            } else if (short..short + 6400).contains(&at) {
                mix += 0.12 * wave(at - short, 660.) * 10_f64.powf(-9. / 20.);
            }
            let expected = mix * 10_f64.powf(-6. / 20.);
            for lane in pcm[at as usize].as_chunks::<8>().0 {
                let actual = f64::from_le_bytes(*lane);
                assert!(
                    (actual - expected).abs() < 1e-5,
                    "remove={remove}, frame {at} at {start}/{short}/{high}: {actual} vs {expected}"
                );
            }
        }
    }
}

// The first instrument must release naturally and skip its next loop
// attack. A sustained seventh instrument distinguishes that from a stop.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_withdrawn_loop_finishes_its_held_note_and_skips_the_next_attack() {
    let xml = sparse_xml()
        .replace("15.9 220 0.12", "3.9 220 0.12")
        .replacen("<subjectiveDuration>16", "<subjectiveDuration>4", 1)
        .replace(
            "<subjectiveDuration>4</subjectiveDuration>\n          <name>High",
            "<subjectiveDuration>16</subjectiveDuration>\n          <name>High",
        )
        .replace("i1 0 3.9 440 0.12", "i7 0 15.9 440 0.12");
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "release.blue", "release");
    assert!(loaded.ok, "{loaded:?}");
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    let first = bank.voice(1).unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_orchestra_bank(
        root.config("release.pcm"),
        &score,
        &engine,
        &routing,
        &bank,
        1,
        None,
    )
    .unwrap();
    let peer = frame(&launch(&mut session, &score, "high"));
    let start = frame(&launch(&mut session, &score, "low"));
    state_after(&mut session, start + 4800);
    let edit = ArrangementEdit::SetEnabled {
        target: first.owner().to_opaque_id(),
        enabled: false,
    };
    doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
        .unwrap()
        .unwrap();
    let change = first.prepare_owner_change(&doc).unwrap();
    let (
        OrchestraApplied::Applied {
            frame: disabled, ..
        },
        _,
    ) = session
        .set_shared_orchestra_owner(change, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
    else {
        panic!("owner did not retire")
    };
    assert!(disabled < start + 24000);
    let end = start + 62000;
    state_after(&mut session, end);
    session.stop().unwrap();
    let bytes = fs::read(root.0.join("release.pcm")).unwrap();
    let (pcm, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    let wave = |at: u64, hz: f64| (std::f64::consts::TAU * hz * at as f64 / f64::from(RATE)).sin();
    // At 240 bpm the 3.9-beat note ends at sample 46,800 and
    // the next loop starts at 48,000. Omit one block on each side of note-off.
    for at in (start..start + 46736).chain(start + 46864..end) {
        let mut signal = 0.12 * wave(at - peer, 440.) * 10_f64.powf(-9. / 20.);
        if at < start + 46800 {
            signal += 0.12 * wave(at - start, 220.);
        }
        let expected = signal * 10_f64.powf(-6. / 20.);
        for lane in pcm[at as usize].as_chunks::<8>().0 {
            let actual = f64::from_le_bytes(*lane);
            assert!(
                (actual - expected).abs() < 1e-5,
                "frame {at} at {peer}/{start}: {actual} vs {expected}"
            );
        }
    }
}
