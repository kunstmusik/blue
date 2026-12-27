//! The address a gesture captured must identify the same sounding owner.
use super::*;
use blue_data::project::DynamicMixerKind;
use blue_host::engine::DynamicMixerControl;

fn binding(audio: &Capture, owner: &str) -> DynamicMixerControl {
    let bindings = audio.run.confirmed_dynamic_routes().unwrap();
    bindings
        .iter()
        .find(|entry| entry.target().owner == owner)
        .unwrap()
        .clone()
}

fn sample(audio: &mut Capture, name: &'static str, scale: f64) {
    let state = audio.run.state().unwrap();
    assert_eq!(state.pass_id, Some(audio.pass));
    let start = master_windows(&mut audio.run, state.sample_frames);
    audio.changes.push((name, start, scale));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn dynamic_previews_restore_both_lanes_and_fence_reincarnated_targets() {
    let mut doc = held(false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let dry = level(-6.);
    let mut audio = Capture::start(&doc, dry, false);
    assert!(audio.run.confirmed_dynamic_routes().unwrap().is_empty());

    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    let tap = add_send(&mut doc, &source, MixerTap::Pre, &room, 0.25);
    let wet = dry + 0.25 * level(-9.);
    audio.adopt(&doc, "new Subchannel and Send", wet);
    let old_room = binding(&audio, &room);
    let old_tap = binding(&audio, &tap);

    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: tap.clone(),
        },
    );
    audio.adopt(&doc, "remove Send", dry);
    let deleted = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    audio.adopt(&doc, "remove Subchannel", dry);
    assert!(audio.run.confirmed_dynamic_routes().unwrap().is_empty());
    doc.replay(&deleted.inverse).unwrap();
    audio.adopt(&doc, "restore Subchannel", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt(&doc, "restore Send", wet);

    let revision = doc.revision();
    let fader = binding(&audio, &room);
    let send = binding(&audio, &tap);
    assert_eq!(audio.run.confirmed_dynamic_routes().unwrap().len(), 2);
    assert_eq!(fader.target().kind, DynamicMixerKind::Level);
    assert_eq!(send.target().kind, DynamicMixerKind::Send);
    for (old, new) in [(&old_room, &fader), (&old_tap, &send)] {
        assert_eq!(old.target().token, new.target().token);
        assert_eq!(old.target().owner, new.target().owner);
        assert_ne!(old.target().incarnation, new.target().incarnation);
        assert!(matches!(
            audio.run.write_dynamic_mixer_control(old, 0.),
            Err(DeliveryError::Fenced)
        ));
    }
    for (target, value) in [
        (&fader, f64::NEG_INFINITY),
        (&fader, 13.),
        (&fader, -97.),
        (&send, f64::NAN),
        (&send, 1.1),
        (&send, -0.1),
    ] {
        assert!(matches!(
            audio.run.write_dynamic_mixer_control(target, value),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    sample(&mut audio, "refused writes", wet);
    audio.run.write_dynamic_mixer_control(&fader, -3.).unwrap();
    sample(&mut audio, "preview level", dry + 0.25 * level(-3.));
    audio.run.write_dynamic_mixer_control(&send, 0.5).unwrap();
    sample(&mut audio, "preview both", dry + 0.5 * level(-3.));
    audio
        .run
        .write_dynamic_mixer_control(&fader, fader.target().amount)
        .unwrap();
    sample(&mut audio, "restore level", dry + 0.5 * level(-9.));
    audio
        .run
        .write_dynamic_mixer_control(&send, send.target().amount)
        .unwrap();
    sample(&mut audio, "restore Send", wet);
    assert_eq!(doc.revision(), revision);
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn startup_send_handle_cannot_cross_an_identical_replay() {
    let doc = held(true);
    let tap = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let gain = level(-6.) * level(-6.);
    let first = Capture::start(&doc, gain * 1.25, false);
    let old = binding(&first, &tap);
    first.verify();
    let mut second = Capture::start(&doc, gain * 1.25, false);
    let current = binding(&second, &tap);
    assert_eq!(old.target(), current.target());
    assert_eq!(second.run.confirmed_dynamic_routes().unwrap().len(), 1);
    assert!(matches!(
        second.run.write_dynamic_mixer_control(&old, 0.),
        Err(DeliveryError::Fenced)
    ));
    sample(&mut second, "foreign pass", gain * 1.25);
    second
        .run
        .write_dynamic_mixer_control(&current, 0.5)
        .unwrap();
    sample(&mut second, "current pass", gain * 1.5);
    second.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn balance_is_distinct_from_level_and_cannot_follow_a_reused_slot() {
    let xml = include_str!("../../../../../fixtures/automation-gain.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="true" panLawDb="-3">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "balance.blue", "balance").ok);
    let mut audio = Capture::start(&doc, 1., false);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mut previous: Option<DynamicMixerControl> = None;
    for i in 0..2 {
        edit(&mut doc, MixerEdit::AddSubchannel {});
        let room = doc.mixer_snapshot().channels[1].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetOutput {
                target: source.clone(),
                destination: room.clone(),
            },
        );
        audio.adopt(&doc, "center", 1.);
        let controls = audio.run.confirmed_dynamic_routes().unwrap();
        assert_eq!(controls.len(), 2);
        let find = |kind| controls.iter().find(|c| c.target().kind == kind).unwrap();
        let pan = find(DynamicMixerKind::Pan);
        let level = find(DynamicMixerKind::Level);
        assert_eq!(pan.target().amount, 0.5);
        assert_eq!(pan.target().owner, room);
        assert_eq!(level.target().owner, room);
        assert_ne!(pan.target().parameter_id, level.target().parameter_id);
        for invalid in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(pan, invalid),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        if let Some(old) = previous.replace(pan.clone()) {
            assert_eq!(old.target().token, pan.target().token);
            assert_ne!(old.target().owner, room);
            assert_ne!(old.target().incarnation, pan.target().incarnation);
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(&old, 0.),
                Err(DeliveryError::Fenced)
            ));
            sample(&mut audio, "replacement still centered", 1.);
        }
        if i == 0 {
            edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
            audio.adopt(&doc, "removed", 1.);
        }
    }
    audio.verify();
}
