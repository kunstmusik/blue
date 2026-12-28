//! Keep the original compiled knob while its processor crosses a Send.
use super::*;
use blue_data::project::BsbEdit;

fn study() -> ProjectDocument {
    // Keep the insert study's knob and parameter identities, without the
    // unrelated private UDO. The held fixture has distinct stereo lanes.
    let insert = include_str!("../../../../../fixtures/mixer-insert-study.blue");
    let post = insert.split_once(r#"<effectsChain bin="post">"#).unwrap().1;
    let (before, udo) = post.split_once("<opcodeList>").unwrap();
    let after = udo
        .split_once("</opcodeList>")
        .unwrap()
        .1
        .split_once("</effectsChain>")
        .unwrap()
        .0;
    let xml = FIXTURE.replace(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        &format!(
            r#"<effectsChain bin="pre"/><effectsChain bin="post">{before}{after}</effectsChain>"#
        ),
    );
    held_from(&xml, false)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn moving_a_bound_gain_preserves_its_writer_and_held_voice() {
    let mut doc = study();
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let key = master.post[0].id.clone();
    let dry = level(-6.);
    let gain = 0.75;
    let mut audio = Capture::start(&doc, dry * gain, false);
    let startup = &audio.startup;
    assert_eq!(
        startup.dynamic_owners().unwrap().warm_placement(),
        Some((startup.post_site, 0))
    );
    let processor = &startup.initial().processors[0];
    assert_eq!(processor.key, key);
    assert!(processor.binding.is_some() && processor.stateful.is_none());
    let control = audio
        .plan
        .controls
        .iter()
        .find(|c| c.parameter_id == "master-post-gain")
        .unwrap();
    assert_eq!(control.owner, key);
    assert!(!control.manual_locked);
    let channel = control.channel.clone();

    let relocate = |channel: String| MixerEdit::MoveEntryTo {
        target: key.clone(),
        channel,
        tap: MixerTap::Pre,
        index: 0,
    };
    edit(&mut doc, relocate(source.id.clone()));
    audio.adopt(&doc, "source Pre", dry * gain);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let send = 0.25;
    add_send(&mut doc, &source.id, MixerTap::Pre, &room, send);
    audio.adopt(&doc, "before Send", (dry + send) * gain);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Pre,
            index: 2,
        },
    );
    audio.adopt(&doc, "after Send", dry * gain + send);
    let moved = edit(&mut doc, relocate(room));
    audio.adopt(&doc, "Subchannel", dry + send * gain);
    let redo = doc.replay(&moved.inverse).unwrap();
    audio.adopt(&doc, "undo to source", dry * gain + send);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "redo to Subchannel", dry + send * gain);

    // A proposed retirement cannot surrender the writer. Restoring the
    // last confirmed rack needs no second transfer or new token.
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let now = audio.run.state().unwrap().sample_frames;
    audio.changes.push((
        "declined retirement",
        master_windows(&mut audio.run, now),
        dry + send * gain,
    ));
    doc.replay(&removed.inverse).unwrap();
    let restored = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert_eq!(restored.effect(), audio.startup.initial());
    assert!(
        audio
            .run
            .publish_current_routing_and_effect(restored, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap()
            .is_none()
    );

    let before = audio.startup.installed_controls(&audio.plan, &doc).unwrap();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget: "post-knob".into(),
                    value: 0.5,
                },
            }],
        },
    );
    let after = audio.startup.installed_controls(&audio.plan, &doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert!(update.deferred.is_none());
    let [write] = update.values.as_slice() else {
        panic!("{update:?}")
    };
    assert_eq!(write.owner, key);
    assert_eq!(write.channel, channel);
    assert_eq!(write.value, 0.5);
    audio
        .run
        .write_controls(vec![(write.channel.clone(), write.value)])
        .unwrap();
    let state = audio.run.state().unwrap();
    assert_eq!(state.pass_id, Some(audio.pass));
    audio.changes.push((
        "Subchannel knob",
        master_windows(&mut audio.run, state.sample_frames),
        dry + send * 0.5,
    ));
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_manual_gain_follows_committed_values_and_undo_in_one_pass() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let library = study();
    let original = library.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let effect = library.copy_effect(&original).unwrap();
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let paste = MixerEdit::PasteEffect {
        channel: master,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
    };
    edit(&mut doc, paste);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let widget = doc.effect_snapshot(&target).unwrap().interface.widgets[1]
        .id
        .clone();
    audio.adopt(&doc, "install", dry * 0.75);

    let change = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget,
                    value: 0.25,
                },
            }],
        },
    );
    let stale = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert!(matches!(
        audio.run.publish_current_routing_and_effect(
            stale,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(DeliveryError::Fenced)
    ));
    audio.adopt(&doc, "committed knob", dry * 0.25);
    doc.replay(&change.inverse).unwrap();
    audio.adopt(&doc, "undo knob", dry * 0.75);

    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "bypass", dry);
    doc.replay(&bypass.inverse).unwrap();
    audio.adopt(&doc, "resume", dry * 0.75);
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
    audio.adopt(&doc, "retire", dry);
    doc.replay(&removal.inverse).unwrap();
    audio.adopt(&doc, "restore", dry * 0.75);

    // Recover adoption frames from the fixed post-receipt measurement
    // windows. Compare the entire 10 ms ramp to the held stereo oscillator.
    let first = audio.changes[0].1;
    let down = audio.changes[2].1 + RATE / 20 - RATE / 8;
    let up = audio.changes[3].1 + RATE / 20 - RATE / 8;
    audio.verify_with(|pcm| {
        let last = RATE / 100 - 1;
        for lane in 0..2 {
            let sample = |frame: usize| {
                let i = 16 + frame * 16 + lane * 8;
                f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
            };
            for (start, from, to) in [(down, 0.75, 0.25), (up, 0.25, 0.75)] {
                for i in 0..=last {
                    let frame = start + i;
                    let gain = from + (to - from) * (i as f64 / last as f64);
                    let reference = first + (frame - first) % (RATE / 20);
                    let expected = sample(reference) * gain;
                    assert!(
                        (sample(frame) - expected).abs() < 1e-5,
                        "lane {lane} frame {frame}: {} vs {expected}",
                        sample(frame)
                    );
                }
            }
        }
    });
}
