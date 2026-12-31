//! Scripted shared-meter delivery, defects, retirement and oversized frames.
//! The harness child publishes on its PUB socket while a shared run sounds.
use super::*;
use crate::engine::ScheduledTransport;

const KEYS: [&str; 2] = ["0", "sub_Master"];

// Entries arrive in std::map order, so the values prove the mapping back
// into layout request order on the peer.
fn phase_one() -> Vec<u8> {
    entry(KEYS[1], [0.5, 0.25], [0.75, 0.5])
}

fn key_zero(rms: [f64; 2], peak: [f64; 2]) -> Vec<u8> {
    entry(KEYS[0], rms, peak)
}

fn entry(key: &str, rms: [f64; 2], peak: [f64; 2]) -> Vec<u8> {
    let mut bytes = vec![0; 64];
    bytes[..key.len()].copy_from_slice(key.as_bytes());
    for lane in rms {
        bytes.extend_from_slice(&lane.to_le_bytes());
    }
    for lane in peak {
        bytes.extend_from_slice(&lane.to_le_bytes());
    }
    bytes
}

fn frame(sequence: u32, entries: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend(entries.concat());
    bytes
}

#[derive(Default)]
pub(super) struct Script {
    publications: usize,
}

impl Script {
    /// One valid frame with the next sequence, whatever the transport does.
    pub(super) fn publish_now(&mut self, events: &Socket) {
        self.publications += 1;
        let master = phase_one();
        let payload = frame(
            self.publications as u32,
            &[master, key_zero([0.25, 0.5], [0.5, 0.75])],
        );
        events.send_parts(&[protocol::METERS_TOPIC, &payload]);
    }

    /// Publish one frame per request while the shared transport sounds.
    /// The native engine publishes nothing without meter channels, so a
    /// live Orchestra startup stays silent here.
    pub(super) fn publish(&mut self, mode: &str, playing: bool, events: &Socket) {
        if !playing {
            return;
        }
        self.publications += 1;
        let sequence = self.publications as u32;
        // Phase two proves that later frames keep advancing the readings.
        let second = self.publications > 8;
        let values = if second {
            ([0.6, 0.5], [0.9, 0.9])
        } else {
            ([0.25, 0.5], [0.5, 0.75])
        };
        let master = if second {
            entry(KEYS[1], [0.5, 0.6], [0.9, 0.9])
        } else {
            phase_one()
        };
        let payload = match mode {
            "meters-large" => frame(
                sequence,
                &[
                    key_zero([0.25, 0.5], [0.5, 0.75]),
                    entry("aux", [0.2, 0.4], [0.4, 0.6]),
                    entry(KEYS[1], [0.5, 0.25], [0.75, 0.5]),
                ],
            ),
            "meters-defective" => {
                let mut payload = frame(sequence, &[master, key_zero(values.0, values.1)]);
                if self.publications > 6 && self.publications.is_multiple_of(3) {
                    payload.push(0);
                }
                payload
            }
            "meters-valid" | "meters-park" => {
                frame(sequence, &[master, key_zero(values.0, values.1)])
            }
            _ => return,
        };
        events.send_parts(&[protocol::METERS_TOPIC, &payload]);
    }
}

/// One ORCHESTRA_REVISION_STATUS receipt for the live Orchestra admission.
/// `score` is the published Score revision the native receipt echoes.
pub(super) fn orchestra_status(payload: &[u8], score: u64) -> Vec<u8> {
    assert_eq!(payload[0], 2);
    let mut out = vec![2];
    out.extend_from_slice(&payload[1..17]);
    for value in [0_u64, 0, 0, score, 0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0_u32; 6] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.push(1); // Outcome::Ready
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.push(0); // No failure
    out
}

fn scheduled_config(private: &Private, mode: &str, manifest: &str) -> EngineConfig {
    let (mut config, _) = scripted(private, mode);
    config.shared_meters = Some(manifest.into());
    config
}

const PHASE_ONE: [[f32; 3]; 4] = [
    [0.25, 0.5, 0.5],
    [0.5, 0.75, 0.75],
    [0.5, 0.75, 0.75],
    [0.25, 0.5, 0.5],
];
const PHASE_TWO: [[f32; 3]; 4] = [
    [0.6, 0.9, 0.9],
    [0.5, 0.9, 0.9],
    [0.5, 0.9, 0.9],
    [0.6, 0.9, 0.9],
];

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn scheduled_frames_reach_state_in_layout_order() {
    let private = Private::new().unwrap();
    let (_, initial) = pause_audition::scheduled_score();
    let config = scheduled_config(&private, "meters-valid", "1:2:0,sub_Master");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    let first = loop {
        assert!(Instant::now() < deadline, "shared meters never arrived");
        let state = session.scheduled_state().unwrap();
        if let Some(window) = state.meters {
            assert!(!state.meters_unavailable);
            break window;
        }
        thread::sleep(TICK);
    };
    assert_eq!(first.lanes.len(), 4);
    assert!(
        first.lanes[..] == PHASE_ONE || first.lanes[..] == PHASE_TWO,
        "{:?}",
        first.lanes
    );
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        assert!(Instant::now() < deadline, "shared meters stopped advancing");
        let state = session.scheduled_state().unwrap();
        // Frames published before phase two keep reporting phase one.
        if let Some(window) = state.meters
            && window.lanes[..] == PHASE_TWO
        {
            break;
        }
        thread::sleep(TICK);
    }
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Playing);
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_defective_frame_marks_unavailability_without_ending_playback() {
    let private = Private::new().unwrap();
    let (_, initial) = pause_audition::scheduled_score();
    let config = scheduled_config(&private, "meters-defective", "1:2:0,sub_Master");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        assert!(Instant::now() < deadline, "no defective frame was observed");
        let state = session.scheduled_state().unwrap();
        if state.meters_unavailable {
            break;
        }
        thread::sleep(TICK);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        assert!(Instant::now() < deadline, "readings never recovered");
        let state = session.scheduled_state().unwrap();
        if state.meters.is_some() && !state.meters_unavailable {
            break;
        }
        thread::sleep(TICK);
    }
    // Playback keeps reporting state and stops cleanly after every defect.
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Playing);
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn park_retires_readings() {
    let private = Private::new().unwrap();
    // Parking a Score needs a session that carries the Score.
    let (_, score) = pause_audition::scheduled_score();
    let clips: blue_data::project::PreparedClipScore = score.into();
    let config = scheduled_config(&private, "meters-park", "1:2:0,sub_Master");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    session.play_shared_score().unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        assert!(Instant::now() < deadline, "shared meters never arrived");
        let state = session.clips_state().unwrap();
        if state.meters.is_some() {
            assert!(!state.meters_unavailable);
            break;
        }
        thread::sleep(TICK);
    }
    let run = session.clips_state().unwrap().run_token;
    session.park_shared_score(run).unwrap();
    let parked = session.clips_state().unwrap();
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    assert!(!parked.score_participating);
    assert!(parked.meters.is_none());
    assert!(!parked.meters_unavailable);
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn frames_queued_before_an_acknowledged_transition_are_never_reported() {
    let private = Private::new().unwrap();
    let (_, score) = pause_audition::scheduled_score();
    let clips: blue_data::project::PreparedClipScore = score.into();
    let config = scheduled_config(&private, "meters-transition", "1:2:0,sub_Master");
    let trace = private.dir.join("meters-transition");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    let quiet = |session: &mut EngineSession| {
        for _ in 0..5 {
            let state = session.clips_state().unwrap();
            assert!(state.meters.is_none(), "a queued frame was reported");
            assert!(!state.meters_unavailable);
            thread::sleep(TICK);
        }
    };

    session.play_shared_score().unwrap();
    let run = session.clips_state().unwrap().run_token;
    session.park_shared_score(run).unwrap();
    quiet(&mut session);

    session.play_shared_score().unwrap();
    quiet(&mut session);
    session
        .stop_all_clips(crate::engine::ClipGrid::Immediate)
        .unwrap();
    quiet(&mut session);

    // A frame sent after the transition is reported, so the parked session is
    // powered and only the drain kept the earlier frames out.
    fs::write(trace.with_extension("publish"), []).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while session.clips_state().unwrap().meters.is_none() {
        assert!(Instant::now() < deadline, "later frames never arrived");
        thread::sleep(TICK);
    }
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_new_run_on_a_powered_session_discards_frames_still_in_transit() {
    let private = Private::new().unwrap();
    let (_, score) = pause_audition::scheduled_score();
    let clips: blue_data::project::PreparedClipScore = score.into();
    let config = scheduled_config(&private, "meters-transition", "1:2:0,sub_Master");
    let trace = private.dir.join("meters-transition");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    session.play_shared_score().unwrap();
    let run = session.clips_state().unwrap().run_token;

    // Written whole before the peer can see it.
    let end = trace.with_extension("end");
    fs::write(&end, clips.end_beat.to_string()).unwrap();
    fs::rename(end, trace.with_extension("complete")).unwrap();
    let completed = session.clips_state().unwrap();
    assert_eq!(completed.run_token, run + 1);
    assert_eq!(completed.transport, ScheduledTransport::Parked);
    assert!(completed.meters.is_none());
    for _ in 0..10 {
        let state = session.clips_state().unwrap();
        assert!(state.meters.is_none(), "a trailing frame was reported");
        assert!(!state.meters_unavailable);
        thread::sleep(TICK);
    }

    fs::write(trace.with_extension("publish"), []).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while session.clips_state().unwrap().meters.is_none() {
        assert!(Instant::now() < deadline, "later frames never arrived");
        thread::sleep(TICK);
    }
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn an_unmetered_live_orchestra_starts_with_a_layout_and_reports_no_readings() {
    let private = Private::new().unwrap();
    let (document, _) = pause_audition::scheduled_score();
    let plan = document.prepare_live_orchestra().unwrap();
    let config = scheduled_config(&private, "meters-orchestra", "1:2:0,sub_Master");
    let mut session = EngineSession::start_live_orchestra(config, &plan, 1).unwrap();
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Playing);
    assert!(state.meters.is_none());
    assert!(!state.meters_unavailable);
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_frame_larger_than_the_first_buffer_is_retired_and_later_frames_arrive() {
    let private = Private::new().unwrap();
    let (_, initial) = pause_audition::scheduled_score();
    let config = scheduled_config(&private, "meters-large", "1:2:0,aux,sub_Master");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut unavailable = false;
    let first = loop {
        assert!(Instant::now() < deadline, "shared meters never arrived");
        let state = session.scheduled_state().unwrap();
        unavailable |= state.meters_unavailable;
        if let Some(window) = state.meters {
            break window;
        }
        thread::sleep(TICK);
    };
    // The first delivered frame exceeded the small initial buffer, so its
    // readings were retired before any complete frame could be reported.
    assert!(unavailable, "the oversized frame was never retired");
    assert_eq!(
        first.lanes,
        [
            [0.25f32, 0.5, 0.5],
            [0.5, 0.75, 0.75],
            [0.2, 0.4, 0.4],
            [0.4, 0.6, 0.6],
            [0.5, 0.75, 0.75],
            [0.25, 0.5, 0.5],
        ]
    );
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Playing);
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}
