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
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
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
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self::allocate(&env::temp_dir(), &NEXT)
    }

    fn allocate(root: &Path, sequence: &AtomicUsize) -> Self {
        loop {
            let id = sequence.fetch_add(1, Ordering::Relaxed);
            let directory = root.join(format!("blue-clips-{}-{id}", std::process::id()));
            match fs::create_dir(&directory) {
                Ok(()) => return Self(directory),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("Cannot create {}: {error}", directory.display()),
            }
        }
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

#[test]
fn concurrent_captures_skip_existing_directories_and_clean_up_only_their_own() {
    let root = Capture::new();
    let occupied = root.0.join(format!("blue-clips-{}-0", std::process::id()));
    fs::create_dir(&occupied).unwrap();
    let marker = occupied.join("keep");
    fs::write(&marker, "untouched").unwrap();

    let sequence = AtomicUsize::new(0);
    let (first, second) = thread::scope(|scope| {
        let worker = scope.spawn(|| Capture::allocate(&root.0, &sequence));
        let second = Capture::allocate(&root.0, &sequence);
        (worker.join().unwrap(), second)
    });
    assert_ne!(first.0, second.0);
    assert!(first.0.is_dir() && second.0.is_dir());
    drop((first, second));
    assert_eq!(fs::read_to_string(marker).unwrap(), "untouched");
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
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
fn synth_refresh_waits_for_partial_relaunch_and_return_to_score() {
    let root = Capture::new();
    let mut graph = graph_with_score();
    let mut session = EngineSession::prepare_clips(root.config("pending.pcm"), &graph, 1).unwrap();
    let play = session.play_shared_score().unwrap();
    frame(&applied(&mut session, play));
    let scene = [1, 2].map(|track_key| ClipLaunch {
        track_key,
        instance_id: u64::from(track_key) + 9,
        entry: ClipEntry::FromStart,
    });
    let start = session
        .reserve_clips(&scene, ClipGrid::Immediate, true)
        .unwrap();
    frame(&applied(&mut session, start));
    let mut revision = session.clips_state().unwrap().applied_wire_revision;

    // Track 2 continues looping while Track 1 waits for a new source.
    for source in [ClipSource::Clip(10), ClipSource::Score] {
        let ticket = if source == ClipSource::Score {
            session.return_tracks(&[1], ClipGrid::Bar).unwrap()
        } else {
            let queued = session.reserve_clips(&scene, ClipGrid::Bar, false).unwrap();
            wait(&mut session, |state| {
                state
                    .tracks
                    .iter()
                    .all(|track| track.pending.is_some_and(|p| p.command_id == queued.id()))
                    .then_some(())
            });
            session.cancel_clip_track(&queued, 2).unwrap();
            wait(&mut session, |state| {
                (state.tracks[1].pending.is_none() && state.tracks[0].pending.is_some())
                    .then_some(())
            });
            session.ready_clips(&queued).unwrap();
            queued
        };
        wait(&mut session, |state| {
            (!state.commands_in_flight
                && state.tracks[1].pending.is_none()
                && state.tracks[0]
                    .pending
                    .is_some_and(|p| p.command_id == ticket.id() && p.source == source))
            .then_some(())
        });
        graph.clips[1].events[0].pfields[3] += 110.;
        assert!(matches!(
            session.publish_clips_revision(graph.clone(), None),
            Err(DeliveryError::Fenced)
        ));
        let effect = applied(&mut session, ticket);
        assert_eq!(frame(&effect), ticket.crossing().unwrap().frame);
        assert_eq!(effect.receipt.members.len(), 1);
        assert_eq!(effect.receipt.members[0].track_key, 1);
        assert_eq!(effect.receipt.members[0].source, source);
        assert_eq!(
            session.clips_state().unwrap().applied_wire_revision,
            revision
        );
        revision += 1;
        assert_eq!(
            session.publish_clips_revision(graph.clone(), None).unwrap(),
            revision
        );
        let state = session.clips_state().unwrap();
        assert_eq!(state.applied_wire_revision, revision);
        assert_eq!(state.tracks[0].source, source);
        assert_eq!(state.tracks[1].source, ClipSource::Clip(11));
        assert!(state.score_participating);
    }
    // A pre-publication read must not steal an immediate Stop's effect
    // from the next observation, even when it has already crossed.
    let stop = session.stop_all_clips(ClipGrid::Immediate).unwrap();
    assert!(matches!(
        session.publish_clips_revision(graph, None),
        Err(DeliveryError::Fenced)
    ));
    frame(&applied(&mut session, stop));
    session.stop().unwrap();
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn private_clip_handoff_to_score_machine_preserves_clock_and_sibling() {
    let xml = include_str!("fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "if p4 == 551 then\nouts aTone, aTone\nelse\nouts aTone, aTone*0\nendif")
        .replacen("blue.soundObject.GenericScore", "blue.soundObject.Machine", 1)
        .replace("<score>i1 0 3.9 220 0.12</score>", r#"<outputMode>AUDIO</outputMode>
          <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>aTone poscil 0.12, 220
outs aTone, aTone*0</instrumentText></instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration><comment/>"#)
        .replace(r#"<track name="First" uniqueId="first"/>"#, r#"<track name="First" uniqueId="first">
          <soundObject type="blue.soundObject.Machine">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration><timeBehavior>2</timeBehavior>
            <outputMode>SCORE</outputMode>
            <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
            <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText>i1 4 3.9 330 0.12
i1 8 3.9 440 0.12
i1 12 3.9 660 0.12</noteText><commandLine/></scoreGeneration><comment/>
          </soundObject></track>"#)
        .replace(r#"<track name="Second" uniqueId="second"/>"#, r#"<track name="Second" uniqueId="second">
          <soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration><timeBehavior>2</timeBehavior>
            <score>i1 2 13 551 0.12</score>
          </soundObject></track>"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "handoff.blue", "launcher").ok);
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    let plan = doc.prepare_clip_score().unwrap();
    let capture = Capture::new();
    let mut session =
        EngineSession::prepare_clips(capture.config("handoff.pcm"), &plan, 1).unwrap();
    let owner = session.launch_name().to_owned();
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: plan.clips[0].instance_id,
        entry: ClipEntry::FromStart,
    };
    let clip = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let start = frame(&applied(&mut session, clip));
    let join = session.play_shared_score().unwrap();
    let joined = applied(&mut session, join);
    assert_eq!(joined.releases, 0);
    assert_eq!(joined.receipt.run_token, 1);

    // At 240 BPM and 48 kHz a bar occupies exactly 48,000 frames.
    let first = session.return_tracks(&[1], ClipGrid::Bar).unwrap();
    let cancelled = first.crossing().unwrap().frame;
    assert_eq!(cancelled, start + u64::from(RATE));
    wait(&mut session, |state| {
        state.tracks[0]
            .pending
            .filter(|p| p.command_id == first.id())
    });
    let cancel = session.cancel_clip_track(&first, 1).unwrap();
    wait(&mut session, |state| {
        state
            .results
            .iter()
            .any(|proof| proof.command_id == cancel.id() && proof.code == ClipResultCode::Cancelled)
            .then_some(())
    });
    let playing = state_after(&mut session, cancelled + 6000);
    assert!(playing.score_participating);
    assert_eq!(
        playing.tracks[0].source,
        ClipSource::Clip(launch.instance_id)
    );
    assert!(playing.tracks[0].pending.is_none());
    assert_eq!(playing.tracks[1].source, ClipSource::Score);

    let second = session.return_tracks(&[1], ClipGrid::Bar).unwrap();
    let returned = frame(&applied(&mut session, second));
    assert_eq!(returned, second.crossing().unwrap().frame);
    assert_eq!(returned, cancelled + u64::from(RATE));
    let next = returned + u64::from(RATE);
    let state = state_after(&mut session, next + 6000);
    assert!(state.score_participating);
    assert_eq!(state.run_token, 1);
    assert!(state.tracks.iter().all(|t| t.source == ClipSource::Score));
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();

    let pcm = mono(&capture.0.join("handoff.pcm"));
    let level = |at, hz| gain_over(&pcm, at + 2 * BLOCK, hz, RATE as usize / 10);
    assert!(level(start, 220.) > 0.11);
    assert!(level(start, 551.) < 0.005);
    for (at, on) in [(cancelled, 220.), (returned, 440.), (next, 660.)] {
        assert!(level(at, on) > 0.11);
        for off in [220., 330., 440., 660.] {
            if off != on {
                assert!(level(at, off) < 0.005);
            }
        }
        assert!(level(at, 551.) > 0.11);
    }

    // Right isolates the held 551 Hz note. At beat eight it has sounded
    // for 1.5 seconds. Restarting there flips its phase. Compare samples
    // on both sides of the crossing to the same window one bar earlier.
    let raw = fs::read(capture.0.join("handoff.pcm")).unwrap();
    let right: Vec<_> = raw[16..]
        .chunks_exact(16)
        .map(|pair| f64::from_le_bytes(pair[8..].try_into().unwrap()))
        .collect();
    assert!(gain_over(&right, cancelled, 551., RATE as usize / 10) > 0.11);
    for at in returned - 4 * BLOCK..returned + 4 * BLOCK {
        let earlier = at - u64::from(RATE);
        assert!(
            (right[at as usize] - right[earlier as usize]).abs() < 0.002,
            "sibling discontinuity at {at}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn private_machine_loops_stop_independently_and_replay_with_new_bodies() {
    let graph = |frequency| {
        let mut xml = include_str!("fixtures/clips-launcher.blue").replacen(
            "blue.soundObject.GenericScore",
            "blue.soundObject.Machine",
            2,
        );
        for (original, hz) in [(220, frequency), (440, 440)] {
            xml = xml.replace(&format!("<score>i1 0 3.9 {original} 0.12</score>"),
              &format!(r#"<outputMode>AUDIO</outputMode>
              <instrument type="blue.orchestra.BlueSynthBuilder"><name>Same name</name>
              <instrumentText>aTone poscil 0.12, {hz}
outs aTone, aTone</instrumentText></instrument>
              <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration><comment/>"#));
        }
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "machine.blue", "launcher").ok);
        assert!(doc.check_clip_playback("loop", None).unwrap().is_empty());
        doc.prepare_clip_score().unwrap()
    };
    let root = Capture::new();
    let play = |hz, file: &str, run| {
        let plan = graph(hz);
        let mut session = EngineSession::prepare_clips(root.config(file), &plan, run).unwrap();
        let owner = session.launch_name().to_owned();
        let launches = plan
            .clips
            .iter()
            .take(2)
            .map(|bin| ClipLaunch {
                track_key: bin.track_key,
                instance_id: bin.instance_id,
                entry: ClipEntry::FromStart,
            })
            .collect::<Vec<_>>();
        let launch = session
            .reserve_clips(&launches, ClipGrid::Immediate, true)
            .unwrap();
        let start = frame(&applied(&mut session, launch));
        let repeat = start + u64::from(RATE);
        state_after(&mut session, repeat + 6000);
        let stop = session.stop_clip(1, launches[0].instance_id).unwrap();
        let solo = frame(&applied(&mut session, stop));
        state_after(&mut session, solo + 6000);
        let all = session.stop_all_clips(ClipGrid::Immediate).unwrap();
        let quiet = frame(&applied(&mut session, all));
        state_after(&mut session, quiet + 6000);
        session.stop().unwrap();
        let pcm = mono(&root.0.join(file));
        // 100 ms covers whole periods at all three frequencies, including
        // 330 Hz. A 50 ms window leaks that voice into both other bins.
        let amplitude =
            |at, frequency| gain_over(&pcm, at + BLOCK * 2, frequency, RATE as usize / 10);
        for at in [start, repeat] {
            assert!(amplitude(at, f64::from(hz)) > 0.11);
            assert!(amplitude(at, 440.) > 0.11);
            assert!(amplitude(at, if hz == 220 { 330. } else { 220. }) < 0.005);
        }
        assert!(amplitude(solo, f64::from(hz)) < 0.005);
        assert!(amplitude(solo, 440.) > 0.11);
        assert!(
            pcm[(quiet + BLOCK * 2) as usize..(quiet + 3000) as usize]
                .iter()
                .all(|v| v.abs() < 1e-6)
        );
        owner
    };
    let original = play(220, "private.pcm", 1);
    assert_ne!(original, play(330, "changed.pcm", 2));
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

const AUDIO_BIN: &str = include_str!("fixtures/audio-bin.blue");

fn audio_document(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let load = doc.load_xml(xml, "audio-bin.blue", "audio-bin");
    assert!(load.ok, "{load:?}");
    doc
}

#[test]
fn audio_bins_require_an_authorized_reader() {
    let doc = audio_document(AUDIO_BIN);
    assert!(
        doc.prepare_clip_score()
            .unwrap_err()
            .message
            .contains("Audio bins")
    );
    assert!(
        doc.check_clip_playback("hit", Some("take")).unwrap()[0]
            .message
            .contains("grant")
    );
}

#[path = "fixtures/audio_bin.rs"]
mod audio_bin;
use audio_bin::stereo_take;

fn audio_options(root: &Capture) -> blue_host::Options {
    blue_host::Options {
        audio_root: Some(root.0.canonicalize().unwrap()),
        ..Default::default()
    }
}

#[test]
fn audio_launch_rejects_missing_or_escaped_sources_and_cancelled_captures() {
    let root = Capture::new();
    let doc = audio_document(AUDIO_BIN);
    let prepare = |options: &blue_host::Options| blue_host::prepare_launcher(&doc, false, options);
    let options = audio_options(&root);
    assert!(prepare(&options).is_err());
    let source = root.0.join("take.wav");
    fs::write(&source, b"truncated").unwrap();
    assert!(prepare(&options).is_err());
    fs::remove_file(&source).unwrap();
    let outside = Capture::new();
    fs::write(outside.0.join("escape.wav"), stereo_take()).unwrap();
    std::os::unix::fs::symlink(outside.0.join("escape.wav"), &source).unwrap();
    assert!(prepare(&options).is_err());
    fs::remove_file(&source).unwrap();
    fs::write(root.0.join("inside.wav"), stereo_take()).unwrap();
    std::os::unix::fs::symlink(root.0.join("inside.wav"), &source).unwrap();
    assert!(prepare(&Default::default()).is_err());
    let (score, plan, media) = prepare(&options).unwrap();
    assert!(media.is_some());
    assert!(plan.matches_shared_startup(&score.document, score.revision, &score.startup));
    assert!(
        doc.project()
            .unwrap()
            .save_xml()
            .contains("<audioFile>take.wav</audioFile>")
    );
    options
        .cancelled
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(prepare(&options).is_err());
}

#[test]
fn audio_bin_retired_grant_cannot_reopen_from_a_snapshot() {
    let root = Capture::new();
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    let doc = audio_document(AUDIO_BIN);
    let options = audio_options(&root);
    let stale = options.clone();
    blue_host::prepare_launcher(&doc, false, &stale).unwrap();
    options
        .audio_revoked
        .store(true, std::sync::atomic::Ordering::Release);
    fs::remove_file(root.0.join("take.wav")).unwrap();
    let error = blue_host::prepare_launcher(&doc, false, &stale)
        .err()
        .unwrap();
    assert!(error.contains("withdrawn"), "{error}");
}

fn disk_pcm(root: &Capture, options: &blue_host::Options) -> Vec<u8> {
    let (head, clips) = AUDIO_BIN.split_once("<clips ").unwrap();
    let audio = clips
        .split_once("<audioClip>")
        .unwrap()
        .1
        .split_once("</audioClip>")
        .unwrap()
        .0;
    let xml = format!("{head}</blueData>").replace(
        r#"uniqueId="first"/>"#,
        &format!(r#"uniqueId="first"><audioClip>{audio}</audioClip></track>"#),
    );
    let doc = audio_document(&xml);
    let offline = blue_host::compile_observed(&doc, true, options).0.unwrap();
    let input = root.0.join("offline.csd");
    let output = root.0.join("reference.raw");
    fs::write(&input, offline).unwrap();
    let result = std::process::Command::new(root.config("unused").executable)
        .current_dir(&root.0)
        .args(["--run-csound", "--", "-h", "-s", "-o"])
        .arg(&output)
        .arg(&input)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::read(output).unwrap()
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn original_audio_bin_launch_and_replay() {
    let root = Capture::new();
    let doc = audio_document(AUDIO_BIN);
    let options = audio_options(&root);
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    let rendered = disk_pcm(&root, &options);
    assert!(rendered.len() >= 24000 * 4);
    for run in 1..=2 {
        let (_, plan, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        plan.live_state(&doc).unwrap();
        let name = format!("launch-{run}.pcm");
        let mut session =
            EngineSession::prepare_audio_clip(root.config(&name), &media.unwrap(), run).unwrap();
        let staged = env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(&session.launch_name()[..25]);
        assert!(staged.join("m1.wav").is_file());
        let ticket = session
            .reserve_clips(
                &[ClipLaunch {
                    track_key: 1,
                    instance_id: 1,
                    entry: ClipEntry::FromStart,
                }],
                ClipGrid::Immediate,
                true,
            )
            .unwrap();
        let start = frame(&applied(&mut session, ticket));
        let state = state_after(&mut session, start + 26000);
        assert_eq!(state.tracks[0].source, ClipSource::Stopped);
        session.stop().unwrap();
        assert!(!staged.exists());
        let bytes = fs::read(root.0.join(name)).unwrap();
        assert!(bytes.len() >= 16 + 16 * (start as usize + 26000));
        for (i, frame) in bytes[16..].chunks_exact(16).enumerate() {
            let sample = |p: usize| f64::from_le_bytes(frame[p..p + 8].try_into().unwrap());
            let expected = if (start..start + 24000).contains(&(i as u64)) {
                let offset = (i - start as usize) * 4;
                let read = |p: usize| {
                    f64::from(i16::from_le_bytes(rendered[p..p + 2].try_into().unwrap())) / 32768.
                };
                (read(offset), read(offset + 2))
            } else {
                (0., 0.)
            };
            assert_eq!(
                (sample(0), sample(8)),
                expected,
                "at frame {i} start {start}"
            );
        }
    }
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn looping_audio_bin_restarts_the_excerpt_until_track_stop_and_replays_fresh_audio() {
    let root = Capture::new();
    let doc = audio_document(&AUDIO_BIN.replace("oneShot", "loop"));
    let source = root.0.join("take.wav");
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 1,
        entry: ClipEntry::FromStart,
    };
    const PERIOD: u64 = 24000;
    for run in 1..=2 {
        // Mark the second half of the selected excerpt. A stuck reader, the
        // wrong offset or a loop over the entire file cannot match both seams.
        let mut take = stereo_take();
        let marker = 2048 * run as i16;
        for frame in take[44 + 24000 * 4..44 + 36000 * 4].chunks_exact_mut(4) {
            frame[..2].copy_from_slice(&(-marker).to_le_bytes());
            frame[2..].copy_from_slice(&marker.to_le_bytes());
        }
        fs::write(&source, take).unwrap();
        assert!(blue_host::prepare_launcher(&doc, false, &Default::default()).is_err());
        let options = audio_options(&root);
        let (_, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        let name = format!("loop-{run}.pcm");
        let mut session =
            EngineSession::prepare_audio_clip(root.config(&name), &media.unwrap(), run).unwrap();
        let ticket = session
            .reserve_clips(&[launch], ClipGrid::Immediate, true)
            .unwrap();
        let start = frame(&applied(&mut session, ticket));
        let through = start + 2 * PERIOD + 4096;
        assert_eq!(
            state_after(&mut session, through).tracks[0].source,
            ClipSource::Clip(1)
        );
        // Unlike an idempotent status query, a fresh FromStart command
        // must reset the existing reader even though the bin ID is stable.
        state_after(&mut session, start + 2 * PERIOD + PERIOD * 3 / 5);
        let ticket = session
            .reserve_clips(&[launch], ClipGrid::Immediate, true)
            .unwrap();
        let restart = frame(&applied(&mut session, ticket));
        assert!((restart - start) % PERIOD >= PERIOD / 2);
        state_after(&mut session, restart + PERIOD + 2048);
        options
            .audio_revoked
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(matches!(
            session.reserve_clips(&[launch], ClipGrid::Immediate, true),
            Err(DeliveryError::Rejected(_))
        ));
        let stop = session.stop_clip(1, 1).unwrap();
        let stopped = frame(&applied(&mut session, stop));
        assert!(stopped >= through);
        assert_eq!(
            state_after(&mut session, stopped + 4096).tracks[0].source,
            ClipSource::Stopped
        );
        session.stop().unwrap();

        let bytes = fs::read(root.0.join(name)).unwrap();
        assert!(bytes.len() >= 16 + 16 * (stopped as usize + 4096));
        for (i, frame) in bytes[16..].chunks_exact(16).enumerate() {
            let i = i as u64;
            if (stopped..stopped + BLOCK).contains(&i) {
                continue;
            }
            let expected = if !(start..stopped).contains(&i) {
                (0., 0.)
            } else if (i - if i >= restart { restart } else { start }) % PERIOD < PERIOD / 2 {
                (0.125, -0.25)
            } else {
                let amplitude = f64::from(marker) / 32768.;
                (-amplitude, amplitude)
            };
            let sample = |p: usize| f64::from_le_bytes(frame[p..p + 8].try_into().unwrap());
            assert_eq!(
                (sample(0), sample(8)),
                expected,
                "run {run}, frame {i}, start {start}, stopped {stopped}"
            );
        }
    }
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn audio_bin_rejects_replaced_source_and_track_stop_releases_only_its_reader() {
    let root = Capture::new();
    let doc = audio_document(AUDIO_BIN);
    let options = audio_options(&root);
    let source = root.0.join("take.wav");
    let new = root.0.join("new.wav");
    fs::write(&source, stereo_take()).unwrap();
    let capture = || {
        blue_host::prepare_launcher(&doc, false, &options)
            .unwrap()
            .2
            .unwrap()
    };
    let stale = capture();
    fs::write(&new, stereo_take()).unwrap();
    fs::rename(&new, &source).unwrap();
    assert!(EngineSession::prepare_audio_clip(root.config("stale.pcm"), &stale, 1).is_err());
    assert!(!root.0.join("stale.pcm").exists());
    let mut session =
        EngineSession::prepare_audio_clip(root.config("stop.pcm"), &capture(), 2).unwrap();
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 1,
        entry: ClipEntry::FromStart,
    };
    let ticket = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let start = frame(&applied(&mut session, ticket));
    fs::write(&source, vec![0; stereo_take().len()]).unwrap();
    state_after(&mut session, start + 4096);
    let stop = session.stop_clip(1, 1).unwrap();
    let stopped = frame(&applied(&mut session, stop));
    state_after(&mut session, stopped + 4096);
    assert!(matches!(
        session.reserve_clips(&[launch], ClipGrid::Immediate, true),
        Err(DeliveryError::Rejected(_))
    ));
    session.stop().unwrap();
    let pcm = mono(&root.0.join("stop.pcm"));
    assert!(
        pcm[start as usize..start as usize + 4096]
            .iter()
            .all(|x| *x == 0.125)
    );
    assert!(pcm[(stopped + BLOCK) as usize..].iter().all(|x| *x == 0.));
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn audio_bin_ready_rechecks_launches_but_allows_a_pending_stop_after_source_loss() {
    let root = Capture::new();
    let doc = audio_document(AUDIO_BIN);
    let source = root.0.join("take.wav");
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 1,
        entry: ClipEntry::FromStart,
    };
    for (run, target) in [
        (1, ClipSource::Clip(1)),
        (2, ClipSource::Stopped),
        (3, ClipSource::Clip(1)),
        (4, ClipSource::Stopped),
    ] {
        let options = audio_options(&root);
        fs::write(&source, stereo_take()).unwrap();
        let (_, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        let mut session = EngineSession::prepare_audio_clip(
            root.config(&format!("ready-{run}.pcm")),
            &media.unwrap(),
            run,
        )
        .unwrap();
        let first = session
            .reserve_clips(&[launch], ClipGrid::Immediate, true)
            .unwrap();
        let start = frame(&applied(&mut session, first));
        let change = ClipChange {
            track_key: 1,
            source: target,
            entry: ClipEntry::FromStart,
        };
        let pending = session
            .reserve_clip_changes(&[change], ClipGrid::Sixteenth, false)
            .unwrap();
        let crossing = pending.crossing().unwrap().frame;
        assert!(crossing > start);
        if run < 3 {
            fs::remove_file(&source).unwrap();
        } else {
            options
                .audio_revoked
                .store(true, std::sync::atomic::Ordering::Release);
        }
        let result = session.ready_clips(&pending);
        if target == ClipSource::Stopped {
            result.unwrap();
            assert_eq!(frame(&applied(&mut session, pending)), crossing);
            assert_eq!(
                state_after(&mut session, crossing + BLOCK).tracks[0].source,
                ClipSource::Stopped
            );
        } else {
            assert!(matches!(result, Err(DeliveryError::Rejected(_))));
        }
        session.stop().unwrap();
    }
}

const AUDIO_SCENE: &str = include_str!("fixtures/audio-scene.blue");

#[test]
fn audio_scene_requires_every_source_inside_the_same_grant() {
    let root = Capture::new();
    let outside = Capture::new();
    let doc = audio_document(AUDIO_SCENE);
    let options = audio_options(&root);
    let prepare = || blue_host::prepare_launcher(&doc, false, &options);
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    let source = root.0.join("echo.wav");
    assert!(prepare().is_err());
    fs::write(outside.0.join("echo.wav"), stereo_take()).unwrap();
    std::os::unix::fs::symlink(outside.0.join("echo.wav"), &source).unwrap();
    assert!(prepare().is_err());
    fs::remove_file(&source).unwrap();
    fs::write(&source, stereo_take()).unwrap();
    assert!(blue_host::prepare_launcher(&doc, false, &Default::default()).is_err());
    let (graph, _, media) = prepare().unwrap();
    assert!(media.is_some());
    assert_eq!(graph.clips.len(), 2);
    options
        .audio_revoked
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(prepare().is_err());
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn audio_scene_starts_together_stops_independently_and_replays() {
    let root = Capture::new();
    let doc = audio_document(AUDIO_SCENE);
    let source = root.0.join("echo.wav");
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    for run in 1..=2 {
        let mut wave = stereo_take();
        let gain = 2048 * run as i16;
        // Mark the first half of the second, longer loop. A shared cursor,
        // swapped Track or reader that crosses the excerpt will change PCM.
        for (i, sample) in wave[44..].chunks_exact_mut(4).enumerate() {
            let level = if i < 24000 { gain } else { -gain };
            sample[..2].copy_from_slice(&level.to_le_bytes());
            sample[2..].copy_from_slice(&(2 * level).to_le_bytes());
        }
        fs::write(&source, wave).unwrap();
        let options = audio_options(&root);
        let (graph, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        let name = format!("scene-{run}.pcm");
        let mut session =
            EngineSession::prepare_audio_clip(root.config(&name), &media.unwrap(), run).unwrap();
        let launches = graph
            .clips
            .iter()
            .map(|clip| ClipLaunch {
                track_key: clip.track_key,
                instance_id: clip.instance_id,
                entry: ClipEntry::FromStart,
            })
            .collect::<Vec<_>>();
        let launch = session
            .reserve_clips(&launches, ClipGrid::Immediate, true)
            .unwrap();
        let start = frame(&applied(&mut session, launch));
        let state = state_after(&mut session, start + 2 * 24000 + 4096);
        assert!(
            state
                .tracks
                .iter()
                .all(|track| matches!(track.source, ClipSource::Clip(_)))
        );
        // A stale second recording must block the entire next scene. Stop
        // remains available, and the surviving reader retains its own bytes.
        fs::write(&source, stereo_take()).unwrap();
        assert!(matches!(
            session.reserve_clips(&launches, ClipGrid::Immediate, true),
            Err(DeliveryError::Rejected(_))
        ));
        let take = graph
            .clips
            .iter()
            .find(|clip| clip.clip_id == "take")
            .unwrap();
        let stop = session.stop_clip(take.track_key, take.instance_id).unwrap();
        let first_stop = frame(&applied(&mut session, stop));
        let state = state_after(&mut session, first_stop + 48000);
        assert!(matches!(state.tracks[0].source, ClipSource::Clip(_)));
        assert_eq!(state.tracks[1].source, ClipSource::Stopped);
        let stop = session.stop_all_clips(ClipGrid::Immediate).unwrap();
        let end = frame(&applied(&mut session, stop));
        state_after(&mut session, end + 4096);
        session.stop().unwrap();
        let bytes = fs::read(root.0.join(name)).unwrap();
        assert!(bytes.len() >= 16 + 16 * (end as usize + 4096));
        for (index, sample) in bytes[16..].chunks_exact(16).enumerate() {
            let i = index as u64;
            if (first_stop..first_stop + BLOCK).contains(&i) || (end..end + BLOCK).contains(&i) {
                continue;
            }
            let expected = if (start..end).contains(&i) {
                let level = if (i - start) % 48000 < 24000 {
                    gain
                } else {
                    -gain
                };
                let echo = f64::from(level) / 32768.;
                if i < first_stop {
                    (0.125 + echo, -0.25 + 2. * echo)
                } else {
                    (echo, 2. * echo)
                }
            } else {
                (0., 0.)
            };
            let value =
                |offset: usize| f64::from_le_bytes(sample[offset..offset + 8].try_into().unwrap());
            assert_eq!((value(0), value(8)), expected, "run {run}, frame {i}");
        }
    }
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn audio_scene_ready_checks_only_the_surviving_reservation_after_track_cancel() {
    check_ready_survivors(AUDIO_SCENE);
}

fn check_ready_survivors(xml: &str) {
    let root = Capture::new();
    for (run, cancel) in [(1, 2), (2, 2), (3, 1)] {
        let doc = audio_document(xml);
        let options = audio_options(&root);
        fs::write(root.0.join("echo.wav"), stereo_take()).unwrap();
        fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
        let (graph, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        let mut session = EngineSession::prepare_audio_clip(
            root.config(&format!("partial-ready-{run}.pcm")),
            &media.unwrap(),
            run,
        )
        .unwrap();
        let launch = |key| ClipLaunch {
            track_key: key,
            instance_id: graph
                .clips
                .iter()
                .find(|c| c.track_key == key)
                .unwrap()
                .instance_id,
            entry: ClipEntry::FromStart,
        };
        let first = session
            .reserve_clips(&[launch(1)], ClipGrid::Immediate, true)
            .unwrap();
        applied(&mut session, first);
        let pending = session
            .reserve_clip_changes(
                &[
                    ClipChange {
                        track_key: 1,
                        source: ClipSource::Stopped,
                        entry: ClipEntry::FromStart,
                    },
                    ClipChange {
                        track_key: 2,
                        source: ClipSource::Clip(launch(2).instance_id),
                        entry: ClipEntry::FromStart,
                    },
                ],
                ClipGrid::Beat,
                false,
            )
            .unwrap();
        wait(&mut session, |state| {
            state.tracks[..2]
                .iter()
                .all(|t| t.pending.is_some_and(|p| p.command_id == pending.id()))
                .then_some(())
        });
        session.cancel_clip_track(&pending, cancel).unwrap();
        let survivor = 3 - cancel;
        wait(&mut session, |state| {
            (state.tracks[cancel as usize - 1].pending.is_none()
                && state.tracks[survivor as usize - 1]
                    .pending
                    .is_some_and(|p| p.command_id == pending.id()))
            .then_some(())
        });
        if run == 1 {
            fs::remove_file(root.0.join("echo.wav")).unwrap();
        } else {
            options
                .audio_revoked
                .store(true, std::sync::atomic::Ordering::Release);
        }
        let ready = session.ready_clips(&pending);
        if survivor == 1 {
            ready.unwrap();
            let stopped = frame(&applied(&mut session, pending));
            let state = state_after(&mut session, stopped + BLOCK);
            assert_eq!(state.tracks[0].source, ClipSource::Stopped);
            assert_eq!(state.tracks[1].source, ClipSource::Score);
        } else {
            assert!(matches!(ready, Err(DeliveryError::Rejected(_))));
        }
        session.stop().unwrap();
    }
}

const MIXED_SCENE: &str = include_str!("fixtures/mixed-scene.blue");

#[test]
fn mixed_scene_needs_the_complete_granted_recording_set_even_for_synth_launch() {
    let root = Capture::new();
    let doc = audio_document(MIXED_SCENE);
    let options = audio_options(&root);
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    assert!(blue_host::prepare_launcher(&doc, false, &options).is_err());
    fs::write(root.0.join("echo.wav"), stereo_take()).unwrap();
    assert!(blue_host::prepare_launcher(&doc, false, &Default::default()).is_err());
    assert!(
        blue_host::prepare_launcher(&doc, false, &options)
            .unwrap()
            .2
            .is_some()
    );
    options
        .audio_revoked
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(blue_host::prepare_launcher(&doc, false, &options).is_err());
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn mixed_scene_repeats_notes_and_two_readers_until_individual_and_global_stop() {
    let root = Capture::new();
    let doc = audio_document(MIXED_SCENE);
    fs::write(root.0.join("take.wav"), stereo_take()).unwrap();
    for run in 1..=2 {
        let echo = root.0.join("echo.wav");
        let mut wave = stereo_take();
        let level = run as i16 * 2048;
        for frame in wave[44..].chunks_exact_mut(4) {
            frame[..2].copy_from_slice(&level.to_le_bytes());
            frame[2..].copy_from_slice(&(-level).to_le_bytes());
        }
        fs::write(&echo, wave).unwrap();
        let options = audio_options(&root);
        let (graph, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        let name = format!("mixed-{run}.pcm");
        let mut session =
            EngineSession::prepare_audio_clip(root.config(&name), &media.unwrap(), run).unwrap();
        let launches = graph
            .clips
            .iter()
            .map(|bin| ClipLaunch {
                track_key: bin.track_key,
                instance_id: bin.instance_id,
                entry: ClipEntry::FromStart,
            })
            .collect::<Vec<_>>();
        let launch = session
            .reserve_clips(&launches, ClipGrid::Immediate, true)
            .unwrap();
        let start = frame(&applied(&mut session, launch));
        let state = state_after(&mut session, start + 48000 + 4096);
        assert_eq!(state.tracks.len(), 3);
        assert!(
            state
                .tracks
                .iter()
                .all(|t| matches!(t.source, ClipSource::Clip(_)))
        );
        // Replacing the recording must also prevent an isolated new synth
        // launch through this same stale publication, without blocking Stop.
        fs::write(&echo, stereo_take()).unwrap();
        let pulse = launches.iter().find(|c| c.track_key == 2).unwrap();
        assert!(matches!(
            session.reserve_clips(std::slice::from_ref(pulse), ClipGrid::Immediate, true),
            Err(DeliveryError::Rejected(_))
        ));
        let stop = session
            .stop_clip(pulse.track_key, pulse.instance_id)
            .unwrap();
        let stopped = frame(&applied(&mut session, stop));
        let state = state_after(&mut session, stopped + 26000);
        assert_eq!(state.tracks[1].source, ClipSource::Stopped);
        assert!(matches!(state.tracks[0].source, ClipSource::Clip(_)));
        assert!(matches!(state.tracks[2].source, ClipSource::Clip(_)));
        let stop = session.stop_all_clips(ClipGrid::Immediate).unwrap();
        let end = frame(&applied(&mut session, stop));
        state_after(&mut session, end + 4096);
        session.stop().unwrap();

        let path = root.0.join(name);
        let left = mono(&path);
        let bytes = fs::read(path).unwrap();
        let right: Vec<_> = bytes[16..]
            .chunks_exact(16)
            .map(|s| f64::from_le_bytes(s[8..].try_into().unwrap()))
            .collect();
        let offset = f64::from(level) / 32768.;
        for (channel, base) in [(&left, 0.125 + offset), (&right, -0.25 - offset)] {
            assert!(channel[..start as usize].iter().all(|&x| x == 0.));
            // 750 Hz is one period per control block. The two recordings
            // add a known DC level while the instrument repeats every 0.5 s.
            for cycle in [start, start + 24000, start + 48000] {
                assert!((gain_over(channel, cycle, 750., 64) - 0.125).abs() < 0.001);
                assert!((channel[cycle as usize] - base).abs() < 0.001);
            }
            assert!(
                channel[(start + 19000) as usize..(start + 23900) as usize]
                    .iter()
                    .all(|&x| x == base)
            );
            assert!(
                channel[(stopped + 4096) as usize..end as usize]
                    .iter()
                    .all(|&x| x == base)
            );
            assert!(
                channel[(end + BLOCK) as usize..(end + 4096) as usize]
                    .iter()
                    .all(|&x| x == 0.)
            );
        }
    }
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn mixed_scene_ready_checks_only_the_surviving_reservation_after_track_cancel() {
    check_ready_survivors(MIXED_SCENE);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn observed_stop_releases_the_playing_clip_and_preserves_its_pending_relaunch() {
    let mut graph = graph();
    graph.tempo[0].bpm = 30.; // Eight seconds before the same instance restarts.
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips(root.config("observed.pcm"), &graph, 1).unwrap();
    let launch = ClipLaunch {
        track_key: 1,
        instance_id: 10,
        entry: ClipEntry::FromStart,
    };
    let play = session
        .reserve_clips(&[launch], ClipGrid::Immediate, true)
        .unwrap();
    let start = frame(&applied(&mut session, play));
    state_after(&mut session, start + u64::from(RATE / 10));
    let next = session
        .reserve_clips(&[launch], ClipGrid::Bar, true)
        .unwrap();
    wait(&mut session, |state| {
        (!state.commands_in_flight
            && state.tracks[0]
                .pending
                .is_some_and(|p| p.command_id == next.id()))
        .then_some(())
    });
    let observed = session.observe_clips().unwrap();
    assert_eq!(observed.tracks[0].source, ClipSource::Clip(10));
    assert_eq!(observed.tracks[0].pending.unwrap().command_id, next.id());
    let stop = session.stop_observed_clip(1, 10, observed.clone()).unwrap();
    assert!(matches!(
        session.stop_observed_clip(1, 10, observed),
        Err(DeliveryError::Fenced)
    ));
    let stopped = applied(&mut session, stop);
    assert!(stopped.releases > 0);
    let state = state_after(&mut session, frame(&stopped) + BLOCK * 3);
    assert_eq!(state.tracks[0].source, ClipSource::Stopped);
    assert_eq!(state.tracks[0].pending.unwrap().command_id, next.id());
    session.stop().unwrap();
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn mixed_note_edit_and_undo_keep_both_readers_until_stop() {
    use blue_data::project::{ClipsEdit, ClipsSlot, ProjectOperation};
    let root = Capture::new();
    let mut doc = audio_document(MIXED_SCENE);
    for name in ["take.wav", "echo.wav"] {
        fs::write(root.0.join(name), stereo_take()).unwrap();
    }
    let options = audio_options(&root);
    let (graph, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
    let mut session =
        EngineSession::prepare_audio_clip(root.config("refresh.pcm"), &media.unwrap(), 1).unwrap();
    let launches = graph
        .clips
        .iter()
        .map(|clip| ClipLaunch {
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            entry: ClipEntry::FromStart,
        })
        .collect::<Vec<_>>();
    let launch = session
        .reserve_clips(&launches, ClipGrid::Immediate, true)
        .unwrap();
    let start = frame(&applied(&mut session, launch));
    let publish = |session: &mut EngineSession, doc: &ProjectDocument| {
        let mut candidate = graph.clone();
        candidate.startup.csd_text.clear();
        let batch = doc
            .prepare_clip_updates(graph.compiled_graph.as_ref().unwrap(), None)
            .unwrap();
        let pulse = candidate
            .clips
            .iter_mut()
            .find(|c| c.clip_id == "pulse")
            .unwrap();
        pulse.events.clone_from(&batch.updates[0].events);
        session.publish_clips_revision(candidate, None).unwrap()
    };
    state_after(&mut session, start + 4096);
    // The installation owns private bytes. Editing notes must never need to
    // resolve the original files, even if they disappeared during playback.
    fs::remove_file(root.0.join("echo.wav")).unwrap();
    let edit = doc
        .submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "hit".into(),
                    group_id: "launcher".into(),
                    track_id: "keys".into(),
                },
                clip_id: "pulse".into(),
                text: "i1 0 0.375 1500 0.125".into(),
            },
        )))
        .unwrap()
        .unwrap();
    let revision = publish(&mut session, &doc);
    state_after(&mut session, start + 24000 + 4096);
    let mut forged = graph.clone();
    forged
        .clips
        .iter_mut()
        .find(|c| c.clip_id == "take")
        .unwrap()
        .looping = false;
    assert!(matches!(
        session.publish_clips_revision(forged, None),
        Err(DeliveryError::Rejected(_))
    ));
    doc.replay(&edit.inverse).unwrap();
    assert!(publish(&mut session, &doc) > revision);
    state_after(&mut session, start + 48000 + 18000);
    options
        .audio_revoked
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(matches!(
        session.publish_clips_revision(graph, None),
        Err(DeliveryError::Rejected(_))
    ));
    let stop = session.stop_all_clips(ClipGrid::Immediate).unwrap();
    let end = frame(&applied(&mut session, stop));
    state_after(&mut session, end + 4096);
    session.stop().unwrap();
    let left = mono(&root.0.join("refresh.pcm"));
    // The shorter reader contributes +0.125 throughout. The longer reader
    // contributes -0.5 outside its middle half, +0.125 inside it.
    for (cycle, pitch) in [750., 1500., 750.].into_iter().enumerate() {
        let first = start + cycle as u64 * 24000;
        for offset in [0, 8192, 15040] {
            assert!((gain_over(&left, first + offset, pitch, 640) - 0.125).abs() < 0.001);
        }
    }
    for offset in (0..48000).step_by(64) {
        let base = if (12000..36000).contains(&offset) {
            0.25
        } else {
            -0.375
        };
        let at = start as usize + offset;
        // Average whole oscillator periods, avoiding a source discontinuity.
        if offset + 64 <= 12000 || (offset >= 12000 && offset + 64 <= 36000) || offset >= 36000 {
            let mean = left[at..at + 64].iter().sum::<f64>() / 64.;
            assert!((mean - base).abs() < 0.001, "offset {offset}: {mean}");
        }
    }
    assert!(
        left[(end + BLOCK) as usize..(end + 4096) as usize]
            .iter()
            .all(|sample| *sample == 0.)
    );
}

#[test]
#[ignore = "Requires Blue Engine paced-null capture"]
fn mixed_publication_waits_for_ready_retrigger_and_quantized_stop_all() {
    let root = Capture::new();
    let doc = audio_document(MIXED_SCENE);
    for name in ["take.wav", "echo.wav"] {
        fs::write(root.0.join(name), stereo_take()).unwrap();
    }
    let (graph, _, media) =
        blue_host::prepare_launcher(&doc, false, &audio_options(&root)).unwrap();
    let mut session =
        EngineSession::prepare_audio_clip(root.config("pending.pcm"), &media.unwrap(), 1).unwrap();
    let scene = graph
        .clips
        .iter()
        .map(|clip| ClipLaunch {
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            entry: ClipEntry::FromStart,
        })
        .collect::<Vec<_>>();
    let launch = session
        .reserve_clips(&scene, ClipGrid::Immediate, true)
        .unwrap();
    frame(&applied(&mut session, launch));
    let mut edited = graph.clone();
    edited
        .clips
        .iter_mut()
        .find(|clip| clip.clip_id == "pulse")
        .unwrap()
        .events[0]
        .pfields[3] = 1500.;
    let fenced =
        |session: &mut EngineSession, ticket: &ClipTicket, candidate: &PreparedClipScore| {
            wait(session, |state| {
                (!state.commands_in_flight
                    && state.tracks.iter().all(|track| {
                        track
                            .pending
                            .is_some_and(|entry| entry.command_id == ticket.id())
                    }))
                .then_some(())
            });
            assert!(matches!(
                session.publish_clips_revision(candidate.clone(), None),
                Err(DeliveryError::Fenced)
            ));
        };
    let retrigger = session
        .reserve_clips(&scene, ClipGrid::Beat, false)
        .unwrap();
    fenced(&mut session, &retrigger, &edited);
    session.ready_clips(&retrigger).unwrap();
    fenced(&mut session, &retrigger, &edited);
    frame(&applied(&mut session, retrigger));
    session.publish_clips_revision(edited, None).unwrap();
    let stop = session.stop_all_clips(ClipGrid::Beat).unwrap();
    fenced(&mut session, &stop, &graph);
    let end = frame(&applied(&mut session, stop));
    let state = state_after(&mut session, end + BLOCK * 3);
    assert!(
        state
            .tracks
            .iter()
            .all(|track| track.source == ClipSource::Stopped && track.pending.is_none())
    );
    session.stop().unwrap();
}

mod clips_launcher {
    mod routing;
}
