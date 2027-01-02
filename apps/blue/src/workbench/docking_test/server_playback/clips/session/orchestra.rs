mod bank;
use super::*;
use crate::engine::OrchestraApplyStatus;

// The held Track is not phase-aligned to a control block. Anchor its
// oscillator to the original activation, including after another launch.
fn check_mix(cx: &mut VisualTestContext, witness: &Witness<'_>, first: f64) {
    let start = fs::metadata(witness.path).map_or(0, |m| m.len());
    let deadline = Instant::now() + Duration::from_secs(5);
    while fs::metadata(witness.path).map_or(0, |m| m.len()) < start + (WINDOW * 16 * 4) as u64 {
        drive(cx);
        assert!(Instant::now() < deadline, "waiting for fresh stereo PCM");
    }
    cx.update(|_, cx| {
        let player = witness.player.read(cx);
        let status = player.clips_status().unwrap();
        assert_eq!(status.run, witness.run);
        assert_eq!(HeldClip::observe(status), witness.held);
        assert!(!status.state.as_ref().unwrap().score_participating);
    });
    let bytes = fs::read(witness.path).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let level = 0.12 * 10_f64.powf(-6. / 20.);
    for (frame, pair) in frames.iter().enumerate().skip(frames.len() - WINDOW) {
        let time = std::f64::consts::TAU / RATE as f64;
        // Both First Track pitches complete whole cycles per block.
        let phase = (frame as f64 - witness.held.activation.0 as f64) * time;
        let expected = level * ((phase * 1560.).sin() + (frame as f64 * time * first).sin());
        for sample in pair.as_chunks::<8>().0 {
            let actual = f64::from_le_bytes(*sample);
            assert!(
                (actual - expected).abs() < 0.0001,
                "First Track {first} Hz, frame {frame}: {actual} vs {expected}"
            );
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared Orchestra and paced null PCM"]
fn clip_first_apply_keeps_the_held_voice_and_changes_the_next_attack(cx: &mut TestAppContext) {
    // Refresh the idle loop, then Apply a body. Both edits should be audible
    // together on the next scene launch, leaving Second held.
    let xml = dry_score_and_clips()
        .replace("60 220 0.12", "60 2250 0.12")
        .replace("60 880 0.12", "60 1560 0.12")
        .replace(
            r#"trackId="second" mode="oneShot""#,
            r#"trackId="first" mode="loop""#,
        )
        .replace(
            "<subjectiveDuration>1</subjectiveDuration>",
            "<subjectiveDuration>64</subjectiveDuration>",
        )
        .replace("i1 0 .75 660 0.12", "i1 0 60 2250 0.12");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("clip-apply.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.run_until_parked();
    cx.dispatch_action(crate::ShowClips);
    click_transport(cx, "clips-launch-scene-0");
    settle(&player, cx, 2);
    let witness = Witness::new(cx, &pcm, &player, false);
    check_mix(cx, &witness, 2250.);

    use blue_data::project::{ClipsEdit, ClipsSlot};
    let wire = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .applied_wire_revision
    });
    apply(&shell, cx, |doc| {
        ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "hit".into(),
                group_id: "launcher".into(),
                track_id: "first".into(),
            },
            clip_id: "short".into(),
            text: "i1 0 60 3000 0.12".into(),
        }))
        .into()
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        drive(cx);
        if cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("editable")
            };
            let revision = project.read(cx).history().unwrap().document().revision();
            let p = player.read(cx);
            let s = p.clips_status().unwrap();
            assert!(
                p.active() && !p.failed && !s.clips_waiting && Instant::now() < deadline,
                "refresh {:?}: {}",
                s.clip_notice,
                p.messages()
            );
            s.clip_refresh_revision == revision
                && s.state.as_ref().unwrap().applied_wire_revision > wire
        }) {
            break;
        }
    }
    check_mix(cx, &witness, 2250.);

    cx.dispatch_action(crate::ShowOrchestra);
    cx.run_until_parked();
    let (project, id, revision, replacement) = cx.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let project = project.clone();
        let doc = project.read(cx).document().unwrap();
        let revision = doc.revision();
        let target = doc.instrument_targets().remove(0);
        let replacement = target.text.unwrap().replace("p4\n", "p4 + 750\n");
        let body = project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .body
            .clone()
            .unwrap();
        body.update(cx, |e, cx| e.set_value(replacement.clone(), window, cx));
        (project, target.id, revision, replacement)
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("orchestra-apply-modified").is_some());
    click_transport(cx, "orchestra-apply-audio");
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        drive(cx);
        if cx.update(|_, cx| {
            let p = player.read(cx);
            let history = project.read(cx).history().unwrap();
            let doc = history.document();
            let status = p.orchestra_apply_status(doc, &id, &replacement);
            assert!(
                p.active() && !p.failed && Instant::now() < deadline,
                "{status:?}: {}",
                p.messages()
            );
            if status != OrchestraApplyStatus::Loaded {
                return false;
            }
            assert!(history.dirty());
            assert_eq!(doc.revision(), revision + 1);
            assert_eq!(
                doc.instrument_targets()[0].text.as_ref(),
                Some(&replacement)
            );
            assert!(!p.orchestra_apply_busy());
            true
        }) {
            break;
        }
    }
    assert!(cx.debug_bounds("orchestra-apply-modified").is_none());
    assert!(cx.debug_bounds("orchestra-apply-audio").is_none());
    check_mix(cx, &witness, 2250.);

    cx.dispatch_action(crate::ShowClips);
    click_transport(cx, "clips-launch-scene-1");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        drive(cx);
        if cx.update(|_, cx| {
            let status = player.read(cx).clips_status().unwrap();
            let hit = status
                .bindings
                .iter()
                .find(|b| b.clip_id == "short")
                .unwrap();
            status.state.as_ref().unwrap().tracks.iter().any(|track| {
                track.track_key == hit.track_key
                    && track.source == ClipSource::Clip(hit.instance_id)
            })
        }) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "waiting for the next Clip attack"
        );
    }
    check_mix(cx, &witness, 3750.);
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared Orchestra and paced null PCM"]
fn parked_scene_rebuilds_for_an_instrument_committed_without_apply(cx: &mut TestAppContext) {
    use blue_data::project::{InstrumentEdit, ProjectEdit};

    let (dir, _, input) = editable(&dry_score_and_clips());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("before.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let original = Witness::new(cx, &pcm, &player, true);
    let status = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let doc = project.read(cx).document().unwrap();
            let target = doc.instrument_targets().remove(0);
            player
                .read(cx)
                .orchestra_apply_status(doc, &target.id, target.text.as_deref().unwrap())
        })
    };
    assert_eq!(status(cx), OrchestraApplyStatus::Loaded);
    // Commit through Workbench history without submitting an audio revision.
    apply(&shell, cx, |doc| {
        let target = doc.instrument_targets().remove(0);
        let instrument = InstrumentEdit {
            target: target.id,
            text: target.text.unwrap().replace("p5, p4", "p5 * 0.5, p4"),
            ..Default::default()
        };
        ProjectOperation::Text(doc.patch(
            None,
            ProjectEdit {
                instrument: Some(instrument),
                ..Default::default()
            },
        ))
        .into()
    });
    assert_eq!(status(cx), OrchestraApplyStatus::Modified);
    let level = 0.12 * 10_f64.powf(-6. / 20.);
    let [low, high, _] = levels(cx, &pcm);
    near(low, level, "original 220 Hz");
    near(high, level, "original 880 Hz");

    click_transport(cx, "blue-stop");
    let deadline = Instant::now() + Duration::from_secs(8);
    while !cx.update(|_, cx| {
        let p = player.read(cx);
        let launcher = p.clips_status().unwrap();
        assert!(launcher.powered);
        assert_eq!(launcher.run, original.run);
        !p.transport_pending()
            && launcher
                .state
                .as_ref()
                .is_some_and(|s| s.transport == ScheduledTransport::Parked)
    }) {
        assert!(
            Instant::now() < deadline,
            "waiting for powered Project Audio to park"
        );
        drive(cx);
    }

    // Keep the old worker's output distinct. Only a new engine receives this path.
    let replay = dir.path().join("after.pcm");
    cx.update(|_, cx| player.update(cx, |p, _| p.test_capture_path = Some(replay.clone())));
    cx.dispatch_action(crate::ShowClips);
    click_transport(cx, "clips-launch-scene-0");
    settle(&player, cx, 2);
    let fresh = Witness::new(cx, &replay, &player, true);
    assert_ne!(fresh.run, original.run);
    assert_eq!(status(cx), OrchestraApplyStatus::Loaded);
    let [low, high, _] = levels(cx, &replay);
    near(low, level * 0.5, "recompiled 220 Hz");
    near(high, level * 0.5, "recompiled 880 Hz");
    stop(&shell, &player, cx);
}
