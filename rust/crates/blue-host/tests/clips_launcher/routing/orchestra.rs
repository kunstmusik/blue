//! Shared Orchestra publication is timed independently of Clip launch.
use super::*;
use blue_data::project::{InstrumentEdit, ProjectEdit};
use blue_host::engine::OrchestraApplied;

fn project() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    // The voice qualifier admits direct signal names on both buses.
    let xml = study_xml().replace(
        "blueMixerOut aTone, aTone * 0.5",
        "blueMixerOut aTone, aTone",
    );
    let result = doc.load_xml(&xml, "voice.blue", "voice");
    assert!(result.ok, "{result:?}");
    doc
}

fn edit(doc: &mut ProjectDocument, text: String) {
    let instrument = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: instrument.id,
                text,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
}

fn reserve(session: &mut EngineSession, score: &PreparedClipScore, id: &str) -> ClipTicket {
    let clip = score.clips.iter().find(|c| c.clip_id == id).unwrap();
    session
        .reserve_clips(
            &[ClipLaunch {
                track_key: clip.track_key,
                instance_id: clip.instance_id,
                entry: ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
        .unwrap()
}

fn launch(session: &mut EngineSession, score: &PreparedClipScore, id: &str) -> ClipEffect {
    let ticket = reserve(session, score, id);
    applied(session, ticket)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn explicit_apply_preserves_a_held_clip_and_changes_the_next_attack() {
    let mut doc = project();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let original = doc
        .prepare_shared_live_orchestra(&score, &plan, &routing)
        .unwrap();
    let root = Capture::new();
    let file = "apply.pcm";
    let mut session = EngineSession::prepare_clips_with_orchestra(
        root.config(file),
        &score,
        &plan,
        &routing,
        &original,
        1,
        None,
    )
    .unwrap();
    let owner = session.launch_name().to_owned();
    let low = launch(&mut session, &score, "low");
    let start = frame(&low);
    let initial = state_after(&mut session, start + 9600);

    // Advance only the launcher revision. Apply must not guess that revision
    // from either the original document or the subsequent source edit.
    let mut malformed = score.clone();
    malformed
        .clips
        .iter_mut()
        .find(|c| c.clip_id == "high")
        .unwrap()
        .events[0]
        .pfields
        .truncate(4);
    assert!(session.publish_clips_revision(malformed, None).is_err());
    assert_eq!(
        session.clips_state().unwrap().applied_wire_revision,
        initial.applied_wire_revision
    );

    use blue_data::project::{ClipsEdit, ClipsSlot};
    let update = doc.clips_patch(ClipsEdit::SetClipText {
        slot: ClipsSlot {
            scene_id: "loop".into(),
            group_id: "launcher".into(),
            track_id: "second".into(),
        },
        clip_id: "high".into(),
        text: "i1 0 3.9 460 0.12".into(),
    });
    doc.submit(ProjectOperation::Clips(update))
        .unwrap()
        .unwrap();
    // The live launcher composes the new bins onto the original session
    // base. Its wire revision is independent of document history.
    let (edited, _) = doc.prepare_clips(false, Default::default()).unwrap();
    let mut refreshed = score.clone();
    refreshed.clips = edited.clips;
    let wire = session.publish_clips_revision(refreshed, None).unwrap();
    assert!(wire > initial.applied_wire_revision);

    let bad = original.authored_body().replace(
        "aTone poscil",
        "aEnv linseg 0, 0.005, 1\naBad linseg 0, aEnv, 1\naTone poscil",
    );
    edit(&mut doc, bad);
    let requested = || Arc::new(AtomicU32::new(doc.revision()));
    let candidate = original.prepare_replacement(&doc).unwrap();
    assert!(matches!(
        session.replace_shared_orchestra(candidate, requested()),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(
        session.shared_orchestra_state().unwrap().sounding_request,
        0
    );

    edit(
        &mut doc,
        original
            .authored_body()
            .replace("p5, p4", "p5 * 0.5, p4 + 200"),
    );
    let candidate = original.prepare_replacement(&doc).unwrap();
    let stale = Arc::new(AtomicU32::new(doc.revision() - 1));
    assert!(matches!(
        session.replace_shared_orchestra(candidate.clone(), stale),
        Err(DeliveryError::Fenced)
    ));
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    let (applied, _) = session
        .replace_shared_orchestra(candidate, desired)
        .unwrap();
    let OrchestraApplied::Applied {
        frame: adopted,
        request,
        ..
    } = applied
    else {
        panic!("corrected body was not adopted");
    };
    let high = launch(&mut session, &score, "high");
    let attack = frame(&high);
    assert!(adopted >= initial.frame && adopted <= attack);
    assert_eq!(high.receipt.run_token, low.receipt.run_token);
    let end = attack + 9600;
    let after = state_after(&mut session, end);
    assert_eq!(after.applied_wire_revision, wire);
    assert_eq!(after.run_token, initial.run_token);
    assert_eq!(
        session.shared_orchestra_state().unwrap().sounding_request,
        request
    );
    assert_eq!(session.launch_name(), owner);
    assert!(end - start < 3 * u64::from(RATE), "missed held note");

    // Input must use the refreshed host revision, even after Apply.
    use blue_host::engine::{ManagedInputDisposition, ManagedInputField::Number, ManagedInputNote};
    let token = session
        .submit_managed_input(
            1,
            vec![ManagedInputNote {
                instrument: Number(1.06),
                onset_seconds: 0.,
                duration_seconds: 0.08,
                pfields: vec![Number(330.), Number(0.1)],
            }],
        )
        .unwrap()[0];
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut started = false;
    'receipts: loop {
        for receipt in session.managed_input_receipts().unwrap() {
            if receipt.token == token {
                match receipt.disposition {
                    ManagedInputDisposition::Started => started = true,
                    ManagedInputDisposition::Finished => {
                        assert!(started);
                        break 'receipts;
                    }
                    other => panic!("unexpected managed input receipt: {other:?}"),
                }
            }
        }
        assert!(Instant::now() < deadline, "managed input did not finish");
        thread::sleep(Duration::from_millis(5));
    }

    // The audition has its own program but must use the confirmed host fence.
    let mut other = ProjectDocument::default();
    assert!(
        other
            .load_xml(
                include_str!("../../../../../fixtures/scheduled-piano-roll.blue"),
                "audition.blue",
                "audition"
            )
            .ok
    );
    session
        .start_shared_audition(&other.prepare_scheduled_score().unwrap())
        .unwrap();
    assert!(session.clips_state().unwrap().audition_active);
    session.stop_shared_audition().unwrap();
    assert!(!session.clips_state().unwrap().audition_active);
    session.stop().unwrap();

    // Dry strip is unity, Master -6 dB. A one-block scheduling error
    // on either side of the adoption or attack would shift these samples.
    let bytes = fs::read(root.0.join(file)).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let (stereo, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    let tone =
        |frame: u64, hz: f64| (std::f64::consts::TAU * hz * frame as f64 / f64::from(RATE)).sin();
    for at in start..end {
        let old = 0.12 * tone(at - start, 220.);
        let new = if at < attack {
            0.
        } else {
            0.06 * tone(at - attack, 660.)
        };
        let expected = (old + new) * 10_f64.powf(-6. / 20.);
        for lane in stereo[at as usize].as_chunks::<8>().0 {
            let measured = f64::from_le_bytes(*lane);
            assert!(
                (measured - expected).abs() < 1e-5,
                "at {at}, start {start}, adoption {adopted}, attack {attack}: {measured} vs {expected}"
            );
        }
    }
}

#[test]
fn startup_rejects_a_foreign_or_revised_voice_before_spawning() {
    let mut doc = project();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let startup = doc
        .prepare_shared_live_orchestra(&score, &plan, &routing)
        .unwrap();
    let other = project();
    let (copy, candidate) = other.prepare_clips(false, Default::default()).unwrap();
    let routes = other
        .prepare_shared_mixer_routing(&copy, &candidate)
        .unwrap();
    let foreign = other
        .prepare_shared_live_orchestra(&copy, &candidate, &routes)
        .unwrap();
    edit(
        &mut doc,
        startup.authored_body().replace("p5, p4", "p5, p4 + 200"),
    );
    let edited = startup.prepare_replacement(&doc).unwrap();
    for wrong in [foreign, edited] {
        let config = EngineConfig::new(PathBuf::new(), PathBuf::new());
        assert!(matches!(
            EngineSession::prepare_clips_with_orchestra(
                config, &score, &plan, &routing, &wrong, 1, None
            ),
            Err(EngineError::InvalidInput(_))
        ));
    }
}

mod bank;
