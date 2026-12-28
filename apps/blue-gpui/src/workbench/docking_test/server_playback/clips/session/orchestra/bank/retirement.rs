use super::*;

#[gpui::test]
#[ignore = "requires Blue Engine shared Orchestra bank and paced null PCM"]
fn disabling_a_clip_assignment_preserves_held_notes_and_undo_allows_the_next_attack(
    cx: &mut TestAppContext,
) {
    exercise_retirement(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared Orchestra bank and paced null PCM"]
fn restoration_rechecks_a_clip_refused_before_the_first_eligible_withdrawal(
    cx: &mut TestAppContext,
) {
    exercise_retirement(cx, true);
}

fn exercise_retirement(cx: &mut TestAppContext, earlier_refusal: bool) {
    use blue_data::project::ArrangementEdit;
    // The second scene replaces only the 880 Hz Clip with a distinct 660 Hz
    // attack on assignment 7. Track 1 must keep its original activation.
    let xml = reversed_strips()
        .replace(
            "<subjectiveDuration>1</subjectiveDuration>",
            "<subjectiveDuration>64</subjectiveDuration>",
        )
        .replace("i1 0 .75 660", "i7 0 60 660");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("owners.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let initial = Witness::new(cx, &pcm, &player, true);
    let (project, owner, strip, other, activation) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let doc = project.read(cx).document().unwrap();
        let seventh = doc.instrument_targets().remove(1);
        assert_eq!(seventh.arrangement_id, "7");
        let status = player.read(cx).clips_status().unwrap();
        let track = status
            .bindings
            .iter()
            .find(|b| b.clip_id == "low")
            .unwrap()
            .track_key;
        (
            project.clone(),
            seventh.id,
            doc.mixer_snapshot().channels[0].id.clone(),
            track,
            status.activations[&track],
        )
    });
    let wait_owner = |cx: &mut VisualTestContext, enabled: bool| {
        let receipt = if enabled {
            "Orchestra instrument 7 restored"
        } else {
            "Orchestra instrument 7 retired"
        };
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            drive(cx);
            if cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    p.active() && !p.failed && Instant::now() < deadline,
                    "waiting for {receipt}: {}",
                    p.messages()
                );
                let status = p.clips_status().unwrap();
                assert_eq!(status.run, initial.run);
                assert_eq!(HeldClip::observe(status), initial.held);
                assert_eq!(status.activations[&other], activation);
                let editor = project.read(cx);
                let history = editor.history().unwrap();
                let doc = history.document();
                let row = doc.instrument_targets().remove(1);
                assert_eq!(row.id, owner);
                assert_eq!(row.enabled, enabled);
                assert_eq!(doc.mixer_snapshot().channels[0].id, strip);
                assert_eq!(history.dirty(), earlier_refusal || !enabled);
                p.messages().contains(receipt)
                    && (!enabled || status.clip_refresh_revision == doc.revision())
                    && !p.orchestra_apply_busy()
                    && if earlier_refusal {
                        // The extra row was removed in a new history state.
                        // Only the Clip refusal needs to settle here.
                        status.clips_waiting != enabled
                    } else {
                        !p.out_of_date(editor.directory())
                    }
            }) {
                break;
            }
        }
    };
    let attack = |cx: &mut VisualTestContext, expected: ClipResultCode| {
        let request = cx.update(|_, cx| {
            let doc = project.read(cx).document().unwrap().clone();
            player.update(cx, |p, _| {
                p.command_clips_for(
                    &doc,
                    initial.run,
                    LauncherCommand::Scene {
                        changes: vec![LauncherChange::Play {
                            clip_id: "short".into(),
                            entry: ClipEntry::FromStart,
                        }],
                        grid: ClipGrid::Immediate,
                    },
                )
                .unwrap()
            })
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            drive(cx);
            if cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    p.active() && !p.failed && Instant::now() < deadline,
                    "waiting for {expected:?}: {}",
                    p.messages()
                );
                let status = p.clips_status().unwrap();
                assert_eq!(status.run, initial.run);
                assert_eq!(status.activations[&other], activation);
                let Some(result) = status.results.iter().find(|r| r.request == request) else {
                    return false;
                };
                if matches!(
                    result.code,
                    ClipResultCode::Reserved | ClipResultCode::Ready
                ) {
                    return false;
                }
                assert!(result.native_id.is_some(), "{result:?}");
                assert_eq!(result.code, expected, "{result:?}");
                if expected == ClipResultCode::Rejected {
                    assert_eq!(HeldClip::observe(status), initial.held);
                }
                true
            }) {
                break;
            }
        }
    };
    hear(cx, &pcm, false, false);
    cx.dispatch_action(crate::ShowOrchestra);
    // Compiled and Stored edits both refresh the graph while assignment
    // 7 is disabled. Let each refusal settle before restoring the owner.
    let wait_refusal = |cx: &mut VisualTestContext| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            drive(cx);
            if cx.update(|_, cx| {
                let p = player.read(cx);
                let status = p.clips_status().unwrap();
                assert_eq!(status.run, initial.run);
                assert_eq!(HeldClip::observe(status), initial.held);
                assert_eq!(status.activations[&other], activation);
                assert!(
                    p.active() && !p.failed && Instant::now() < deadline,
                    "waiting for disabled Clip refusal: {:?} {}",
                    status.clip_notice,
                    p.messages()
                );
                status.clip_refresh_revision == project.read(cx).document().unwrap().revision()
                    && status.clips_waiting
                    && status.clip_notice.is_some()
            }) {
                break;
            }
        }
    };
    let add_extra = |cx: &mut VisualTestContext| {
        apply(&shell, cx, |doc| {
            let add = ArrangementEdit::AddAt { id: "2".into() };
            ProjectOperation::Arrangement(doc.arrangement_patch(add)).into()
        });
    };
    if earlier_refusal {
        add_extra(cx);
        // The extra assignment makes the bank ineligible. The disabled
        // graph settles before removing 2 makes retirement possible.
        apply(&shell, cx, |doc| {
            let edit = ArrangementEdit::SetEnabled {
                target: owner.clone(),
                enabled: false,
            };
            ProjectOperation::Arrangement(doc.arrangement_patch(edit)).into()
        });
        wait_refusal(cx);
        apply(&shell, cx, |doc| {
            let extra = doc
                .instrument_targets()
                .into_iter()
                .find(|t| t.arrangement_id == "2")
                .unwrap();
            ProjectOperation::Arrangement(
                doc.arrangement_patch(ArrangementEdit::Remove { target: extra.id }),
            )
            .into()
        });
        wait_owner(cx, false);
        apply(&shell, cx, |doc| {
            let edit = ArrangementEdit::SetEnabled {
                target: owner.clone(),
                enabled: true,
            };
            ProjectOperation::Arrangement(doc.arrangement_patch(edit)).into()
        });
    } else {
        click_transport(cx, "instrument-use-1");
        wait_owner(cx, false);
        attack(cx, ClipResultCode::Rejected);
        hear(cx, &pcm, false, false);
        add_extra(cx);
        wait_refusal(cx);
        apply(&shell, cx, |_| Command::Undo);
        wait_refusal(cx);
        apply(&shell, cx, |doc| {
            ProjectOperation::Text(doc.patch(
                None,
                ProjectEdit {
                    title: Some("Disabled target study".into()),
                    ..Default::default()
                },
            ))
            .into()
        });
        wait_refusal(cx);
        apply(&shell, cx, |_| Command::Undo);
        wait_refusal(cx);
        apply(&shell, cx, |_| Command::Undo);
    }
    wait_owner(cx, true);
    attack(cx, ClipResultCode::Applied);
    let [low, old, _] = levels(cx, &pcm);
    let base = 0.12 * 10_f64.powf(-6. / 20.);
    near(low, base, "unchanged first assignment");
    near(old, 0., "replaced held Clip");
    let (rate, samples) = captured(&pcm);
    near(
        amplitude(&samples[samples.len() - WINDOW..], rate, 660.),
        base * 10_f64.powf(-9. / 20.),
        "restored assignment 7",
    );
    stop(&shell, &player, cx);
}
