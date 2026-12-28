//! Compare the held oscillator against each accepted gain on the same pass.
//! Capture accounts for Master gain and checks every sample on both lanes.
use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn cold_inserts_follow_source_subchannel_and_master_taps_in_send_order() {
    let mut doc = held(false);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let send = add_send(&mut doc, &source.id, MixerTap::Pre, &room, 0.25);
    audio.adopt(&doc, "parallel path", dry + 0.25);

    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Half".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let snapshot = doc.mixer_snapshot();
    let chain = &snapshot.channels[0].pre;
    assert_eq!(chain[0].id, send);
    let first = chain[1].id.clone();
    // A stale preparation must neither consume an audible revision nor
    // leave a second insert running when the current request is accepted.
    let stale = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert!(matches!(
        audio.run.publish_current_routing_and_effect(
            stale,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(DeliveryError::Fenced)
    ));
    audio.adopt(&doc, "after source Send", dry * 0.5 + 0.25);

    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: first.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    // The first insert now halves both paths and remains there throughout.
    let direct = dry * 0.5;
    let wet = 0.125;
    audio.adopt(&doc, "before source Send", direct + wet);
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let copy = doc.mixer_snapshot().channels[0].pre[1].id.clone();
    assert_ne!(copy, first);
    audio.adopt(&doc, "both before Send", (direct + wet) * 0.5);
    let place = |channel: &str, tap| MixerEdit::MoveEntryTo {
        target: copy.clone(),
        channel: channel.into(),
        tap,
        index: 0,
    };
    edit(&mut doc, place(&source.id, MixerTap::Post));
    audio.adopt(&doc, "source Post", direct * 0.5 + wet);

    // A second Pre Send makes the Subchannel taps distinguishable.
    add_send(&mut doc, &room, MixerTap::Pre, &master.id, 0.5);
    audio.adopt(&doc, "Subchannel Send", direct * 0.5 + wet * 1.5);
    edit(&mut doc, place(&room, MixerTap::Pre));
    audio.adopt(&doc, "Subchannel Pre", direct + wet * 0.75);
    edit(&mut doc, place(&room, MixerTap::Post));
    audio.adopt(&doc, "Subchannel Post", direct + wet);

    let sum = direct + wet * 1.5;
    edit(&mut doc, place(&master.id, MixerTap::Pre));
    audio.adopt(&doc, "Master Pre", sum * 0.5);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: copy.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "bypass copy only", sum);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: copy.clone(),
            enabled: true,
        },
    );
    audio.adopt(&doc, "enable copy", sum * 0.5);
    edit(&mut doc, place(&master.id, MixerTap::Post));
    audio.adopt(&doc, "Master Post", sum * 0.5);
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: copy.clone(),
        },
    );
    audio.adopt(&doc, "remove copy", sum);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(
        doc.mixer_snapshot().channels.last().unwrap().post[0].id,
        copy
    );
    audio.adopt(&doc, "Undo removal", sum * 0.5);
    audio.verify();
}

mod retirement;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn stock_pi_changes_only_the_left_master_lane_at_the_receipt() {
    check_stock_pi(held(false), std::f64::consts::PI);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn stock_pi_uses_the_startup_source_even_after_a_refused_change() {
    for value in [2., 2.5] {
        let mut doc = held(false);
        set_orchestra(&mut doc, &format!("#define M_PI #{value}#"));
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let mut reopened = ProjectDocument::default();
        assert!(reopened.load_xml(&xml, "macro.blue", "macro").ok);
        check_stock_pi(reopened, value);
    }
}

pub(super) fn set_orchestra(
    doc: &mut ProjectDocument,
    text: &str,
) -> blue_data::project::ProjectChange {
    use blue_data::project::{ProjectCodeField, ProjectOperation};
    let patch = doc.project_code_patch(ProjectCodeField::GlobalOrchestra, text.into());
    doc.submit(ProjectOperation::ProjectCode(patch))
        .unwrap()
        .unwrap()
}

fn constant(master: &str, factor: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: master.to_owned(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Stock Constant Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: format!("aout1 = ain1 * {factor}\naout2 = ain2"),
            comments: String::new(),
        }],
    }
}

fn check_stock_pi(mut doc: ProjectDocument, value: f64) {
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let rejected = edit(&mut doc, constant(&master, "$BLUE_UNPROVEN"));
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    doc.replay(&rejected.inverse).unwrap();
    let added = edit(&mut doc, constant(&master, "$M_PI"));
    audio.adopt_stereo(&doc, "insert", [dry * value, dry]);
    // Changing a dependency cannot silently reinterpret an installed gain.
    // The continuous capture below includes this unacknowledged interval.
    let altered = set_orchestra(&mut doc, "#define M_PI #3#");
    assert!(doc.live_mixer_routing_update(&audio.startup).is_err());
    let frame = audio.run.state().unwrap().sample_frames;
    master_windows(&mut audio.run, frame);
    doc.replay(&altered.inverse).unwrap();
    let removed = doc.replay(&added.inverse).unwrap();
    audio.adopt(&doc, "undo", dry);
    doc.replay(&removed.inverse).unwrap();
    audio.adopt_stereo(&doc, "redo", [dry * value, dry]);

    // Every settled window and revision is checked by Capture. Reuse the
    // original 22-cycle dry reference between those windows, including fades.
    let starts = audio.changes.iter().map(|(_, n, _)| *n).collect::<Vec<_>>();
    audio.verify_with(|pcm| {
        let period = RATE / 20;
        let reference = |n: usize, lane| sample(pcm, starts[0] + (n - starts[0]) % period, lane);
        for (i, &start) in starts.iter().enumerate() {
            let begin = if i == 0 { start } else { adoption(start) };
            let end = starts.get(i + 1).map_or(start + period, |n| adoption(*n));
            assert!(end >= begin + RATE / 100);
            for n in begin..end {
                let wet = match i {
                    0 => 0.,
                    2 => 1. - ramp(n - begin),
                    _ => ramp(n - begin),
                };
                let left = reference(n, 0) * (1. + wet * (value - 1.));
                assert!((sample(pcm, n, 0) - left).abs() < 1e-5, "left frame {n}");
                assert!(
                    (sample(pcm, n, 1) - reference(n, 1)).abs() < 1e-5,
                    "right frame {n}"
                );
            }
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn stock_pi_retains_manual_send_routing_and_master_last() {
    let mut doc = held(false);
    set_orchestra(&mut doc, "#define M_PI #2#");
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    edit(&mut doc, constant(&master.id, "$M_PI"));
    let stereo = |scale| [2. * scale, scale];
    audio.adopt_stereo(&doc, "gain", stereo(dry));
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    audio.adopt_stereo(&doc, "new Subchannel", stereo(dry));
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    audio.adopt_stereo(&doc, "level", stereo(dry));
    let target = add_send(&mut doc, &source.id, MixerTap::Pre, &room, 0.25);
    let wet = dry + 0.25 * level(-9.);
    audio.adopt_stereo(&doc, "send", stereo(wet));
    let transfer = edit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target,
            destination: master.id,
        },
    );
    audio.adopt_stereo(&doc, "direct", stereo(dry + 0.25));
    doc.replay(&transfer.inverse).unwrap();
    audio.adopt_stereo(&doc, "restore", stereo(wet));
    audio.verify();
}
