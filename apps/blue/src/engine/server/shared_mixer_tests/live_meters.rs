//! Shared Score publication, retirement, and comparison with the same run's PCM.
use super::*;
use blue_host::engine::MeterWindow;

#[test]
fn a_defect_drops_peaks_without_allowing_stale_readings_to_return() {
    let (player, request) = built(&metered(MIXER), true);
    let pass = request.meters.unwrap();
    let deliver = |sequence, count, peak, unavailable| {
        let window = MeterWindow {
            sequence,
            lanes: vec![[peak; 3]; count],
        };
        publish_meters(&pass, Some(&window), unavailable, &player.log);
    };
    deliver(8, 4, 1., false);
    assert!(matches!(pass.consume(), MeterObservation::Data(frame) if frame.sequence == 8));
    deliver(9, 4, 1., false);
    // A malformed window does not claim sequence 10. Previously the desktop
    // then accepted a delayed 8 or 9 because it also forgot sequence 9.
    for (sequence, count) in [(10, 3), (8, 4), (9, 4)] {
        deliver(sequence, count, 2., false);
        assert!(matches!(
            pass.consume(),
            MeterObservation::Unavailable { .. }
        ));
    }
    // A later valid window can accompany a defect flag in the same drain.
    deliver(10, 4, 0.25, true);
    let MeterObservation::Data(frame) = pass.consume() else {
        panic!("the current window must restore metering");
    };
    assert_eq!(frame.sequence, 10);
    assert_eq!(frame.invalidated_through, 9);
    assert!(frame.lanes.iter().all(|lane| lane.max_peak == 0.25));
    // A displayed clip followed by a fault and a low reading between
    // polls carries the boundary even if another good frame follows.
    deliver(11, 4, 1.25, false);
    assert!(matches!(pass.consume(), MeterObservation::Data(frame) if frame.lanes[0].peak > 1.));
    deliver(12, 4, 0.25, true);
    deliver(13, 4, 0.125, false);
    let MeterObservation::Data(recovered) = pass.consume() else {
        panic!("the low reading must be immediately available");
    };
    assert_eq!(recovered.invalidated_through, 11);
    assert_eq!(recovered.sequence, 13);
    assert_eq!(recovered.lanes[0].max_peak, 0.25);
    let next = pass.next().unwrap();
    next.publish(&MeterWindow {
        sequence: 1,
        lanes: vec![[0.5; 3]; 4],
    })
    .unwrap();
    deliver(14, 4, 1., false);
    let MeterObservation::Data(replayed) = next.consume() else {
        panic!("a fresh pass owns its sequence");
    };
    assert_ne!(frame.pass, replayed.pass);
    assert_eq!(replayed.sequence, 1);
    assert_eq!(replayed.invalidated_through, 0);
    assert!(replayed.lanes.iter().all(|lane| lane.max_peak == 0.5));
}

fn request(player: &mut Player, doc: &ProjectDocument, capture: PathBuf) -> Request {
    player.test_capture_path = Some(capture);
    let request = play_as_workbench(player, doc, PlaybackSnapshot::for_test(doc.clone(), true));
    assert!(request.shared_writer && matches!(request.shared, Some(SharedRequest::Scheduled(..))));
    assert_eq!(
        request.meters.as_ref().unwrap().manifest(),
        "1:2:0,sub_Master"
    );
    assert!(request.capture_path.is_some());
    request
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn shared_meters_follow_held_stereo_pcm_after_stop_replay_level_and_undo() {
    let mut doc = metered(&held_note_and_e4());
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    let first = request(&mut player, &doc, dir.path().join("first.pcm"));
    player.server = Some(Run::start(first, player.generation.clone()).unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let retired = loop {
        player.poll_server();
        assert!(
            player.server.is_some() && std::time::Instant::now() < deadline,
            "{}",
            player.messages()
        );
        if let MeterObservation::Data(frame) = player.consume_meters()
            && frame.lanes[2].peak > 0.
        {
            break frame.pass;
        }
        thread::sleep(std::time::Duration::from_millis(10));
    };
    player.stop();
    assert!(matches!(player.consume_meters(), MeterObservation::Idle));

    let replay = request(&mut player, &doc, dir.path().join("replay.pcm"));
    let channels = doc.mixer_snapshot().channels;
    let mut readings = Vec::new();
    let mut action: Option<ProjectChange> = None;
    let checkpoints = [0.5, 1.5, 3.7];
    let signal = perform_stereo(&mut player, replay, |player, elapsed| {
        if readings.len() < checkpoints.len()
            && elapsed >= checkpoints[readings.len()]
            && let MeterObservation::Data(frame) = player.consume_meters()
        {
            assert_ne!(frame.pass.run, retired.run);
            assert!(
                player
                    .clear_meter_peaks(retired, &channels[1].id, &frame.layout.strips()[1].csd_key)
                    .is_none()
            );
            assert!(player.meter_matches(&frame.layout, doc.document_id(), doc.revision()));
            for (strip, channel) in frame.layout.strips().iter().zip(&channels) {
                assert_eq!(strip.strip_id, channel.id);
            }
            readings.push(frame);
        }
        if elapsed >= 0.9 && readings.len() == 1 && action.is_none() {
            let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -15.,
            });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            action = Some(change);
        } else if elapsed >= 2.
            && let Some(change) = action.take()
        {
            let undone = doc.replay(&change.inverse).unwrap();
            player.reconcile(Some((&doc, undone.inverse.live_edit().unwrap())));
        }
    });

    assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    assert_eq!(readings.len(), 3);
    for pair in readings.windows(2) {
        assert_eq!(pair[0].pass, pair[1].pass);
        assert!(pair[0].sequence < pair[1].sequence);
    }
    for (lane, pcm) in signal.iter().enumerate() {
        let baseline = tone(window(pcm, 0.4, 0.2), C4);
        assert!(baseline > 0.001);
        for ((frame, at), ratio) in readings.iter().zip(checkpoints).zip([1., gain(-12.), 1.]) {
            let samples = window(pcm, at - 0.1, 0.2);
            let peak = samples.iter().copied().map(f64::abs).fold(0., f64::max);
            let rms = (samples.iter().map(|x| x * x).sum::<f64>() / samples.len() as f64).sqrt();
            let master = frame.lanes[2 + lane];
            println!("t={at} lane={lane} PCM peak={peak} RMS={rms} Master={master:?}");
            close(tone(samples, C4) / baseline, ratio);
            close(f64::from(master.peak), peak);
            close(f64::from(master.rms), rms);
            close(
                f64::from(frame.lanes[lane].peak / readings[0].lanes[lane].peak),
                ratio,
            );
        }
        // C4 remains present across both transitions before the E4 onset.
        for block in window(pcm, 0.3, 2.1).as_chunks::<{ RATE / 50 }>().0 {
            assert!(tone(block, C4) > 0.2 * baseline);
        }
    }
}

mod routed_faders;
