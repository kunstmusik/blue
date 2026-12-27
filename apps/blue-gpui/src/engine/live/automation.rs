//! Deliver an authored transaction whole. The inbox holds adjacent project
//! edits, while this worker alone knows which definitions actually sound.
use super::{Delivery, Queue, Write};
use blue_data::project::{EngineAutomation, EngineAutomationValue, EnginePlan, LiveControlError};
use blue_host::engine::{AutomationUpdate, DeliveryError};

pub(super) type Group = std::collections::BTreeSet<String>;

// Keep disjoint groups separate so a rejected gesture cannot block an
// independent lane. Overlaps form one group until a complete replacement.
pub(super) fn fence(groups: &mut Vec<Group>, mut affected: Group) {
    groups.retain(|group| {
        if group.is_disjoint(&affected) {
            return true;
        }
        affected.extend(group.iter().cloned());
        false
    });
    if affected.len() > 1 {
        groups.push(affected);
    }
}

fn incomplete(groups: &[Group], owners: &Group, projected: &Group) -> bool {
    // An owner edited outside the pass window can have no new projected
    // definition. It cannot count as part of a complete replacement.
    groups
        .iter()
        .any(|g| !g.is_disjoint(owners) && !g.is_subset(projected))
}

impl Delivery {
    pub(super) fn automation(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        revision: u32,
        owners: Group,
        proposal: Result<Vec<EngineAutomationValue>, String>,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        let projected = proposal
            .iter()
            .flatten()
            .map(|p| p.parameter_id.clone())
            .collect();
        let overlaps = incomplete(&self.deferred, &owners, &projected);
        let releases = proposal
            .as_ref()
            .is_ok_and(|lanes| !lanes.is_empty() && lanes.iter().all(|lane| !lane.owned));
        // Handing controls back never waits for a replacement group.
        let outcome = match proposal {
            _ if overlaps && !releases => {
                Err("A previous multi-line change must be applied together.".into())
            }
            Err(reason) => Err(reason),
            Ok(mut changes) => {
                // Undo of a rejected change can already be audible. Comparing
                // against the preceding authored state would issue a redundant
                // command.
                changes.retain(|next| {
                    let (owned, automation, value) = self.lane(plan, &next.channel);
                    owned != next.owned
                        || automation != next.automation.as_ref()
                        || next.automation.is_some()
                            && self.resolution(plan, &next.channel) != Some(&next.resolution)
                        || owned && value != Some(next.value)
                });
                match self.hand_over(plan, changes, send) {
                    Ok(()) => Ok(()),
                    Err(error @ DeliveryError::Unresolved(_)) => return Err(error.to_string()),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        match outcome {
            Ok(()) => self.deferred.retain(|g| !g.is_subset(&owners)),
            Err(reason) => {
                fence(&mut self.deferred, owners);
                // The next Play would refuse such a curve as well.
                let mut desired = queue.desired()?;
                let when = if desired.shared_routes.is_some() {
                    super::SHARED_DEFERRED
                } else if reason.starts_with(LiveControlError::UNPLAYABLE) {
                    "It is saved."
                } else {
                    "It is saved and is heard on the next Play."
                };
                desired.notice = Some(format!(
                    "Automation edit at revision {revision} was deferred. {when} {reason}"
                ));
            }
        }
        Ok(())
    }

    /// The resolution of a channel's definition, as last confirmed.
    fn resolution<'a>(&'a self, plan: &'a EnginePlan, channel: &str) -> Option<&'a String> {
        self.confirmed
            .get(channel)
            .map(|lane| &lane.resolution)
            .or_else(|| {
                (plan.controls.iter())
                    .find(|control| control.channel == channel)
                    .map(|control| &control.resolution)
            })
    }

    /// Whether automation owns a channel, its installed curve and its value,
    /// as last confirmed by the engine. A deleted curve with a refused
    /// hold still owns the channel, with no known value.
    pub(super) fn lane<'a>(
        &'a self,
        plan: &'a EnginePlan,
        channel: &str,
    ) -> (bool, Option<&'a EngineAutomation>, Option<f64>) {
        if self.unconfirmed_holds.contains(channel) {
            return (true, None, None);
        }
        if let Some(lane) = self.confirmed.get(channel) {
            return (lane.owned, lane.automation.as_ref(), Some(lane.value));
        }
        plan.controls
            .iter()
            .find(|control| control.channel == channel)
            .map_or((false, None, None), |control| {
                (
                    control.manual_locked,
                    control.automation.as_ref(),
                    Some(control.value),
                )
            })
    }

    /// Deletions, then updates, then creations. A declined step leaves the
    /// remaining lanes with their current owners.
    fn hand_over(
        &mut self,
        plan: &EnginePlan,
        changes: Vec<EngineAutomationValue>,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), DeliveryError> {
        let (defined, removed): (Vec<_>, Vec<_>) = changes
            .into_iter()
            .partition(|lane| lane.automation.is_some());
        let (updated, created): (Vec<_>, Vec<_>) = defined
            .into_iter()
            .partition(|lane| self.lane(plan, &lane.channel).1.is_some());
        for lane in removed {
            if !self.unconfirmed_holds.contains(&lane.channel) {
                send(Write::Delete(lane.channel.clone()))?;
            }
            if lane.owned {
                // Delete and the held write have distinct receipts. The
                // last sample of the deleted curve is unknown. Fence the
                // channel until a hold, new curve or release succeeds.
                self.confirmed.remove(&lane.channel);
                self.sounding.remove(&lane.channel);
                self.committed.remove(&lane.channel);
                self.unconfirmed_holds.insert(lane.channel.clone());
                send(Write::Controls(vec![(lane.channel.clone(), lane.value)]))?;
            }
            self.adopt(lane);
        }
        for (lanes, write) in [
            (updated, Write::Automation as fn(_) -> _),
            (created, Write::Create as fn(_) -> _),
        ] {
            if lanes.is_empty() {
                continue;
            }
            send(write(
                lanes.iter().filter_map(AutomationUpdate::defined).collect(),
            ))?;
            for lane in lanes {
                self.adopt(lane);
            }
        }
        Ok(())
    }

    fn adopt(&mut self, lane: EngineAutomationValue) {
        let channel = lane.channel.clone();
        self.sounding.remove(&channel);
        self.committed.remove(&channel);
        self.unknown.remove(&channel);
        self.unconfirmed_holds.remove(&channel);
        if !lane.owned {
            self.committed.insert(channel.clone(), lane.manual_value());
            self.unknown.insert(channel.clone());
        }
        self.confirmed.insert(channel, lane);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Live;
    use super::*;
    use blue_data::project::{
        AutomationEdit, EngineControl, LiveEdit, MixerEdit, MixerTap, ProjectDocument,
        ProjectOperation,
    };
    use blue_host::engine::EngineError;
    use std::sync::Arc;

    #[test]
    fn automated_readback_is_paced_and_never_reaches_a_replacement_editor() {
        use crate::engine::Player;
        use std::time::{Duration, Instant};
        let (doc, live) = project();
        let (owner, id) = lane_ids(&live);
        let channel = gain(&live.plan).channel.clone();
        let queue = live.queue();
        let mut player = Player::default();
        player.set_test_elapsed(Some(1.));
        player.live = Some(live);
        let poll = |subscription: &mut _, owner: &str| {
            player.automated_values(
                subscription,
                doc.document_id(),
                doc.revision(),
                owner,
                std::slice::from_ref(&id),
            )
        };
        let mut editor = None;
        let now = Instant::now();
        let mut due = now;
        assert_eq!(poll(&mut editor, &owner), None);
        queue.observe_due(&mut due, now, Some(7), |pass, channels| {
            assert_eq!(pass, 7);
            assert_eq!(channels, std::slice::from_ref(&channel));
            Some(vec![Some(-12.)])
        });
        for _ in 0..20 {
            assert_eq!(poll(&mut editor, &owner), Some(vec![Some(-12.)]));
            queue.observe_due(
                &mut due,
                now + Duration::from_millis(49),
                Some(7),
                |_, _| panic!("too soon"),
            );
        }
        let later = due;
        queue.observe_due(&mut due, later, Some(7), |_, _| {
            // Drop the visible lease and reselect even the same owner while
            // the host is busy. No queue lock crosses the call.
            assert_eq!(poll(&mut editor, "sibling"), None);
            assert!(editor.is_none());
            assert_eq!(poll(&mut editor, &owner), None);
            Some(vec![Some(-9.)])
        });
        assert_eq!(poll(&mut editor, &owner), None);
        player.test_automated_read(|_| Some(vec![Some(-10.)]));
        assert_eq!(poll(&mut editor, &owner), Some(vec![Some(-10.)]));
        player.test_automated_read(|_| None);
        assert_eq!(poll(&mut editor, &owner), None);
        drop(editor);
        player.test_automated_read(|_| panic!("detached"));
    }

    #[test]
    fn automated_readback_expires_across_edits_loop_stop_and_replay() {
        use crate::engine::Player;
        let (mut doc, live) = project();
        let (owner, id) = lane_ids(&live);
        let queue = live.queue();
        let mut player = Player::default();
        player.set_test_elapsed(Some(1.));
        player.live = Some(live);
        let mut editor = None;
        let mut poll = |player: &Player, doc: &ProjectDocument| {
            player.automated_values(
                &mut editor,
                doc.document_id(),
                doc.revision(),
                &owner,
                std::slice::from_ref(&id),
            )
        };
        assert_eq!(poll(&player, &doc), None);
        let mut due = std::time::Instant::now();
        queue.observe_due(&mut due, std::time::Instant::now(), Some(1), |_, _| {
            apply_edit(
                &mut doc,
                player.live.as_mut().unwrap(),
                Edit::Lane(AutomationEdit::Remove {
                    owner: owner.clone(),
                    id: id.clone(),
                }),
            );
            Some(vec![Some(-9.)])
        });
        assert_eq!(poll(&player, &doc), None);
        player.test_automated_read(|_| panic!("write takes priority"));
        let mut worker = Delivery::default();
        worker
            .drain(&player.live.as_ref().unwrap().plan, &queue, |_| Ok(()))
            .unwrap();
        player.test_automated_read(|_| None);
        assert_eq!(poll(&player, &doc), None);
        apply_edit(
            &mut doc,
            player.live.as_mut().unwrap(),
            Edit::Lane(AutomationEdit::Assign {
                owner: owner.clone(),
                id: id.clone(),
                enable: true,
            }),
        );
        worker
            .drain(&player.live.as_ref().unwrap().plan, &queue, |_| Ok(()))
            .unwrap();
        assert_eq!(poll(&player, &doc), None);
        player.test_automated_read(|_| {
            queue.finish_pass().unwrap();
            Some(vec![Some(-11.)])
        });
        assert_eq!(poll(&player, &doc), None);
        player.live.as_mut().unwrap().epoch = 1;
        assert_eq!(poll(&player, &doc), None);
        player.test_automated_read(|_| Some(vec![Some(-15.)]));
        assert_eq!(poll(&player, &doc), Some(vec![Some(-15.)]));
        let mut due = std::time::Instant::now();
        queue.observe_due(&mut due, std::time::Instant::now(), Some(2), |_, _| {
            player.stop();
            assert_eq!(poll(&player, &doc), None);
            player.enable_preview_test(&doc);
            assert_eq!(poll(&player, &doc), None);
            Some(vec![Some(-17.)])
        });
        assert_eq!(poll(&player, &doc), None);
        player.test_automated_read(|_| Some(vec![Some(-21.)]));
        assert_eq!(poll(&player, &doc), Some(vec![Some(-21.)]));
    }

    #[test]
    fn overlapping_batches_remain_indivisible_until_replaced() {
        let (_, live) = project();
        let mut worker = Delivery::default();
        let group = |names: &str| names.split_whitespace().map(String::from).collect();
        let mut run = |id, names, proposal| {
            let queue = live.queue();
            worker
                .automation(&live.plan, &queue, id, group(names), proposal, &mut |_| {
                    panic!("no audible delta")
                })
                .unwrap();
            queue.take_notice().is_some()
        };
        assert!(run(1, "a b", Err("mixed".into())));
        assert!(run(2, "b c", Ok(vec![])));
        assert!(run(3, "a", Ok(vec![])));
        assert!(!run(4, "d", Ok(vec![])));
        assert!(run(5, "a b c", Ok(vec![])));
        assert!(run(6, "a", Ok(vec![])));
        let all = group("a b c");
        assert!(incomplete(&worker.deferred, &all, &group("a c")));
        assert!(!incomplete(&worker.deferred, &all, &all));
    }

    #[test]
    fn a_color_edit_cannot_block_the_loop_boundary() {
        let (mut doc, mut live) = project();
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let gain = live
            .plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        let edit = doc.automation_patch(
            layer,
            AutomationEdit::Color {
                owner: gain.owner.clone(),
                id: gain.parameter_id.clone(),
                color: 0x3399ff,
            },
        );
        doc.submit(ProjectOperation::Automation(edit))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        assert_eq!(live.revision, doc.revision());
        live.queue().finish_pass().unwrap();
    }

    fn project() -> (ProjectDocument, Live) {
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue")
            .replace(r#"automationEnabled="false""#, r#"automationEnabled="true""#)
            .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "gain.blue", "test").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(&doc).unwrap();
        (doc, Live::new(plan, state))
    }

    #[test]
    fn failed_edit_never_seeds_a_loop_or_makes_undo_rewrite_an_unchanged_curve() {
        let (mut doc, mut live) = project();
        let plan = live.plan.clone();
        let gain = plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        let queue = live.queue();
        let mut worker = Delivery::default();
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::MovePoint {
                owner: gain.owner.clone(),
                id: gain.parameter_id.clone(),
                index: 0,
                time: 0.,
                value: -11.,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        let undone = doc.replay(&change.inverse).unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        let mut count = 0;
        worker
            .drain(&plan, &queue, |write| {
                let Write::Automation(entries) = write else {
                    panic!()
                };
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].channel, gain.channel);
                count += 1;
                Err(DeliveryError::Rejected("refused".into()))
            })
            .unwrap();
        assert_eq!(count, 1);
        assert!(queue.take_notice().unwrap().contains("refused"));
        assert_eq!(worker.repeat(&plan).unwrap().controls, plan.controls);
        let redone = doc.replay(&undone.inverse).unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        worker.drain(&plan, &queue, |_| Ok(())).unwrap();
        let confirmed = worker.repeat(&plan).unwrap();
        assert_eq!(
            confirmed.controls,
            doc.to_realtime_engine_plan().unwrap().controls
        );
        doc.replay(&redone.inverse).unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        let error = worker
            .drain(&plan, &queue, |_| {
                Err(DeliveryError::Unresolved(EngineError::Timeout("test")))
            })
            .unwrap_err();
        assert!(error.contains("Replay required"));
        assert_eq!(worker.repeat(&plan).unwrap().controls, confirmed.controls);
    }

    /// One project edit, committed as the workbench reconciles it.
    fn apply_edit(doc: &mut ProjectDocument, live: &mut Live, edit: Edit) {
        let operation = match edit {
            Edit::Lane(edit) => ProjectOperation::Automation(
                doc.automation_patch(doc.automation_snapshot().layers[0].id.clone(), edit),
            ),
            Edit::Level(level) => {
                let target = gain(&live.plan).owner.clone();
                ProjectOperation::Mixer(
                    doc.mixer_patch(MixerEdit::SetChannelLevel { target, level }),
                )
            }
        };
        let change = doc.submit(operation).unwrap().unwrap();
        assert!(!live.commit(doc, change.inverse.live_edit().unwrap()));
    }

    enum Edit {
        Lane(AutomationEdit),
        Level(f64),
    }

    fn name(write: &Write) -> String {
        match write {
            Write::Delete(_) => "delete".into(),
            Write::Create(entries) => format!("create {}", entries.len()),
            Write::Automation(entries) => format!("update {}", entries.len()),
            Write::Controls(values) => {
                let values: Vec<_> = values.iter().map(|(_, value)| value.to_string()).collect();
                format!("write {}", values.join(","))
            }
            _ => "other".into(),
        }
    }

    /// Drain once against an engine that fails the write named by `fail`.
    fn drain(
        worker: &mut Delivery,
        live: &Live,
        fail: Option<(&str, bool)>,
    ) -> (Vec<String>, Result<(), String>) {
        let mut writes = Vec::new();
        let plan = live.plan.clone();
        let result = worker.drain(&plan, &live.queue(), |write| {
            let write = name(&write);
            let outcome = match fail {
                Some((prefix, lost)) if write.starts_with(prefix) => Err(if lost {
                    DeliveryError::Unresolved(EngineError::Timeout("test"))
                } else {
                    DeliveryError::Rejected("refused".into())
                }),
                _ => Ok(()),
            };
            writes.push(write);
            outcome
        });
        (writes, result)
    }

    /// The next loop pass owns and seeds the lane as the project now says.
    fn assert_repeat(worker: &mut Delivery, doc: &ProjectDocument, live: &Live) {
        let lane = |plan: &EnginePlan| {
            let control = gain(plan);
            (
                control.manual_locked,
                control.automation.clone(),
                control.value,
            )
        };
        let next = worker.repeat(&live.plan).unwrap();
        let project = doc.to_realtime_engine_plan().unwrap();
        assert_eq!(lane(&next), lane(&project));
    }

    fn gain(plan: &EnginePlan) -> &EngineControl {
        let mut controls = plan.controls.iter();
        controls.find(|c| c.parameter_id == "study-gain").unwrap()
    }

    #[test]
    fn a_curve_can_be_removed_after_a_parameterized_master_effect_was_added() {
        use crate::engine::live::mixer::Mailbox;
        use blue_data::project::{BsbEdit, BsbWidgetType, EffectEdit};

        let (mut doc, mut live) = project();
        live.queue().lock().mixer = Mailbox::Active(None);
        let master = gain(&live.plan).owner.clone();
        let patch = doc.mixer_patch(MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![
                EffectEdit::Widget {
                    edit: BsbEdit::AddWidget {
                        parent: None,
                        widget: "control".into(),
                        kind: BsbWidgetType::Knob,
                        x: 0,
                        y: 0,
                    },
                },
                EffectEdit::Definition {
                    name: "Added".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1\naout2 = ain2".into(),
                    comments: String::new(),
                },
            ],
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(&doc, LiveEdit::MixerEffects));
        let (owner, id) = lane_ids(&live);
        apply_edit(
            &mut doc,
            &mut live,
            Edit::Lane(AutomationEdit::Remove { owner, id }),
        );
        apply_edit(&mut doc, &mut live, Edit::Level(-9.));
        let (writes, result) = drain(&mut Delivery::default(), &live, None);
        result.unwrap();
        assert_eq!(writes, ["delete", "write -6", "write -9"]);
    }

    #[test]
    fn fader_automation_on_a_routed_pass_keeps_other_controls_writable() {
        use crate::engine::live::mixer::MixerStartup;

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue");
        assert!(doc.load_xml(xml, "sends.blue", "routed").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(.., state) = &startup else {
            panic!("the Send study uses routed playback");
        };
        let mut live = Live::new(plan.clone(), state.as_ref().clone());
        live.routed = Some((
            match &startup {
                MixerStartup::Routing(layout, ..) => layout.clone(),
                MixerStartup::Effects(_) => unreachable!(),
            },
            state.clone(),
        ));
        live.queue().activate_mixer(&startup);
        let (owner, id) = lane_ids(&live);
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::Assign {
                owner,
                id,
                enable: true,
            },
        );
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, LiveEdit::Automation));
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: source,
            level: -3.,
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(&doc, LiveEdit::Manual));
        assert!(live.bindings_current);
        let (writes, result) = drain(&mut Delivery::default(), &live, None);
        result.unwrap();
        assert_eq!(
            writes.last().map(String::as_str),
            Some("write -3"),
            "{writes:?}"
        );
    }

    #[test]
    fn undoing_routed_automation_brings_back_values_and_previews() {
        use crate::engine::live::mixer::MixerStartup;

        for lane in ["fader", "send"] {
            let mut doc = ProjectDocument::default();
            let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue");
            assert!(doc.load_xml(xml, "sends.blue", "routed").ok);
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let startup = MixerStartup::prepare(&doc, &plan).unwrap();
            let MixerStartup::Routing(layout, _, state) = &startup else {
                panic!("the Send study uses routed playback");
            };
            let mut live = Live::new(plan.clone(), state.as_ref().clone());
            live.queue().activate_mixer(&startup);
            let source = doc.mixer_snapshot().channels[0].clone();
            let send = &source.post[0];
            let parameter = send.send.as_ref().unwrap().parameter_id.clone();
            let snapshot = doc.automation_snapshot();
            let (owner, id) = match lane {
                "fader" => lane_ids(&live),
                _ => (send.id.clone(), parameter.clone()),
            };
            let assign = doc.automation_patch(
                snapshot.layers[0].id.clone(),
                AutomationEdit::Assign {
                    owner,
                    id,
                    enable: true,
                },
            );
            let mut undo = Vec::new();
            let mut operation = ProjectOperation::Automation(assign);
            for step in 0..2 {
                if step == 1 {
                    let target = source.id.clone();
                    let edit = MixerEdit::SetChannelGates {
                        target,
                        muted: Some(true),
                        solo: None,
                    };
                    operation = ProjectOperation::Mixer(doc.mixer_patch(edit));
                }
                let change = doc.submit(operation.clone()).unwrap().unwrap();
                assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
                undo.push(change.inverse);
            }
            doc.live_mixer_routing_update(layout).unwrap();
            for inverse in undo.iter().rev() {
                let change = doc.replay(inverse).unwrap();
                assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
            }
            assert!(live.bindings_current, "{lane}");

            let mut player = crate::engine::Player::default();
            player.position = Some(0.5);
            let revision = doc.revision();
            player.live = Some(live);
            for target in [
                (gain(&plan).owner.clone(), "study-gain".to_owned(), -20.),
                (send.id.clone(), parameter.clone(), 0.75),
            ] {
                assert!(
                    player
                        .preview(&plan.document, revision, vec![target.clone()])
                        .is_some(),
                    "{lane} {target:?}"
                );
            }
        }
    }

    fn lane_ids(live: &Live) -> (String, String) {
        let control = gain(&live.plan);
        (control.owner.clone(), control.parameter_id.clone())
    }

    #[test]
    fn a_lane_changes_owner_on_the_running_pass_and_the_loop_repeat() {
        let (mut doc, mut live) = project();
        let (owner, id) = lane_ids(&live);
        let mut worker = Delivery::default();
        let mut step = |edit: Edit, expected: &[&str]| {
            apply_edit(&mut doc, &mut live, edit);
            let (writes, result) = drain(&mut worker, &live, None);
            result.unwrap();
            assert_eq!(writes, expected);
            assert_repeat(&mut worker, &doc, &live);
        };
        let remove = || {
            Edit::Lane(AutomationEdit::Remove {
                owner: owner.clone(),
                id: id.clone(),
            })
        };
        let assign = || {
            Edit::Lane(AutomationEdit::Assign {
                owner: owner.clone(),
                id: id.clone(),
                enable: true,
            })
        };
        let delete_point = |index| {
            Edit::Lane(AutomationEdit::DeletePoint {
                owner: owner.clone(),
                id: id.clone(),
                index,
            })
        };
        step(remove(), &["delete", "write -6"]);
        // The released knob is writable from the next edit.
        step(Edit::Level(-9.), &["write -9"]);
        step(Edit::Level(-7.), &["write -7"]);
        step(assign(), &["create 1"]);
        step(remove(), &["delete", "write -7"]);
        step(assign(), &["create 1"]);
        // Crossing the definition threshold in both directions.
        step(delete_point(3), &["update 1"]);
        step(delete_point(2), &["update 1"]);
        step(delete_point(1), &["delete", "write -6"]);
        step(
            Edit::Lane(AutomationEdit::InsertPoint {
                owner: owner.clone(),
                id: id.clone(),
                index: 1,
                time: 2.,
                value: -12.,
            }),
            &["create 1"],
        );
    }

    #[test]
    fn undo_and_redo_of_a_removal_move_the_owner_back_and_forth() {
        let (mut doc, mut live) = project();
        let (owner, id) = lane_ids(&live);
        let mut worker = Delivery::default();
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::Remove { owner, id },
        );
        let mut change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        for expected in [
            &["delete", "write -6"][..],
            &["create 1"],
            &["delete", "write -6"],
            &["create 1"],
        ] {
            assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
            let (writes, result) = drain(&mut worker, &live, None);
            result.unwrap();
            assert_eq!(writes, expected);
            assert_repeat(&mut worker, &doc, &live);
            change = doc.replay(&change.inverse).unwrap();
        }
    }

    #[test]
    fn a_refused_step_keeps_the_owner_and_a_lost_reply_ends_delivery() {
        let removal = |live: &Live| {
            let (owner, id) = lane_ids(live);
            Edit::Lane(AutomationEdit::Remove { owner, id })
        };
        let assignment = |live: &Live| {
            let (owner, id) = lane_ids(live);
            Edit::Lane(AutomationEdit::Assign {
                owner,
                id,
                enable: true,
            })
        };

        // A refused deletion keeps the curve. The channel takes no knob write.
        let (mut doc, mut live) = project();
        let mut worker = Delivery::default();
        let edit = removal(&live);
        apply_edit(&mut doc, &mut live, edit);
        let (writes, result) = drain(&mut worker, &live, Some(("delete", false)));
        result.unwrap();
        assert_eq!(writes, ["delete"]);
        assert!(live.queue().take_notice().unwrap().contains("refused"));
        assert_eq!(
            worker.repeat(&live.plan).unwrap().controls,
            live.plan.controls
        );
        apply_edit(&mut doc, &mut live, Edit::Level(-9.));
        let (writes, result) = drain(&mut worker, &live, None);
        result.unwrap();
        assert!(writes.is_empty(), "{writes:?}");
        assert!(live.queue().take_notice().is_some());

        // A refused value keeps the channel released and is tried again.
        let (mut doc, mut live) = project();
        let mut worker = Delivery::default();
        let edit = removal(&live);
        apply_edit(&mut doc, &mut live, edit);
        let (writes, result) = drain(&mut worker, &live, Some(("write", false)));
        result.unwrap();
        assert_eq!(writes[..2], ["delete", "write -6"]);
        assert!(live.queue().take_notice().unwrap().contains("refused"));
        apply_edit(&mut doc, &mut live, Edit::Level(-9.));
        let (writes, result) = drain(&mut worker, &live, None);
        result.unwrap();
        assert_eq!(writes, ["write -9"]);

        // A refused creation leaves the knob in charge.
        let edit = assignment(&live);
        apply_edit(&mut doc, &mut live, edit);
        let (writes, result) = drain(&mut worker, &live, Some(("create", false)));
        result.unwrap();
        assert_eq!(writes, ["create 1"]);
        assert!(live.queue().take_notice().unwrap().contains("refused"));
        let next = worker.repeat(&live.plan).unwrap();
        let control = gain(&next);
        assert!(!control.manual_locked && control.automation.is_none());

        for (lost, expected) in [
            ("delete", &["delete"][..]),
            ("write", &["delete", "write -6"]),
        ] {
            let (mut doc, mut live) = project();
            let edit = removal(&live);
            apply_edit(&mut doc, &mut live, edit);
            apply_edit(&mut doc, &mut live, Edit::Level(-9.));
            let (writes, result) = drain(&mut Delivery::default(), &live, Some((lost, true)));
            assert!(result.unwrap_err().contains("Replay required"));
            assert_eq!(writes, expected, "nothing follows a lost {lost}");
        }
        let (mut doc, mut live) = project();
        let mut worker = Delivery::default();
        let edit = removal(&live);
        apply_edit(&mut doc, &mut live, edit);
        drain(&mut worker, &live, None).1.unwrap();
        let edit = assignment(&live);
        apply_edit(&mut doc, &mut live, edit);
        let (writes, result) = drain(&mut worker, &live, Some(("create", true)));
        assert!(result.is_err());
        assert_eq!(writes, ["create 1"]);
    }
}
