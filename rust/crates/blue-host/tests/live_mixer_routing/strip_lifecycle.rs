//! A held left tone and a right attack two seconds later in an ordinary
//! routed Score. Both are addressed to the number the assignment started on.
use super::super::*;
use blue_data::project::{ArrangementEdit, ProjectChange, ProjectOperation};
use std::{
    thread,
    time::{Duration, Instant},
};

const SR: usize = 48_000;
const ATTACK: usize = 2 * SR;

fn project() -> ProjectDocument {
    let mut xml = STUDY
        .replace("44100", "48000")
        .replace("aTone poscil 0.16, 440\nblueMixerOut aTone, aTone * 0.5",
            "aHeld poscil p4, 448\naLater poscil p5, 712\nblueMixerOut aHeld, aLater")
        .replace("i1 0 6", "i1 0 6 0.125 0\ni1 2 4 0 0.0625")
        .replace("<channel>\n      <name>Master</name>",
            r#"<channelList list="subChannels"><channel><name>Room</name><outChannel>Master</outChannel></channel></channelList><channel><name>Master</name>"#)
        .replace("<level>-6</level>", "<level>0</level>");
    let start = xml.find("<parameter ").unwrap();
    let end = xml.find("</parameter>").unwrap() + "</parameter>".len();
    xml.replace_range(start..end, "");
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "held.blue", "held");
    assert!(report.ok, "{report:?}");
    doc
}

fn wait(run: &mut EngineSession, frame: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = run.state().unwrap();
        assert!(state.running && Instant::now() < deadline, "{state:?}");
        if state.sample_frames >= frame as u64 {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn arrangement(doc: &mut ProjectDocument, op: ArrangementEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(op)))
        .unwrap()
        .unwrap()
}

fn source(doc: &ProjectDocument) -> String {
    doc.mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap()
}

fn mute(doc: &mut ProjectDocument) -> ProjectChange {
    let target = source(doc);
    edit(
        doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    )
}

fn verify(bytes: &[u8], muted: usize, restored: usize) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let sample = |frame: usize, lane: usize| {
        let offset = 16 + frame * 16 + lane * 8;
        f64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
    };
    // Compare phase against absolute Score time. An RMS-only assertion can
    // pass when the held voice starts over with the same level.
    for (lane, hz, amplitude, onset) in [(0, 448., 0.125, 0), (1, 712., 0.0625, ATTACK)] {
        for frame in (0..muted).chain(restored + SR / 20..restored + SR / 8) {
            let expected = if frame < onset {
                0.
            } else {
                amplitude * (std::f64::consts::TAU * hz * (frame - onset) as f64 / SR as f64).sin()
            };
            let value = sample(frame, lane);
            assert!(
                (value - expected).abs() < 0.0001,
                "lane {lane}, frame {frame}: {value} vs {expected}"
            );
        }
        assert!(restored > muted + SR / 20);
        for frame in muted + SR / 20..restored {
            assert!(
                sample(frame, lane).abs() < 1e-8,
                "stale gate at {frame}:{lane}"
            );
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn routed_strip_lifecycle_keeps_held_and_later_score_notes_on_the_compiled_owner() {
    for action in ["renumber", "disable", "remove"] {
        let (_dir, config) = two_tap_config();
        let capture = config.capture_path.clone().unwrap();
        let mut doc = project();
        let instrument = doc.instrument_targets()[0].id.clone();
        let original = source(&doc);
        let xml = doc.project().unwrap().save_xml();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
        let pass = run.state().unwrap().pass_id.unwrap();
        let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
            run.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
        };
        wait(&mut run, SR / 4);
        let target = instrument.clone();
        let change = match action {
            "renumber" => ArrangementEdit::Renumber {
                target,
                id: "7".into(),
            },
            "disable" => ArrangementEdit::SetEnabled {
                target,
                enabled: false,
            },
            _ => ArrangementEdit::Remove { target },
        };
        let mut history = vec![arrangement(&mut doc, change)];
        assert!(startup.assignment_layout_changed(&doc));
        assert!(publish(&mut run, &doc).is_none());
        if action == "remove" {
            history.push(arrangement(
                &mut doc,
                ArrangementEdit::AddAt { id: "1".into() },
            ));
            assert_ne!(source(&doc), original);
            assert_ne!(doc.instrument_targets()[0].id, instrument);
            assert!(startup.assignment_layout_changed(&doc));
            history.push(mute(&mut doc));
            assert!(publish(&mut run, &doc).is_none());
        } else {
            assert_eq!(source(&doc), original);
        }
        assert!(run.state().unwrap().sample_frames < ATTACK as u64);
        wait(&mut run, ATTACK + SR / 4);
        while let Some(change) = history.pop() {
            doc.replay(&change.inverse).unwrap();
            assert!(publish(&mut run, &doc).is_none());
        }
        assert_eq!(source(&doc), original);
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        assert!(!startup.assignment_layout_changed(&doc));
        let gate = mute(&mut doc);
        let off = publish(&mut run, &doc).unwrap();
        assert_eq!(off.audible_revision, 1);
        wait(&mut run, off.sample_frame as usize + SR / 8);
        doc.replay(&gate.inverse).unwrap();
        let on = publish(&mut run, &doc).unwrap();
        assert_eq!(on.audible_revision, 2);
        wait(&mut run, on.sample_frame as usize + SR / 4);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        run.stop().unwrap();
        verify(
            &fs::read(capture).unwrap(),
            off.sample_frame as usize,
            on.sample_frame as usize,
        );
    }
}
