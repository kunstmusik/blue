//! Explicit engine acceptance through the ordinary Workbench Play controls.
//! Each Player gets a disposable capture, which selects the paced null backend.
mod audition;
mod blue_x7;
pub(in crate::workbench) mod clips;
mod control_edits;
mod live_cells;
mod machines;
mod scheduled;
use super::{click_transport, open_input};
use crate::{
    engine::{MeterObservation, MeterPassId, Player},
    project::{Command, ProjectEditor},
    workbench::{
        Playback, Workbench,
        transport::format::{PlayheadClock, display_position},
    },
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const STUDY: &str = include_str!("../../../../../rust/fixtures/automation-gain.blue");
const RATE: usize = 44_100;

fn study(start: f64, end: f64, looping: bool, meters: bool) -> String {
    let xml = STUDY
        .replace("automationEnabled=\"false\"", "automationEnabled=\"true\"")
        .replace("i1 0 6", &format!("i1 {start} {}", 6. - start))
        .replace(
            "</blueData>",
            &format!(
                "<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime>\
                 <loopRendering>{looping}</loopRendering></blueData>"
            ),
        );
    if meters {
        xml.replace("<mixer>", "<mixer><enableMeters>true</enableMeters>")
    } else {
        xml
    }
}

fn editable(xml: &str) -> (tempfile::TempDir, PathBuf, crate::Input) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test project.BLUE");
    fs::write(&path, xml).unwrap();
    let input = ProjectEditor::open(path.clone(), true).into();
    (dir, path, input)
}

pub(in crate::workbench) fn capture(
    shell: &Entity<Workbench>,
    cx: &mut VisualTestContext,
    path: &Path,
) -> Entity<Player> {
    cx.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        player.update(cx, |player, _| {
            assert!(!player.active());
            player.test_capture_path = Some(path.to_owned());
        });
        player
    })
}

pub(in crate::workbench) fn drive(cx: &mut VisualTestContext) {
    thread::sleep(Duration::from_millis(10));
    cx.executor().advance_clock(Duration::from_millis(32));
    cx.run_until_parked();
}

pub(in crate::workbench) fn finish(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    limit: f64,
) -> (String, String, f64) {
    finish_observing(player, cx, limit, |meters| {
        assert!(matches!(meters, MeterObservation::Unmetered));
    })
}

pub(in crate::workbench) fn finish_observing(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    limit: f64,
    mut observe: impl FnMut(MeterObservation),
) -> (String, String, f64) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut last = 0.;
    loop {
        let (active, elapsed, status, log) = cx.update(|_, cx| {
            let player = player.read(cx);
            if player.elapsed().is_some() {
                observe(player.consume_meters());
            }
            (
                player.active(),
                player.elapsed(),
                player.status(),
                player.messages(),
            )
        });
        if !active {
            return (status, log.to_string(), last);
        }
        if let Some(elapsed) = elapsed {
            assert!(
                (last..=limit).contains(&elapsed),
                "position {elapsed} after {last}"
            );
            last = elapsed;
        }
        assert!(Instant::now() < deadline, "timed out at {status}: {log}");
        drive(cx);
    }
}

fn gain(path: &Path, elapsed: f64, expected_db: f64) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    // A 100 ms interval contains exactly 44 tone periods and averages out
    // the sine phase. At a ramp the block-sized interpolation error is < .01 dB.
    let first = 16 + ((elapsed - 0.05) * RATE as f64).round() as usize * 16;
    let last = first + (RATE / 10) * 16;
    let window = bytes.get(first..last).expect("captured PCM window");
    let mut power = [0.; 2];
    for frame in window.as_chunks::<16>().0 {
        for (power, bytes) in power.iter_mut().zip(frame.as_chunks::<8>().0) {
            let sample = f64::from_le_bytes(*bytes);
            assert!(sample.is_finite());
            *power += sample * sample;
        }
    }
    let rms = power.map(|p| (p / (RATE / 10) as f64).sqrt());
    let db = 20. * (rms[0] * 2f64.sqrt() / 0.16).log10();
    eprintln!("master gain at {elapsed:.2}s: {db:.3} dB");
    assert!(
        (db - expected_db).abs() < 0.12,
        "gain at {elapsed}s was {db:.3} dB, expected {expected_db} dB"
    );
    assert!(
        (rms[1] / rms[0] - 0.5).abs() < 0.002,
        "wrong channel balance: {rms:?}"
    );
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn master_effect_history_reaches_the_same_performance(cx: &mut TestAppContext) {
    check_live_mixer_history(cx, STUDY, -18.0412, quarter_gain);
}

fn quarter_gain(doc: &blue_data::project::ProjectDocument) -> blue_data::project::MixerEdit {
    use blue_data::project::{EffectEdit, MixerEdit, MixerTap};
    MixerEdit::AddEffect {
        channel: doc.mixer_snapshot().channels.last().unwrap().id.clone(),
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Quarter".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.25".into(),
            comments: String::new(),
        }],
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn output_route_history_reaches_the_same_performance(cx: &mut TestAppContext) {
    use blue_data::project::{MixerChannelKind, MixerEdit};
    let xml = STUDY.replace(
        "<channel>\n      <name>Master</name>",
        r#"<channelList list="subChannels">
        <channel><name>Warm Return</name><outChannel>Master</outChannel><level>-12</level></channel>
        </channelList><channel><name>Master</name>"#,
    );
    check_live_mixer_history(cx, &xml, -18., |doc| MixerEdit::SetOutput {
        target: doc
            .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
            .unwrap(),
        destination: doc
            .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
            .unwrap(),
    });
}

fn check_live_mixer_history(
    cx: &mut TestAppContext,
    xml: &str,
    wet_db: f64,
    edit: impl FnOnce(&blue_data::project::ProjectDocument) -> blue_data::project::MixerEdit,
) {
    use blue_data::project::ProjectOperation;
    let (dir, path, input) = editable(xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("mix.pcm");
    let player = capture(&shell, cx, &pcm);
    let (operation, initial, routed) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        let edit = edit(doc);
        let routed = matches!(edit, blue_data::project::MixerEdit::SetOutput { .. });
        (
            ProjectOperation::Mixer(doc.mixer_patch(edit)),
            doc.revision(),
            routed,
        )
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let wait = |cx: &mut VisualTestContext, time: f64, marker: &str| loop {
        drive(cx);
        let (active, elapsed, log) = cx.update(|_, cx| {
            let p = player.read(cx);
            (p.active(), p.elapsed(), p.messages())
        });
        assert!(
            active && Instant::now() < deadline,
            "waiting for {marker} at {elapsed:?}: {log}"
        );
        if let Some(at) = elapsed
            && at >= time
            && log.contains(marker)
        {
            break at;
        }
    };
    click_transport(cx, "blue-play");
    let mut at = wait(cx, 0.4, "");
    let mut points = vec![(0.15, -6.)];
    for (i, cmd) in [operation.into(), Command::Undo, Command::Redo]
        .into_iter()
        .enumerate()
    {
        wait(cx, at + 0.55, "");
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(cmd, window, cx))
            })
        });
        at = wait(
            cx,
            at,
            &format!(
                "Live mixer revision {} · audible revision",
                initial + i as u32 + 1
            ),
        );
        points.push((at + 0.2, if i == 1 { -6. } else { wet_db }));
    }
    // A routed performance still owns the same Master Post site. Insert
    // a gain after switching, then move the upstream fader independently.
    if routed {
        for (index, expected) in [-30.0412, -36.0412].into_iter().enumerate() {
            wait(cx, at + 0.55, "");
            cx.update(|window, cx| {
                shell.update(cx, |shell, cx| {
                    let Playback::Project(project) = &shell.playback else {
                        panic!()
                    };
                    let doc = project.read(cx).history().unwrap().document();
                    let edit = if index == 0 {
                        quarter_gain(doc)
                    } else {
                        blue_data::project::MixerEdit::SetChannelLevel {
                            target: doc
                                .mixer_channel_id_at(
                                    blue_data::project::MixerChannelKind::Source,
                                    Some(0),
                                )
                                .unwrap(),
                            level: -6.,
                        }
                    };
                    let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
                    assert!(shell.apply_project_command(op.into(), window, cx));
                })
            });
            at = if index == 0 {
                wait(
                    cx,
                    at,
                    &format!("Live mixer revision {} · audible revision", initial + 4),
                )
            } else {
                wait(cx, at + 0.65, "")
            };
            points.push((at + 0.25, expected));
        }
    }
    let (status, log, _) = finish(&player, cx, 6.1);
    assert_eq!(status, "Finished", "{log}");
    for (time, db) in points {
        gain(&pcm, time, db);
    }
    assert_eq!(fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn automated_play_without_meters_reaches_natural_completion(cx: &mut TestAppContext) {
    let xml = study(0., 4.6, false, false);
    let (dir, path, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("master.pcm");
    let player = capture(&shell, cx, &pcm);

    click_transport(cx, "blue-play");
    let (status, log, elapsed) = finish(&player, cx, 4.7);
    assert_eq!(status, "Finished", "{log}");
    assert!(elapsed > 3.);
    gain(&pcm, 1., -6.);
    gain(&pcm, 3., -12.);
    gain(&pcm, 4.3, -18.);
    assert_eq!(fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn range_loop_resets_progress_and_meters_with_the_same_automation(cx: &mut TestAppContext) {
    // One second at 60 BPM before the step, then one second at 120 BPM.
    // Keep the gain ramp linear in beats on both sides of the tempo step.
    let xml = study(2.5, 5.5, true, true).replace(
        "<score>\n    <soundObject",
        r#"<score><timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
            <tempoPoint beat="3.5" tempo="120"/>
            </tempoMap></timeContext><soundObject"#,
    );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    // Detached panels observe the same shell and can be its last drawn view.
    // Starting Play must still complete in the owning project window.
    let mixer = cx.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let id = owner
                .pane_for(crate::workbench::PanelKey::Mixer, cx)
                .unwrap()
                .entity_id()
                .into();
            owner.float_panels(id, false, window, cx);
            id
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(shell.read(cx).frames.host(mixer).is_some()));
    let pcm = dir.path().join("loop.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut first: Option<MeterPassId> = None;
    let mut previous: Option<(MeterPassId, f64)> = None;
    loop {
        let sample = cx.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                player.active(),
                "{}: {}",
                player.status(),
                player.messages()
            );
            let (Some(elapsed), MeterObservation::Data(frame)) =
                (player.elapsed(), player.consume_meters())
            else {
                return None;
            };
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected project");
            };
            let project = project.read(cx);
            let transport = project.transport().unwrap();
            let range = transport.patch.range;
            let (beat, seconds) =
                display_position(transport, range.start, PlayheadClock::Elapsed(elapsed));
            let expected_beat = if elapsed < 1. {
                2.5 + elapsed
            } else {
                3.5 + 2. * (elapsed - 1.)
            };
            assert!((2.5..=5.5).contains(&beat), "beat {beat}");
            assert!(
                (beat - expected_beat.min(5.5)).abs() < 0.001,
                "beat {beat} at {elapsed}s"
            );
            assert!((2.5..=4.5).contains(&seconds), "second {seconds}");
            assert!((seconds - (2.5 + elapsed).min(4.5)).abs() < 0.001);
            let document = project.history().unwrap().document();
            let channels = document.mixer_snapshot().channels;
            assert_eq!(frame.layout.revision(), document.revision());
            assert_eq!(frame.layout.nchnls(), 2);
            assert_eq!(frame.layout.strips().len(), 2);
            assert_eq!(frame.layout.strips()[0].strip_id, channels[0].id);
            assert_eq!(frame.layout.strips()[1].strip_id, channels[1].id);
            assert_eq!(channels[0].name, "1");
            assert_eq!(channels[1].name, "Master");
            Some((elapsed, frame))
        });
        if let Some((elapsed, frame)) = sample {
            if let Some((pass, position)) = previous {
                if frame.pass == pass {
                    assert!(elapsed >= position, "position regressed within a pass");
                } else {
                    assert!(elapsed < position, "position did not reset at the loop");
                }
            }
            previous = Some((frame.pass, elapsed));
            // Sample the plateau once per pass, with enough time for the
            // on-disk capture and the latest complete meter window to arrive.
            if (1.65..1.95).contains(&elapsed) && first != Some(frame.pass) {
                let expected = 0.16 / 2f32.sqrt();
                let master = expected * 10f32.powf(-18. / 20.);
                for (lane, expected) in
                    frame
                        .lanes
                        .iter()
                        .zip([expected, expected / 2., master, master / 2.])
                {
                    assert!(
                        (lane.rms - expected).abs() < 0.005,
                        "attributed RMS: {lane:?}, expected {expected}"
                    );
                }
                gain(&pcm, 0.5, -12.);
                gain(&pcm, 1.15, -16.8);
                gain(&pcm, 1.55, -18.);
                if let Some(first) = first {
                    assert_eq!(first.run, frame.pass.run);
                    assert_eq!(first.pass + 1, frame.pass.pass);
                    break;
                }
                assert_eq!(frame.pass.pass, 1);
                first = Some(frame.pass);
            }
        }
        assert!(
            Instant::now() < deadline,
            "did not observe two metered passes"
        );
        drive(cx);
    }
    click_transport(cx, "blue-stop");
    cx.update(|_, cx| {
        let player = player.read(cx);
        assert_eq!(player.status(), "Stopped");
        assert_eq!(player.elapsed(), None);
        assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    });
    let generation = cx.update(|_, cx| player.read(cx).generation.clone());
    // The capture directory must outlive native teardown.
    drop(generation.lock().unwrap());
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn bad_orchestra_and_pending_stop_allow_clean_replay(cx: &mut TestAppContext) {
    let xml = study(2.5, 4.5, false, false);
    let broken = xml.replace("aTone poscil 0.16, 440", "aTone = )");
    let (dir, _, input) = editable(&broken);
    let (shell, cx) = open_input(cx, input);
    let abandoned = dir.path().join("abandoned.pcm");
    let player = capture(&shell, cx, &abandoned);

    click_transport(cx, "blue-play");
    let (status, log, elapsed) = finish(&player, cx, 2.1);
    assert_eq!(status, "Failed", "{log}");
    assert!(
        log.contains("Project Play failed") && log.to_lowercase().contains("error"),
        "{log}"
    );
    assert_eq!(elapsed, 0.);
    assert!(!abandoned.exists());
    assert!(cx.debug_bounds("output-status").is_some());

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!("expected project");
            };
            let body = project
                .read(cx)
                .draft
                .as_ref()
                .unwrap()
                .body
                .clone()
                .unwrap();
            body.update(cx, |state, cx| {
                state.set_value(
                    "aTone poscil 0.16, 440\nblueMixerOut aTone, aTone * 0.5",
                    window,
                    cx,
                );
            });
            assert!(shell.apply_project_command(Command::Apply, window, cx));
            // Both actions happen before GPUI can publish the preparation.
            shell.toggle_csd(window, cx);
            assert_eq!(player.read(cx).status(), "Generating CSD…");
            shell.toggle_csd(window, cx);
            assert_eq!(player.read(cx).status(), "Stopped");
        });
    });
    let pcm = dir.path().join("replay.pcm");
    capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    let (status, log, elapsed) = finish(&player, cx, 2.1);
    assert_eq!(status, "Finished", "{log}");
    assert!(!log.contains("Project Play failed"), "{log}");
    assert!(elapsed > 1.);
    assert!(!abandoned.exists());
    gain(&pcm, 0.5, -12.);
    gain(&pcm, 1.6, -18.);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, Csound 7 and BLUE_JAVA_JAR; null audio only"]
fn authorized_java_uses_the_same_automated_play_path(cx: &mut TestAppContext) {
    let xml = study(2.5, 4.5, false, false)
        .replace("GenericScore\"", "PythonObject\"")
        .replace(
            "<score>i1 2.5 3.5</score>",
            "<pythonCode>score = 'i1 2.5 3.5'</pythonCode>",
        );
    let (dir, path, _) = editable(&xml);
    let jar = std::env::var_os("BLUE_JAVA_JAR").expect("Supply BLUE_JAVA_JAR");
    let input = crate::parse_input(
        [
            "--java-jar".into(),
            jar,
            "--edit-project".into(),
            path.clone().into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("java.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    let (status, log, elapsed) = finish(&player, cx, 2.1);
    assert_eq!(status, "Finished", "{log}");
    assert!(elapsed > 1.);
    gain(&pcm, 0.5, -12.);
    gain(&pcm, 1.6, -18.);
    assert_eq!(fs::read_to_string(path).unwrap(), xml);
}
#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, Csound 7 and BLUE_JAVA_JAR; null audio only"]
fn a_python_object_plays_after_allow_once(cx: &mut TestAppContext) {
    let xml = study(2.5, 4.5, false, false)
        .replace("GenericScore\"", "PythonObject\"")
        .replace(
            "<score>i1 2.5 3.5</score>",
            "<pythonCode>score = 'i1 2.5 3.5'</pythonCode>",
        );
    let (dir, path, input) = editable(&xml);
    let jar = std::env::var_os("BLUE_JAVA_JAR").expect("Supply BLUE_JAVA_JAR");
    let (shell, cx) = open_input(cx, input);
    cx.update(|_, cx| {
        cx.set_global(crate::script_permission::TestRuntime(Ok(PathBuf::from(
            jar,
        ))));
    });
    let pcm = dir.path().join("java.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!player.read(cx).active()));
    let allow = cx.debug_bounds("scripts-once").unwrap().center();
    cx.simulate_click(allow, gpui_kit::Modifiers::default());
    cx.run_until_parked();
    let (status, log, elapsed) = finish(&player, cx, 2.1);
    assert_eq!(status, "Finished", "{log}");
    assert!(elapsed > 1.);
    gain(&pcm, 0.5, -12.);
    assert_eq!(fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7, paced null audio only"]
fn live_level_gates_undo_and_repeat_keep_the_same_performance(cx: &mut TestAppContext) {
    use blue_data::project::{MixerEdit, ProjectOperation};
    let xml = study(0., 4., true, true)
        .replace("automationEnabled=\"true\"", "automationEnabled=\"false\"");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("live.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    let await_frame = meter_reader(&player);
    let initial = await_frame(cx, 1, 0.22);
    let master = initial.layout.strips()[1].strip_id.clone();
    let edit = |cx: &mut VisualTestContext, operation: Option<MixerEdit>, redo: bool| {
        cx.update(|w, cx| {
            shell.update(cx, |owner, cx| {
                let Playback::Project(project) = &owner.playback else {
                    panic!()
                };
                let doc = project.read(cx).history().unwrap().document();
                let command = match operation {
                    Some(edit) => ProjectOperation::Mixer(doc.mixer_patch(edit)).into(),
                    None if redo => Command::Redo,
                    None => Command::Undo,
                };
                assert!(owner.apply_project_command(command, w, cx));
            })
        });
        cx.run_until_parked();
    };
    let check = |cx: &mut VisualTestContext, at: f64, db: Option<f64>| {
        let frame = await_frame(cx, 1, at);
        assert_eq!(frame.pass, initial.pass);
        assert!(frame.lanes[0].rms > 0.1);
        let level = db.map_or(0., |value| 0.16 * 10f64.powf(value / 20.) / 2f64.sqrt());
        assert!(
            (frame.lanes[2].rms as f64 - level).abs() < 0.004,
            "at {at} expected {level}, got {:?}",
            frame.lanes
        );
    };
    edit(
        cx,
        Some(MixerEdit::SetChannelLevel {
            target: master.clone(),
            level: -14.,
        }),
        false,
    );
    check(cx, 0.72, Some(-14.));
    edit(cx, None, false);
    check(cx, 1.17, Some(-6.));
    edit(cx, None, true);
    check(cx, 1.62, Some(-14.));
    edit(
        cx,
        Some(MixerEdit::SetChannelGates {
            target: master,
            muted: Some(true),
            solo: None,
        }),
        false,
    );
    check(cx, 2.07, None);
    edit(cx, None, false);
    check(cx, 2.52, Some(-14.));
    edit(cx, None, true);
    check(cx, 2.97, None);
    edit(cx, None, false);
    check(cx, 3.42, Some(-14.));
    let second = await_frame(cx, 2, 0.48);
    assert_eq!(second.pass.run, initial.pass.run);
    gain(&pcm, 0.25, -14.);
    click_transport(cx, "blue-stop");
}

fn meter_reader(
    player: &Entity<Player>,
) -> impl Fn(&mut VisualTestContext, u64, f64) -> crate::engine::MeterFrame + '_ {
    let deadline = Instant::now() + Duration::from_secs(16);
    move |cx: &mut VisualTestContext, pass: u64, at: f64| loop {
        let found = cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(p.active(), "{} {}", p.status(), p.messages());
            if let MeterObservation::Data(frame) = p.consume_meters()
                && frame.pass.pass == pass
                && p.elapsed().unwrap_or_default() >= at
            {
                return Some(frame);
            }
            None
        });
        if let Some(frame) = found {
            break frame;
        }
        assert!(Instant::now() < deadline, "waiting for pass {pass} at {at}");
        drive(cx);
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7, paced null audio only"]
fn live_curve_history_and_removal_reach_the_pass_and_its_repeat(cx: &mut TestAppContext) {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    let xml = study(0., 4., true, true)
        .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#);
    let points = xml.find("<linePoint").unwrap()..xml.find("</line>").unwrap();
    let mut xml = xml;
    xml.replace_range(
        points,
        r#"<linePoint x="0" y="-6"/><linePoint x="6" y="-6"/>"#,
    );
    let (dir, path, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("curve.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    let read = meter_reader(&player);
    let first = read(cx, 1, 0.20);
    let mut first_edit = true;
    let mut edit = |cx: &mut VisualTestContext, command: Option<Command>| {
        cx.update(|w, cx| {
            shell.update(cx, |workbench, cx| {
                let Playback::Project(project) = &workbench.playback else {
                    panic!()
                };
                let command = command.unwrap_or_else(|| {
                    let doc = project.read(cx).history().unwrap().document();
                    let owner = first.layout.strips()[1].strip_id.clone();
                    let layer = doc.automation_snapshot().layers[0].id.clone();
                    let id = String::from("study-gain");
                    let op = if std::mem::take(&mut first_edit) {
                        AutomationEdit::MovePoint {
                            owner,
                            id,
                            index: 1,
                            time: 6.,
                            value: -18.,
                        }
                    } else {
                        AutomationEdit::DeletePoint {
                            owner,
                            id,
                            index: 1,
                        }
                    };
                    ProjectOperation::Automation(doc.automation_patch(layer, op)).into()
                });
                assert!(workbench.apply_project_command(command, w, cx));
            })
        });
        cx.run_until_parked();
    };
    for (command, at, db) in [
        (None, 1., -7.5),
        (Some(Command::Undo), 1.65, -6.),
        (Some(Command::Redo), 2.3, -10.1),
        // Below two points the definition is deleted and the fader value
        // is written.
        (None, 3.1, -6.),
    ] {
        edit(cx, command);
        assert_eq!(read(cx, 1, at).pass, first.pass);
        gain(&pcm, at - 0.25, db);
    }
    cx.update(|_, cx| {
        assert!(
            !player.read(cx).messages().contains("was deferred"),
            "{}",
            player.read(cx).messages()
        )
    });
    edit(cx, Some(Command::Save));
    let saved = fs::read_to_string(&path).unwrap();
    let mut reopened = blue_data::project::ProjectDocument::default();
    assert!(reopened.load_xml(&saved, "reloaded.blue", "reopened").ok);
    let prepared = reopened.to_realtime_engine_plan().unwrap();
    let reloaded = prepared
        .controls
        .iter()
        .find(|p| p.parameter_id == "study-gain")
        .unwrap();
    assert!(reloaded.manual_locked && reloaded.automation.is_none());
    assert_eq!(reloaded.value, -6.);
    assert_eq!(saved.matches("<linePoint").count(), 1);
    assert_eq!(read(cx, 2, 0.6).pass.run, first.pass.run);
    gain(&pcm, 0.25, -6.);
    click_transport(cx, "blue-stop");
    click_transport(cx, "blue-play");
    assert_ne!(read(cx, 1, 0.6).pass.run, first.pass.run);
    gain(&pcm, 0.25, -6.);
    click_transport(cx, "blue-stop");
}
#[gpui::test]
#[ignore = "requires the managed Blue Engine with paced null PCM"]
fn machine_private_automation_reaches_project_audio_and_replays(cx: &mut TestAppContext) {
    let xml = crate::test_support::SINE
        .replace("blue.soundObject.GenericScore", "Machine")
        .replace("<score>i1 0 2 440 0.2</score>",r#"
          <outputMode>AUDIO</outputMode>
          <instrument type="blue.orchestra.BlueSynthBuilder">
            <instrumentText>aTone poscil 0.16 * &lt;level&gt;, 440
outs aTone, aTone * 0.5</instrumentText>
            <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
                <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
              </bsbObject>
            </bsbObject></graphicInterface>
            <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.25" automationEnabled="true">
              <line min="0" max="1" version="2"><linePoint x="0" y="0.25"/><linePoint x="1" y="0.75"/></line>
            </parameter></parameterList>
          </instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration>
          <comment/>"#);
    let (dir, _, input) = editable(&xml);
    let (shell, view) = open_input(cx, input);
    for name in ["first.pcm", "replay.pcm"] {
        let path = dir.path().join(name);
        let player = capture(&shell, view, &path);
        click_transport(view, "blue-play");
        let (status, log, elapsed) = finish(&player, view, 2.2);
        assert!(elapsed > 1.7, "{status} {log}");
        for time in [0.25_f64, 1., 1.75] {
            gain(&path, time, 20. * (0.25 + 0.25 * time).log10());
        }
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn live_pan_history_and_rejected_value_reach_pcm_and_replay(cx: &mut TestAppContext) {
    use blue_data::project::{MixerChannelKind, MixerEdit, MixerPanControl, ProjectOperation};

    let xml = STUDY.replace("<mixer>", "<mixer panningEnabled=\"true\">");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("pan.pcm");
    let player = capture(&shell, cx, &pcm);
    let source = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
            .unwrap()
    });
    let wait = |cx: &mut VisualTestContext, target: f64| {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            drive(cx);
            let (active, elapsed, log) = cx.update(|_, cx| {
                let p = player.read(cx);
                (p.active(), p.elapsed(), p.messages())
            });
            assert!(
                active && Instant::now() < deadline,
                "waiting at {elapsed:?}: {log}"
            );
            if let Some(at) = elapsed
                && at >= target
            {
                break at;
            }
        }
    };
    click_transport(cx, "blue-play");
    wait(cx, 0.5);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let doc = project.read(cx).history().unwrap().document();
            let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetPanValue {
                target: source.clone(),
                control: MixerPanControl::Position,
                value: 1.,
            }));
            assert!(shell.apply_project_command(op.into(), window, cx));
        })
    });
    wait(cx, 1.5);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    wait(cx, 2.5);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Redo, window, cx));
        })
    });
    wait(cx, 3.5);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let doc = project.read(cx).history().unwrap().document();
            let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetPanValue {
                target: source.clone(),
                control: MixerPanControl::Position,
                value: 2.,
            }));
            assert!(!shell.apply_project_command(op.into(), window, cx));
        })
    });
    let (status, log, _) = finish(&player, cx, 6.1);
    assert_eq!(status, "Finished", "{log}");
    let balance = |path: &Path, elapsed: f64| {
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            RATE as u32
        );
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
        let first = 16 + ((elapsed - 0.05) * RATE as f64).round() as usize * 16;
        let mut energy = [0.; 2];
        for frame in bytes[first..first + RATE / 10 * 16].as_chunks::<16>().0 {
            for (sum, sample) in energy.iter_mut().zip(frame.as_chunks::<8>().0) {
                let value = f64::from_le_bytes(*sample);
                assert!(value.is_finite());
                *sum += value * value;
            }
        }
        energy
    };
    let centered = balance(&pcm, 0.3);
    assert!(centered[0] > 1. && centered[1] > 0.1, "{centered:?}");
    let right = balance(&pcm, 1.2);
    assert!(right[1] > 0.1 && right[0] < right[1] * 0.001, "{right:?}");
    let restored = balance(&pcm, 2.2);
    assert!(restored[0] > 1. && restored[1] > 0.1, "{restored:?}");
    for at in [3.2, 4.2] {
        let right = balance(&pcm, at);
        assert!(right[1] > 0.1 && right[0] < right[1] * 0.001, "{right:?}");
    }
    let replay = dir.path().join("pan-replay.pcm");
    capture(&shell, cx, &replay);
    click_transport(cx, "blue-play");
    let (status, log, _) = finish(&player, cx, 6.1);
    assert_eq!(status, "Finished", "{log}");
    let right = balance(&replay, 0.5);
    assert!(right[1] > 0.1 && right[0] < right[1] * 0.001, "{right:?}");
}
