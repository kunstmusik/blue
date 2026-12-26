//! Real shared launcher PCM and control evidence through a paced null sink.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use blue_data::project::{
    PreparedClip, PreparedClipEvent, PreparedClipScore, ProjectDocument, ScheduledTempoPoint,
};
use blue_host::engine::{
    ClipChange, ClipEffect, ClipEntry, ClipGrid, ClipLaunch, ClipResultCode, ClipSessionState,
    ClipSource, ClipTicket, DeliveryError, EngineConfig, EngineSession, ScheduledTransport,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RATE: u32 = 48_000;
const BLOCK: u64 = 64;

fn graph() -> PreparedClipScore {
    let xml = include_str!("fixtures/clips-launcher.blue");
    let mut doc = ProjectDocument::default();
    let load = doc.load_xml(xml, "launcher.blue", "launcher");
    assert!(load.ok, "{load:?}");
    let startup = doc.to_runtime_score_csd(true).unwrap().startup;
    // Host-only coverage for the wire graph and real shared transport.
    // Project-to-event compilation and stable wire keys are covered in blue-data.
    let clip = |id: &str, instance, track, length, duration, frequency, looping| PreparedClip {
        clip_id: id.into(),
        instance_id: instance,
        track_key: track,
        length_beats: length,
        looping,
        events: vec![PreparedClipEvent {
            key: instance,
            source_order: 0,
            start_beat: 0.,
            end_beat: duration,
            pfields: vec![1., 0., duration, frequency, 0.12],
        }],
    };
    PreparedClipScore {
        document: "launcher".into(),
        revision: 7,
        startup,
        tempo: vec![ScheduledTempoPoint {
            beat: 0.,
            bpm: 240.,
            linear: false,
        }],
        tracks: vec![1, 2],
        clips: vec![
            clip("low", 10, 1, 4., 3.9, 220., true),
            clip("high", 11, 2, 4., 3.9, 440., true),
            clip("short", 12, 2, 1., 0.75, 660., false),
        ],
        events: vec![],
        score_track_keys: vec![],
        start_beat: 0.,
        end_beat: 0.,
        bounded: false,
        tail_seconds: 0.,
        grid: vec![(0., 4.)],
        compiled_graph: None,
    }
}

struct Capture(PathBuf);
impl Capture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = env::temp_dir().join(format!("blue-clips-{}-{nonce}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn config(&self, name: &str) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = Some(self.0.join(name));
        config.paced_capture = true;
        config
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait<T>(session: &mut EngineSession, mut ready: impl FnMut(ClipSessionState) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let state = session.clips_state().unwrap();
        if let Some(value) = ready(state) {
            return value;
        }
        assert!(Instant::now() < deadline, "missing launcher evidence");
        thread::sleep(Duration::from_millis(10));
    }
}

fn applied(session: &mut EngineSession, ticket: ClipTicket) -> ClipEffect {
    wait(session, |state| {
        state
            .effects
            .into_iter()
            .find(|effect| effect.receipt.command_id == ticket.id())
    })
}

fn frame(effect: &ClipEffect) -> u64 {
    assert_eq!(effect.receipt.code, ClipResultCode::Applied);
    effect.receipt.frame_order.unwrap().0
}

fn state_after(session: &mut EngineSession, frame: u64) -> ClipSessionState {
    wait(session, |state| (state.frame >= frame).then_some(state))
}

fn mono(path: &Path) -> Vec<f64> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    bytes[16..]
        .chunks_exact(16)
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect()
}

fn gain(pcm: &[f64], first: u64, frequency: f64) -> f64 {
    gain_over(pcm, first, frequency, RATE as usize / 20)
}

fn gain_over(pcm: &[f64], first: u64, frequency: f64, count: usize) -> f64 {
    let first = first as usize;
    let (real, imag) = pcm[first..first + count].iter().enumerate().fold(
        (0., 0.),
        |(real, imag), (index, sample)| {
            let angle = std::f64::consts::TAU * frequency * index as f64 / f64::from(RATE);
            (real + sample * angle.cos(), imag + sample * angle.sin())
        },
    );
    2. * real.hypot(imag) / count as f64
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn cancelling_one_track_of_stop_all_preserves_the_other_stop() {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("fixtures/clips-launcher.blue"),
            "launcher.blue",
            "launcher"
        )
        .ok
    );
    let graph = doc.prepare_clip_score().unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips(root.config("partial.pcm"), &graph, 4).unwrap();
    let launches = graph
        .clips
        .iter()
        .take(2)
        .map(|clip| ClipLaunch {
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            entry: ClipEntry::FromStart,
        })
        .collect::<Vec<_>>();
    let play = session
        .reserve_clips(&launches, ClipGrid::Immediate, true)
        .unwrap();
    applied(&mut session, play);
    let stop = session.stop_all_clips(ClipGrid::Bar).unwrap();
    wait(&mut session, |s| {
        s.tracks
            .iter()
            .all(|t| t.pending.is_some_and(|p| p.command_id == stop.id()))
            .then_some(())
    });
    let cancel = session.cancel_clip_track(&stop, 1).unwrap();
    wait(&mut session, |s| {
        s.results
            .iter()
            .any(|r| r.command_id == cancel.id() && r.code == ClipResultCode::Cancelled)
            .then_some(())
    });
    let stopped = applied(&mut session, stop);
    let state = state_after(&mut session, frame(&stopped) + BLOCK * 3);
    assert_eq!(
        state.tracks[0].source,
        ClipSource::Clip(launches[0].instance_id)
    );
    assert_eq!(state.tracks[1].source, ClipSource::Stopped);
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn launcher_replacing_one_pending_track_keeps_the_rest_of_the_scene() {
    let graph = graph();
    let root = Capture::new();
    let mut session =
        EngineSession::prepare_clips(root.config("superseded.pcm"), &graph, 3).unwrap();
    let launch = |track_key, instance_id| ClipLaunch {
        track_key,
        instance_id,
        entry: ClipEntry::FromStart,
    };
    let cold = session
        .reserve_clips(&[launch(1, 10)], ClipGrid::Immediate, true)
        .unwrap();
    let _ = frame(&applied(&mut session, cold));
    let changes = [
        ClipChange {
            track_key: 1,
            source: ClipSource::Stopped,
            entry: ClipEntry::FromStart,
        },
        ClipChange {
            track_key: 2,
            source: ClipSource::Clip(11),
            entry: ClipEntry::FromStart,
        },
    ];
    let scene = session
        .reserve_clip_changes(&changes, ClipGrid::Bar, false)
        .unwrap();
    let pending = |state: &ClipSessionState, index: usize, id: u64| {
        state.tracks[index]
            .pending
            .is_some_and(|pending| pending.command_id == id)
    };
    wait(&mut session, |state| {
        (pending(&state, 0, scene.id()) && pending(&state, 1, scene.id())).then_some(())
    });

    let replacement = session
        .reserve_clips(&[launch(2, 12)], ClipGrid::Bar, true)
        .unwrap();
    assert_eq!(replacement.crossing(), scene.crossing());
    wait(&mut session, |state| {
        (pending(&state, 0, scene.id()) && pending(&state, 1, replacement.id())).then_some(())
    });
    let _ = session.ready_clips(&scene).unwrap();
    let (mut survived, mut adopted) = (None, None);
    let (survived, adopted) = wait(&mut session, |state| {
        for effect in state.effects {
            match effect.receipt.command_id {
                id if id == scene.id() => survived = Some(effect),
                id if id == replacement.id() => adopted = Some(effect),
                _ => {}
            }
        }
        survived.clone().zip(adopted.clone())
    });
    let switched = frame(&survived);
    assert_eq!(switched, frame(&adopted));
    let members = |effect: &ClipEffect| {
        effect
            .receipt
            .members
            .iter()
            .map(|member| (member.track_key, member.source))
            .collect::<Vec<_>>()
    };
    assert_eq!(members(&survived), [(1, ClipSource::Stopped)]);
    assert_eq!(members(&adopted), [(2, ClipSource::Clip(12))]);
    let _ = state_after(&mut session, switched + u64::from(RATE / 10));
    session.stop().unwrap();
    let pcm = mono(&root.0.join("superseded.pcm"));
    assert!(gain(&pcm, switched + BLOCK * 2, 660.) > 0.11);
    assert!(gain(&pcm, switched + BLOCK * 2, 220.) < 0.005);
    assert!(gain(&pcm, switched + BLOCK * 2, 440.) < 0.005);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn launcher_real_quantized_scene_cancel_one_shot_stop_and_replay() {
    let graph = graph();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips(root.config("first.pcm"), &graph, 1).unwrap();
    let owner = session.launch_name().to_owned();
    let parked = session.clips_state().unwrap();
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    assert_eq!(parked.run_token, 0);
    let launch = |track_key, instance_id| ClipLaunch {
        track_key,
        instance_id,
        entry: ClipEntry::FromStart,
    };
    assert!(matches!(
        session.reserve_clips(&[launch(2, 10)], ClipGrid::Immediate, true),
        Err(DeliveryError::InvalidInput(_))
    ));
    let cold = session
        .reserve_clips(&[launch(1, 10)], ClipGrid::Immediate, true)
        .unwrap();
    assert_eq!(cold.run_token(), 0);
    let cold_effect = applied(&mut session, cold);
    let start = frame(&cold_effect);
    assert_eq!(cold_effect.receipt.run_token, 1);
    assert_eq!(cold_effect.receipt.members[0].source, ClipSource::Clip(10));

    let reserve = session
        .reserve_clips(&[launch(2, 11)], ClipGrid::Bar, false)
        .unwrap();
    let boundary = reserve.crossing().unwrap();
    assert_eq!(boundary.beat, 4.);
    assert_eq!(boundary.frame - start, u64::from(RATE));
    wait(&mut session, |state| {
        state.tracks.iter().find_map(|track| {
            track
                .pending
                .filter(|pending| pending.command_id == reserve.id())
        })
    });
    let cancel = session.cancel_clips(&reserve).unwrap();
    wait(&mut session, |state| {
        state.results.iter().find_map(|proof| {
            (proof.command_id == cancel.id() && proof.code == ClipResultCode::Cancelled)
                .then_some(())
        })
    });
    let after_cancel = state_after(&mut session, boundary.frame + u64::from(RATE / 20));
    assert_eq!(after_cancel.tracks[0].source, ClipSource::Clip(10));
    assert_eq!(after_cancel.tracks[1].source, ClipSource::Score);
    assert!(after_cancel.tracks[1].pending.is_none());

    let changes = [
        ClipChange {
            track_key: 1,
            source: ClipSource::Stopped,
            entry: ClipEntry::FromStart,
        },
        ClipChange {
            track_key: 2,
            source: ClipSource::Clip(11),
            entry: ClipEntry::FromStart,
        },
    ];
    let ready = session
        .reserve_clip_changes(&changes, ClipGrid::Bar, false)
        .unwrap();
    let scheduled = ready.crossing().unwrap();
    assert_eq!(scheduled.beat, 8.);
    wait(&mut session, |state| {
        state.tracks[1]
            .pending
            .filter(|pending| pending.command_id == ready.id())
    });
    let _ = session.ready_clips(&ready).unwrap();
    let scene = applied(&mut session, ready);
    let switched = frame(&scene);
    assert_eq!(switched, scheduled.frame);
    assert_eq!(scene.receipt.run_token, 1);
    assert_eq!(scene.receipt.members.len(), 2);
    let playing = state_after(&mut session, switched + u64::from(RATE / 8));
    assert_eq!(playing.tracks[0].source, ClipSource::Stopped);
    assert_eq!(playing.tracks[1].source, ClipSource::Clip(11));
    assert!(playing.tracks[1].phase_frames.is_some());
    assert_eq!(session.launch_name(), owner);

    let stop = session.stop_clip(2, 11).unwrap();
    let stopped = applied(&mut session, stop);
    assert!(stopped.releases > 0);
    let silence = frame(&stopped);
    let _ = state_after(&mut session, silence + u64::from(RATE / 10));
    let short = session
        .reserve_clips(&[launch(2, 12)], ClipGrid::Immediate, true)
        .unwrap();
    let start_short = frame(&applied(&mut session, short));
    let later = state_after(&mut session, start_short + u64::from(RATE / 3));
    assert_eq!(later.tracks[1].source, ClipSource::Stopped);
    assert_eq!(later.run_token, 1);
    let all = session.stop_all_clips(ClipGrid::Immediate).unwrap();
    let _ = applied(&mut session, all);
    session.stop().unwrap();

    let pcm = mono(&root.0.join("first.pcm"));
    assert!(gain(&pcm, boundary.frame + BLOCK * 2, 220.) > 0.11);
    assert!(gain(&pcm, boundary.frame + BLOCK * 2, 440.) < 0.005);
    assert!(gain(&pcm, switched + BLOCK * 2, 440.) > 0.11);
    assert!(gain(&pcm, switched + BLOCK * 2, 220.) < 0.005);
    assert!(gain(&pcm, silence + BLOCK * 2, 440.) < 0.005);
    assert!(gain(&pcm, start_short + BLOCK * 2, 660.) > 0.11);
    assert!(gain(&pcm, start_short + u64::from(RATE / 4) + BLOCK, 660.) < 0.005);

    let mut replay = EngineSession::prepare_clips(root.config("replay.pcm"), &graph, 2).unwrap();
    assert_ne!(replay.launch_name(), owner);
    assert!(matches!(
        replay.cancel_clips(&reserve),
        Err(DeliveryError::Fenced)
    ));
    let replayed = replay
        .reserve_clips(&[launch(1, 10)], ClipGrid::Immediate, true)
        .unwrap();
    let replayed = applied(&mut replay, replayed);
    assert_eq!(replayed.receipt.run_token, 1);
    let _ = state_after(&mut replay, frame(&replayed) + u64::from(RATE / 10));
    replay.stop().unwrap();
    assert!(
        gain(
            &mono(&root.0.join("replay.pcm")),
            frame(&replayed) + BLOCK,
            220.
        ) > 0.11
    );
}

fn graph_with_score() -> PreparedClipScore {
    let mut graph = graph();
    graph.end_beat = 16.;
    graph.bounded = true;
    for index in 0..8 {
        for (track, frequency) in [(1, 330.), (2, 550.)] {
            let order = graph.events.len() as u32;
            let start = f64::from(index) * 2.;
            graph.events.push(PreparedClipEvent {
                key: u64::from(order) + 100,
                source_order: order,
                start_beat: start,
                end_beat: start + 1.9,
                pfields: vec![1., start, 1.9, frequency, 0.12],
            });
            graph.score_track_keys.push(track);
        }
    }
    graph
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn launcher_handoff_score_return_clips_first_join_and_live_timing() {
    check_score_return(graph_with_score());
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn literal_machine_launch_return_stop_and_replay() {
    let machine = r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText>i1 0 3.9 220 0.12</noteText><commandLine/></scoreGeneration><comment/>"#;
    let mut xml = include_str!("fixtures/clips-launcher.blue")
        .replacen(
            "blue.soundObject.GenericScore",
            "blue.soundObject.Machine",
            1,
        )
        .replace("<score>i1 0 3.9 220 0.12</score>", machine)
        .replace(
            "</blueData>",
            "<renderEndTime>16</renderEndTime></blueData>",
        );
    for (name, id, hz) in [("First", "first", 330), ("Second", "second", 550)] {
        let notes = (0..8)
            .map(|i| format!("i1 {} 1.9 {hz} 0.12", i * 2))
            .collect::<Vec<_>>()
            .join("\n");
        xml = xml.replace(
            &format!(r#"<track name="{name}" uniqueId="{id}"/>"#),
            &format!(
                r#"<track name="{name}" uniqueId="{id}">
            <soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>{notes}</score></soundObject></track>"#
            ),
        );
    }
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "machine.blue", "launcher").ok);
    let plan = doc.prepare_clip_score().unwrap();
    assert_eq!(plan.events.len(), 16);
    check_score_return(plan);
}

fn check_score_return(graph: PreparedClipScore) {
    let instance = graph.clips[0].instance_id;
    let root = Capture::new();
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: instance,
        entry: ClipEntry::FromStart,
    };
    let mut session =
        EngineSession::prepare_clips(root.config("score-first.pcm"), &graph, 1).unwrap();
    let owner = session.launch_name().to_owned();
    let play = session.play_shared_score().unwrap();
    let start = frame(&applied(&mut session, play));
    assert!(state_after(&mut session, start + 6_000).score_participating);

    let clip = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let override_frame = frame(&applied(&mut session, clip));
    let overridden = state_after(&mut session, override_frame + 6_000);
    assert_eq!(overridden.tracks[0].source, ClipSource::Clip(instance));
    assert_eq!(overridden.tracks[1].source, ClipSource::Score);

    let returning = session.return_tracks(&[1], ClipGrid::Bar).unwrap();
    let returned = applied(&mut session, returning);
    let return_frame = frame(&returned);
    assert_eq!(return_frame, returning.crossing().unwrap().frame);
    assert_eq!(returned.receipt.members[0].source, ClipSource::Score);
    assert_eq!(returned.receipt.run_token, 1);
    let _ = state_after(&mut session, return_frame + 5_000);
    assert_eq!(session.launch_name(), owner);

    let pending = session
        .reserve_clips(&[launch], ClipGrid::Bar, false)
        .unwrap();
    wait(&mut session, |state| {
        state.tracks[0]
            .pending
            .filter(|group| group.command_id == pending.id())
    });
    let looping = session.set_shared_loop(Some((2., 6.))).unwrap();
    let _ = applied(&mut session, looping);
    let seek = session.seek_shared_score(5.8).unwrap();
    let seeked = applied(&mut session, seek);
    let seek_position = seeked.receipt.crossing.unwrap();
    assert!((seek_position.beat - 5.8).abs() < 1e-12);
    assert_eq!(seeked.receipt.run_token, 1);
    let wrapped = wait(&mut session, |state| {
        (state.pass > seek_position.pass).then_some(state)
    });
    assert!(wrapped.score_participating);
    assert_eq!(wrapped.run_token, 1);
    assert_eq!(wrapped.tracks[0].source, ClipSource::Score);
    assert!(wrapped.tracks[0].pending.is_none());
    assert!(matches!(
        session.ready_clips(&pending),
        Err(DeliveryError::Fenced)
    ));
    session.stop().unwrap();

    let score_first = mono(&root.0.join("score-first.pcm"));
    let amplitude = |frame, hz| gain_over(&score_first, frame + BLOCK * 2, hz, RATE as usize / 10);
    assert!(amplitude(start, 330.) > 0.11);
    assert!(amplitude(start, 550.) > 0.11);
    assert!(amplitude(override_frame, 220.) > 0.11);
    assert!(amplitude(override_frame, 330.) < 0.005);
    assert!(amplitude(override_frame, 550.) > 0.11);
    assert!(amplitude(return_frame, 330.) > 0.11);
    assert!(amplitude(return_frame, 220.) < 0.005);

    let mut session =
        EngineSession::prepare_clips(root.config("clips-first.pcm"), &graph, 2).unwrap();
    let owner = session.launch_name().to_owned();
    let clip = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let start = frame(&applied(&mut session, clip));
    assert!(!state_after(&mut session, start + 6_000).score_participating);
    let returning = session.return_tracks(&[1], ClipGrid::Immediate).unwrap();
    let returned = applied(&mut session, returning);
    let quiet = frame(&returned);
    assert_eq!(returned.receipt.run_token, 1);
    assert_eq!(returned.receipt.members[0].source, ClipSource::Score);
    assert!(returned.releases > 0);
    let returned_state = state_after(&mut session, quiet + 5_000);
    assert!(!returned_state.score_participating);
    assert_eq!(returned_state.tracks[0].source, ClipSource::Score);
    let rearmed = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    assert_eq!(applied(&mut session, rearmed).receipt.run_token, 1);
    let join = session.play_shared_score().unwrap();
    let joined = applied(&mut session, join);
    assert_eq!(joined.receipt.run_token, clip.run_token() + 1);
    assert_eq!(joined.releases, 0);
    let later = state_after(&mut session, start + u64::from(RATE) * 7 / 6);
    assert!(later.score_participating);
    assert_eq!(later.tracks[0].source, ClipSource::Clip(instance));
    assert_eq!(later.tracks[1].source, ClipSource::Score);
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();
    let clips_first = mono(&root.0.join("clips-first.pcm"));
    assert!(gain(&clips_first, quiet + BLOCK * 2, 220.) < 0.005);
    assert!(gain(&clips_first, quiet + BLOCK * 2, 330.) < 0.005);
    let after_onset = start + u64::from(RATE) + BLOCK * 2;
    let amplitude = |hz| gain_over(&clips_first, after_onset, hz, RATE as usize / 10);
    assert!(amplitude(220.) > 0.11);
    assert!(amplitude(550.) > 0.11);
    assert!(amplitude(330.) < 0.005);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_launcher_observes_score_completion_while_owner_stays_warm() {
    let mut graph = graph_with_score();
    graph.end_beat = 2.;
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips(root.config("bound.pcm"), &graph, 1).unwrap();
    let start = session.play_shared_score().unwrap();
    let started = frame(&applied(&mut session, start));
    let clip = session
        .reserve_clips(
            &[ClipLaunch {
                track_key: 1,
                instance_id: 10,
                entry: ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
        .unwrap();
    let adopted = frame(&applied(&mut session, clip));
    assert!(adopted >= started);
    let overridden = state_after(&mut session, adopted + 5_000);
    assert!(overridden.score_participating);
    assert_eq!(overridden.tracks[0].source, ClipSource::Clip(10));
    // Deliberately withhold polling past the authored half-second end. An
    // action based on the last shown rolling frame must not start run 3.
    thread::sleep(Duration::from_millis(600));
    assert!(matches!(
        session.reserve_clips(
            &[ClipLaunch {
                track_key: 1,
                instance_id: 10,
                entry: ClipEntry::FromStart
            }],
            ClipGrid::Immediate,
            true
        ),
        Err(DeliveryError::Fenced)
    ));
    let completed = wait(&mut session, |state| {
        (state.transport == ScheduledTransport::Parked && state.run_token == 2).then_some(state)
    });
    assert!(!completed.score_participating);
    assert_eq!(completed.beat, 2.);
    assert!(
        completed
            .tracks
            .iter()
            .all(|track| track.source == ClipSource::Score)
    );
    assert!(matches!(
        session.seek_shared_score(0.25),
        Err(DeliveryError::InvalidInput(_))
    ));
    let start = session.play_shared_score().unwrap();
    assert_eq!(applied(&mut session, start).receipt.run_token, 3);
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_launcher_pauses_releases_and_resumes_at_the_frozen_clip_phase() {
    let graph = graph_with_score();
    let root = Capture::new();
    let pcm_name = "pause.pcm";
    let mut session = EngineSession::prepare_clips(root.config(pcm_name), &graph, 5).unwrap();
    let owner = session.launch_name().to_owned();
    let score = session.play_shared_score().unwrap();
    let started = frame(&applied(&mut session, score));
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 10,
        entry: ClipEntry::FromStart,
    };
    let clip = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let launched = frame(&applied(&mut session, clip));
    assert!(launched >= started);

    let pending = session
        .reserve_clips(&[launch], ClipGrid::Bar, false)
        .unwrap();
    wait(&mut session, |state| {
        (state.frame >= launched + 6_000
            && state.tracks[0]
                .pending
                .is_some_and(|group| group.command_id == pending.id()))
        .then_some(())
    });
    let pause = session.pause_shared_score(clip.run_token()).unwrap();
    let paused = applied(&mut session, pause);
    assert!(paused.releases >= 2);
    assert_eq!(paused.receipt.run_token, clip.run_token());
    let paused_at = paused.receipt.crossing.unwrap();
    let state = session.clips_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Paused);
    assert_eq!(state.beat, paused_at.beat);
    assert_eq!(state.pass, paused_at.pass);
    assert!(state.score_participating);
    assert_eq!(state.tracks[0].source, ClipSource::Clip(10));
    assert!(state.tracks[0].pending.is_none());
    let (phase, cycle) = state.tracks[0].phase_frames.unwrap();

    let still = state_after(&mut session, paused_at.frame + 7_000);
    assert_eq!(still.beat, state.beat);
    assert_eq!(still.pass, state.pass);
    assert_eq!(still.run_token, state.run_token);
    assert_eq!(still.tracks[0].phase_frames, Some((phase, cycle)));
    assert!(matches!(
        session.pause_shared_score(still.run_token),
        Err(DeliveryError::Rejected(_))
    ));

    let resume = session.resume_shared_score(still.run_token).unwrap();
    let resumed = applied(&mut session, resume).receipt.crossing.unwrap();
    assert_eq!(
        (resumed.beat, resumed.pass),
        (paused_at.beat, paused_at.pass)
    );
    let rolling = session.clips_state().unwrap();
    assert_eq!(rolling.transport, ScheduledTransport::Playing);
    assert_eq!(rolling.run_token, still.run_token);
    assert_eq!(rolling.tracks[0].source, ClipSource::Clip(10));
    assert_eq!(session.launch_name(), owner);

    let clip_wrap = resumed.frame + (cycle - phase).round() as u64;
    let score_attack = resumed.frame + ((2. - resumed.beat) * 12_000.).round() as u64;
    state_after(&mut session, clip_wrap.max(score_attack) + 6_000);
    session.stop().unwrap();

    let pcm = mono(&root.0.join(pcm_name));
    assert!(gain(&pcm, launched + 2 * BLOCK, 220.) > 0.11);
    let silent = |start| {
        pcm[start as usize..start as usize + 2_400]
            .iter()
            .all(|sample| sample.abs() < 0.0001)
    };
    assert!(silent(paused_at.frame + 2 * BLOCK));
    assert!(silent(resumed.frame + 2 * BLOCK));
    assert!(gain(&pcm, score_attack + 2 * BLOCK, 550.) > 0.11);
    let clip_gain = |start| gain_over(&pcm, start, 220., 4_800);
    assert!(clip_gain(clip_wrap - 5_000) < 0.005);
    assert!(clip_gain(clip_wrap + 2 * BLOCK) > 0.11);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_launcher_parks_and_replays_without_replacing_its_owner() {
    let graph = graph_with_score();
    let root = Capture::new();
    let pcm_name = "park.pcm";
    let mut session = EngineSession::prepare_clips(root.config(pcm_name), &graph, 6).unwrap();
    let owner = session.launch_name().to_owned();
    let play = session.play_shared_score().unwrap();
    let started = frame(&applied(&mut session, play));
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 10,
        entry: ClipEntry::FromStart,
    };
    let clip = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let launched = frame(&applied(&mut session, clip));
    assert!(launched >= started);
    let pending = session
        .reserve_clips(&[launch], ClipGrid::Bar, false)
        .unwrap();
    let rolling = wait(&mut session, |state| {
        (state.frame >= launched + 6_000
            && state.tracks[0]
                .pending
                .is_some_and(|group| group.command_id == pending.id()))
        .then_some(state)
    });

    let park = session.park_shared_score(rolling.run_token).unwrap();
    let parked = applied(&mut session, park);
    let parked_at = frame(&parked);
    assert!(parked.releases >= 2);
    assert_eq!(parked.receipt.run_token, rolling.run_token + 1);
    let stopped = state_after(&mut session, parked_at + 7_000);
    assert_eq!(stopped.transport, ScheduledTransport::Parked);
    assert!(!stopped.score_participating);
    assert!(
        stopped
            .tracks
            .iter()
            .all(|track| { track.source == ClipSource::Score && track.pending.is_none() })
    );
    assert_eq!(session.launch_name(), owner);

    let play = session.play_shared_score().unwrap();
    let replayed = applied(&mut session, play);
    let replay_at = frame(&replayed);
    assert_eq!(replayed.receipt.run_token, stopped.run_token + 1);
    assert_eq!(session.launch_name(), owner);
    assert!(matches!(
        session.park_shared_score(rolling.run_token),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        session.pause_shared_score(rolling.run_token),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        session.resume_shared_score(rolling.run_token),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        session.ready_clips(&pending),
        Err(DeliveryError::Fenced)
    ));
    let replay = state_after(&mut session, replay_at + 6_000);
    assert_eq!(replay.transport, ScheduledTransport::Playing);
    assert_eq!(replay.run_token, replayed.receipt.run_token);
    assert!(replay.score_participating);
    session.stop().unwrap();

    let pcm = mono(&root.0.join(pcm_name));
    let amplitude = |from, hz| gain_over(&pcm, from + 2 * BLOCK, hz, 4_800);
    assert!(amplitude(launched, 220.) > 0.11);
    assert!(amplitude(parked_at, 220.) < 0.005);
    assert!(amplitude(parked_at, 550.) < 0.005);
    assert!(amplitude(replay_at, 330.) > 0.11);
    assert!(amplitude(replay_at, 550.) > 0.11);
    assert!(amplitude(replay_at, 220.) < 0.005);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn shared_launcher_installs_saved_range_before_either_participant_starts() {
    let mut graph = graph_with_score();
    graph.start_beat = 2.;
    graph.end_beat = 6.;
    // Make the outgoing Score note cross the saved end, and give it a
    // measurable release after the next pass starts.
    let csd = &mut graph.startup.csd_text;
    assert!(csd.contains("aTone poscil p5, p4"));
    *csd = csd.replace(
        "aTone poscil p5, p4",
        "aTail linsegr 1, 0.04, 0\naTone poscil p5 * aTail, p4",
    );
    let mut track_two = graph
        .events
        .iter_mut()
        .zip(&graph.score_track_keys)
        .filter_map(|(event, track)| (*track == 2).then_some(event));
    let before = track_two.next().unwrap();
    before.pfields[3] = 770.;
    let outgoing = track_two.nth(1).unwrap();
    assert_eq!(outgoing.start_beat, 4.);
    outgoing.end_beat = 6.25;
    outgoing.pfields[2] = 2.25;
    outgoing.pfields[3] = 650.;
    let outside = track_two.next().unwrap();
    assert_eq!(outside.start_beat, 6.);
    outside.pfields[3] = 990.;

    let root = Capture::new();
    let range = Some((2., 6.));
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 10,
        entry: ClipEntry::FromStart,
    };
    for (generation, score_first, pcm_name) in [
        (7, true, "loop-score-first.pcm"),
        (8, false, "loop-clips-first.pcm"),
    ] {
        let mut session = EngineSession::prepare_clips_with_loop(
            root.config(pcm_name),
            &graph,
            generation,
            range,
        )
        .unwrap();
        let owner = session.launch_name().to_owned();
        let initial = session.clips_state().unwrap();
        assert_eq!(initial.transport, ScheduledTransport::Parked);
        assert_eq!(initial.loop_range, range);
        let start;
        if score_first {
            let score = session.play_shared_score().unwrap();
            let played = applied(&mut session, score);
            start = frame(&played);
            assert_eq!(played.receipt.crossing.unwrap().beat, 2.);
            state_after(&mut session, start + 5_000);
            let clip = session
                .reserve_clips(&[launch], ClipGrid::Immediate, true)
                .unwrap();
            applied(&mut session, clip);
        } else {
            let clip = session
                .reserve_clips(&[launch], ClipGrid::Immediate, true)
                .unwrap();
            let played = applied(&mut session, clip);
            start = frame(&played);
            assert_eq!(played.receipt.crossing.unwrap().beat, 0.);
            let clips_only = state_after(&mut session, start + 5_000);
            assert!(!clips_only.score_participating);
            assert_eq!(clips_only.loop_range, range);
            let score = session.play_shared_score().unwrap();
            let joined = applied(&mut session, score);
            assert_eq!(joined.receipt.run_token, clips_only.run_token);
            assert!(joined.receipt.crossing.unwrap().beat > 0.);
            assert_eq!(joined.releases, 0);
        }
        let before_wrap = if score_first { 48_000 } else { 72_000 };
        let wrap_frame = start + before_wrap;
        let rolled = state_after(&mut session, wrap_frame + 7_000);
        assert_eq!(rolled.loop_range, range);
        assert_eq!(rolled.run_token, 1);
        assert_eq!(rolled.pass, 1);
        assert!(rolled.score_participating);
        assert_eq!(rolled.tracks[0].source, ClipSource::Clip(10));
        let expected = 2. + (rolled.frame - wrap_frame) as f64 / 12_000.;
        assert!((rolled.beat - expected).abs() < 0.0001, "{rolled:?}");

        let stop = session.park_shared_score(rolled.run_token).unwrap();
        let stopped = applied(&mut session, stop);
        let stopped_at = frame(&stopped);
        assert!(stopped.releases >= 2);
        let parked = state_after(&mut session, stopped_at + 7_000);
        assert_eq!(parked.loop_range, range);
        assert_eq!(parked.transport, ScheduledTransport::Parked);
        assert_eq!(session.launch_name(), owner);
        session.stop().unwrap();

        let pcm = mono(&root.0.join(pcm_name));
        let amplitude = |from, hz| gain_over(&pcm, from, hz, 4_800);
        assert!(amplitude(wrap_frame - 5_000, 650.) > 0.11);
        assert!(amplitude(wrap_frame + 2_200, 550.) > 0.11);
        assert!(amplitude(wrap_frame + 2_200, 650.) < 0.005);
        assert!(amplitude(wrap_frame + 2_200, 990.) < 0.005);
        assert!(amplitude(wrap_frame - 5_000, 220.) > 0.11);
        assert!(amplitude(stopped_at + 2_200, 220.) < 0.005);
        assert!(amplitude(stopped_at + 2_200, 550.) < 0.005);
        // The outgoing 650 Hz voice is audible just after the boundary
        // before its release tail decays, alongside the new pass.
        assert!(gain_over(&pcm, wrap_frame + 2 * BLOCK, 650., 960) > 0.04);
    }
}
