use super::*;
use blue_data::project::{MixerEdit, ProjectOperation};

fn project() -> (ProjectDocument, Player) {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../../rust/fixtures/automation-gain.blue"),
            "gain.blue",
            "live"
        )
        .ok
    );
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    (doc, player)
}

fn targets(plan: &EnginePlan, value: f64) -> Vec<Target> {
    let binding = plan
        .controls
        .iter()
        .find(|p| p.parameter_id == "study-gain")
        .unwrap();
    vec![(binding.owner.clone(), binding.parameter_id.clone(), value)]
}

#[test]
fn delayed_preview_must_drain_before_restoration_and_obsolete_leases_are_inert() {
    let (_, mut player) = project();
    let live = player.live.as_ref().unwrap();
    let queue = live.queue();
    let plan = live.plan.clone();
    let press = |v| {
        player
            .preview(&plan.document, plan.revision, targets(&plan, v))
            .unwrap()
    };
    let drag = press(-6.);
    let mut delivery = Delivery::default();
    delivery
        .deliver(&plan, &queue, |_| panic!("unchanged press"))
        .unwrap();
    for v in -30..-10 {
        assert!(drag.update(targets(&plan, v as f64)));
    }
    let mut drag = Some(drag);
    delivery
        .deliver(&plan, &queue, |changes| {
            assert_eq!(changes[0].1, -11.);
            // The old seed could still be visible at this point. Only this
            // receipt drains B, even if the UI has already canceled it.
            drop(drag.take());
            assert!(queue.lock().preview.is_none());
            Ok(())
        })
        .unwrap();
    assert!(
        delivery
            .deliver(&plan, &queue, |changes| {
                assert_eq!(changes[0].1, -6.);
                Err("unconfirmed restoration".into())
            })
            .is_err()
    );
    assert_eq!(delivery.sounding.values().next().unwrap().value, -11.);
    let a = press(-19.);
    let b = press(-3.);
    assert!(!a.update(targets(&plan, -1.)));
    drop(a);
    assert_eq!(player.preview_values(), targets(&plan, -3.));
    player.stop();
    drop(queue);
    assert!(!b.update(targets(&plan, -9.)));
}

/// Two routed Sends sounding their committed amounts.
fn routed() -> (Arc<EnginePlan>, Queue, Delivery) {
    let plan = project().1.live.as_ref().unwrap().plan.clone();
    let committed = RoutedValues::from([(1, 0.2), (2, 0.3)]);
    let delivery = Delivery {
        sounding_routed: committed.clone(),
        committed_routed: committed,
        ..Default::default()
    };
    (plan, Queue::default(), delivery)
}

fn overlay(sends: &[(u16, f64)]) -> Overlay {
    Overlay {
        dynamic: None,
        identity: Arc::new(()),
        values: Values::new(),
        routed: sends.iter().copied().collect(),
    }
}

fn poison(queue: &Queue) {
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = queue.0.lock().unwrap();
            panic!("interrupted desired update");
        }))
        .is_err()
    );
}

#[test]
fn observation_failure_revokes_a_held_preview_without_undoing_the_edit() {
    let (mut doc, mut player) = project();
    let saved = doc.project().unwrap().save_xml();
    let live = player.live.as_ref().unwrap();
    let plan = live.plan.clone();
    let worker = live.queue();
    player.install_test_ordinary_run(true).unwrap();
    let target = targets(&plan, 0.).remove(0).0;
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
        target,
        level: -12.,
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    let edited = doc.project().unwrap().save_xml();
    assert_ne!(edited, saved);
    let preview = player
        .preview(&plan.document, doc.revision(), targets(&plan, -20.))
        .unwrap();
    let old = player.server.as_ref().unwrap().current.clone();
    assert!(
        std::panic::catch_unwind(|| {
            let _guard = old.lock().unwrap();
            panic!("injected worker observation failure");
        })
        .is_err()
    );
    player.poll_test_server();
    assert!(player.failed && worker.check().is_err());
    assert!(!preview.update(targets(&plan, -14.)));
    assert_eq!(doc.project().unwrap().save_xml(), edited);
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), edited);
    player.enable_preview_test(&doc);
    assert!(player.live.as_ref().unwrap().queue().check().is_ok());
    assert!(!preview.update(targets(&plan, -11.)));
}

#[test]
fn interrupted_queue_revokes_preview_machine_mail_and_loop_reuse() {
    let (_, player) = project();
    let live = player.live.as_ref().unwrap();
    let queue = live.queue();
    let plan = &live.plan;
    let preview = player
        .preview(&plan.document, plan.revision, targets(plan, -8.))
        .unwrap();
    poison(&queue);
    assert!(!preview.update(targets(plan, -15.)));
    drop(preview);
    assert!(
        queue
            .machine_mail::<()>(|_| panic!("untrusted machine input"))
            .is_err()
    );
    assert!(queue.finish_pass().is_err());
    assert!(queue.take_notice().is_none());
    assert!(Queue::default().check().is_ok());
}

#[test]
fn unavailable_projection_does_not_become_a_deferred_edit() {
    let (doc, mut player) = project();
    let live = player.live.as_mut().unwrap();
    let queue = live.queue();
    assert!(
        queue
            .projection::<()>(Err(LiveControlError::StateUnavailable))
            .is_err()
    );
    assert!(!live.commit(&doc, LiveEdit::Compiled));
    assert!(queue.check().is_err());
    assert!(queue.take_notice().is_none());
    assert!(player.retire_unavailable_live());
    assert!(player.live.is_none());
}

#[test]
fn interrupted_receipt_stops_before_the_second_send_and_never_replays_the_first() {
    let (plan, queue, mut delivery) = routed();
    gesture(&queue, &[(1, 0.4), (2, 0.7)]);
    let mut writes = 0;
    assert!(
        delivery
            .drain(&plan, &queue, |write| {
                assert!(matches!(write, Write::RoutingControl(..)));
                writes += 1;
                poison(&queue);
                Ok(())
            })
            .is_err()
    );
    assert_eq!(writes, 1);
    assert!(
        delivery
            .drain(&plan, &queue, |_| panic!("duplicate delivery"))
            .is_err()
    );
    assert!(delivery.settle(&plan, &queue).is_err());
}

fn gesture(queue: &Queue, sends: &[(u16, f64)]) {
    let mut desired = queue.lock();
    desired.preview = Some(overlay(sends));
    desired.changed = true;
}

#[test]
fn a_declined_blue_x7_write_keeps_the_pass_and_the_sounding_value() {
    use blue_data::project::{ArrangementEdit, BlueX7Edit};

    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(crate::test_support::SINE, "voice.blue", "live")
            .ok
    );
    let patch = doc.arrangement_patch(ArrangementEdit::AddBlueX7 {});
    doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
    let target = doc.instrument_targets().pop().unwrap().id;
    let edit = BlueX7Edit::SetControl {
        key: "common.feedback".into(),
        value: 3,
    };
    let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
    let change = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));

    let mut delivery = Delivery::default();
    delivery
        .drain(&plan, &live.queue(), |write| {
            let Write::Controls(values) = write else {
                panic!("unexpected write");
            };
            assert_eq!(values.len(), 1);
            Err(DeliveryError::Rejected("refused".into()))
        })
        .unwrap();
    assert!(live.queue().take_notice().unwrap().contains("refused"));
    assert!(delivery.committed.is_empty() && delivery.sounding.is_empty());
    assert_eq!(delivery.repeat(&plan).unwrap().controls, plan.controls);
}

fn move_to(queue: &Queue, sends: &[(u16, f64)]) {
    let mut desired = queue.lock();
    desired.preview.as_mut().unwrap().routed = sends.iter().copied().collect();
    desired.changed = true;
}

fn cancel(queue: &Queue) {
    let mut desired = queue.lock();
    desired.preview = None;
    desired.changed = true;
}

/// One drain against an engine that refuses what `refuse` selects.
/// Returns every attempted Send write.
fn attempts(
    (plan, queue, delivery): &mut (Arc<EnginePlan>, Queue, Delivery),
    mut refuse: impl FnMut(u16, f64) -> bool,
) -> Vec<(u16, f64)> {
    let mut writes = Vec::new();
    delivery
        .drain(plan, queue, |write| {
            let Write::RoutingControl(token, value) = write else {
                panic!("unexpected write");
            };
            writes.push((token, value));
            if refuse(token, value) {
                Err(DeliveryError::Rejected("refused".into()))
            } else {
                Ok(())
            }
        })
        .unwrap();
    writes
}

#[test]
fn a_refused_later_write_restores_the_committed_send() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5)]);
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.5)]);
    move_to(&run.1, &[(1, 0.6)]);
    assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.6)]);
    assert!(run.1.lock().preview.is_none());
    assert!(run.1.take_notice().unwrap().contains("refused"));
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
    assert_eq!(attempts(&mut run, |_, _| false), []);
    assert!(run.1.take_notice().is_none());
}

#[test]
fn one_refused_target_returns_the_accepted_ones_to_committed() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5), (2, 0.6)]);
    assert_eq!(
        attempts(&mut run, |token, _| token == 2),
        [(1, 0.5), (2, 0.6)]
    );
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
    assert_eq!(attempts(&mut run, |_, _| false), []);
}

#[test]
fn a_refused_first_write_needs_no_restore() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5)]);
    assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.5)]);
    for _ in 0..3 {
        assert_eq!(attempts(&mut run, |_, _| true), []);
    }
    assert!(run.1.take_notice().unwrap().contains("refused"));
}

#[test]
fn a_refused_restore_stops_at_the_limit_until_a_new_gesture() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5)]);
    attempts(&mut run, |_, _| false);
    cancel(&run.1);
    assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
    assert!(run.1.take_notice().is_none());
    for drain in 2..=8 {
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
        assert_eq!(run.1.take_notice().is_some(), drain == 8, "drain {drain}");
    }
    for _ in 0..3 {
        assert_eq!(attempts(&mut run, |_, _| true), []);
    }
    assert!(run.1.take_notice().is_none());
    gesture(&run.1, &[(1, 0.7)]);
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.7)]);
    cancel(&run.1);
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);
}

#[test]
fn the_limit_notice_names_the_difference_and_progress_resets_the_count() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5), (2, 0.6)]);
    attempts(&mut run, |_, _| false);
    cancel(&run.1);
    // Send 1 never restores. Send 2 still does, which counts as progress.
    assert_eq!(
        attempts(&mut run, |token, _| token == 1),
        [(1, 0.2), (2, 0.3)]
    );
    for _ in 0..8 {
        assert_eq!(attempts(&mut run, |token, _| token == 1), [(1, 0.2)]);
    }
    assert!(run.1.take_notice().unwrap().contains("until the next Play"));
    assert_eq!(attempts(&mut run, |_, _| false), []);
}

#[test]
fn a_refusal_cannot_erase_a_cancel_or_a_newer_gesture() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5)]);
    attempts(&mut run, |_, _| false);
    move_to(&run.1, &[(1, 0.6)]);
    let queue = run.1.clone();
    attempts(&mut run, |_, _| {
        cancel(&queue);
        true
    });
    assert!(run.1.lock().changed);
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.2)]);

    gesture(&run.1, &[(1, 0.5)]);
    attempts(&mut run, |_, _| {
        gesture(&queue, &[(1, 0.9)]);
        true
    });
    assert!(run.1.lock().preview.is_some());
    assert_eq!(attempts(&mut run, |_, _| false), [(1, 0.9)]);
}

#[test]
fn a_stuck_restore_never_ends_a_gesture_on_another_send() {
    let mut run = routed();
    gesture(&run.1, &[(1, 0.5)]);
    attempts(&mut run, |_, _| false);
    cancel(&run.1);
    assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
    gesture(&run.1, &[(2, 0.7)]);
    assert_eq!(
        attempts(&mut run, |token, _| token == 1),
        [(1, 0.2), (2, 0.7)]
    );
    assert!(run.1.lock().preview.is_some());
    assert!(run.1.take_notice().is_none());
    // The stuck Send keeps its own bounded retry while the gesture sounds.
    for _ in 0..6 {
        assert!(run.1.take_notice().is_none());
        assert_eq!(attempts(&mut run, |_, _| true), [(1, 0.2)]);
    }
    assert!(run.1.take_notice().unwrap().contains("could not restore"));
    assert_eq!(attempts(&mut run, |_, _| true), []);
    assert!(run.1.lock().preview.is_some());
}

#[test]
fn saving_the_live_repeat_setting_never_ends_an_ordinary_pass() {
    let (mut doc, mut player) = project();
    let queue = player.live.as_ref().unwrap().queue();
    for enabled in [true, false] {
        // The pass ended and the next repetition is not observed yet.
        queue.finish_pass().unwrap();
        let edit = blue_data::project::BlueLiveEdit::SetRepeatEnabled { enabled };
        let edit = ProjectOperation::BlueLive(doc.blue_live_patch(edit));
        let change = doc.submit(edit).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert!(player.live.is_some(), "the pass goes on");
        assert!(!player.failed);
    }
}

#[test]
fn newer_preview_cannot_mask_a_commit_or_enter_the_repeat_seed() {
    let (mut doc, mut player) = project();
    let live = player.live.as_ref().unwrap();
    let queue = live.queue();
    let plan = live.plan.clone();
    let old = player
        .preview(&plan.document, doc.revision(), targets(&plan, -22.))
        .unwrap();
    let target = targets(&plan, 0.).remove(0).0;
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
        target,
        level: -12.,
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    assert!(!old.update(targets(&plan, -3.)));
    let current = player
        .preview(&plan.document, doc.revision(), targets(&plan, -21.))
        .unwrap();
    let mut delivery = Delivery::default();
    let mut writes = vec![];
    delivery
        .deliver(&plan, &queue, |values| {
            writes.push(values[0].1);
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [-12., -21.]);
    queue.finish_pass().unwrap();
    let next = delivery.repeat(&plan).unwrap();
    assert!(!current.update(targets(&plan, -24.)));
    assert!(
        player
            .preview(&plan.document, doc.revision(), targets(&plan, -3.))
            .is_none()
    );
    delivery
        .deliver(&plan, &queue, |_| panic!("old preview escaped into repeat"))
        .unwrap();
    assert_eq!(
        next.controls
            .iter()
            .find(|v| v.parameter_id == "study-gain")
            .unwrap()
            .value,
        -12.
    );
    assert!(
        player
            .preview("other", doc.revision(), targets(&plan, 0.))
            .is_none()
    );
    assert!(
        player
            .preview(&plan.document, plan.revision, targets(&plan, 0.))
            .is_none()
    );
}
#[test]
fn opening_a_gate_cannot_overtake_a_committed_attenuation() {
    let (mut doc, mut player) = project();
    let live = player.live.as_ref().unwrap();
    let queue = live.queue();
    let plan = live.plan.clone();
    let target = targets(&plan, 0.).remove(0).0;
    let mut commit = |edit| {
        let patch = doc.mixer_patch(edit);
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    };
    let gate = |muted| MixerEdit::SetChannelGates {
        target: target.clone(),
        muted: Some(muted),
        solo: None,
    };
    commit(gate(true));
    commit(MixerEdit::SetChannelLevel {
        target: target.clone(),
        level: -40.,
    });
    let mut order = Vec::new();
    let mut delivery = Delivery::default();
    delivery
        .drain(&plan, &queue, |request| {
            match request {
                Write::Delete(_)
                | Write::InsertedCurve(_)
                | Write::DynamicAutomation(..)
                | Write::Automation(_)
                | Write::Create(_)
                | Write::Routing(_)
                | Write::Dynamic(..)
                | Write::RoutingControl(..) => panic!("unexpected write"),
                Write::Gates(_) => order.push("mute"),
                Write::Controls(values) => {
                    assert_eq!(values[0].1, -40.);
                    commit(gate(false));
                    order.push("level");
                }
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(order, ["mute", "level"]);
    delivery
        .drain(&plan, &queue, |request| {
            assert!(matches!(request, Write::Gates(_)));
            order.push("open");
            Ok(())
        })
        .unwrap();
    assert_eq!(order, ["mute", "level", "open"]);
    commit(gate(true));
    // A mute still queued at the end of a pass seeds the next one.
    queue.finish_pass().unwrap();
    delivery.settle(&plan, &queue).unwrap();
    assert!(delivery.gates.as_ref().unwrap().contains(&0));
    delivery.repeat(&plan).unwrap();
}

/// Drain once, declining the `decline`th write, and name what was sent.
fn declining(
    delivery: &mut Delivery,
    plan: &EnginePlan,
    queue: &Queue,
    decline: Option<usize>,
) -> Vec<String> {
    let mut writes = Vec::new();
    delivery
        .drain(plan, queue, |write| {
            writes.push(match write {
                Write::Controls(values) => format!("write {}", values[0].1),
                Write::Gates(vector) => format!("gates {vector:?}"),
                _ => panic!("unexpected write"),
            });
            if decline == Some(writes.len()) {
                Err(DeliveryError::Rejected("refused".into()))
            } else {
                Ok(())
            }
        })
        .unwrap();
    writes
}

fn commit_mixer_edit(doc: &mut ProjectDocument, player: &mut Player, edit: MixerEdit) {
    let patch = doc.mixer_patch(edit);
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
    assert!(player.live.is_some());
}

/// A playing pass of three instruments, or of two Tracks, with the Mixer on.
fn mixing(tracks: bool) -> (ProjectDocument, Player) {
    let channel = |link: &str| {
        format!(
            r#"<channel association="{link}"><name>{link}</name><outChannel>Master</outChannel></channel>"#
        )
    };
    let (instruments, lists, score) = if tracks {
        (
            String::new(),
            format!(
                r#"<channelListGroups><channelList listName="Tracks" association="group">{}{}</channelList></channelListGroups>"#,
                channel("one"),
                channel("two"),
            ),
            r#"<trackLayerGroup name="Tracks" uniqueId="group"><tracks>
                <track name="one" uniqueId="one"/><track name="two" uniqueId="two"/>
                </tracks></trackLayerGroup>"#,
        )
    } else {
        (
                (1..=3)
                    .map(|id| {
                        format!(
                            r#"<instrumentAssignment arrangementId="{id}"><instrument type="blue.orchestra.GenericInstrument"><name>{id}</name><instrumentText>blueMixerOut a(0), a(0)</instrumentText></instrument></instrumentAssignment>"#
                        )
                    })
                    .collect(),
                format!(
                    r#"<channelList list="channels">{}{}{}</channelList>"#,
                    channel("1"),
                    channel("2"),
                    channel("3"),
                ),
                "",
            )
    };
    let xml = format!(
        r#"<blueData version="2.10.1"><projectProperties><sampleRate>44100</sampleRate><ksmps>64</ksmps><channels>2</channels></projectProperties>
            <arrangement>{instruments}</arrangement><mixer><enabled>true</enabled>{lists}
            <channel><name>Master</name><outChannel>Master</outChannel></channel></mixer>
            <score trackLayerMuteSoloMode="audio">{score}</score></blueData>"#
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "mixing.blue", "mixing");
    assert!(report.ok, "{report:?}");
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    (doc, player)
}

fn play_through(doc: &mut ProjectDocument, player: &mut Player, op: ProjectOperation) {
    let change = doc.submit(op).unwrap().unwrap();
    player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
    assert!(player.live.is_some() && player.position.is_some());
}

/// Level writes as (parameter, compiled channel), and gate vectors.
fn handed_over(player: &Player) -> (Vec<(String, String)>, Vec<Vec<u8>>) {
    let queue = player.live.as_ref().unwrap().queue();
    let pending = std::mem::take(&mut queue.lock().pending);
    let mut levels = vec![];
    let mut gates = vec![];
    for edit in pending {
        if let Pending::Controls(update) = edit {
            levels.extend(
                update
                    .values
                    .into_iter()
                    .map(|value| (value.parameter_id, value.channel)),
            );
            gates.extend(update.gates);
        }
    }
    (levels, gates)
}

fn strip(doc: &ProjectDocument, link: &str) -> String {
    let channels = doc.mixer_snapshot().channels;
    let channel = channels.into_iter().find(|c| c.association == link);
    channel.unwrap().id
}

fn mute(doc: &ProjectDocument, target: String) -> ProjectOperation {
    ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
        target,
        muted: Some(true),
        solo: None,
    }))
}

fn output_gate(plan: &EnginePlan, link: &str) -> usize {
    let bindings = plan.playback.mixer_gate_bindings.as_ref().unwrap();
    let identity = format!("association:{link}");
    let gate = bindings
        .gates
        .iter()
        .find(|gate| gate.locator.route == "output" && gate.locator.channel_identity == identity);
    gate.unwrap().ordinal
}

#[test]
fn a_removed_instrument_leaves_the_other_channels_under_control() {
    use blue_data::project::ArrangementEdit;

    let (mut doc, mut player) = mixing(false);
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let third = strip(&doc, "3");
    let fader = doc
        .mixer_control_parameter_id(&third, None)
        .unwrap()
        .to_owned();
    let compiled = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == fader)
        .unwrap()
        .channel
        .clone();
    let second = strip(&doc, "2");
    let op = mute(&doc, second);
    play_through(&mut doc, &mut player, op);
    assert_eq!(handed_over(&player).1.len(), 1);

    for id in ["2", "1"] {
        let target = doc
            .instrument_targets()
            .into_iter()
            .find(|row| row.arrangement_id == id)
            .unwrap()
            .id;
        let edit = ArrangementEdit::Remove { target };
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
        play_through(&mut doc, &mut player, op);
        assert!(queue.take_notice().unwrap().contains("next Play"));
        assert_eq!(handed_over(&player), Default::default());
    }
    let level = MixerEdit::SetChannelLevel {
        target: third.clone(),
        level: -12.,
    };
    let op = ProjectOperation::Mixer(doc.mixer_patch(level));
    play_through(&mut doc, &mut player, op);
    assert_eq!(handed_over(&player).0, [(fader, compiled)]);
    assert!(queue.take_notice().is_none());
    let op = mute(&doc, third);
    play_through(&mut doc, &mut player, op);
    let gates = handed_over(&player).1;
    // The muted channel that left stays muted.
    assert_eq!(gates[0][output_gate(&plan, "2")], 0);
    assert_eq!(gates[0][output_gate(&plan, "3")], 0);
    assert_eq!(gates[0][output_gate(&plan, "1")], 1);

    // A new instrument takes a freed ID, but none of the old writes.
    let op = ProjectOperation::Arrangement(
        doc.arrangement_patch(ArrangementEdit::AddAt { id: "1".into() }),
    );
    play_through(&mut doc, &mut player, op);
    queue.take_notice();
    assert_eq!(handed_over(&player), Default::default());
    let added = strip(&doc, "1");
    let level = MixerEdit::SetChannelLevel {
        target: added.clone(),
        level: -20.,
    };
    let op = ProjectOperation::Mixer(doc.mixer_patch(level));
    play_through(&mut doc, &mut player, op);
    assert_eq!(handed_over(&player), Default::default());
    assert!(queue.take_notice().unwrap().contains("next Play"));
    let op = mute(&doc, added);
    play_through(&mut doc, &mut player, op);
    assert_eq!(handed_over(&player), Default::default());
    assert!(queue.take_notice().unwrap().contains("next Play"));
}

#[test]
fn renumber_rename_and_track_removal_keep_the_pass_and_its_mutes() {
    use blue_data::project::{ArrangementEdit, StructureEdit};

    let (mut doc, mut player) = mixing(false);
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let target = doc.instrument_targets()[0].id.clone();
    let rename = ArrangementEdit::Rename {
        target: target.clone(),
        name: "Lead".into(),
    };
    let renumber = ArrangementEdit::Renumber {
        target,
        id: "7".into(),
    };
    for (edit, noticed) in [(rename, false), (renumber, true)] {
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
        play_through(&mut doc, &mut player, op);
        assert_eq!(queue.take_notice().is_some(), noticed);
        assert_eq!(handed_over(&player), Default::default());
    }
    let moved = strip(&doc, "7");
    let op = mute(&doc, moved);
    play_through(&mut doc, &mut player, op);
    assert_eq!(handed_over(&player).1[0][output_gate(&plan, "1")], 0);

    let (mut doc, mut player) = mixing(true);
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer { layer }));
    play_through(&mut doc, &mut player, op);
    assert!(queue.take_notice().unwrap().contains("next Play"));
    let other = strip(&doc, "two");
    let op = mute(&doc, other);
    play_through(&mut doc, &mut player, op);
    let gates = handed_over(&player).1;
    assert_eq!(gates[0][output_gate(&plan, "two")], 0);
    assert_eq!(gates[0][output_gate(&plan, "one")], 1);
}

#[test]
fn ordinary_pan_decline_keeps_the_previous_seed_and_blocks_unmute_until_recovery() {
    use blue_data::project::MixerPanMode;
    for (key, value) in [
        ("gk_blue_pan_mode_0", 2.),
        ("gk_blue_score_pan_law", -6.),
        ("gk_blue_score_pan_boost", 1.),
    ] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
        assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_mut().unwrap();
        live.ordinary_panners = true;
        let (queue, plan) = (live.queue(), live.plan.clone());
        let gate = |muted| MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(muted),
            solo: None,
        };
        let mut delivery = Delivery::default();
        commit_mixer_edit(&mut doc, &mut player, gate(true));
        let setting = match key {
            "gk_blue_pan_mode_0" => MixerEdit::SetPanMode {
                target: target.clone(),
                mode: MixerPanMode::DualPan,
            },
            "gk_blue_score_pan_law" => MixerEdit::SetPanLaw { db: value },
            _ => MixerEdit::SetPanBoost { enabled: true },
        };
        commit_mixer_edit(&mut doc, &mut player, setting);
        assert_eq!(declining(&mut delivery, &plan, &queue, Some(2)).len(), 2);
        assert!(delivery.declined.contains_key(key));
        // A new gesture must not raise the level or repan a signal
        // through the previous setting before recovery.
        let preview = player
            .preview(
                doc.document_id(),
                doc.revision(),
                vec![(target.clone(), "source-pan".into(), 0.9)],
            )
            .unwrap();
        assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
        drop(preview);
        assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
        assert!(delivery.declined.contains_key(key));
        commit_mixer_edit(&mut doc, &mut player, gate(false));
        let muted = delivery.gates.clone().unwrap();
        assert!(muted.contains(&0));
        queue.finish_pass().unwrap();
        delivery.settle(&plan, &queue).unwrap();
        let repeated = delivery.repeat(&plan).unwrap();
        assert_eq!(seed(&repeated, key), seed(&plan, key));
        assert_eq!(Delivery::default().current_gates(&repeated), Some(muted));
        assert!(delivery.declined.contains_key(key));
        assert_eq!(
            declining(&mut delivery, &plan, &queue, Some(1)),
            [format!("write {value}")]
        );
        assert!(delivery.wanted_gates.is_some());
        commit_mixer_edit(
            &mut doc,
            &mut player,
            MixerEdit::SetChannelLevel { target, level: -9. },
        );
        let writes = declining(&mut delivery, &plan, &queue, None);
        assert_eq!(writes.len(), 2);
        assert!(writes[1].starts_with("gates"));
        let next = delivery.repeat(&plan).unwrap();
        assert_eq!(seed(&next, key).unwrap(), value);
        assert!(
            next.playback
                .csd_text
                .contains(&format!("{key} init {value}\n"))
        );
    }
}

#[test]
fn ordinary_pan_retries_a_gate_only_refusal_on_repeat_without_another_level() {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
    assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    let live = player.live.as_mut().unwrap();
    live.ordinary_panners = true;
    let (queue, plan) = (live.queue(), live.plan.clone());
    let gate = |muted| MixerEdit::SetChannelGates {
        target: target.clone(),
        muted: Some(muted),
        solo: None,
    };
    let mut delivery = Delivery::default();
    let open = delivery.current_gates(&plan).unwrap();
    commit_mixer_edit(&mut doc, &mut player, gate(true));
    let mute = declining(&mut delivery, &plan, &queue, None);
    assert_eq!(mute.len(), 1);
    let closed = delivery.gates.clone().unwrap();
    assert_ne!(closed, open);
    commit_mixer_edit(&mut doc, &mut player, gate(false));
    let refused = declining(&mut delivery, &plan, &queue, Some(1));
    assert_eq!(refused, [format!("gates {open:?}")]);
    assert!(delivery.declined.is_empty());
    commit_mixer_edit(&mut doc, &mut player, gate(true));
    commit_mixer_edit(&mut doc, &mut player, gate(false));
    queue.finish_pass().unwrap();
    delivery.settle(&plan, &queue).unwrap();
    let repeated = delivery.repeat(&plan).unwrap();
    assert_eq!(Delivery::default().current_gates(&repeated), Some(closed));
    let writes = declining(&mut delivery, &repeated, &queue, None);
    assert_eq!(writes.last(), refused.first());
    assert_eq!(delivery.gates, Some(open));
    assert!(delivery.wanted_gates.is_none() && !delivery.held_back);
}

#[test]
fn shared_bypass_retry_waits_for_attenuation_even_after_an_input_advance() {
    for reject_level in [false, true] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue")
            .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
        assert!(doc.load_xml(&xml, "gain.blue", "shared").ok);
        let master = doc.mixer_snapshot().channels.pop().unwrap();
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let queue = Queue::default();
        let mut live =
            Live::new_live_input(plan.clone(), plan.live_state(&doc).unwrap(), queue.clone());
        let mut delivery = Delivery::default();

        // A routine input revision does not start a second handover.
        let rename = blue_data::project::ArrangementEdit::Rename {
            target: doc.instrument_targets()[0].id.clone(),
            name: "Renamed".into(),
        };
        doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(rename)))
            .unwrap()
            .unwrap();
        live.advance(&doc);
        assert!(!queue.lock().shared_gate_batch);

        let mut commit = |edit| {
            let change = doc
                .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                .unwrap()
                .unwrap();
            live.try_commit(&doc, change.inverse.live_edit().unwrap())
                .unwrap();
        };
        commit(MixerEdit::SetEntryEnabled {
            target: master.pre[0].id.clone(),
            enabled: false,
        });
        let refused = declining(&mut delivery, &plan, &queue, Some(1));
        assert_eq!(refused.len(), 1);
        assert!(refused[0].starts_with("gates"));
        let bypass = delivery.wanted_gates.as_ref().unwrap();
        assert!(delivery.closures(&plan, bypass).is_none());
        // A combined mute and bypass must close the output alone.
        let mut mixed = bypass.clone();
        let output = plan
            .playback
            .mixer_gate_bindings
            .as_ref()
            .unwrap()
            .gates
            .iter()
            .find(|gate| gate.locator.route == "output" && gate.initial == 1)
            .unwrap()
            .ordinal;
        mixed[output] = 0;
        let mut expected = delivery.current_gates(&plan).unwrap();
        expected[output] = 0;
        assert_eq!(delivery.closures(&plan, &mixed), Some(expected));

        let level = |level| MixerEdit::SetChannelLevel {
            target: master.id.clone(),
            level,
        };
        commit(level(-12.));
        let writes = declining(&mut delivery, &plan, &queue, reject_level.then_some(1));
        if reject_level {
            assert_eq!(writes, ["write -12"]);
            commit(level(-18.));
            let retry = declining(&mut delivery, &plan, &queue, None);
            assert_eq!(retry, ["write -18", refused[0].as_str()]);
        } else {
            assert_eq!(writes, ["write -12", refused[0].as_str()]);
        }
    }
}

#[test]
fn ordinary_pan_retries_muting_before_boost_even_after_another_refusal() {
    use blue_data::project::MixerPanMode;
    for reject_again in [false, true] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
        assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mode = doc.mixer_patch(MixerEdit::SetPanMode {
            target: target.clone(),
            mode: MixerPanMode::DualPan,
        });
        doc.submit(ProjectOperation::Mixer(mode)).unwrap().unwrap();
        let mut player = Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_mut().unwrap();
        live.ordinary_panners = true;
        let (queue, plan) = (live.queue(), live.plan.clone());
        let mut delivery = Delivery::default();
        commit_mixer_edit(
            &mut doc,
            &mut player,
            MixerEdit::SetChannelGates {
                target: target.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        let mute = declining(&mut delivery, &plan, &queue, Some(1));
        assert_eq!(mute.len(), 1);
        assert!(mute[0].starts_with("gates"));
        commit_mixer_edit(
            &mut doc,
            &mut player,
            MixerEdit::SetPanBoost { enabled: true },
        );
        let writes = declining(&mut delivery, &plan, &queue, reject_again.then_some(1));
        assert_eq!(writes[0], mute[0]);
        if reject_again {
            assert_eq!(writes, mute);
            assert!(delivery.committed.is_empty());
            commit_mixer_edit(
                &mut doc,
                &mut player,
                MixerEdit::SetChannelLevel { target, level: -9. },
            );
            let retry = declining(&mut delivery, &plan, &queue, None);
            assert_eq!(retry[0], mute[0]);
            assert_eq!(retry.len(), 2);
        } else {
            assert_eq!(writes[1], "write 1");
        }
        assert_eq!(delivery.committed["gk_blue_score_pan_boost"].value, 1.);
    }
}

#[test]
fn a_declined_level_holds_back_a_gate_opening_until_a_level_lands() {
    let (mut doc, mut player) = project();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let target = targets(&plan, 0.).remove(0).0;
    let level = |level| MixerEdit::SetChannelLevel {
        target: target.clone(),
        level,
    };
    let gate = |muted| MixerEdit::SetChannelGates {
        target: target.clone(),
        muted: Some(muted),
        solo: None,
    };
    let mut delivery = Delivery::default();
    commit_mixer_edit(&mut doc, &mut player, gate(true));
    // The level is declined, and again when the unmute offers it again.
    commit_mixer_edit(&mut doc, &mut player, level(-40.));
    let writes = declining(&mut delivery, &plan, &queue, Some(2));
    assert_eq!(writes.len(), 2, "{writes:?}");
    commit_mixer_edit(&mut doc, &mut player, gate(false));
    let writes = declining(&mut delivery, &plan, &queue, Some(1));
    assert_eq!(writes, ["write -40"], "no opening");
    assert!(queue.take_notice().unwrap().contains("mute or solo"));
    assert!(delivery.committed.is_empty());

    // The waiting unmute follows the next level without another press.
    commit_mixer_edit(&mut doc, &mut player, level(-30.));
    let writes = declining(&mut delivery, &plan, &queue, None);
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert_eq!(writes[0], "write -30");
    assert!(writes[1].starts_with("gates"), "{writes:?}");
}

#[test]
fn a_declined_knob_does_not_hold_back_an_unmute() {
    use blue_data::project::{ArrangementEdit, BsbEdit};

    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../rust/fixtures/bsb-controls.blue").replacen(
        "<score",
        "<mixer><enabled>true</enabled><channel><name>Master</name>\
             <outChannel>Master</outChannel><level>-6</level>\
             <effectsChain bin=\"pre\"/><effectsChain bin=\"post\"/></channel></mixer><score",
        1,
    );
    assert!(doc.load_xml(&xml, "controls.blue", "declined-knob").ok);
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let gate = |muted| MixerEdit::SetChannelGates {
        target: master.clone(),
        muted: Some(muted),
        solo: None,
    };
    commit_mixer_edit(&mut doc, &mut player, gate(true));
    let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: doc.instrument_targets()[0].id.clone(),
        edit: BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.5,
        },
    });
    let change = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    commit_mixer_edit(&mut doc, &mut player, gate(false));
    // The knob is offered again with the next batch of any control.
    let writes = declining(&mut Delivery::default(), &plan, &queue, Some(2));
    assert_eq!(writes.len(), 4, "{writes:?}");
    assert_eq!(writes[1], writes[2], "{writes:?}");
    assert!(writes[3].starts_with("gates"), "{writes:?}");
}

#[test]
fn a_declined_preview_is_dropped_and_the_pass_continues() {
    let (doc, player) = project();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let mut delivery = Delivery::default();
    let drag = player
        .preview(&plan.document, doc.revision(), targets(&plan, -22.))
        .unwrap();
    assert_eq!(
        declining(&mut delivery, &plan, &queue, Some(1)),
        ["write -22"]
    );
    assert!(player.preview_values().is_empty());
    assert!(!drag.update(targets(&plan, -23.)));
    assert!(queue.take_notice().unwrap().contains("refused"));
    assert!(declining(&mut delivery, &plan, &queue, None).is_empty());
}

#[test]
fn a_large_edit_is_written_in_batches_and_a_declined_batch_is_retried() {
    let (doc, player) = project();
    let plan = player.live.as_ref().unwrap().plan.clone();
    let (owner, id, value) = targets(&plan, -12.).remove(0);
    let sample = plan.manual_preview(&doc, &owner, &id, value).unwrap();
    let queue = Queue::default();
    let mut delivery = Delivery::default();
    let mut values = Values::new();
    for index in 0..300 {
        let mut value = sample.clone();
        value.channel = format!("c{index:03}");
        delivery.unknown.insert(value.channel.clone());
        values.insert(value.channel.clone(), value);
    }
    let mut sizes = Vec::new();
    let mut apply = |delivery: &mut Delivery, decline: usize| {
        delivery
            .apply(&plan, &queue, values.clone(), &mut |write| {
                let Write::Controls(batch) = write else {
                    panic!("unexpected write");
                };
                sizes.push(batch.len());
                if sizes.len() == decline {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap()
            .len()
    };
    assert_eq!(apply(&mut delivery, 2), 44);
    assert_eq!(delivery.sounding.len(), 256);
    assert_eq!(apply(&mut delivery, 0), 0);
    assert_eq!(sizes, [256, 44, 44]);
}

/// Note moves and input settings require that nothing else changed since
/// the pass state, so a deferred edit must leave that state current.
#[test]
fn a_deferred_edit_leaves_the_pass_state_able_to_advance() {
    let (mut doc, mut player) = project();
    let live = player.live.as_mut().unwrap();
    let target = targets(&live.plan, 0.).remove(0).0;
    let level = MixerEdit::SetChannelLevel {
        target,
        level: -30.,
    };
    let patch = doc.mixer_patch(level);
    doc.submit(ProjectOperation::Mixer(patch)).unwrap();
    live.defer(&doc, LiveEdit::Manual, "No write.");
    let patch = doc.clips_patch(blue_data::project::ClipsEdit::CreateScene {});
    doc.submit(ProjectOperation::Clips(patch)).unwrap();
    live.advance(&doc);
    assert!(live.follows(&doc));
}

#[test]
fn one_owner_is_never_split_across_batches() {
    let (doc, player) = project();
    let plan = player.live.as_ref().unwrap().plan.clone();
    let (owner, id, value) = targets(&plan, -12.).remove(0);
    let sample = plan.manual_preview(&doc, &owner, &id, value).unwrap();
    let mut delivery = Delivery::default();
    let mut values = Values::new();
    // Two voices whose channel names interleave.
    for index in 0..310 {
        let mut value = sample.clone();
        value.owner = format!("voice{}", index % 2);
        value.channel = format!("c{index:03}");
        delivery.unknown.insert(value.channel.clone());
        values.insert(value.channel.clone(), value);
    }
    let mut batches = Vec::new();
    delivery
        .apply(&plan, &Queue::default(), values.clone(), &mut |write| {
            let Write::Controls(batch) = write else {
                panic!("unexpected write");
            };
            let mut owners: Vec<_> = batch
                .iter()
                .map(|(channel, _)| values[channel].owner.clone())
                .collect();
            owners.dedup();
            batches.push((batch.len(), owners));
            Ok(())
        })
        .unwrap();
    assert_eq!(
        batches,
        [(155, vec!["voice0".into()]), (155, vec!["voice1".into()])]
    );

    // The channels of one Machine stay together although each is private.
    for (index, value) in values.values_mut().enumerate() {
        value.owner = value.channel.clone();
        value.machine = Some(format!("voice{}", index % 2));
    }
    delivery.unknown.extend(values.keys().cloned());
    let mut machines = Vec::new();
    delivery
        .apply(&plan, &Queue::default(), values.clone(), &mut |write| {
            let Write::Controls(batch) = write else {
                panic!("unexpected write");
            };
            let mut owners: Vec<_> = batch
                .iter()
                .map(|(channel, _)| values[channel].machine.clone().unwrap())
                .collect();
            owners.dedup();
            machines.push((batch.len(), owners));
            Ok(())
        })
        .unwrap();
    assert_eq!(
        machines,
        [(155, vec!["voice0".into()]), (155, vec!["voice1".into()])]
    );
}

#[test]
fn a_full_queue_merges_adjacent_values_instead_of_failing() {
    let (mut doc, mut player) = project();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let target = targets(&plan, 0.).remove(0).0;
    for step in 0..140 {
        let edit = MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -20. - f64::from(step % 2),
        };
        commit_mixer_edit(&mut doc, &mut player, edit);
    }
    assert_eq!(queue.lock().pending.len(), 128);
    let writes = declining(&mut Delivery::default(), &plan, &queue, None);
    assert_eq!(writes.last().unwrap(), "write -21");
    assert!(queue.take_notice().is_none());
}

/// A Machine channel reader and its independent copy.
fn machines() -> (ProjectDocument, Player, Vec<String>) {
    let voice = |start: u32| {
        format!(
            r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode>
                <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
                <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
                  <instrumentText>kGain = &lt;level&gt;</instrumentText>
                  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
                    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
                      <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.2</value>
                    </bsbObject></bsbObject></graphicInterface>
                  <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.2" automationEnabled="false">
                    <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
                  </parameter></parameterList>
                </instrument>
                <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
                <comment/></soundObject>"#
        )
    };
    let xml = crate::test_support::SINE.replace(
        "</soundLayer>",
        &format!("{}{}</soundLayer>", voice(0), voice(3)),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "machines.blue", "live").ok);
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    let targets = doc
        .object_properties_targets()
        .into_iter()
        .filter(|t| t.kind == blue_data::project::ObjectPropertiesKind::Machine)
        .map(|t| t.id)
        .collect();
    (doc, player, targets)
}

fn machine_edit(
    doc: &mut ProjectDocument,
    player: &mut Player,
    target: &str,
    edit: blue_data::project::MachineEdit,
) -> blue_data::project::ProjectChange {
    let edit = blue_data::project::SoundObjectEdit::Machine { edit };
    let patch = doc.sound_object_patch(target.into(), edit);
    let change = doc
        .submit(ProjectOperation::SoundObject(patch))
        .unwrap()
        .unwrap();
    player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
    change
}

/// Drain once, returning every write. `refuse` declines that one.
fn drained(delivery: &mut Delivery, plan: &EnginePlan, queue: &Queue, refuse: bool) -> Vec<String> {
    let mut writes = Vec::new();
    delivery
        .drain(plan, queue, |write| {
            writes.push(match write {
                Write::Controls(values) => format!("{values:?}"),
                Write::Create(_) => "create".into(),
                Write::Automation(_) => "automation".into(),
                Write::Delete(_) => "delete".into(),
                _ => panic!("unexpected write"),
            });
            if refuse {
                Err(DeliveryError::Rejected("refused".into()))
            } else {
                Ok(())
            }
        })
        .unwrap();
    writes
}

#[test]
fn repeated_machine_preview_and_late_refusal_stay_with_their_pass() {
    let xml = include_str!("../../../../../rust/fixtures/repeated-machine.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "repeated.blue", "live").ok);
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let owner = plan
        .machine_channels()
        .into_iter()
        .next()
        .unwrap()
        .placement;
    let gain = |value| vec![(owner.clone(), "gain".into(), value)];
    let preview = player
        .preview(&plan.document, doc.revision(), gain(0.5))
        .unwrap();
    assert_eq!(player.preview_values().len(), 4);
    let mut old = Delivery::default();
    let mut writes = 0;
    old.drain(&plan, &queue, |write| {
        let Write::Controls(values) = write else {
            panic!("expected gain controls")
        };
        writes += values.len();
        // Simulate a negative reply returning after Stop and replay.
        player.stop();
        player.enable_preview_test(&doc);
        Err(DeliveryError::Rejected("retired pass".into()))
    })
    .unwrap();
    assert_eq!(writes, 4);
    assert!(player.preview_values().is_empty());
    let new = player.live.as_ref().unwrap().queue();
    assert!(new.take_notice().is_none());
    let current = player
        .preview(&plan.document, doc.revision(), gain(0.3))
        .unwrap();
    drop(preview);
    assert_eq!(player.preview_values().len(), 4);
    assert!(player.preview_values().iter().all(|target| target.2 == 0.3));
    drop(current);
    assert!(player.preview_values().is_empty());
}

#[test]
fn machine_values_preview_commit_replay_decline_and_repeat_on_their_channel() {
    use blue_data::project::{BsbEdit, BsbPresetEdit, MachineEdit, ScoreLinePoint, SelectionEdit};

    let (mut doc, mut player, targets) = machines();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let mut delivery = Delivery::default();
    let mut drain = |refuse| drained(&mut delivery, &plan, &queue, refuse);
    let write = |value: f64| format!("[(\"gk_blue_auto1\", {value:?})]");
    let bsb = |edit| MachineEdit::Bsb {
        edit: Box::new(edit),
        phase: None,
    };
    let turn = |value| MachineEdit::SetParameterValue {
        parameter: "level".into(),
        value,
    };

    let drag = player
        .preview(
            &plan.document,
            doc.revision(),
            vec![(targets[1].clone(), "level".into(), 0.5)],
        )
        .unwrap();
    assert_eq!(drain(false), [write(0.5)]);
    drop(drag);
    assert_eq!(drain(false), [write(0.2)]);

    let preset = BsbPresetEdit::AddPreset {
        parent: vec![],
        name: "held".into(),
        id: "held".into(),
    };
    let stored = BsbEdit::Presets { edit: preset };
    machine_edit(&mut doc, &mut player, &targets[1], bsb(stored));
    assert!(drain(false).is_empty());

    let change = machine_edit(&mut doc, &mut player, &targets[1], turn(0.4));
    assert_eq!(drain(false), [write(0.4)]);
    let undone = doc.replay(&change.inverse).unwrap();
    player.reconcile(Some((&doc, undone.inverse.live_edit().unwrap())));
    assert_eq!(drain(false), [write(0.2)]);
    doc.replay(&undone.inverse).unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    assert_eq!(drain(false), [write(0.4)]);
    let preset = "held".into();
    machine_edit(
        &mut doc,
        &mut player,
        &targets[1],
        bsb(BsbEdit::Recall { preset }),
    );
    assert_eq!(drain(false), [write(0.2)]);

    // A declined value is reported and offered again with the next edit.
    machine_edit(&mut doc, &mut player, &targets[1], turn(0.6));
    assert_eq!(drain(true), [write(0.6)]);
    assert!(queue.take_notice().unwrap().contains("refused"));
    machine_edit(&mut doc, &mut player, &targets[1], turn(0.7));
    assert_eq!(drain(false), [write(0.7)]);

    let curve = |enabled| MachineEdit::SetAutomation {
        parameter: "level".into(),
        enabled,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: [0., 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
    };
    machine_edit(&mut doc, &mut player, &targets[1], curve(true));
    assert!(drain(false).contains(&"create".into()));
    machine_edit(&mut doc, &mut player, &targets[1], curve(false));
    let removed = drain(false);
    assert_eq!(removed, ["delete".into(), write(0.7)]);

    let repeated = delivery.repeat(&plan).unwrap();
    let values: Vec<_> = repeated.controls.iter().map(|c| c.value).collect();
    assert_eq!(values, [0.2, 0.7]);

    // Removing a placement is a structural edit and ends the pass.
    let patch = doc.selection_patch(SelectionEdit::Remove {
        targets: vec![targets[0].clone()],
    });
    let change = doc
        .submit(ProjectOperation::Selection(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), None);
}

#[test]
fn machine_edits_keep_playing_and_only_waiting_ones_say_so() {
    use blue_data::project::{BsbEdit, MachineEdit, MachineTextField, ScoreLinePoint};

    let (mut doc, mut player, targets) = machines();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let mut delivery = Delivery::default();
    let mut drain = || drained(&mut delivery, &plan, &queue, false);
    // Flat on every grid, so only the definition tells resolutions apart.
    let curve = |resolution: &str| MachineEdit::SetAutomation {
        parameter: "level".into(),
        enabled: true,
        curve: "LINEAR".into(),
        resolution: resolution.into(),
        points: [0., 1.].map(|x| ScoreLinePoint { x, y: 0.5 }).into(),
    };
    machine_edit(&mut doc, &mut player, &targets[0], curve("0.5"));
    assert!(!drain().is_empty());
    machine_edit(&mut doc, &mut player, &targets[0], curve("0.25"));
    assert!(!drain().is_empty(), "a resolution change was not sent");

    // Performing the automated knob is heard through its curve.
    let performed = MachineEdit::Bsb {
        edit: Box::new(BsbEdit::SetValue {
            widget: "slider".into(),
            value: 0.75,
        }),
        phase: Some(0.25),
    };
    machine_edit(&mut doc, &mut player, &targets[0], performed);
    assert!(!drain().is_empty());
    assert_eq!(queue.take_notice(), None);

    let text = |field, value: &str| MachineEdit::SetText {
        field,
        value: value.into(),
    };
    let quiet = [
        MachineEdit::SetInterfaceEditEnabled { enabled: false },
        text(MachineTextField::Comment, "later"),
    ];
    for edit in quiet {
        machine_edit(&mut doc, &mut player, &targets[0], edit);
        assert!(player.live.is_some());
        assert!(drain().is_empty());
        assert_eq!(queue.take_notice(), None);
    }
    let code = text(MachineTextField::InstrumentText, "kGain = 2 * <level>");
    machine_edit(&mut doc, &mut player, &targets[0], code);
    assert!(player.live.is_some(), "a code edit stopped playback");
    assert!(drain().is_empty());
    assert_eq!(queue.take_notice().as_deref(), Some(DEFERRED));
    // A loop repeats the code its pass was given.
    let repeated = delivery.repeat(&plan).unwrap();
    assert!(!repeated.playback.csd_text.contains("kGain = 2 *"));
}

#[test]
fn a_refused_curve_leaves_the_knob_to_be_written_when_it_goes() {
    use blue_data::project::{BsbEdit, MachineEdit, ScoreLinePoint};

    let (mut doc, mut player, targets) = machines();
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let mut delivery = Delivery::default();
    let mut drain = |refuse| drained(&mut delivery, &plan, &queue, refuse);
    let curve = |enabled| MachineEdit::SetAutomation {
        parameter: "level".into(),
        enabled,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: [0., 0.5, 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
    };
    machine_edit(&mut doc, &mut player, &targets[0], curve(true));
    assert_eq!(drain(true), ["create"]);
    assert!(queue.take_notice().is_some());

    // Performed where the curve already has that value: no curve to send.
    let performed = MachineEdit::Bsb {
        edit: Box::new(BsbEdit::SetValue {
            widget: "slider".into(),
            value: 0.5,
        }),
        phase: Some(0.5),
    };
    machine_edit(&mut doc, &mut player, &targets[0], performed);
    assert!(drain(false).is_empty());
    assert_eq!(queue.take_notice().as_deref(), Some(SILENT_CURVE));

    machine_edit(&mut doc, &mut player, &targets[0], curve(false));
    assert_eq!(drain(false), ["[(\"gk_blue_auto0\", 0.5)]"]);
}

#[test]
fn a_curve_no_play_could_take_is_not_promised_to_the_next_one() {
    use blue_data::project::{LiveControlError, MachineEdit, ScoreLinePoint};

    // Curves can't be placed beneath a layer's note processor.
    let voice = r#"<soundObject type="Machine"><outputMode>BOTH</outputMode>
          <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
          <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
            <instrumentText>kGain = &lt;level&gt;</instrumentText><graphicInterface/>
            <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.2"/>
            </parameterList></instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/>
          <noteText>i&lt;MACHINE_ID&gt; 0 2</noteText><commandLine/></scoreGeneration>
          <comment/></soundObject>"#;
    let chain = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor">
          <pfield>2</pfield><value>0</value></noteProcessor></noteProcessorChain>"#;
    let xml =
        crate::test_support::SINE.replace("</soundLayer>", &format!("{voice}{chain}</soundLayer>"));
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "machines.blue", "live").ok);
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    let target = (doc.object_properties_targets().into_iter())
        .find(|t| t.kind == blue_data::project::ObjectPropertiesKind::Machine)
        .unwrap()
        .id;
    let live = player.live.as_ref().unwrap();
    let (queue, plan) = (live.queue(), live.plan.clone());
    let mut delivery = Delivery::default();
    let edit = MachineEdit::SetAutomation {
        parameter: "level".into(),
        enabled: true,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: [0., 1.].map(|x| ScoreLinePoint { x, y: x }).into(),
    };
    machine_edit(&mut doc, &mut player, &target, edit);
    assert!(drained(&mut delivery, &plan, &queue, false).is_empty());
    let notice = queue.take_notice().unwrap();
    assert!(notice.contains(LiveControlError::UNPLAYABLE), "{notice}");
    assert!(!notice.contains("next Play"), "{notice}");
}
