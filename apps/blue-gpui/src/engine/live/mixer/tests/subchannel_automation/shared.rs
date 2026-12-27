//! Exercise the shared launcher handoff with a real clip plan and history.
//! Only delivery to the native session and the route receipts are simulated.
mod parallel;
mod saved;
use super::*;

fn shared_xml() -> String {
    let mixer = include_str!("../../../../../../../../rust/fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    include_str!("../../../../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
        )
        .replacen(
            "<score>",
            r#"<score>
            <soundObject type="blue.soundObject.PolyObject">
                <startTime>0</startTime><subjectiveDuration>6</subjectiveDuration>
                <name>Automation</name><timeBehavior>2</timeBehavior>
                <soundLayer name="Lines"/>
            </soundObject>"#,
            1,
        )
}

fn dry_launcher() -> Score {
    launch(&shared_xml())
}

fn launch(xml: &str) -> Score {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "shared.blue", "shared");
    assert!(report.ok, "{report:?}");
    let (clips, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let layout = Arc::new(doc.prepare_shared_mixer_routing(&clips, &plan).unwrap());
    let state = plan.live_state(&doc).unwrap();
    let routed = layout.live_state(&plan, &doc).unwrap();
    let mut live = Live::new_live_input(Arc::new(plan), state, Queue::default());
    live.queue().activate_routing(&layout);
    live.routed = Some((layout, Arc::new(routed)));
    Score {
        history: ProjectHistory::new(doc),
        live,
        worker: Delivery::default(),
    }
}

fn launcher() -> Score {
    let mut score = dry_launcher();
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let [source, room, _] = score
        .history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -12.,
        },
    );
    score.route(false);
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id,
        },
    );
    score.route(false);
    score
}

#[test]
fn shared_history_keeps_project_beats_and_independent_writers_across_a_gate() {
    let mut score = launcher();
    let queue = score.live.queue();
    let send = score.target(Kind::Send);
    let level = score.target(Kind::Level);
    score.automate(assign(&send));
    score.automate(assign(&level));
    assert_eq!(
        score.drain(None),
        [(Kind::Send, Some(send.amount)), (Kind::Level, Some(-12.))]
    );
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelGates {
            target: level.owner.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    score.route(true);
    score.automate(AutomationEdit::Select {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
    });
    score.automate(AutomationEdit::InsertPoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 1,
        time: 4.,
        value: 0.,
    });
    for undo in [None, Some(true), Some(false)] {
        if let Some(undo) = undo {
            score.history.travel(!undo).unwrap().unwrap();
            score.follow(undo);
        }
        let mut points = None;
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                let Write::DynamicAutomation(target, Some(curve)) = write else {
                    panic!("unexpected shared writer")
                };
                assert_eq!(target, send);
                assert!(points.replace(curve.points).is_none());
                Ok(())
            })
            .unwrap();
        let end = if undo == Some(true) {
            (1., send.amount)
        } else {
            (4., 0.)
        };
        assert_eq!(points.unwrap(), [(0., send.amount), end]);
    }
    // An independent path is eligible, moving the automated Send is not.
    let master = score
        .history
        .document()
        .mixer_snapshot()
        .channels
        .last()
        .unwrap()
        .id
        .clone();
    compiled_edit(
        &mut score,
        MixerEdit::SetSendDestination {
            target: send.owner.clone(),
            destination: master,
        },
    );
    assert!(score.drain(None).is_empty());
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("turn Project Audio off")
    );
    score.history.travel(false).unwrap().unwrap();
    let undo = score.history.live_change(true).unwrap();
    score.live.commit(score.history.document(), undo);
    score.route(false);
    score.automate(release(&send));
    assert_eq!(score.drain(None), [(Kind::Send, None)]);
    assert!(queue.lock().dynamic_lanes.locked(&level.parameter_id));
}

#[test]
fn shared_handback_failure_requires_confirmed_repair_before_manual_control() {
    let mut score = launcher();
    let level = score.target(Kind::Level);
    let queue = score.live.queue();
    score.automate(assign(&level));
    assert_eq!(score.drain(None), [(Kind::Level, Some(-12.))]);
    score.automate(release(&level));
    assert_eq!(score.drain(Some(Kind::Level)), [(Kind::Level, None)]);
    assert!(score.worker.blocks_opening());
    assert!(queue.lock().dynamic_lanes.locked(&level.parameter_id));
    let notice = queue.take_notice().unwrap();
    assert!(
        notice.contains("Subchannel level")
            && notice.contains("turn Project Audio off")
            && notice.contains("refused"),
        "{notice}"
    );
    score.history.travel(false).unwrap().unwrap();
    score.follow(true);
    assert_eq!(score.drain(None), [(Kind::Level, Some(-12.))]);
    score.history.travel(true).unwrap().unwrap();
    score.follow(false);
    assert_eq!(score.drain(None), [(Kind::Level, None)]);
    assert!(!score.worker.blocks_opening());
    assert!(!queue.lock().dynamic_lanes.locked(&level.parameter_id));
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: level.owner,
            level: -6.,
        },
    );
    score.route(false);
    assert_eq!(score.target(Kind::Level).amount, -6.);
}

#[test]
fn shared_receipts_cannot_outlive_the_launcher_or_change_clock() {
    for retire in [false, true] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        score.automate(assign(&send));
        if retire {
            queue.finish_pass().unwrap();
        } else {
            queue.lock().shared_routes = None;
        }
        assert!(score.drain(None).is_empty());
        assert!(!queue.lock().dynamic_lanes.locked(&send.parameter_id));
        if !retire {
            assert!(
                queue
                    .take_notice()
                    .unwrap()
                    .contains("turn Project Audio off")
            );
        }
    }
}

#[test]
fn releasing_a_shared_send_cannot_publish_a_deferred_subchannel_boost() {
    let mut score = launcher();
    let queue = score.live.queue();
    let send = score.target(Kind::Send);
    let level = score.target(Kind::Level);
    score.automate(assign(&send));
    assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
    // A confirmed Send permits an independent fader edit. A pending
    // point still cannot authorize publication of the new level.
    score.automate(AutomationEdit::MovePoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: 0.375,
    });
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: level.owner.clone(),
            level: 12.,
        },
    );
    assert_eq!(score.drain(None), [(Kind::Send, Some(0.375))]);
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("turn Project Audio off")
    );
    assert!(queue.lock().dynamic_lanes.deferred_manual.is_some());
    score.automate(release(&send));
    assert_eq!(score.drain(None), [(Kind::Send, None)]);
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    assert_blocked_graph(&mut score);
    assert_eq!(score.target(Kind::Level), level);
}

#[test]
fn a_missing_projection_under_master_automation_cannot_lend_an_unheard_amount() {
    for active in [false, true] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        let level = score.target(Kind::Level);
        if active {
            score.automate(assign(&send));
            assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
        }
        let master = Master::new(&score);
        master.assign(&mut score);
        master.drain(&mut score);
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel {
                target: level.owner.clone(),
                level: 12.,
            },
        );
        assert!(score.drain(None).is_empty());
        assert!(queue.lock().dynamic_lanes.deferred_manual.is_some());
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("turn Project Audio off")
        );
        master.release(&mut score);
        if active {
            score.automate(release(&send));
            assert_eq!(score.drain(None), [(Kind::Send, None)]);
        }
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        assert_blocked_graph(&mut score);
        assert_eq!(score.target(Kind::Level), level);
        score.history.travel(false).unwrap().unwrap();
        let kind = score.history.live_change(true).unwrap();
        score.live.commit(score.history.document(), kind);
        assert_blocked_graph(&mut score);
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel {
                target: level.owner.clone(),
                level: level.amount,
            },
        );
        score.route(false);
        assert!(queue.lock().dynamic_lanes.deferred_manual.is_none());
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        score.route(false);
        assert_eq!(score.target(Kind::Level), level);
    }
}

// Shared compiled holds use a deletion marker and a fixed write. They
// must never be confused with route automation or another strip's gain.
struct Master {
    owner: String,
    id: String,
    channel: String,
}

impl Master {
    fn new(score: &Score) -> Self {
        let doc = score.history.document();
        let owner = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let id = doc
            .mixer_control_parameter_id(&owner, None)
            .unwrap()
            .to_owned();
        let channel = score
            .live
            .plan
            .controls
            .iter()
            .find(|control| control.owner == owner && control.parameter_id == id)
            .unwrap()
            .channel
            .clone();
        Self { owner, id, channel }
    }

    fn assign(&self, score: &mut Score) {
        score.automate(AutomationEdit::Assign {
            owner: self.owner.clone(),
            id: self.id.clone(),
            enable: true,
        });
    }

    fn release(&self, score: &mut Score) {
        score.automate(AutomationEdit::Remove {
            owner: self.owner.clone(),
            id: self.id.clone(),
        });
        self.drain(score);
    }

    fn drain(&self, score: &mut Score) {
        let queue = score.live.queue();
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                match write {
                    Write::Delete(channel) => assert_eq!(channel, self.channel),
                    Write::Controls(values) => {
                        assert!(values.iter().all(|(channel, _)| channel == &self.channel))
                    }
                    _ => panic!("unexpected Master writer"),
                }
                Ok(())
            })
            .unwrap();
        queue.take_notice();
    }
}

#[test]
fn an_older_graph_receipt_cannot_unlock_a_later_unprojected_level() {
    for adding in [false, true] {
        let mut score = launcher();
        let queue = score.live.queue();
        let master = Master::new(&score);
        let level = score.target(Kind::Level);
        let (target, value) = if adding {
            compiled_edit(&mut score, MixerEdit::AddSubchannel {});
            (
                score.history.document().mixer_snapshot().channels[2]
                    .id
                    .clone(),
                12.,
            )
        } else {
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelLevel {
                    target: level.owner.clone(),
                    level: -24.,
                },
            );
            (level.owner.clone(), level.amount)
        };
        master.assign(&mut score);
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel {
                target,
                level: value,
            },
        );
        assert!(queue.lock().dynamic_lanes.deferred_manual.is_some());
        // Deliver the first graph in isolation, then the Master hold, exactly
        // in queue order. The later level has no receipt of its own.
        let rest = queue.lock().pending.split_off(1);
        score.route(false);
        queue.lock().pending.extend(rest);
        assert!(queue.lock().dynamic_lanes.deferred_manual.is_some());
        if !adding {
            assert_eq!(score.target(Kind::Level).amount, -24.);
        }
        master.drain(&mut score);
        master.release(&mut score);
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        assert_blocked_graph(&mut score);
    }
}

#[test]
fn undo_to_shared_startup_retracts_an_unread_deferral_with_its_reason() {
    let mut score = dry_launcher();
    let queue = score.live.queue();
    let patch = score
        .history
        .document()
        .mixer_patch(MixerEdit::AddSubchannel {});
    score
        .history
        .perform(ProjectOperation::Mixer(patch), "Add Subchannel", &[], None)
        .unwrap()
        .unwrap();
    let kind = score.history.live_change(false).unwrap();
    score
        .live
        .defer(score.history.document(), kind, "Queue full.");
    assert!(queue.lock().notice.as_deref().is_some_and(|notice| {
        notice.contains("turn Project Audio off") && notice.ends_with("Queue full.")
    }));
    score.history.travel(false).unwrap().unwrap();
    assert!(score.live.plan.compiled_from(score.history.document()));
    let undo = score.history.live_change(true).unwrap();
    score.live.commit(score.history.document(), undo);
    assert!(queue.take_notice().is_none());
}

#[test]
fn restoring_a_refused_path_ignores_only_compiled_subchannel_levels() {
    let xml = crate::test_support::saved_shared_send(&shared_xml(), MixerTap::Post);
    let mut score = launch(&xml);
    let queue = score.live.queue();
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let channels = score.history.document().mixer_snapshot().channels;
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: channels[2].id.clone(),
        },
    );
    score.route(false);
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: channels[2].id.clone(),
            level: -9.,
        },
    );
    score.route(false);

    let level = score.target(Kind::Level);
    assert_eq!(level.owner, channels[2].id);
    assert_eq!(level.amount, -9.);
    score.automate(assign(&level));
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    let refused = score.history.document().mixer_snapshot().channels[3]
        .id
        .clone();
    assert_eq!(score.drain(None), [(Kind::Level, Some(-9.))]);
    assert!(queue.lock().dynamic_lanes.deferred_topology.is_some());
    score.automate(release(&level));
    assert_eq!(score.drain(None), [(Kind::Level, None)]);

    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: channels[1].id.clone(),
            level: -12.,
        },
    );
    let mut levels = Vec::new();
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::Controls(values) = write else {
                panic!("compiled fader published a deferred path")
            };
            levels.extend(values.into_iter().map(|(_, value)| value));
            Ok(())
        })
        .unwrap();
    assert_eq!(levels, [-12.]);
    compiled_edit(&mut score, MixerEdit::RemoveSubchannel { target: refused });
    score.route(false);
    assert_eq!(score.target(Kind::Level), level);
    assert!(queue.lock().dynamic_lanes.deferred_topology.is_none());
}
