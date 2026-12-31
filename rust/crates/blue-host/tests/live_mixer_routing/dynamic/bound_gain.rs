//! Keep the original compiled knob while its processor crosses a Send.
use super::*;
use blue_data::project::BsbEdit;

const INSERT: &str = include_str!("../../../../../fixtures/mixer-insert-study.blue");

fn study() -> ProjectDocument {
    study_with(INSERT)
}

fn study_with(insert: &str) -> ProjectDocument {
    // Keep the insert study's knob and parameter identities, without the
    // unrelated private UDO. The held fixture has distinct stereo lanes.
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
        [dry + send * gain; 2],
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
        [dry + send * 0.5; 2],
    ));
    audio.verify();
}

fn install_manual_gain(
    doc: &mut ProjectDocument,
    audio: &mut Capture,
    dry: f64,
) -> (String, String) {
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
    edit(doc, paste);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let widget = doc.effect_snapshot(&target).unwrap().interface.widgets[1]
        .id
        .clone();
    audio.adopt(doc, "install", dry * 0.75);

    (target, widget)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_manual_gain_follows_committed_values_and_undo_in_one_pass() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let (target, widget) = install_manual_gain(&mut doc, &mut audio, dry);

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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_knob_previews_cancel_and_release_without_stale_writes() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let (target, widget) = install_manual_gain(&mut doc, &mut audio, dry);
    let installed = audio.run.confirmed_manual_gain().unwrap();
    assert_eq!(installed.owner(), target);
    assert_eq!(installed.amount(), 0.75);

    // Preview writes have no graph receipt. Keep their windows separate
    // so Capture still checks the exact audible revision on each adoption.
    let mut windows = Vec::new();
    let mut listen = |audio: &mut Capture, name, gain| {
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let window = master_windows(&mut audio.run, state.sample_frames);
        windows.push((name, window, [dry * gain; 2]));
        window
    };
    audio.run.write_manual_gain(&installed, 0.25).unwrap();
    listen(&mut audio, "preview", 0.25);
    let cancel = audio.run.confirmed_manual_gain().unwrap();
    assert_eq!(cancel.amount(), 0.75);
    audio
        .run
        .write_manual_gain(&cancel, cancel.amount())
        .unwrap();
    listen(&mut audio, "cancel", 0.75);
    audio.run.write_manual_gain(&installed, 0.4).unwrap();
    listen(&mut audio, "second preview", 0.4);

    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue { widget, value: 0.3 },
            }],
        },
    );
    for value in [0.85, 0.1, 0.6, 0.4] {
        audio.run.write_manual_gain(&installed, value).unwrap();
    }
    audio.adopt(&doc, "release", dry * 0.3);
    let release = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    let committed = audio.run.confirmed_manual_gain().unwrap();
    assert_eq!(committed.amount(), 0.3);
    assert!(matches!(
        audio.run.write_manual_gain(&installed, 0.9),
        Err(DeliveryError::Fenced)
    ));
    let end = listen(&mut audio, "after stale write", 0.3) + RATE / 20;

    // A gate change advances the graph revision without changing the
    // committed scalar. Restore the confirmed value before handing off.
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    for value in [0.8, 0.2, 0.5, committed.amount()] {
        audio.run.write_manual_gain(&committed, value).unwrap();
    }
    audio.adopt(&doc, "mute source", 0.);
    assert!(matches!(
        audio.run.write_manual_gain(&committed, 0.9),
        Err(DeliveryError::Fenced)
    ));
    doc.replay(&mute.inverse).unwrap();
    audio.adopt(&doc, "unmute source", dry * 0.3);
    let active = audio.run.confirmed_manual_gain().unwrap();
    audio.run.write_manual_gain(&active, 0.5).unwrap();
    listen(&mut audio, "current handle", 0.5);

    audio
        .run
        .write_manual_gain(&active, active.amount())
        .unwrap();
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "bypass", dry);
    assert!(audio.run.confirmed_manual_gain().is_none());
    assert!(matches!(
        audio.run.write_manual_gain(&active, 0.9),
        Err(DeliveryError::Fenced)
    ));
    doc.replay(&bypass.inverse).unwrap();
    audio.adopt(&doc, "resume", dry * 0.3);
    let resumed = audio.run.confirmed_manual_gain().unwrap();
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
    audio.adopt(&doc, "remove", dry);
    assert!(audio.run.confirmed_manual_gain().is_none());
    assert!(matches!(
        audio.run.write_manual_gain(&resumed, 0.9),
        Err(DeliveryError::Fenced)
    ));
    doc.replay(&removal.inverse).unwrap();
    audio.adopt(&doc, "reinstall", dry * 0.3);
    assert!(matches!(
        audio.run.write_manual_gain(&resumed, 0.9),
        Err(DeliveryError::Fenced)
    ));
    let restored = audio.run.confirmed_manual_gain().unwrap();
    audio.run.write_manual_gain(&restored, 0.6).unwrap();
    listen(&mut audio, "restored handle", 0.6);

    // From the end of the 10 ms ramp through the stale write, neither
    // stereo lane may rebound, even for a single block between windows.
    let first = audio.changes[0].1;
    audio.changes.extend(windows);
    audio.verify_with(|pcm| {
        for frame in release + RATE / 100..end {
            let reference = first + (frame - first) % (RATE / 20);
            for lane in 0..2 {
                let sample = |index: usize| {
                    let offset = 16 + index * 16 + lane * 8;
                    f64::from_le_bytes(pcm[offset..offset + 8].try_into().unwrap())
                };
                assert!(
                    (sample(frame) - sample(reference) * 0.3).abs() < 1e-5,
                    "release rebound at frame {frame}, lane {lane}"
                );
            }
        }
    });
}

// Distinguish ownership by isolating each processor as well as measuring
// their product. Swapping two scalar gains would otherwise sound identical.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn independent_installed_copies_restore_a_sibling_preview_on_commit() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let (first, widget) = install_manual_gain(&mut doc, &mut audio, dry);
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let second = doc.mixer_snapshot().channels.last().unwrap().post[1]
        .id
        .clone();
    let copy_widget = doc.effect_snapshot(&second).unwrap().interface.widgets[1]
        .id
        .clone();
    assert_ne!(widget, copy_widget);
    audio.adopt(&doc, "duplicate", dry * 0.75 * 0.75);
    assert!(audio.run.confirmed_manual_gain().is_none());

    let change = |target: &str, id: &str, value| MixerEdit::EditEffect {
        target: target.into(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: id.into(),
                value,
            },
        }],
    };
    let bypass = |target: &str| MixerEdit::SetEntryEnabled {
        target: target.into(),
        enabled: false,
    };
    edit(&mut doc, change(&first, &widget, 0.4));
    audio.adopt(&doc, "first changes", dry * 0.4 * 0.75);

    let mut windows = Vec::new();
    let mut listen = |audio: &mut Capture, name, gain| {
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let start = master_windows(&mut audio.run, state.sample_frames);
        windows.push((name, start, [dry * gain; 2]));
    };
    let gains = audio.run.confirmed_manual_gains();
    assert_eq!(gains.len(), 2);
    let a = gains[0].clone();
    let b = gains[1].clone();
    assert_eq!((a.owner(), b.owner()), (first.as_str(), second.as_str()));
    audio.run.write_manual_gain(&a, 0.2).unwrap();
    listen(&mut audio, "first preview", 0.2 * 0.75);
    audio.run.write_manual_gain(&b, 0.6).unwrap();
    listen(&mut audio, "both previews", 0.2 * 0.6);
    let changed = edit(&mut doc, change(&second, &copy_widget, 0.5));
    audio.adopt(&doc, "restore first and commit second", dry * 0.4 * 0.5);
    for old in [&a, &b] {
        assert!(matches!(
            audio.run.write_manual_gain(old, 1.),
            Err(DeliveryError::Fenced)
        ));
    }
    let mute_first = edit(&mut doc, bypass(&first));
    audio.adopt(&doc, "second alone", dry * 0.5);
    assert_eq!(audio.run.confirmed_manual_gain().unwrap().owner(), second);
    doc.replay(&mute_first.inverse).unwrap();
    audio.adopt(&doc, "restore first", dry * 0.4 * 0.5);
    let mute_second = edit(&mut doc, bypass(&second));
    audio.adopt(&doc, "first alone", dry * 0.4);
    assert_eq!(audio.run.confirmed_manual_gain().unwrap().owner(), first);
    doc.replay(&mute_second.inverse).unwrap();
    audio.adopt(&doc, "restore second", dry * 0.4 * 0.5);
    doc.replay(&changed.inverse).unwrap();
    audio.adopt(&doc, "undo second value", dry * 0.4 * 0.75);
    let first = audio.changes[0].1;
    let (_, window, _) = audio
        .changes
        .iter()
        .find(|(name, ..)| *name == "restore first and commit second")
        .unwrap();
    let adoption = *window + RATE / 20 - RATE / 8;
    audio.changes.extend(windows);
    // Both processors retarget on the same receipt. A single block of
    // skew would be invisible in the settled windows.
    audio.verify_with(|pcm| {
        let last = RATE / 100 - 1;
        for lane in 0..2 {
            let sample = |frame: usize| {
                let i = 16 + frame * 16 + lane * 8;
                f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
            };
            for i in 0..=last {
                let frame = adoption + i;
                let reference = first + (frame - first) % (RATE / 20);
                let t = i as f64 / last as f64;
                let expected = sample(reference) * (0.2 + 0.2 * t) * (0.6 - 0.1 * t);
                assert!(
                    (sample(frame) - expected).abs() < 1e-5,
                    "sibling adoption lane {lane} frame {frame}: {} vs {expected}",
                    sample(frame)
                );
            }
        }
    });
}

mod automation;
mod stereo;
