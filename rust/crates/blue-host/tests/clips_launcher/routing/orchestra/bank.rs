use super::*;

fn sparse_xml() -> String {
    study_xml()
        .replace("blueMixerOut aTone, aTone * 0.5", "blueMixerOut aTone, aTone")
        .replace("</arrangement>", r#"
    <instrumentAssignment arrangementId="7" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Seventh</name>
        <instrumentText>aHigh poscil p5, p4
blueMixerOut aHigh, aHigh</instrumentText>
      </instrument>
    </instrumentAssignment>
    </arrangement>"#)
        .replace("</tracks>", r#"<track name="Third" uniqueId="third"/></tracks>"#)
        .replace(r#"trackId="second" mode="oneShot""#, r#"trackId="third" mode="oneShot""#)
        .replace("i1 0 .75 660", "i7 0 .75 660")
        .replacen("<channel><name>1</name>", r#"<channel association="7"><name>Seventh</name><outChannel>Master</outChannel><level>-9</level><muted>false</muted><solo>false</solo>
        <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="1"><name>First</name>"#, 1)
}

fn sparse_project() -> ProjectDocument {
    let xml = sparse_xml();
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "sparse.blue", "sparse");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn revise(
    doc: &mut ProjectDocument,
    plan: &blue_data::project::SharedLiveOrchestraPlan,
    suffix: &str,
) {
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: plan.owner().to_opaque_id(),
                text: plan.authored_body().replace("p5, p4", suffix),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn sparse_bodies_keep_independent_receipts_and_reversed_strips() {
    let mut doc = sparse_project();
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    let first = bank.voice(1).unwrap();
    let seventh = bank.voice(7).unwrap();
    let root = Capture::new();
    let file = "sparse.pcm";
    let mut session = EngineSession::prepare_clips_with_orchestra_bank(
        root.config(file),
        &score,
        &engine,
        &routing,
        &bank,
        1,
        None,
    )
    .unwrap();
    let start = frame(&launch(&mut session, &score, "low"));
    state_after(&mut session, start + 4800);
    // Both instruments are edited before either is applied. Only the
    // selected one may reach the engine, even at the same project revision.
    revise(&mut doc, &first, "p5 * 0.5, p4 + 100");
    revise(&mut doc, &seventh, "p5, p4 + 200");
    let revision = doc.revision();
    let desired = Arc::new(AtomicU32::new(revision));
    let adopt = |session: &mut EngineSession,
                 plan: &blue_data::project::SharedLiveOrchestraPlan| {
        let candidate = plan.prepare_replacement(&doc).unwrap();
        let (applied, _) = session
            .replace_shared_orchestra(candidate, desired.clone())
            .unwrap();
        let OrchestraApplied::Applied { frame, request, .. } = applied else {
            panic!("unconfirmed target {}", plan.target());
        };
        (frame, request)
    };
    let (adopted7, request7) = adopt(&mut session, &seventh);
    assert_eq!(
        session
            .shared_orchestra_voice_state(1)
            .unwrap()
            .sounding_request,
        0
    );
    let short = frame(&launch(&mut session, &score, "short"));
    state_after(&mut session, short + 1536);
    let (adopted1, request1) = adopt(&mut session, &first);
    assert!(request1 > request7);
    assert!(adopted1 < short + 6400, "missed the held seventh voice");
    state_after(&mut session, short + 10240);
    let high = frame(&launch(&mut session, &score, "high"));
    state_after(&mut session, high + 6400);
    let again = frame(&launch(&mut session, &score, "short"));
    let end = again + 6400;
    state_after(&mut session, end);
    let confirmed: Vec<_> = session
        .shared_orchestra_states()
        .unwrap()
        .into_iter()
        .map(|(target, state)| (target, state.sounding_request))
        .collect();
    assert_eq!(confirmed, vec![(1, request1), (7, request7)]);
    assert!(start < adopted7 && adopted7 <= short && short < adopted1 && adopted1 <= high);
    assert!(end - start < 3 * u64::from(RATE));
    session.stop().unwrap();
    let bytes = fs::read(root.0.join(file)).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let (stereo, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    let wave = |samples: u64, hz: f64| {
        (std::f64::consts::TAU * hz * samples as f64 / f64::from(RATE)).sin()
    };
    // Omit the one-shot release boundary. Both attacks and adoptions
    // are checked from their exact frames, including the held voice.
    for at in (start..short + 6400).chain(short + 10240..end) {
        let mut sample = 0.12 * wave(at - start, 220.);
        if at >= high {
            sample += 0.06 * wave(at - high, 540.);
        }
        if at >= again {
            sample += 0.12 * wave(at - again, 860.) * 10_f64.powf(-9. / 20.);
        } else if (short..short + 6400).contains(&at) {
            sample += 0.12 * wave(at - short, 860.) * 10_f64.powf(-9. / 20.);
        }
        let expected = sample * 10_f64.powf(-6. / 20.);
        for lane in stereo[at as usize].as_chunks::<8>().0 {
            let actual = f64::from_le_bytes(*lane);
            assert!(
                (actual - expected).abs() < 1e-5,
                "frame {at} at {start}/{short}/{high}: {actual} vs {expected}"
            );
        }
    }
}

mod moves;
mod owners;
