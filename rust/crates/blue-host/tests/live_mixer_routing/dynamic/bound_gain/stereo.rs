use super::*;

fn pair_transfer(doc: &ProjectDocument) -> blue_data::project::EffectTransfer {
    let mut donor = ProjectDocument::default();
    let xml = include_str!("../../../../../../fixtures/mixer-stereo-gain.blue");
    assert!(donor.load_xml(xml, "pair.blue", "pair").ok);
    let original = donor.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let transfer = donor.copy_effect(&original).unwrap();
    doc.detached_effect_transfer(&transfer.xml()).unwrap()
}

fn start_with_pair() -> (ProjectDocument, Capture, String) {
    let mut doc = held(false);
    let dry = level(-6.);
    let audio = Capture::start_with(&doc, dry, false, true);
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let effect = pair_transfer(&doc);
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: master,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let key = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    (doc, audio, key)
}

// The fixture deliberately serializes the right parameter first. Bind the
// knobs by code and identity, then measure each lane independently.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn separate_lanes_share_one_processor_and_restore_the_other_preview_at_adoption() {
    let (mut doc, mut audio, key) = start_with_pair();
    let dry = level(-6.);
    let knobs = doc.effect_snapshot(&key).unwrap().interface.widgets;
    let change = |index: usize, value| MixerEdit::EditEffect {
        target: key.clone(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: knobs[index].id.clone(),
                value,
            },
        }],
    };
    let levels = |l, r| [dry * l, dry * r];
    audio.adopt_stereo(&doc, "both ports", levels(0.75, 0.25));
    let install = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    let [left, right] = audio.run.confirmed_manual_gains() else {
        panic!("expected two ports")
    };
    assert_eq!(left.owner(), key);
    assert_eq!(right.owner(), key);
    assert_ne!(
        left.binding().parameter_id(),
        right.binding().parameter_id()
    );
    assert_eq!((left.amount(), right.amount()), (0.75, 0.25));
    let (left, right) = (left.clone(), right.clone());
    let mut windows = Vec::new();
    let mut listen = |audio: &mut Capture, stage, pair| {
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let start = master_windows(&mut audio.run, state.sample_frames);
        windows.push((stage, start, pair));
    };
    audio.run.write_manual_gain(&right, 0.9).unwrap();
    listen(&mut audio, "right preview", levels(0.75, 0.9));
    audio.run.write_manual_gain(&right, right.amount()).unwrap();
    listen(&mut audio, "right cancel", levels(0.75, 0.25));
    audio.run.write_manual_gain(&left, 0.125).unwrap();
    listen(&mut audio, "left preview", levels(0.125, 0.25));
    let changed = edit(&mut doc, change(2, 0.5));
    audio.adopt_stereo(&doc, "commit right", levels(0.75, 0.5));
    let adoption = audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    for old in [&left, &right] {
        assert!(matches!(
            audio.run.write_manual_gain(old, 1.),
            Err(DeliveryError::Fenced)
        ));
    }
    let disabled = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "bypass both", dry);
    assert!(audio.run.confirmed_manual_gains().is_empty());
    doc.replay(&disabled.inverse).unwrap();
    audio.adopt_stereo(&doc, "enable both", levels(0.75, 0.5));
    doc.replay(&changed.inverse).unwrap();
    audio.adopt_stereo(&doc, "undo right", levels(0.75, 0.25));
    edit(&mut doc, change(1, 0.375));
    audio.adopt_stereo(&doc, "commit left", levels(0.375, 0.25));
    let first = audio.changes[0].1;
    audio.changes.extend(windows);
    audio.verify_with(|pcm| {
        let last = RATE / 100 - 1;
        for (lane, (from, to)) in [(0.125, 0.75), (0.25, 0.5)].into_iter().enumerate() {
            let sample = |frame: usize| {
                let i = 16 + frame * 16 + lane * 8;
                f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
            };
            // Compare the first audible contribution during the 10 ms
            // native dry-to-wet admission fade, including its endpoints.
            for i in 0..=last {
                let frame = install + i;
                let reference = first + (frame - first) % (RATE / 20);
                let amount = [0.75, 0.25][lane];
                let mix = i as f64 / last as f64;
                let expected = sample(reference) * (1. + (amount - 1.) * mix);
                assert!(
                    (sample(frame) - expected).abs() < 1e-5,
                    "initial lane {lane} frame {frame}: {} vs {expected}",
                    sample(frame)
                );
            }
            for i in 0..=last {
                let frame = adoption + i;
                let reference = first + (frame - first) % (RATE / 20);
                let expected = sample(reference) * (from + (to - from) * (i as f64 / last as f64));
                assert!(
                    (sample(frame) - expected).abs() < 1e-5,
                    "stereo adoption lane {lane} frame {frame}: {} vs {expected}",
                    sample(frame)
                );
            }
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn installed_gain_crosses_a_send_without_changing_its_two_controls() {
    let (mut doc, mut audio, key) = start_with_pair();
    let dry = level(-6.);
    let send = 0.25;
    let before = [0.75, 0.25].map(|gain| (dry + send) * gain);
    let after = [0.75, 0.25].map(|gain| dry * gain + send);
    audio.adopt_stereo(&doc, "install at Master Post", [dry * 0.75, dry * 0.25]);
    let initial = audio.run.confirmed_manual_gains().to_vec();
    assert_eq!(initial.len(), 2);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let tap = add_send(&mut doc, &source, MixerTap::Pre, &room, send);
    audio.adopt_stereo(&doc, "Send into Master", before);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: key.clone(),
            channel: source,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    audio.adopt_stereo(&doc, "gain before Send", before);
    let boundary = |audio: &Capture| audio.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
    let prior = audio.run.confirmed_manual_gains()[1].clone();
    let change = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Pre,
            index: 2,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].pre[0].id, tap);
    audio.adopt_stereo(&doc, "gain after Send", after);
    let moved = boundary(&audio);
    assert!(matches!(
        audio.run.write_manual_gain(&prior, 0.9),
        Err(DeliveryError::Fenced)
    ));
    let redo = doc.replay(&change.inverse).unwrap();
    audio.adopt_stereo(&doc, "undo to before", before);
    let undone = boundary(&audio);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt_stereo(&doc, "redo to after", after);
    let redone = boundary(&audio);
    let current = audio.run.confirmed_manual_gains();
    assert_eq!(current.len(), 2);
    for (old, new) in initial.iter().zip(current) {
        assert_eq!(new.owner(), key);
        assert_eq!(old.binding(), new.binding());
        assert_eq!(old.amount(), new.amount());
    }
    let right = current[1].clone();
    for (name, value) in [("preview after move", 0.6), ("cancel after move", 0.25)] {
        audio.run.write_manual_gain(&right, value).unwrap();
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let window = master_windows(&mut audio.run, state.sample_frames);
        audio
            .changes
            .push((name, window, [after[0], dry * value + send]));
    }
    audio.verify_with(|pcm| {
        // The move uses the existing 10 ms topology correction. Check it
        // from the exact receipt, including the preceding and settled blocks.
        for (boundary, previous, next) in [
            (moved, before, after),
            (undone, after, before),
            (redone, before, after),
        ] {
            super::super::edges::verify_stereo_edges(pcm, boundary, previous, next, 0., true);
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn paste_a_stereo_gain_directly_after_an_existing_source_send() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let send = add_send(&mut doc, &source, MixerTap::Pre, &room, 0.25);
    audio.adopt(&doc, "unprocessed", dry + 0.25);
    let effect = pair_transfer(&doc);
    let paste = edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: source,
            tap: MixerTap::Pre,
            after: Some(send.clone()),
            effect,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].pre[0].id, send);
    audio.adopt_stereo(&doc, "direct paste", [dry * 0.75 + 0.25, dry * 0.25 + 0.25]);
    assert_eq!(audio.run.confirmed_manual_gains().len(), 2);
    doc.replay(&paste.inverse).unwrap();
    audio.adopt(&doc, "undo paste", dry + 0.25);
    assert!(audio.run.confirmed_manual_gains().is_empty());
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_stereo_gain_follows_source_subchannel_and_master_at_adoption() {
    let (mut doc, mut audio, key) = start_with_pair();
    let dry = level(-6.);
    let gains = [0.75, 0.25];
    let pre = 0.25;
    let post = 0.125;
    let parallel = pre + dry * post;
    let master_mix = gains.map(|gain| (dry + parallel) * gain);
    let before = gains.map(|gain| pre + dry * (1. + post) * gain);
    let after = gains.map(|gain| dry * gain + parallel);
    let room_mix = gains.map(|gain| dry + parallel * gain);
    audio.adopt_stereo(&doc, "install", gains.map(|gain| dry * gain));
    let initial = audio.run.confirmed_manual_gains().to_vec();
    assert_eq!(initial.len(), 2);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    add_send(&mut doc, &source.id, MixerTap::Pre, &room.id, pre);
    let tap = add_send(&mut doc, &source.id, MixerTap::Post, &room.id, post);
    audio.adopt_stereo(&doc, "parallel Pre and Post Sends", master_mix);
    let relocate = |channel, tap| MixerEdit::MoveEntryTo {
        target: key.clone(),
        channel,
        tap,
        index: 0,
    };
    edit(&mut doc, relocate(source.id, MixerTap::Post));
    audio.adopt_stereo(&doc, "before source Post Send", before);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].post[0].id, tap);
    audio.adopt_stereo(&doc, "after source Post Send", after);
    let stale = audio.run.confirmed_manual_gains()[1].clone();
    let moved = edit(&mut doc, relocate(room.id, MixerTap::Post));
    audio.adopt_stereo(&doc, "Subchannel Post", room_mix);
    assert!(matches!(
        audio.run.write_manual_gain(&stale, 0.9),
        Err(DeliveryError::Fenced)
    ));
    let redo = doc.replay(&moved.inverse).unwrap();
    audio.adopt_stereo(&doc, "Undo to after source Post Send", after);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt_stereo(&doc, "Redo to Subchannel", room_mix);
    edit(&mut doc, relocate(master.id, MixerTap::Pre));
    audio.adopt_stereo(&doc, "Master Pre", master_mix);
    let current = audio.run.confirmed_manual_gains();
    assert_eq!(current.len(), 2);
    for (old, new) in initial.iter().zip(current) {
        assert_eq!(new.owner(), key);
        assert_eq!(old.binding(), new.binding());
        assert_eq!(old.amount(), new.amount());
    }
    // Isolate order-only corrections from the initial install and Send gate.
    let steps = audio.changes[2..].to_vec();
    let right = current[1].clone();
    for (name, value) in [
        ("preview Master Pre", 0.6),
        ("cancel Master Pre preview", gains[1]),
    ] {
        audio.run.write_manual_gain(&right, value).unwrap();
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let window = master_windows(&mut audio.run, state.sample_frames);
        audio
            .changes
            .push((name, window, [master_mix[0], (dry + parallel) * value]));
    }
    audio.verify_with(|pcm| {
        for pair in steps.windows(2) {
            let (_, _, previous) = pair[0];
            let (_, window, next) = pair[1];
            super::super::edges::verify_stereo_edges(
                pcm,
                adoption(window),
                previous,
                next,
                0.,
                true,
            );
        }
    });
}
