//! Only fixture construction is direct. Reopen the saved project, power the
//! real launcher and use Workbench history while both Clips remain audible.
use super::*;
use blue_data::project::AutomationEdit;

fn saved_curve() -> String {
    let xml = saved_shared_send(&automation_study(), MixerTap::Post);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "curve.blue", "fixture").ok);
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    let entry = &doc.mixer_snapshot().channels[0].post[0];
    let owner = entry.id.clone();
    let id = entry.send.as_ref().unwrap().parameter_id.clone();
    let mut edit = |op| {
        doc.submit(ProjectOperation::Automation(
            doc.automation_patch(layer.clone(), op),
        ))
        .unwrap()
        .unwrap();
    };
    edit(AutomationEdit::Assign {
        owner: owner.clone(),
        id: id.clone(),
        enable: true,
    });
    edit(AutomationEdit::MovePoint {
        owner: owner.clone(),
        id: id.clone(),
        index: 0,
        time: 0.,
        value: 0.875,
    });
    for (index, time, value) in [(1, 8., 0.875), (2, 12., 0.125)] {
        edit(AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: id.clone(),
            index,
            time,
            value,
        });
    }
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn gain(amount: f64) -> f64 {
    let attenuation = 10_f64.powf(-6. / 20.);
    attenuation * (1. + amount * attenuation)
}

fn mix(amount: f64) -> [f64; 6] {
    let level = 0.12 * gain(amount);
    [level, level, 0., 0., 0., 0.]
}

// Each new note adds a 20 ms triangular marker to the right channel.
// Verify the first block, including sample zero, before any UI measurement.
fn check_attack_block(pcm: &Path, initial_gain: f64) {
    let bytes = fs::read(pcm).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let marker = |frame: &[u8; 16]| {
        let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
        let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
        right - 0.5 * left
    };
    let start = frames
        .iter()
        .position(|frame| marker(frame).abs() > 1e-6)
        .unwrap();
    for (index, frame) in frames[start..start + 64].iter().enumerate() {
        let expected = initial_gain * 0.06 * (1. - index as f64 / (0.020 * RATE as f64));
        let actual = marker(frame);
        assert!(
            (expected - actual).abs() < 0.0002,
            "attack sample {index}: {actual} vs {expected}"
        );
    }
}

// Change a held loop for its next repeat and undo it before that boundary.
// Require the native wire revision, not just the UI document revision.
fn refresh_held_clip(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
) {
    use blue_data::project::{ClipsEdit, ClipsSlot};
    for undo in [false, true] {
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
        apply(shell, cx, |doc| {
            if undo {
                return Command::Undo;
            }
            ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "loop".into(),
                    group_id: "launcher".into(),
                    track_id: "first".into(),
                },
                clip_id: "low".into(),
                text: "i1 0 60 1125 0.12".into(),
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
                    "refresh: {:?}, {}",
                    s.clip_notice,
                    p.messages()
                );
                s.clip_refresh_revision == revision
                    && s.state.as_ref().unwrap().applied_wire_revision > wire
            }) {
                break;
            }
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn saved_send_curve_owns_first_block_score_join_release_undo_and_replay(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&saved_curve());
    let (shell, cx) = open_input(cx, input);
    let (project, layer, owner, id) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let entry = &doc.mixer_snapshot().channels[0].post[0];
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.amount, 0.375);
        assert!(send.amount_automated);
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| l.ids.contains(&send.parameter_id))
            .unwrap();
        (
            project.clone(),
            layer.id,
            entry.id.clone(),
            send.parameter_id.clone(),
        )
    });
    let mut previous = None;
    for pass in 0..2 {
        let pcm = dir.path().join(format!("saved-curve-{pass}.pcm"));
        let player = capture(&shell, cx, &pcm);
        power_and_launch(&shell, &player, cx);
        let mut witness = Witness::new(cx, &pcm, &player, true);
        assert_ne!(previous.replace(witness.run), Some(witness.run));
        let lease = cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .input
                .lease()
                .unwrap()
        });
        let preview = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let doc = project.read(cx).history().unwrap().document();
                player.read(cx).preview(
                    doc.document_id(),
                    doc.revision(),
                    vec![(owner.clone(), id.clone(), 0.375)],
                )
            })
        };
        witness.measure(cx, "initial plateau", mix(0.875));
        check_attack_block(&pcm, gain(0.875));
        let mut cursor = 0;
        check_attacks(&pcm, &mut cursor, 2, gain(0.875));
        assert!(preview(cx).is_none());
        let deadline = Instant::now() + Duration::from_secs(6);
        while cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .state
                .as_ref()
                .unwrap()
                .beat
        }) < 12.
        {
            assert!(
                Instant::now() < deadline,
                "waiting for the final breakpoint"
            );
            drive(cx);
        }
        witness.measure(cx, "later plateau", mix(0.125));
        if pass == 0 {
            refresh_held_clip(&shell, &player, cx);
            assert!(preview(cx).is_none());
        }
        join(&shell, &player, cx);
        witness.begin_score(cx);
        witness.measure(cx, "Score joins without resetting the curve", mix(0.125));
        assert!(preview(cx).is_none());
        apply(&shell, cx, |doc| {
            ProjectOperation::Automation(doc.automation_patch(
                layer.clone(),
                AutomationEdit::Remove {
                    owner: owner.clone(),
                    id: id.clone(),
                },
            ))
            .into()
        });
        witness.measure(cx, "manual handback", mix(0.375));
        if pass == 0 {
            refresh_held_clip(&shell, &player, cx);
        }
        let manual = preview(cx).unwrap();
        apply(&shell, cx, |_| Command::Undo);
        assert!(!manual.update(vec![(owner.clone(), id.clone(), 1.)]));
        drop(manual);
        witness.measure(cx, "undo restores curve on the current beat", mix(0.125));
        assert!(preview(cx).is_none());
        assert!(!cx.update(|_, cx| project.read(cx).history().unwrap().dirty()));
        check_attacks(&pcm, &mut cursor, 0, gain(0.125));
        click_transport(cx, "blue-audio");
        witness.await_retirement(cx, &lease);
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn unsupported_saved_send_powers_input_only_and_keeps_the_automated_amount_locked(
    cx: &mut TestAppContext,
) {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&saved_curve(), "unsupported.blue", "fixture")
            .ok
    );
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    // A single duplicate now qualifies as a manual companion. Three
    // Sends remain outside the supported automated startup shape.
    for _ in 0..2 {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::DuplicateSend {
                target: target.clone(),
            },
        )))
        .unwrap()
        .unwrap();
    }
    let (dir, _, input) = editable(&doc.project().unwrap().checked_save_xml().unwrap());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("powered-input.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    let lease = loop {
        drive(cx);
        if let Some(port) = cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(
                p.active() && !p.failed && Instant::now() < deadline,
                "{}",
                p.messages()
            );
            let status = p.clips_status()?;
            if !status.input.ready() || !p.messages().contains("Clips unavailable") {
                return None;
            }
            assert!(status.powered && status.bindings.is_empty() && status.state.is_none());
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("editable")
            };
            let doc = project.read(cx).history().unwrap().document();
            let entry = &doc.mixer_snapshot().channels[0].post[0];
            let send = entry.send.as_ref().unwrap();
            assert!(send.amount_automated);
            assert!(
                p.preview(
                    doc.document_id(),
                    doc.revision(),
                    vec![(entry.id.clone(), send.parameter_id.clone(), 0.375)]
                )
                .is_none()
            );
            status.input.lease()
        }) {
            break port;
        }
    };
    let midi = lease
        .press_midi(MidiTarget::Number(1), 69, 220., 0.1)
        .unwrap();
    let [low, high, _] = levels(cx, &pcm);
    assert!(
        midi.active() && low > 0.03 && high < 0.001,
        "MIDI levels {low} {high}"
    );
    drop(midi);
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(8);
    while lease.ready() || !cx.update(|_, cx| player.read(cx).generation.try_lock().is_ok()) {
        assert!(Instant::now() < deadline);
        drive(cx);
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn paired_saved_send_curves_release_and_undo_one_writer_at_a_time(cx: &mut TestAppContext) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&saved_curve(), "pair.blue", "fixture").ok);
    crate::test_support::add_automated_pre_send(&mut doc);
    let (dir, _, input) = editable(&doc.project().unwrap().checked_save_xml().unwrap());
    let (shell, cx) = open_input(cx, input);
    let (project, layer, targets) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable")
        };
        let doc = project.read(cx).history().unwrap().document();
        let source = &doc.mixer_snapshot().channels[0];
        let targets = [&source.pre[0], &source.post[0]].map(|entry| {
            let send = entry.send.as_ref().unwrap();
            assert!(send.amount_automated);
            (entry.id.clone(), send.parameter_id.clone(), send.amount)
        });
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| targets.iter().all(|(_, id, _)| l.ids.contains(id)))
            .unwrap();
        (project.clone(), layer.id, targets)
    });
    let pcm = dir.path().join("paired-saved-curves.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let lease = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap()
    });
    let preview = |cx: &mut VisualTestContext, index: usize| {
        let (owner, id, manual) = &targets[index];
        cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            player.read(cx).preview(
                doc.document_id(),
                doc.revision(),
                vec![(owner.clone(), id.clone(), *manual)],
            )
        })
    };
    let gain = |pre, post| paired_gain(pre, post, -6.);
    let mix = |pre, post| {
        let level = 0.12 * gain(pre, post);
        [level, level, 0., 0., 0., 0.]
    };
    witness.measure(cx, "paired launch plateau", mix(0.25, 0.875));
    check_attack_block(&pcm, gain(0.25, 0.875));
    let mut cursor = 0;
    check_attacks(&pcm, &mut cursor, 2, gain(0.25, 0.875));
    wait_for_curve_plateau(cx, &player);
    witness.measure(cx, "Post changes while Pre holds", mix(0.25, 0.125));
    for (index, expected) in [(0, mix(0.625, 0.125)), (1, mix(0.25, 0.375))] {
        let (owner, id, manual) = &targets[index];
        assert!(preview(cx, index).is_none());
        apply(&shell, cx, |doc| {
            ProjectOperation::Automation(doc.automation_patch(
                layer.clone(),
                AutomationEdit::Remove {
                    owner: owner.clone(),
                    id: id.clone(),
                },
            ))
            .into()
        });
        witness.measure(cx, "only selected Send becomes manual", expected);
        assert!(preview(cx, 1 - index).is_none());
        let released = preview(cx, index).unwrap();
        apply(&shell, cx, |_| Command::Undo);
        assert!(!released.update(vec![(owner.clone(), id.clone(), *manual)]));
        drop(released);
        witness.measure(cx, "Undo reacquires only that tap", mix(0.25, 0.125));
        assert!(preview(cx, index).is_none());
        assert!(preview(cx, 1 - index).is_none());
        assert!(!cx.update(|_, cx| project.read(cx).history().unwrap().dirty()));
    }
    check_attacks(&pcm, &mut cursor, 0, gain(0.25, 0.125));
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn mixed_saved_sends_preserve_post_automation_during_manual_pre_edits(cx: &mut TestAppContext) {
    mixed_saved_pair(cx, MixerTap::Pre);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn mixed_saved_sends_preserve_pre_and_level_automation_during_manual_post_edits(
    cx: &mut TestAppContext,
) {
    mixed_saved_pair(cx, MixerTap::Post);
}

fn mixed_saved_pair(cx: &mut TestAppContext, manual_tap: MixerTap) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&saved_curve(), "mixed.blue", "before-save").ok);
    crate::test_support::add_automated_pre_send(&mut doc);
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    let source = &doc.mixer_snapshot().channels[0];
    // Expected plateaus are [Pre amount, Post amount, Subchannel dB].
    let (manual, start, late, changed, passes) = match manual_tap {
        MixerTap::Pre => (0, [0.625, 0.875, -6.], [0.625, 0.125, -6.], 0.25, 1),
        MixerTap::Post => {
            let pre = &source.pre[0];
            for (index, time, value) in [(1, 8., 0.25), (2, 12., 0.75)] {
                let patch = doc.automation_patch(
                    layer.clone(),
                    AutomationEdit::InsertPoint {
                        owner: pre.id.clone(),
                        id: pre.send.as_ref().unwrap().parameter_id.clone(),
                        index,
                        time,
                        value,
                    },
                );
                doc.submit(ProjectOperation::Automation(patch))
                    .unwrap()
                    .unwrap();
            }
            add_subchannel_level_curve(&mut doc);
            (1, [0.25, 0.375, -3.], [0.75, 0.375, -12.], 0.875, 2)
        }
    };
    let entry = [&source.pre[0], &source.post[0]][manual];
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Remove {
            owner: entry.id.clone(),
            id: entry.send.as_ref().unwrap().parameter_id.clone(),
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    let (dir, _, input) = editable(&doc.project().unwrap().checked_save_xml().unwrap());
    let (shell, cx) = open_input(cx, input);
    let mut previous = None;
    for pass in 0..passes {
        let pcm = dir.path().join(format!("mixed-saved-{pass}.pcm"));
        let player = capture(&shell, cx, &pcm);
        power_and_launch(&shell, &player, cx);
        let mut witness = Witness::new(cx, &pcm, &player, true);
        assert_ne!(previous.replace(witness.run), Some(witness.run));
        let (project, lease) = cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("editable")
            };
            (
                project.clone(),
                player
                    .read(cx)
                    .clips_status()
                    .unwrap()
                    .input
                    .lease()
                    .unwrap(),
            )
        });
        let mix = |[pre, post, sub]: [f64; 3]| {
            let level = 0.12 * paired_gain(pre, post, sub);
            [level, level, 0., 0., 0., 0.]
        };
        let initial = paired_gain(start[0], start[1], start[2]);
        witness.measure(cx, "mixed Sends at startup", mix(start));
        check_attack_block(&pcm, initial);
        let mut cursor = 0;
        check_attacks(&pcm, &mut cursor, 2, initial);
        wait_for_curve_plateau(cx, &player);
        witness.measure(cx, "saved curves at beat 12", mix(late));
        let (target, base, receipts) = cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            let source = &doc.mixer_snapshot().channels[0];
            let entries = [&source.pre[0], &source.post[0]];
            for (index, entry) in entries.iter().enumerate() {
                let send = entry.send.as_ref().unwrap();
                assert_eq!(send.amount_automated, index != manual);
                let preview = player.read(cx).preview(
                    doc.document_id(),
                    doc.revision(),
                    vec![(entry.id.clone(), send.parameter_id.clone(), send.amount)],
                );
                assert_eq!(preview.is_some(), index == manual);
            }
            (
                entries[manual].id.clone(),
                doc.revision(),
                player.read(cx).watch_mixer_adoptions(),
            )
        });
        // Start on the already measured final plateau, before submitting the
        // edit. Include the last full block even if publication is immediate.
        let frames = || (fs::metadata(&pcm).unwrap().len() as usize - 16) / 16;
        let before = frames();
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
                target,
                amount: changed,
            }))
            .into()
        });
        let mut edited = late;
        edited[manual] = changed;
        witness.measure(cx, "manual Send edit", mix(edited));
        let middle = frames();
        assert!(cx.update(|_, cx| project.read(cx).history().unwrap().dirty()));
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "manual Send Undo", mix(late));
        assert!(!cx.update(|_, cx| project.read(cx).history().unwrap().dirty()));
        check_attacks(&pcm, &mut cursor, 0, paired_gain(late[0], late[1], late[2]));
        let after = frames();
        click_transport(cx, "blue-audio");
        witness.await_retirement(cx, &lease);
        let (edit_revision, edit_order, edit) = receipts.try_recv().expect("manual Send edit");
        let (undo_revision, undo_order, undo) = receipts.try_recv().expect("manual Send Undo");
        assert!(receipts.try_recv().is_err(), "extra Mixer adoption");
        assert_eq!((edit_revision, undo_revision), (base + 1, base + 2));
        assert_eq!(undo_order, edit_order + 1);
        let edit = usize::try_from(edit).unwrap();
        let undo = usize::try_from(undo).unwrap();
        assert!(edit.is_multiple_of(64) && undo.is_multiple_of(64));
        assert!(
            (before..=middle - WINDOW).contains(&edit) && (middle..=after - WINDOW).contains(&undo),
            "Send edit {edit}, Undo {undo}, capture positions {before}, {middle}, {after}"
        );
        eprintln!("Manual {manual_tap:?} pass {pass}: edit frame {edit}, Undo frame {undo}");
        let bytes = fs::read(&pcm).unwrap();
        let captured = bytes[16..].as_chunks::<16>().0;
        // Both routes stay open. Only the manual contribution changes,
        // without a topology fade. Never realign either oscillator to PCM.
        let (old, new) = (mix(late), mix(edited));
        for (frame, stereo) in captured[..after].iter().enumerate().skip(before - 64) {
            let expected = if (edit..undo).contains(&frame) {
                new
            } else {
                old
            };
            let left = f64::from_le_bytes(stereo[..8].try_into().unwrap());
            let right = f64::from_le_bytes(stereo[8..].try_into().unwrap());
            witness.check_frame("manual Send", frame, left, right, expected);
        }
    }
}

fn add_subchannel_level_curve(doc: &mut ProjectDocument) {
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    let owner = doc.mixer_snapshot().channels[1].id.clone();
    let id = doc
        .mixer_control_parameter_id(&owner, None)
        .unwrap()
        .to_owned();
    for edit in [
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
        AutomationEdit::MovePoint {
            owner: owner.clone(),
            id: id.clone(),
            index: 0,
            time: 0.,
            value: -3.,
        },
        AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: id.clone(),
            index: 1,
            time: 8.,
            value: -3.,
        },
        AutomationEdit::InsertPoint {
            owner,
            id,
            index: 2,
            time: 12.,
            value: -12.,
        },
    ] {
        doc.submit(ProjectOperation::Automation(
            doc.automation_patch(layer.clone(), edit),
        ))
        .unwrap()
        .unwrap();
    }
}

fn wait_for_curve_plateau(cx: &mut VisualTestContext, player: &Entity<Player>) {
    let deadline = Instant::now() + Duration::from_secs(6);
    while cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .beat
    }) < 12.
    {
        assert!(
            Instant::now() < deadline,
            "waiting for the saved curve plateau"
        );
        drive(cx);
    }
}

// Both Sends share the same Subchannel. Only Post crosses the source fader.
fn paired_gain(pre: f64, post: f64, subchannel: f64) -> f64 {
    let db = |level: f64| 10_f64.powf(level / 20.);
    db(-6.) * (db(-3.) + db(subchannel) * (pre + db(-3.) * post))
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn paired_sends_keep_the_compiled_subchannel_level_until_project_audio_restarts(
    cx: &mut TestAppContext,
) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&saved_curve(), "level.blue", "fixture").ok);
    crate::test_support::add_automated_pre_send(&mut doc);
    add_subchannel_level_curve(&mut doc);
    let (dir, _, input) = editable(&doc.project().unwrap().checked_save_xml().unwrap());
    let (shell, cx) = open_input(cx, input);
    let (project, layer, owner, id) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable")
        };
        let doc = project.read(cx).history().unwrap().document();
        let owner = doc.mixer_snapshot().channels[1].id.clone();
        let id = doc
            .mixer_control_parameter_id(&owner, None)
            .unwrap()
            .to_owned();
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| l.ids.contains(&id))
            .unwrap();
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: owner.clone(),
            level: 0.,
        });
        assert!(matches!(
            doc.clone().submit(ProjectOperation::Mixer(patch)),
            Err(blue_data::project::EditError::AutomatedMixerChannelLevel)
        ));
        (project.clone(), layer.id, owner, id)
    });
    let expected = |post, sub| {
        let level = 0.12 * paired_gain(0.25, post, sub);
        [level, level, 0., 0., 0., 0.]
    };
    let mut previous = None;
    for (pass, level) in [-12., 0.].into_iter().enumerate() {
        let pcm = dir.path().join(format!("paired-level-{pass}.pcm"));
        let player = capture(&shell, cx, &pcm);
        power_and_launch(&shell, &player, cx);
        let mut witness = Witness::new(cx, &pcm, &player, true);
        assert_ne!(previous.replace(witness.run), Some(witness.run));
        let lease = cx.update(|_, cx| {
            let status = player.read(cx).clips_status().unwrap();
            assert!(!status.supports_shared_audition);
            status.input.lease().unwrap()
        });
        let check_locked = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                let doc = project.read(cx).history().unwrap().document();
                assert!(
                    player
                        .read(cx)
                        .preview(
                            doc.document_id(),
                            doc.revision(),
                            vec![(owner.clone(), id.clone(), -9.)]
                        )
                        .is_none()
                );
            });
        };
        check_locked(cx);
        witness.measure(cx, "saved Subchannel at launch", expected(0.875, -3.));
        check_attack_block(&pcm, paired_gain(0.25, 0.875, -3.));
        let mut cursor = 0;
        check_attacks(&pcm, &mut cursor, 2, paired_gain(0.25, 0.875, -3.));
        wait_for_curve_plateau(cx, &player);
        witness.measure(
            cx,
            "Post and Subchannel reach the saved points",
            expected(0.125, level),
        );
        if pass == 0 {
            refresh_held_clip(&shell, &player, cx);
            apply(&shell, cx, |doc| {
                ProjectOperation::Automation(doc.automation_patch(
                    layer.clone(),
                    AutomationEdit::MovePoint {
                        owner: owner.clone(),
                        id: id.clone(),
                        index: 2,
                        time: 12.,
                        value: 0.,
                    },
                ))
                .into()
            });
            witness.measure_with_notice(
                cx,
                "curve edit waits for restart",
                expected(0.125, level),
                true,
            );
            check_locked(cx);
            assert!(cx.update(|_, cx| project.read(cx).history().unwrap().dirty()));
        }
        check_attacks(&pcm, &mut cursor, 0, paired_gain(0.25, 0.125, level));
        click_transport(cx, "blue-audio");
        witness.await_retirement(cx, &lease);
    }
}
