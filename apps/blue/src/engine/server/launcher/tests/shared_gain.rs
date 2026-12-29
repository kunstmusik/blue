//! A powered launcher's engine clock advances before its first project beat.
use super::*;
use crate::history::ProjectHistory;
use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};

fn study(saved_range: &str) -> ProjectDocument {
    // Keep one low Clip sounding across history, with no second event in the window.
    let xml = dry_shared_xml()
        .replace("</blueData>", &format!("{saved_range}</blueData>"))
        .replace("t 0 240", "t 0 120")
        .replace(
            "blueMixerOut aTone, aTone",
            "blueMixerOut aTone, aTone * 0.5",
        )
        .replace("3.9 220 0.12", "15.9 220 0.12")
        .replacen("<subjectiveDuration>4", "<subjectiveDuration>16", 1)
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
            <soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>i1 8 2 550 0.12</score>
            </soundObject></track>"#,
        );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "shared.blue", "shared-clock");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn paste(history: &mut ProjectHistory) {
    // Use the study's bound stereo gain without its private opcode.
    let study = include_str!("../../../../../../../rust/fixtures/mixer-insert-study.blue");
    let post = study.split_once(r#"<effectsChain bin="post">"#).unwrap().1;
    let (body, rest) = post.split_once("<opcodeList>").unwrap();
    let widgets = rest
        .split_once("</opcodeList>")
        .unwrap()
        .1
        .split_once("</effect>")
        .unwrap()
        .0;
    let xml = format!("{body}{widgets}</effect>").replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true">
        <line version="2" min="0" max="1">
          <linePoint x="0" y="0.875"/><linePoint x="1.5" y="0.125"/>
          <linePoint x="4" y="0.75"/>
        </line></parameter>"#,
    );
    let doc = history.document();
    let edit = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(xml.trim()).unwrap(),
    };
    let label = edit.label();
    let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
    history.perform(op, label, &[], None).unwrap().unwrap();
}

fn power(doc: &ProjectDocument, player: &mut Player, capture: std::path::PathBuf) {
    let startup = Startup {
        runtime: Runtime::default(),
        document: doc.clone(),
        directory: None,
        host: Default::default(),
        for_play: false,
        ordinary: None,
        metering: false,
        log: player.log.clone(),
        capture_path: Some(capture),
    };
    let (run, _) = startup
        .start(LauncherCommand::Power, player.generation.clone())
        .unwrap();
    player.compiled = Some(Compiled::new(doc.document_id(), &doc.history_state(), None));
    player.keep_transport(doc);
    player.server = Some(run);
}

fn wait(player: &mut Player, ready: impl Fn(&LauncherStatus, &ClipSessionState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        player.poll();
        let status = player.clips_status().expect("shared launcher retired");
        if status.state.as_deref().is_some_and(|s| ready(status, s)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{status:?}: {}",
            player.messages()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null capture only"]
fn shared_master_gain_tracks_project_beats_through_paste_undo_and_redo() {
    let mut history = ProjectHistory::new(study(""));
    let doc = history.document();
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("held.pcm");
    let mut player = Player::default();
    let receipts = player.watch_mixer_adoptions();
    power(doc, &mut player, capture.clone());
    let owner = player.server.as_ref().unwrap().token();

    // Let the engine pass half a second at beat zero. An elapsed-time
    // writer would already be a full beat ahead at launch.
    wait(&mut player, |s, state| {
        s.input.ready() && state.frame >= 24_000
    });
    let parked = player.clips_status().unwrap();
    let id = parked.run;
    assert_eq!(parked.state.as_ref().unwrap().beat, 0.);
    player.command_clips_for(doc, id, launch()).unwrap();
    wait(&mut player, |s, state| {
        sounding(s, "low").is_some_and(|(track, _)| {
            s.activations
                .get(&track)
                .is_some_and(|&(frame, _)| state.frame >= frame + 12_000)
        })
    });
    let active = player.clips_status().unwrap();
    let (track, instance) = sounding(active, "low").unwrap();
    let activation = active.activations[&track];
    let start = activation.0;
    let transport = active.state.as_ref().unwrap().run_token;

    let mut frames = [0; 3];
    for (step, travel) in [None, Some(false), Some(true)].into_iter().enumerate() {
        if let Some(redo) = travel {
            history.travel(redo).unwrap().unwrap();
        } else {
            paste(&mut history);
        }
        let doc = history.document();
        let kind = history.live_change(step == 1).unwrap();
        assert_eq!(
            player.reconcile(Some((doc, kind))),
            None,
            "{}",
            player.messages()
        );
        let (revision, audible, adopted) = receipts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((revision, audible), (doc.revision(), step as u64 + 1));
        frames[step] = adopted;
        // Undo after the slope changes, then allow the retirement to settle.
        let until = if step == 0 {
            start + 52_800
        } else {
            adopted + 12_000
        };
        wait(&mut player, |_, s| s.frame >= until);
        let current = player.clips_status().unwrap();
        assert!(Arc::ptr_eq(
            &owner,
            &player.server.as_ref().unwrap().token()
        ));
        assert_eq!(current.run, id);
        let state = current.state.as_ref().unwrap();
        assert_eq!(state.run_token, transport);
        assert_eq!(sounding(current, "low"), Some((track, instance)));
        assert_eq!(current.activations[&track], activation);
        let held = state.tracks.iter().find(|t| t.track_key == track).unwrap();
        let (phase, period) = held.phase_frames.unwrap();
        let elapsed = (state.frame - start) as f64;
        assert!(elapsed < period && (phase - elapsed).abs() <= 64.);
        assert!(player.mixer_warning().is_none(), "{}", player.messages());
    }
    assert!(receipts.try_recv().is_err());
    captured_lanes(player, capture, |pcm, lane| {
        verify(pcm, lane, start, frames)
    });
}

fn captured_lanes(
    mut player: Player,
    capture: std::path::PathBuf,
    verify_lane: impl Fn(&[f64], usize),
) {
    let worker = player.server.as_mut().unwrap().worker.take().unwrap();
    player.stop();
    worker.join().unwrap().unwrap();
    let bytes = std::fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (frames_pcm, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    for lane in 0..2 {
        let pcm = frames_pcm
            .iter()
            .map(|frame| {
                let offset = lane * 8;
                f64::from_le_bytes(frame[offset..offset + 8].try_into().unwrap())
            })
            .collect::<Vec<_>>();
        verify_lane(&pcm, lane);
    }
}

fn amount(beat: f64) -> f64 {
    if beat < 1.5 {
        0.875 - 0.5 * beat
    } else {
        0.125 + 0.25 * (beat - 1.5)
    }
}

fn verify(pcm: &[f64], lane: usize, start: u64, [paste, undo, redo]: [u64; 3]) {
    assert!(paste >= start + 12_000 && paste < start + 36_000);
    assert!(undo >= start + 52_800 && redo >= undo + 12_000 && redo + 8_000 < start + 96_000);
    // Eleven complete cycles at 220 Hz. Comparing each sample against
    // the same dry period catches phase resets throughout all three fades.
    let dry = start + 4_800;
    let reference = &pcm[dry as usize..dry as usize + 2_400];
    let peak = reference.iter().copied().fold(0., f64::max);
    let expected = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
    assert!((peak - expected).abs() < 1e-4);
    let fade = |i: u64| (i as f64 / 479.).min(1.);
    for frame in dry..redo + 8_000 {
        let mix = if frame < paste {
            0.
        } else if frame < undo {
            fade(frame - paste)
        } else if frame < redo {
            1. - fade(frame - undo)
        } else {
            fade(frame - redo)
        };
        let block = frame - frame % 64;
        // A retiring writer may hold the preceding block during Undo.
        let first = if (undo..redo).contains(&frame) {
            undo - 64
        } else {
            block
        };
        let sample = reference[((frame - dry) % 2_400) as usize];
        let scaled = |k: u64| sample * (1. + mix * (amount((k - start) as f64 / 24_000.) - 1.));
        let (a, b) = (scaled(first), scaled(block));
        let actual = pcm[frame as usize];
        assert!(
            (a.min(b) - 1e-6..=a.max(b) + 1e-6).contains(&actual),
            "lane {lane}, frame {frame}: {actual} vs {a}..{b}"
        );
    }
}

// At 120 BPM the first crossing is 55,680 frames from Clip launch.
// Each repeat spans 44,160 frames (202.4 oscillator cycles), so a voice
// restart cannot reproduce the original dry phase across the two wraps.
const END: u64 = 55_680;
const PERIOD: u64 = 44_160;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null capture only"]
fn shared_master_gain_repeats_the_saved_score_range_under_one_held_clip() {
    let mut history = ProjectHistory::new(study(
        "<renderStartTime>0.48</renderStartTime><renderEndTime>2.32</renderEndTime>\
         <loopRendering>true</loopRendering>",
    ));
    let doc = history.document();
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("wrapped.pcm");
    let mut player = Player::default();
    let receipts = player.watch_mixer_adoptions();
    power(doc, &mut player, capture.clone());
    let owner = player.server.as_ref().unwrap().token();
    wait(&mut player, |s, state| {
        s.input.ready() && state.frame >= 24_000
    });
    let parked = player.clips_status().unwrap();
    let id = parked.run;
    let range = Some((0.48, 2.32));
    assert_eq!(parked.state.as_ref().unwrap().loop_range, range);
    player.command_clips_for(doc, id, launch()).unwrap();
    wait(&mut player, |s, state| {
        sounding(s, "low").is_some_and(|(track, _)| {
            s.activations
                .get(&track)
                .is_some_and(|&(frame, _)| state.frame >= frame + 8_000)
        })
    });
    let active = player.clips_status().unwrap();
    let voice = sounding(active, "low").unwrap();
    let activation = active.activations[&voice.0];
    let start = activation.0;
    let transport = active.state.as_ref().unwrap().run_token;
    assert!(!active.state.as_ref().unwrap().score_participating);
    player
        .command_clips_for(doc, id, LauncherCommand::PlayScore)
        .unwrap();
    wait(&mut player, |_, state| state.score_participating);

    paste(&mut history);
    let doc = history.document();
    let kind = history.live_change(false).unwrap();
    assert_eq!(
        player.reconcile(Some((doc, kind))),
        None,
        "{}",
        player.messages()
    );
    let (revision, audible, adopted) = receipts.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!((revision, audible), (doc.revision(), 1));
    assert!(adopted >= start + 8_000 && adopted + 4_800 < start + END);

    for pass in 0..=2 {
        let until = start
            + if pass == 0 {
                END - 8_000
            } else {
                END + (pass - 1) * PERIOD + 8_000
            };
        wait(&mut player, |_, state| state.frame >= until);
        let current = player.clips_status().unwrap();
        let state = current.state.as_ref().unwrap();
        assert_eq!(state.loop_range, range);
        assert!(state.score_participating);
        assert_eq!(state.pass, pass);
        let elapsed = state.frame - start;
        let beat = (elapsed - pass * PERIOD) as f64 / 24_000.;
        assert!((state.beat - beat).abs() < 1e-5, "{state:?}");
        assert!(Arc::ptr_eq(
            &owner,
            &player.server.as_ref().unwrap().token()
        ));
        assert_eq!(current.run, id);
        assert_eq!(state.run_token, transport);
        assert_eq!(sounding(current, "low"), Some(voice));
        assert_eq!(current.activations[&voice.0], activation);
        let held = state
            .tracks
            .iter()
            .find(|t| t.track_key == voice.0)
            .unwrap();
        let (phase, period) = held.phase_frames.unwrap();
        assert!((phase - elapsed as f64).abs() <= 64. && (elapsed as f64) < period);
        assert!(player.mixer_warning().is_none(), "{}", player.messages());
    }
    assert!(receipts.try_recv().is_err());
    captured_lanes(player, capture, |pcm, lane| {
        let dry = start + 4_800;
        let reference = &pcm[dry as usize..dry as usize + 2_400];
        let peak = reference.iter().copied().fold(0., f64::max);
        let expected = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
        assert!((peak - expected).abs() < 1e-4);
        for frame in adopted + 480..start + END + PERIOD + 4_800 {
            let block = frame - frame % 64 - start;
            let project = if block < END {
                block
            } else {
                END - PERIOD + (block - END) % PERIOD
            };
            let sample = reference[((frame - dry) % 2_400) as usize];
            let expected = sample * amount(project as f64 / 24_000.);
            let actual = pcm[frame as usize];
            assert!(
                (actual - expected).abs() < 1e-6,
                "lane {lane}, frame {frame}: {actual} vs {expected}"
            );
        }
    });
}
