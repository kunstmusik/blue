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
    let first = first as usize;
    let count = RATE as usize / 20;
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
