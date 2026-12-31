//! A startup echo straddles the Send, then moves onto the Subchannel.
//! A later copy hears the complete sum and starts with its own silence.
use super::*;

fn ordered_study() -> ProjectDocument {
    let mut doc = study();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (target, level) in [(room.id.clone(), -9.), (master.id.clone(), -3.)] {
        edit(&mut doc, MixerEdit::SetChannelLevel { target, level });
    }
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: master.post[0].id.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    add_send(&mut doc, &source.id, MixerTap::Post, &room.id, AMOUNT);
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Stereo trim".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                comments: String::new(),
            }],
        },
    );
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut reopened = ProjectDocument::default();
    assert!(reopened.load_xml(&xml, "ordered.blue", "ordered-study").ok);
    reopened
}

fn startup_owners(doc: &ProjectDocument) -> (String, String) {
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(source.post[1].send.as_ref().unwrap().amount, AMOUNT);
    (source.post[0].id.clone(), master.post[0].id.clone())
}

// A private timeline per installation. Apply the scalar Master fader
// before this linear echo in the reference, then the asymmetric trim.
fn copied_echo(input: &[Pair], start: usize, end: usize, output: &mut [Pair]) {
    let mut feedback = vec![[0.; 2]; end - start];
    for n in start + TAP..end {
        let i = n - start;
        for lane in 0..2 {
            let cross = if i >= TAP + BLOCK {
                feedback[i - TAP - BLOCK][1 - lane]
            } else {
                0.
            };
            let echo = input[n - TAP][lane] + 0.5 * cross;
            feedback[i][lane] = echo;
            output[n][lane] += echo;
        }
    }
}

fn expected([after, room, copy, off, on, remove, undo]: [usize; 7]) -> Vec<Pair> {
    let base = reference(
        &[
            (0, Site::BeforeSend),
            (after, Site::AfterSend),
            (room, Site::Return),
        ],
        false,
    );
    let mut output = base.clone();
    copied_echo(&base, copy, remove, &mut output);
    copied_echo(&base, undo, FRAMES, &mut output);
    for (n, pair) in output.iter_mut().enumerate() {
        if !(off..on).contains(&n) {
            pair[0] *= 0.5;
            pair[1] *= 0.25;
        }
    }
    output
}

#[test]
fn ordered_startup_owners_and_copied_feedback_are_independent() {
    let doc = ordered_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let (delay, gain) = startup_owners(&doc);
    let owners = startup.dynamic_owners().unwrap();
    assert_eq!(owners.cold_placements(), [(delay, 1, 0), (gain, 5, 0)]);
    let [first, last] = startup.initial().processors.as_slice() else {
        panic!("two owners")
    };
    assert!(first.stateful.is_some() && last.stateful.is_none());
    let [after, room, copy, off, on, remove, undo] = [1, 2, 3, 4, 5, 6, 7].map(|n| n * SR / 2);
    let pcm = expected([after, room, copy, off, on, remove, undo]);
    let base = reference(
        &[
            (0, Site::BeforeSend),
            (after, Site::AfterSend),
            (room, Site::Return),
        ],
        false,
    );
    for lane in 0..2 {
        let trim = [0.5, 0.25][lane];
        for start in [copy, undo] {
            let before = start + TAP - 1;
            assert_eq!(pcm[before][lane], base[before][lane] * trim);
            assert!((pcm[start + TAP][lane] - base[start + TAP][lane] * trim).abs() > 0.001);
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn ordered_startup_delay_moves_across_send_and_strip_with_a_fresh_copy() {
    let mut doc = ordered_study();
    let (delay, gain) = startup_owners(&doc);
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let other = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let (_dir, config) = two_tap_config();
    let path = config.capture_path.clone().unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let pass = run.state().unwrap().pass_id.unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let wait = |run: &mut EngineSession, target: usize| {
        loop {
            let state = run.state().unwrap();
            assert!(state.running && Instant::now() < deadline, "{state:?}");
            if state.sample_frames >= target as u64 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
    };
    let submit = |run: &mut EngineSession,
                  doc: &ProjectDocument,
                  layout: &blue_data::project::LiveMixerRoutingStartup| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(layout).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    // A valid edit bound to another compilation cannot authorize this
    // run. Let the old echo continue, explicitly undo, then redo here.
    wait(&mut run, SR / 4);
    let move_after = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: delay.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    assert!(matches!(
        submit(&mut run, &doc, &other),
        Err(DeliveryError::InvalidInput(_))
    ));
    wait(&mut run, SR / 2);
    let redo = doc.replay(&move_after.inverse).unwrap();
    assert!(submit(&mut run, &doc, &startup).unwrap().is_none());
    doc.replay(&redo.inverse).unwrap();
    let mut changes = Vec::new();
    let mut apply = |doc: &ProjectDocument, site: Site| {
        let target = changes.last().map_or(SR / 2, |&(frame, _)| frame + SR / 3);
        wait(&mut run, target);
        let ack = submit(&mut run, doc, &startup).unwrap().unwrap();
        assert_eq!(ack.revision, doc.revision());
        assert_eq!(ack.audible_revision, changes.len() as u64 + 1);
        assert_eq!(ack.order, 0);
        assert!(!ack.retained_rack);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        assert_eq!(run.launch_name(), launch);
        let frame = ack.sample_frame as usize;
        assert!(frame.is_multiple_of(BLOCK) && (target..END_INPUT - TAP).contains(&frame));
        changes.push((frame, site));
        frame
    };
    let after = apply(&doc, Site::AfterSend);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: delay.clone(),
            channel: room.id,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let room = apply(&doc, Site::Return);
    let effect = doc.copy_effect(&delay).unwrap();
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: master.id,
            tap: MixerTap::Pre,
            after: None,
            effect,
        },
    );
    let id = doc.mixer_snapshot().channels[2].pre[0].id.clone();
    assert_ne!(id, delay);
    let copy = apply(&doc, Site::Return);
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: gain,
            enabled: false,
        },
    );
    let off = apply(&doc, Site::Return);
    doc.replay(&bypass.inverse).unwrap();
    let on = apply(&doc, Site::Return);
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target: id.clone() });
    let remove = apply(&doc, Site::Return);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[2].pre[0].id, id);
    let undo = apply(&doc, Site::Return);
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();
    verify_capture(
        &fs::read(path).unwrap(),
        &changes,
        &expected([after, room, copy, off, on, remove, undo]),
    );
}
