//! A new delay starts empty, stays warm across moves, and starts empty
//! again after removal even when Undo restores the same project key.
use super::*;

type Frames = [usize; 5];

fn sites([add, moved, remove, undo, tail]: Frames) -> [(usize, Site); 5] {
    [
        (add, Site::Pre),
        (moved, Site::Post),
        (remove, Site::Post),
        (undo, Site::Post),
        (tail, Site::Pre),
    ]
}

fn reference_cold(frames: Frames) -> Vec<Pair> {
    let [add, _, remove, undo, _] = frames;
    let moves = sites(frames);
    // Compare outside the transition windows in verify_capture. The first
    // echo is 40 ms after insertion, beyond the 10 ms fade. Only retirement
    // discards the feedback line. Moving across the fader changes its input
    // and the output scale without resetting a single delayed sample.
    let mut result = render(&moves, false, |n| (add..remove).contains(&n).then_some(1.));
    let restored = render(&moves, false, |n| (n >= undo).then_some(1.));
    result[undo..].copy_from_slice(&restored[undo..]);
    result
}

#[test]
fn cold_delay_witness_distinguishes_a_reset_move_from_a_resumed_undo() {
    let frames = [SR / 2, SR, 2 * SR, 3 * SR, END_INPUT + 4 * BLOCK];
    let [add, moved, remove, undo, tail] = frames;
    let moves = sites(frames);
    let expected = reference_cold(frames);
    let active = |n| ((add..remove).contains(&n) || n >= undo).then_some(1.);
    let reset = render(&moves, true, active);
    let resumed = render(&moves, false, active);
    for lane in 0..2 {
        for frame in [moved, tail] {
            let i = frame + SMOOTH;
            assert!((expected[i][lane] - reset[i][lane]).abs() > 0.001);
        }
        let i = undo + SMOOTH;
        assert!((expected[i][lane] - resumed[i][lane]).abs() > 0.001);
        assert_eq!(expected[i][lane], input(i)[lane] * gains(Site::Post)[0]);
        assert!(expected[undo + TAP][lane] > input(undo + TAP)[lane] * gains(Site::Post)[0]);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn cold_delay_moves_with_its_tail_but_undo_after_removal_starts_fresh() {
    let mut doc = study();
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id,
            level: -3.,
        },
    );
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: master.post[0].id.clone(),
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let (_dir, config) = two_tap_config();
    let path = config.capture_path.clone().unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut audible = 0;
    let mut publish = |doc: &ProjectDocument, target: usize| {
        let candidate = doc.live_mixer_routing_update(&startup).unwrap();
        loop {
            let state = run.state().unwrap();
            assert!(state.running && Instant::now() < deadline, "{state:?}");
            if state.sample_frames >= target as u64 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let receipt = run
            .publish_current_routing_and_effect(candidate, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap()
            .unwrap();
        audible += 1;
        assert_eq!(receipt.audible_revision, audible);
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(receipt.order, 0);
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        let frame = receipt.sample_frame as usize;
        assert_eq!(frame % BLOCK, 0);
        assert!((target..target + SR / 4).contains(&frame), "{receipt:?}");
        frame
    };

    let code = include_str!("../../../../../../fixtures/live-delay.blue")
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.id,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    );
    let add = publish(&doc, SR / 2);
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let relocate = |tap| MixerEdit::MoveEntry {
        target: key.clone(),
        tap,
        index: 0,
    };
    edit(&mut doc, relocate(MixerTap::Post));
    let moved = publish(&doc, SR);
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    let remove = publish(&doc, 2 * SR);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[0].post[0].id, key);
    let undo = publish(&doc, 3 * SR);
    edit(&mut doc, relocate(MixerTap::Pre));
    let tail = publish(&doc, END_INPUT);
    let frames = [add, moved, remove, undo, tail];
    eprintln!("Cold delay receipts: {frames:?}");
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();
    verify_capture(
        &fs::read(path).unwrap(),
        &sites(frames),
        &reference_cold(frames),
    );
}
