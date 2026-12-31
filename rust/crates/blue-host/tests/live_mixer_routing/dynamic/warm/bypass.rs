//! A delay muted but still processing would forget the signal during
//! the silent part of this study. A reset would lose it immediately.
use super::*;

fn wet(n: usize, intervals: &[(usize, usize)]) -> Option<f64> {
    for &(off, on) in intervals {
        let last = SMOOTH - 1;
        if (off..off + SMOOTH.next_multiple_of(BLOCK)).contains(&n) {
            return Some(1. - (n - off).min(last) as f64 / last as f64);
        }
        if (off..on).contains(&n) {
            return None;
        }
        if (on..on + SMOOTH).contains(&n) {
            return Some((n - on) as f64 / last as f64);
        }
    }
    Some(1.)
}

#[test]
fn paused_feedback_is_distinct_from_running_silently_or_resetting() {
    let moves = [(SR, Site::Return)];
    let on = END_INPUT + SR / 2;
    let intervals = [(2 * SR, on)];
    let expected = render(&moves, false, |n| wet(n, &intervals));
    let running = render(&moves, false, |n| {
        Some(wet(n, &intervals).unwrap_or_default())
    });
    let reset = render(&[(SR, Site::Return), (on, Site::Return)], true, |n| {
        wet(n, &intervals)
    });
    assert_eq!(wet(2 * SR + SMOOTH, &intervals), Some(0.));
    assert_eq!(
        wet(2 * SR + SMOOTH.next_multiple_of(BLOCK), &intervals),
        None
    );
    for lane in 0..2 {
        let i = on + SMOOTH.next_multiple_of(BLOCK);
        assert!(expected[i][lane].abs() > 0.001);
        assert!(running[i][lane].abs() < 1e-4);
        assert_eq!(reset[i][lane], 0.);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn bypass_on_a_subchannel_pauses_the_delay_through_undo_redo_and_silent_input() {
    let mut doc = study();
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id.clone(),
            level: -3.,
        },
    );
    let key = master.post[0].id.clone();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    assert_eq!(
        startup.dynamic_owners().unwrap().warm_placement(),
        Some((3, 0))
    );
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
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
            assert_eq!(state.pass_id, Some(pass));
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
        assert!((target..target + SR / 3).contains(&frame), "{receipt:?}");
        eprintln!("Subchannel delay {receipt:?}");
        frame
    };

    // Install the new parallel Send downstream of the delay, so its
    // startup gate cannot change samples entering the feedback line.
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: key.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let post = publish(&doc, SR / 2);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    let send = add_send(&mut doc, &source.id, MixerTap::Post, &room, AMOUNT);
    let before = publish(&doc, SR);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: key.clone(),
            channel: room,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let sub = publish(&doc, 3 * SR / 2);
    let moves = [
        (post, Site::Post),
        (before, Site::BeforeSend),
        (sub, Site::Return),
    ];

    let change = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    let bypass = publish(&doc, 2 * SR);
    let undo = doc.replay(&change.inverse).unwrap();
    let restored = publish(&doc, 5 * SR / 2);
    doc.replay(&undo.inverse).unwrap();
    let again = publish(&doc, 3 * SR);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
    );
    // No input for half a second. Resuming must make the *old* signal
    // audible again, even though both dry lanes have been silent.
    let resumed = publish(&doc, END_INPUT + SR / 2);
    let channels = doc.mixer_snapshot().channels;
    assert_eq!(channels[1].pre[0].id, key);
    assert_eq!(channels[0].post[0].id, send);
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();

    let intervals = [(bypass, restored), (again, resumed)];
    let expected = render(&moves, false, |n| wet(n, &intervals));
    // Exclude only topology smoothing. All four bypass ramps, both dry
    // stretches and the resumed feedback tail are checked sample by sample.
    verify_capture(&fs::read(capture).unwrap(), &moves, &expected);
}
