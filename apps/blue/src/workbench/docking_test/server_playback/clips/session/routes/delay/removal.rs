//! Delete the saved strip through the Mixer, keeping the original held voices.
use super::*;
use crate::engine::{MeterObservation, MeterPassId};

fn show_mixer(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-f5");
    cx.run_until_parked();
}

fn select_strip(cx: &mut VisualTestContext) {
    let name = cx.debug_bounds("mixer-strip-name-1").unwrap().center();
    cx.simulate_click(name, gpui_kit::Modifiers::default());
    cx.run_until_parked();
}

fn request_removal(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
}

#[gpui::test]
fn saved_subchannel_confirmation_respects_drafts_and_savepoints(cx: &mut TestAppContext) {
    let (_dir, path, input) = editable(&saved_delay(true));
    let (shell, cx) = open_input(cx, input);
    show_mixer(cx);
    let project = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        project.clone()
    });
    let snapshot = |cx: &mut VisualTestContext, dirty| {
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.dirty(), dirty);
            history.document().mixer_snapshot().channels
        })
    };
    let initial = snapshot(cx, false);
    select_strip(cx);
    request_removal(cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(snapshot(cx, false), initial);
    select_strip(cx);
    request_removal(cx);
    cx.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |title, cx| {
            title.set_value("Unpublished", window, cx);
            cx.emit(gpui::component::input::InputEvent::Change);
        });
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Remove");
    cx.run_until_parked();
    assert_eq!(snapshot(cx, false), initial);
    cx.update(|_, cx| {
        let editor = project.read(cx);
        assert!(editor.pending(cx));
        assert_eq!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .title
                .read(cx)
                .value()
                .as_ref(),
            "Unpublished"
        );
    });
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
    cx.dispatch_action(crate::DiscardProject);
    cx.run_until_parked();
    select_strip(cx);
    request_removal(cx);
    cx.simulate_prompt_answer("Remove");
    cx.run_until_parked();
    let removed = snapshot(cx, true);
    assert_eq!(removed.len(), 2);
    assert_eq!(removed[1], initial[2]);
    assert_eq!(removed[0].post[0].id, initial[0].post[0].id);
    let send = initial[0].post[0].send.as_ref().unwrap();
    let verify = |saved: &crate::project::ProjectEditor, restored: bool| {
        let channels = saved
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels;
        assert_eq!(channels.len(), if restored { 3 } else { 2 });
        let route = channels[0].post[0].send.as_ref().unwrap();
        assert_eq!(route.parameter_id, send.parameter_id);
        assert_eq!(route.amount, send.amount);
        assert_eq!(route.destination.as_ref(), Some(&channels[1].id));
        assert_eq!(channels.last().unwrap().name, "Master");
        if restored {
            assert_eq!(channels[1].pre[0].name, "Stereo delay");
            assert_eq!(channels[1].name, initial[1].name);
        }
    };
    cx.dispatch_action(crate::SaveProject);
    cx.run_until_parked();
    assert_eq!(snapshot(cx, false), removed);
    verify(
        &crate::project::ProjectEditor::open(path.clone(), true),
        false,
    );
    cx.dispatch_action(crate::UndoProject);
    cx.run_until_parked();
    assert_eq!(snapshot(cx, true), initial);
    cx.dispatch_action(crate::RedoProject);
    cx.run_until_parked();
    assert_eq!(snapshot(cx, false), removed);
    cx.dispatch_action(crate::UndoProject);
    cx.run_until_parked();
    cx.dispatch_action(crate::SaveProject);
    cx.run_until_parked();
    assert_eq!(snapshot(cx, false), initial);
    verify(&crate::project::ProjectEditor::open(path, true), true);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn delete_saved_subchannel_and_restore_its_fader_on_held_clips(cx: &mut TestAppContext) {
    let xml = saved_delay(true).replace(
        "<enableMeters>false</enableMeters>",
        "<enableMeters>true</enableMeters>",
    );
    assert!(xml.contains("<enableMeters>true</enableMeters>"));
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("remove-subchannel.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, initial, parameter) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        let initial = doc.mixer_snapshot().channels;
        let parameter = doc
            .mixer_control_parameter_id(&initial[1].id, None)
            .unwrap()
            .to_owned();
        (project.clone(), lease, initial, parameter)
    });
    let owner = &initial[1].id;
    let target = |level| vec![(owner.clone(), parameter.clone(), level)];
    let preview = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            player
                .read(cx)
                .preview(doc.document_id(), doc.revision(), target(-6.))
        })
    };
    // A restored project ID must not authorize a peak-clear request captured
    // by the old strip. Accept either a new meter pass or a new physical key.
    let mut active_meter = None;
    let mut retired_meter: Option<(MeterPassId, String)> = None;
    let mut surviving = None;
    let mut check =
        |cx: &mut VisualTestContext, witness: &mut Witness<'_>, label: &str, present: bool| {
            measure(
                witness,
                cx,
                label,
                0.375,
                if present {
                    Output::Delay
                } else {
                    Output::Master
                },
                false,
            );
            cx.update(|_, cx| {
                let history = project.read(cx).history().unwrap();
                assert_eq!(history.dirty(), !present);
                let channels = history.document().mixer_snapshot().channels;
                if present {
                    assert_eq!(channels, initial);
                } else {
                    assert_eq!(history.undo_label(), Some("Remove Subchannel"));
                    assert_eq!(channels.len(), 2);
                    assert_eq!(channels[1].id, initial[2].id);
                    assert_eq!(channels[0].post[0].id, initial[0].post[0].id);
                    let send = channels[0].post[0].send.as_ref().unwrap();
                    assert_eq!(send.destination.as_ref(), Some(&initial[2].id));
                    assert_eq!(send.amount, 0.375);
                }
            });
            // The advisory topic has its own cadence, so compare
            // a fresh complete window on the same plateau, not its timestamp.
            let expected = captured_master(witness.path);
            let mut baseline = None;
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let observation = cx.update(|_, cx| player.read(cx).consume_meters());
                if let MeterObservation::Data(frame) = &observation {
                    assert_eq!(frame.pass.run, witness.run);
                    let strips = frame.layout.strips();
                    let key = |id: &str| {
                        strips
                            .iter()
                            .find(|s| s.strip_id == id)
                            .map(|s| s.csd_key.clone())
                    };
                    let current = key(owner);
                    if current.is_some() == present && strips.len() == 2 + usize::from(present) {
                        assert_eq!(frame.layout.nchnls(), 2);
                        assert_eq!(frame.lanes.len(), strips.len() * 2);
                        // The dynamic meter topic is appended after compiled lanes.
                        // Its order is independent of Master-last execution.
                        let index = strips
                            .iter()
                            .position(|s| s.strip_id == initial[2].id)
                            .unwrap();
                        let master = &frame.lanes.as_chunks::<2>().0[index];
                        if frame.sequence <= *baseline.get_or_insert(frame.sequence)
                            || !master.iter().zip(expected).all(|(lane, (peak, rms))| {
                                (f64::from(lane.peak) - peak).abs() < 0.004
                                    && (f64::from(lane.rms) - rms).abs() < 0.004
                            })
                        {
                            assert!(
                                Instant::now() < deadline,
                                "{label}: Master {master:?}, captured {expected:?}"
                            );
                            drive(cx);
                            continue;
                        }
                        let fixed = [key(&initial[0].id).unwrap(), key(&initial[2].id).unwrap()];
                        assert_eq!(fixed, *surviving.get_or_insert_with(|| fixed.clone()));
                        if !present {
                            retired_meter =
                                Some(active_meter.take().expect("saved Subchannel meter"));
                        }
                        cx.update(|_, cx| {
                            let player = player.read(cx);
                            let doc = project.read(cx).history().unwrap().document();
                            assert!(player.meter_matches(
                                &frame.layout,
                                doc.document_id(),
                                doc.revision()
                            ));
                            if let Some(key) = &current {
                                assert!(player.clear_meter_peaks(frame.pass, owner, key).is_some());
                            }
                            if let Some((pass, stale)) = &retired_meter {
                                assert_eq!(player.clear_meter_peaks(*pass, owner, stale), None);
                            }
                        });
                        if let Some(key) = current {
                            active_meter = Some((frame.pass, key));
                        }
                        break;
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "{label}: stale meters {observation:?}"
                );
                drive(cx);
            }
        };
    check(cx, &mut witness, "saved", true);
    show_mixer(cx);
    select_strip(cx);
    let old = preview(cx).unwrap();
    assert!(old.update(target(-12.)));
    let quiet = 0.375 * 10_f64.powf(-6. / 20.);
    measure(
        &mut witness,
        cx,
        "original preview",
        quiet,
        Output::Delay,
        false,
    );
    request_removal(cx);
    cx.simulate_prompt_answer("Remove");
    cx.run_until_parked();
    check(cx, &mut witness, "retargeted to Master", false);
    assert!(preview(cx).is_none());
    assert!(!old.update(target(0.)));
    cx.dispatch_action(crate::UndoProject);
    cx.run_until_parked();
    check(cx, &mut witness, "restored", true);
    let fresh = preview(cx).unwrap();
    assert!(fresh.update(target(-12.)));
    assert!(!old.update(target(0.)));
    drop(old);
    measure(&mut witness, cx, "new preview", quiet, Output::Delay, false);
    drop(fresh);
    check(cx, &mut witness, "cancelled", true);
    cx.dispatch_action(crate::RedoProject);
    cx.run_until_parked();
    check(cx, &mut witness, "removed again", false);
    cx.dispatch_action(crate::UndoProject);
    cx.run_until_parked();
    check(cx, &mut witness, "fresh again", true);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target: owner.clone(),
            muted: Some(true),
            solo: None,
        }))
        .into()
    });
    measure(
        &mut witness,
        cx,
        "mute restored strip",
        0.,
        Output::Delay,
        false,
    );
    // A missing meter packet is not a measurement of silence. The
    // restored Subchannel uses the dynamic topic's own sequence.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut first = None;
    loop {
        let observation = cx.update(|_, cx| player.read(cx).consume_meters());
        if let MeterObservation::Data(frame) = &observation {
            assert_eq!(frame.pass.run, witness.run);
            let index = frame
                .layout
                .strips()
                .iter()
                .position(|s| &s.strip_id == owner)
                .unwrap();
            let sequence = frame
                .dynamic
                .filter(|(start, _, _)| index >= *start)
                .map_or(frame.sequence, |(_, seq, _)| seq);
            if sequence > *first.get_or_insert(sequence)
                && frame.lanes.as_chunks::<2>().0[index]
                    .iter()
                    .all(|lane| lane.peak == 0. && lane.rms == 0.)
            {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "waiting for measured silence: {observation:?}"
        );
        drive(cx);
    }
    cx.dispatch_action(crate::UndoProject);
    cx.run_until_parked();
    check(cx, &mut witness, "unmuted", true);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
    let (old_pass, old_key) = active_meter.take().unwrap();
    cx.update(|_, cx| {
        assert!(matches!(
            player.read(cx).consume_meters(),
            MeterObservation::Idle
        ));
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
    });

    // Disable the subscription for the next run. Audio remains measurable
    // and the previous strip identity can no longer clear a retained peak.
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetMetersEnabled { enabled: false }))
            .into()
    });
    let plain = dir.path().join("unmetered.pcm");
    let player = capture(&shell, cx, &plain);
    power_and_launch(&shell, &player, cx);
    let mut second = Witness::new(cx, &plain, &player, true);
    assert_ne!(second.run, witness.run);
    measure(
        &mut second,
        cx,
        "meters disabled",
        0.375,
        Output::Delay,
        false,
    );
    let lease = cx.update(|_, cx| {
        let p = player.read(cx);
        assert!(matches!(p.consume_meters(), MeterObservation::Unmetered));
        assert_eq!(p.clear_meter_peaks(old_pass, owner, &old_key), None);
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Disable Mixer Meters"));
        p.clips_status().unwrap().input.lease().unwrap()
    });
    click_transport(cx, "blue-audio");
    second.await_retirement(cx, &lease);
    apply(&shell, cx, |_| Command::Undo);
    cx.update(|_, cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

fn captured_master(path: &Path) -> [(f64, f64); 2] {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let frames = bytes[16..].as_chunks::<16>().0;
    std::array::from_fn(|lane| {
        let mut peak = 0.0_f64;
        let mut squares = 0.;
        for frame in &frames[frames.len() - WINDOW..] {
            let sample = f64::from_le_bytes(frame.as_chunks::<8>().0[lane]);
            peak = peak.max(sample.abs());
            squares += sample * sample;
        }
        assert!(peak > 0.01);
        (peak, (squares / WINDOW as f64).sqrt())
    })
}
