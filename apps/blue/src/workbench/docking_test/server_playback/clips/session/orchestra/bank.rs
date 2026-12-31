mod retirement;
use super::*;
use OrchestraApplyStatus::{Loaded, Modified};
use blue_data::project::{InstrumentEdit, ProjectEdit};

fn reversed_strips() -> String {
    dry_score_and_clips()
        .replace("i1 0 60 880", "i7 0 60 880")
        .replace("</arrangement>", r#"
        <instrumentAssignment arrangementId="7" isEnabled="true">
          <instrument type="blue.orchestra.GenericInstrument" enabled="true">
            <name>Seventh</name>
            <instrumentText>aHigh poscil p5, p4
blueMixerOut aHigh, aHigh</instrumentText>
          </instrument>
        </instrumentAssignment></arrangement>"#)
        .replacen("<channel><name>1</name>", r#"<channel association="7"><name>Seventh</name><outChannel>Master</outChannel><level>-9</level>
            <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            <channel association="1"><name>First</name>"#, 1)
}

// Whole cycles at all four pitches. Measure both output lanes, including
// the absence of the superseded attacks and the reversed strips' own gains.
fn hear(cx: &mut VisualTestContext, path: &Path, first: bool, seventh: bool) {
    let start = fs::metadata(path).map_or(0, |m| m.len());
    let deadline = Instant::now() + Duration::from_secs(5);
    while fs::metadata(path).map_or(0, |m| m.len()) < start + (WINDOW * 16 * 4) as u64 {
        drive(cx);
        assert!(Instant::now() < deadline, "waiting for new Scene audio");
    }
    let bytes = fs::read(path).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let base = 0.12 * 10_f64.powf(-6. / 20.);
    let quiet = base * 10_f64.powf(-9. / 20.);
    for lane in [0, 8] {
        let samples: Vec<_> = frames[frames.len() - WINDOW..]
            .iter()
            .map(|frame| f64::from_le_bytes(frame[lane..lane + 8].try_into().unwrap()))
            .collect();
        for (hz, expected) in [
            (220., if first { 0. } else { base }),
            (320., if first { base * 0.5 } else { 0. }),
            (880., if seventh { 0. } else { quiet }),
            (1080., if seventh { quiet } else { 0. }),
        ] {
            let actual = amplitude(&samples, RATE as f64, hz);
            assert!(
                (actual - expected).abs() < 0.001,
                "lane {lane} at {hz} Hz: {actual} vs {expected}"
            );
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared Orchestra bank and paced null PCM"]
fn sparse_apply_is_per_assignment_and_parked_reuse_requires_both_receipts(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&reversed_strips());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("bank.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let initial = Witness::new(cx, &pcm, &player, true);
    let states = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let doc = project.read(cx).document().unwrap();
            let targets = doc.instrument_targets();
            [0, 1].map(|i| {
                let row = &targets[i];
                player
                    .read(cx)
                    .orchestra_apply_status(doc, &row.id, row.text.as_deref().unwrap())
            })
        })
    };
    assert_eq!(states(cx), [Loaded, Loaded]);
    hear(cx, &pcm, false, false);
    for (index, number, next) in [(0, "1", "p5 * 0.5, p4 + 100"), (1, "7", "p5, p4 + 200")] {
        apply(&shell, cx, |doc| {
            let target = doc.instrument_targets().remove(index);
            assert_eq!(target.arrangement_id, number);
            let instrument = InstrumentEdit {
                target: target.id,
                text: target.text.unwrap().replace("p5, p4", next),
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
    }
    assert_eq!(states(cx), [Modified, Modified]);
    cx.dispatch_action(crate::ShowOrchestra);
    let publish = |cx: &mut VisualTestContext, row: &'static str, expected| {
        use gpui_kit::{point, px};
        cx.run_until_parked();
        // Select the row margin, away from the inline name and number editors.
        let bounds = cx.debug_bounds(row).unwrap();
        cx.simulate_click(
            point(bounds.left() + px(4.), bounds.center().y),
            Default::default(),
        );
        cx.run_until_parked();
        assert!(cx.debug_bounds("orchestra-apply-modified").is_some());
        click_transport(cx, "orchestra-apply-audio");
        let deadline = Instant::now() + Duration::from_secs(8);
        while states(cx) != expected {
            drive(cx);
            assert!(
                Instant::now() < deadline,
                "waiting for {expected:?}, got {:?}",
                states(cx)
            );
        }
        assert!(cx.debug_bounds("orchestra-apply-modified").is_none());
    };
    publish(cx, "instrument-1", [Modified, Loaded]);
    // Re-attack both while still playing. Only assignment 7 should change.
    command(&shell, &player, cx, launch());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cx.update(|_, cx| {
        let status = player.read(cx).clips_status().unwrap();
        assert_eq!(status.run, initial.run);
        status
            .activations
            .get(&initial.held.track)
            .is_some_and(|at| at.0 > initial.held.activation.0)
    }) {
        drive(cx);
        assert!(Instant::now() < deadline, "waiting for Scene re-attack");
    }
    hear(cx, &pcm, false, true);
    publish(cx, "instrument-0", [Loaded, Loaded]);

    let park = |cx: &mut VisualTestContext| {
        click_transport(cx, "blue-stop");
        let deadline = Instant::now() + Duration::from_secs(8);
        while !cx.update(|_, cx| {
            let p = player.read(cx);
            let status = p.clips_status().unwrap();
            assert_eq!(status.run, initial.run);
            !p.transport_pending()
                && status
                    .state
                    .as_ref()
                    .is_some_and(|s| s.transport == ScheduledTransport::Parked)
        }) {
            drive(cx);
            assert!(
                Instant::now() < deadline,
                "waiting for powered launcher to park"
            );
        }
    };
    park(cx);
    cx.dispatch_action(crate::ShowClips);
    click_transport(cx, "clips-launch-scene-0");
    settle(&player, cx, 2);
    assert_eq!(Witness::new(cx, &pcm, &player, true).run, initial.run);
    hear(cx, &pcm, true, true);

    // Undo the edit to 7, leaving 1 (the last published body) unchanged.
    // A single global comparison against 1 would incorrectly reuse this run.
    apply(&shell, cx, |_| Command::Undo);
    assert_eq!(states(cx), [Loaded, Modified]);
    park(cx);
    let replay = dir.path().join("rebuilt.pcm");
    cx.update(|_, cx| player.update(cx, |p, _| p.test_capture_path = Some(replay.clone())));
    click_transport(cx, "clips-launch-scene-0");
    settle(&player, cx, 2);
    assert_ne!(Witness::new(cx, &replay, &player, true).run, initial.run);
    assert_eq!(states(cx), [Loaded, Loaded]);
    hear(cx, &replay, true, false);
    stop(&shell, &player, cx);
}
