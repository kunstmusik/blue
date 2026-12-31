//! A route must become audible while the old source still owns the Track.
//! The two changes are confirmed on different clocks.
use super::*;

fn handoff_project(two_tracks: bool) -> String {
    // New Score attacks every beat, so Return need not resurrect an old note.
    // Only the held sibling marks its attacks on the right channel.
    let notes: String = (0..60)
        .map(|beat| format!("i1 {beat} 1 2250 0.08\n"))
        .collect();
    let mut xml = voices(true)
        .replace("t 0 240", "t 0 60")
        .replace("i1 0 60 2250 0.08", &notes)
        .replace("60 880 0.12", "60 3000 0.08")
        .replace("60 220 0.12", "60 1500 0.12")
        .replace("aTone poscil p5, p4\naAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack", "aTone poscil p5, p4\nblueMixerOut aTone, aTone * 0.5");
    // Leave the attack probe only in the first voice.
    xml = xml.replacen(
        "blueMixerOut aTone, aTone * 0.5",
        "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
        1,
    );
    if two_tracks {
        // Move the other instrument and its strip under First. Now both
        // public numbers are chosen by Track ownership, not event p1.
        let voice = xml
            .split_once("<instrumentAssignment ")
            .unwrap()
            .1
            .split_once('>')
            .unwrap()
            .1
            .split_once("</instrumentAssignment>")
            .unwrap()
            .0
            .to_owned();
        xml.replace_range(
            xml.find("<instrumentAssignment ").unwrap()..xml.find("</arrangement>").unwrap(),
            "",
        );
        let start = xml.find(r#"<channel association="7">"#).unwrap();
        let end = start + xml[start..].find("</channel>").unwrap() + "</channel>".len();
        let strip = xml[start..end].replace(
            r#"association="7"><name>Lead</name>"#,
            r#"association="first"><name/>"#,
        );
        xml.replace_range(start..end, "");
        xml = xml
            .replacen("</channelList>", &format!("{strip}</channelList>"), 1)
            .replace(
                r#"uniqueId="first">"#,
                &format!(r#"uniqueId="first">{voice}"#),
            );
    }
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "handoff.blue", "before-save");
    assert!(report.ok, "{report:?}");
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn score_first_routes_an_embedded_track_before_its_reserved_clip(cx: &mut TestAppContext) {
    exercise(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn clips_first_hands_back_one_embedded_track_and_replays_the_powered_mix(cx: &mut TestAppContext) {
    exercise(cx, true);
}

fn exercise(cx: &mut TestAppContext, powered: bool) {
    let (dir, _, input) = editable(&handoff_project(powered));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("track-handoff.pcm");
    let player = capture(&shell, cx, &pcm);
    if powered {
        power_and_launch(&shell, &player, cx);
    } else {
        click_transport(cx, "blue-play");
        settle(&player, cx, 0);
    }
    let (run, token, key, instance) = cx.update(|_, cx| {
        let p = player.read(cx);
        let status = p.clips_status().expect("shared launcher");
        let high = status
            .bindings
            .iter()
            .find(|b| b.clip_id == "high")
            .unwrap();
        let state = status.state.as_ref().unwrap();
        assert_eq!(status.powered, powered);
        assert_ne!(state.score_participating, powered);
        (
            status.run,
            state.run_token,
            high.track_key,
            high.instance_id,
        )
    });
    let snapshot = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(p.active() && !p.failed, "{}", p.messages());
            let status = p.clips_status().unwrap();
            let state = status.state.as_ref().unwrap();
            assert_eq!((status.run, state.run_token), (run, token));
            assert!(state.score_participating);
            let track = state.tracks.iter().find(|t| t.track_key == key).unwrap();
            (
                state.beat,
                track.source,
                track.pending,
                status.activations.get(&key).copied(),
            )
        })
    };
    let clip = ClipSource::Clip(instance);
    let siblings = usize::from(powered);
    if powered {
        join(&shell, &player, cx);
        assert_eq!(snapshot(cx).1, clip);
        command(
            &shell,
            &player,
            cx,
            LauncherCommand::Return(vec![key], ClipGrid::Immediate),
        );
        settle(&player, cx, siblings);
    }
    // Wait for a fresh scheduled attack and enough space before a bar.
    let deadline = Instant::now() + Duration::from_secs(8);
    while !(1.1..1.7).contains(&(snapshot(cx).0 % 4.)) {
        assert!(Instant::now() < deadline, "waiting for Score beat");
        drive(cx);
    }
    let mut cursor = 0;
    let mut measure = |cx: &mut VisualTestContext, from_clip: bool, paths: f64, attacks: usize| {
        let size = || fs::metadata(&pcm).unwrap().len();
        let target = size() + (4 * WINDOW * 16) as u64;
        let deadline = Instant::now() + Duration::from_secs(5);
        while size() < target {
            drive(cx);
            assert!(Instant::now() < deadline, "waiting for stereo capture");
        }
        let held = 0.12 * gain(-9.);
        let moving = 0.08 * gain(-15.) * paths;
        let bytes = fs::read(&pcm).unwrap();
        let frames = bytes[16..].as_chunks::<16>().0;
        for (frame, pair) in frames.iter().enumerate().skip(frames.len() - WINDOW) {
            // All three frequencies complete whole cycles per 64-frame block.
            let t = std::f64::consts::TAU * (frame % 64) as f64 / RATE as f64;
            let hz = if from_clip { 3000. } else { 2250. };
            let reference = held * (1500. * t).sin() + moving * (hz * t).sin();
            for (lane, scale) in [(0, 1.), (8, 0.5)] {
                let actual = f64::from_le_bytes(pair[lane..lane + 8].try_into().unwrap());
                assert!(
                    (actual - reference * scale).abs() < 0.0001,
                    "frame {frame}, lane {lane}, {hz} Hz, {paths} paths: {actual} vs {}",
                    reference * scale
                );
            }
        }
        check_attacks(&pcm, &mut cursor, attacks, gain(-9.));
        frames.len() as u64
    };
    measure(cx, false, 1., 1);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    let reserve = |cx: &mut VisualTestContext, action, destination| {
        command(&shell, &player, cx, action);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            drive(cx);
            let (beat, _, pending, _) = snapshot(cx);
            if let Some(pending) = pending {
                assert_eq!(pending.source, destination);
                let at = pending.crossing.unwrap();
                assert!(at.beat > beat);
                assert!((at.beat / 4. - (at.beat / 4.).round()).abs() < 1e-8);
                break at.frame;
            }
            assert!(
                Instant::now() < deadline,
                "missing reservation at beat {beat}"
            );
        }
    };
    let high = || LauncherCommand::Scene {
        changes: vec![LauncherChange::Play {
            clip_id: "high".into(),
            entry: ClipEntry::FromStart,
        }],
        grid: ClipGrid::Bar,
    };
    let launch_frame = reserve(cx, high(), clip);
    apply(&shell, cx, |doc| {
        let [reed, _, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        assert_eq!(reed.association, "second");
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: reed.id,
            tap: MixerTap::Post,
            destination: room.id,
        }))
        .into()
    });
    assert!(measure(cx, false, 2., 0) < launch_frame);
    let (_, source, pending, _) = snapshot(cx);
    assert_eq!(source, ClipSource::Score);
    assert_eq!(pending.unwrap().crossing.unwrap().frame, launch_frame);
    settle(&player, cx, siblings + 1);
    let (_, source, _, activation) = snapshot(cx);
    assert_eq!(source, clip);
    assert_eq!(activation.unwrap().0, launch_frame);
    measure(cx, true, 2., 0);
    apply(&shell, cx, |_| Command::Undo);
    measure(cx, true, 1., 0);
    let returning = reserve(
        cx,
        LauncherCommand::Return(vec![key], ClipGrid::Bar),
        ClipSource::Score,
    );
    apply(&shell, cx, |_| Command::Redo);
    assert!(measure(cx, true, 2., 0) < returning);
    settle(&player, cx, siblings);
    let (_, source, _, activation) = snapshot(cx);
    assert_eq!(source, ClipSource::Score);
    assert_eq!(activation.unwrap().0, returning);
    measure(cx, false, 2., 0);
    if powered {
        // A cancelled handoff must not survive into the parked session.
        reserve(cx, high(), clip);
        let pending = snapshot(cx).2.unwrap().command_id;
        let request = cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .results
                .iter()
                .find(|r| r.native_id == Some(pending))
                .unwrap()
                .request
        });
        let cancel = cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let doc = project.read(cx).document().unwrap().clone();
            player.update(cx, |p, _| {
                p.command_clips_for(&doc, run, LauncherCommand::Cancel(request))
                    .unwrap()
            })
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .results
                .iter()
                .any(|r| r.request == cancel && r.code == ClipResultCode::Cancelled)
        }) {
            drive(cx);
            assert!(Instant::now() < deadline, "missing cancellation");
        }
        assert_eq!(snapshot(cx).1, ClipSource::Score);
        assert!(snapshot(cx).2.is_none());
        click_transport(cx, "blue-stop");
        let deadline = Instant::now() + Duration::from_secs(6);
        while !cx.update(|_, cx| {
            let p = player.read(cx);
            let s = p.clips_status().unwrap();
            assert_eq!(s.run, run);
            !p.transport_pending()
                && s.state.as_ref().unwrap().transport == ScheduledTransport::Parked
        }) {
            drive(cx);
            assert!(Instant::now() < deadline);
        }
        click_transport(cx, "blue-play");
        settle(&player, cx, 0);
        cx.update(|_, cx| {
            let p = player.read(cx);
            let status = p.clips_status().unwrap();
            assert_eq!(status.run, run);
            let state = status.state.as_ref().unwrap();
            assert_ne!(state.run_token, token);
            assert!(state.score_participating);
        });
        measure(cx, false, 2., 1);
    }
    stop(&shell, &player, cx);
}
