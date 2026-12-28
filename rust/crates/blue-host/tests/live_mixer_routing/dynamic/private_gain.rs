//! Hold one oscillator across inserting and editing a private opcode.
//! The parallel Send distinguishes a local gain from a Master change.
use super::*;
use blue_data::project::ProjectOpcodeEdit;

fn private_effect(doc: &ProjectDocument, channel: String) -> MixerEdit {
    let mut study = ProjectDocument::default();
    let xml = include_str!("../../../../../fixtures/live-private-gain.blue");
    assert!(study.load_xml(xml, "study.blue", "private-source").ok);
    let key = study.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let effect = study.copy_effect(&key).unwrap();
    MixerEdit::PasteEffect {
        channel,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn routed_private_gain_stays_at_the_confirmed_tap_after_a_body_edit() {
    let mut doc = held(false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);

    edit(&mut doc, MixerEdit::AddSubchannel {});
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    let send = 0.25;
    add_send(&mut doc, &source, MixerTap::Pre, &bus, send);
    audio.adopt(&doc, "parallel dry paths", dry + send);

    let paste = private_effect(&doc, source.clone());
    edit(&mut doc, paste);
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    audio.adopt(&doc, "insert on source", dry * 0.5 + send);
    let change = |coefficient: &str| MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id: id.clone(),
                code: Some(format!("aValue xin\nxout aValue * {coefficient}")),
                name: None,
                inputs: None,
                out_types: None,
                comments: None,
            },
        }],
    };
    edit(&mut doc, change("0.25"));
    audio.adopt(&doc, "edit source coefficient", dry * 0.25 + send);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: target.clone(),
            channel: bus,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    audio.adopt(&doc, "move to Subchannel", dry + send * 0.25);
    let scaled = edit(&mut doc, change("0.75"));
    audio.adopt(&doc, "edit the Subchannel coefficient", dry + send * 0.75);
    let redo = doc.replay(&scaled.inverse).unwrap();
    audio.adopt(&doc, "undo the edit", dry + send * 0.25);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "redo the edit", dry + send * 0.75);
    let bad = edit(&mut doc, change("0.125 + 0.125"));
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    let measured = master_windows(&mut audio.run, frame);
    doc.replay(&bad.inverse).unwrap();
    edit(&mut doc, change("0.5"));
    audio.adopt(&doc, "recover", dry + send * 0.5);
    assert_eq!(doc.effect_opcode_state(&target).unwrap().opcodes[0].id, id);
    edit(&mut doc, change("0.0"));
    audio.adopt(&doc, "close gain", dry);
    edit(&mut doc, change("0.01"));
    audio.adopt(&doc, "open just above silence", dry + send * 0.01);
    let receipt = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    let first = audio.changes[0].1;
    audio.changes.insert(
        audio.changes.len() - 1,
        ("held after refusal", measured, [dry + send * 0.75; 2]),
    );
    audio.verify_with(|pcm| {
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        for lane in 0..2 {
            let mut peak = 0.0_f64;
            for i in 0..RATE / 100 {
                let frame = receipt + i;
                let source = sample(first + (frame - first) % (RATE / 20), lane) / dry;
                if source.abs() > 0.01 {
                    let gain = (sample(frame, lane) / source - dry) / send;
                    peak = peak.max(gain.abs());
                }
            }
            eprintln!("gain in first 10 ms on lane {lane}: {peak}");
            assert!(
                peak > 0.009 && peak <= 0.0101,
                "gain surged on lane {lane}: {peak}"
            );
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn private_gain_ramp_is_monotonic_at_twenty_four_samples_per_block() {
    // A steady input lets us check every sample, including the first one
    // after a phasor wrap. Use the actual dry reading for both stereo lanes.
    let xml = FIXTURE
        .replace("<ksmps>64</ksmps>", "<ksmps>24</ksmps>")
        .replace("aTone poscil 0.16, 440", "aTone = 0.125");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "ramp.blue", "ramp").ok);
    let mut audio = Capture::start_with(&doc, 1., false, true);
    assert_eq!(audio.run.state().unwrap().ksmps, 24);
    let first = audio.changes[0].1;
    let mut apply = |doc: &ProjectDocument| {
        let next = doc.live_mixer_routing_update(&audio.startup).unwrap();
        let receipt = audio
            .run
            .publish_current_routing_and_effect(next, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap()
            .unwrap();
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(receipt.sample_frame % 24, 0);
        master_windows(&mut audio.run, receipt.sample_frame);
        receipt.sample_frame as usize
    };
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let paste = private_effect(&doc, master);
    edit(&mut doc, paste);
    apply(&doc);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let change = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Edit {
                    id,
                    code: Some("aValue xin\nxout aValue * 0.0".into()),
                    name: None,
                    inputs: None,
                    out_types: None,
                    comments: None,
                },
            }],
        },
    );
    let down = apply(&doc);
    doc.replay(&change.inverse).unwrap();
    let up = apply(&doc);
    assert_eq!(audio.run.state().unwrap().pass_id, Some(audio.pass));
    audio.run.stop().unwrap();
    let pcm = fs::read(audio.path).unwrap();
    let last = RATE / 100 - 1;
    for lane in 0..2 {
        let sample = |frame: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        let dry = sample(first);
        assert!(dry.abs() > 0.001);
        for (frame, from, to) in [(down, 0.5, 0.), (up, 0., 0.5)] {
            let mut previous = from;
            for i in 0..=last + 24 {
                let actual = sample(frame + i) / dry;
                let expected = from + (to - from) * (i.min(last) as f64 / last as f64);
                assert!(
                    (actual - expected).abs() < 1e-6 && (actual - previous) * (to - from) >= -1e-8,
                    "lane {lane}, frame {frame}+{i}: {actual} vs {expected}"
                );
                previous = actual;
            }
        }
    }
}
