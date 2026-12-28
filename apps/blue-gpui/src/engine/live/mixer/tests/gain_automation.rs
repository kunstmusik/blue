//! A bound Master Post gain already in the rack may change writers even
//! while an automated replacement rack itself cannot be installed.
use super::*;
use crate::engine::live::{Delivery, Write};
use blue_data::project::{AutomationEdit, EditError};

const ID: &str = "Gain-gain";

fn automate(pass: &mut Pass, edit: AutomationEdit) {
    let layer = pass.doc.automation_snapshot().layers[0].id.clone();
    let op = pass.doc.automation_patch(layer, edit);
    let change = pass
        .doc
        .submit(ProjectOperation::Automation(op))
        .unwrap()
        .unwrap();
    pass.follow(&change);
    pass.applied.push(change);
}

#[test]
fn master_gain_manual_authority_follows_automation_receipts_and_undo() {
    for routed in [false, true] {
        for refuse_release in [false, true] {
            check_handoff(routed, refuse_release);
        }
    }
}

fn check_handoff(routed: bool, refuse_release: bool) {
    let (mut pass, startup, queue) = master_gain_pass(routed);
    let plan = pass.plan.clone();
    let owner = pass.entry("Master", 0);
    let writer = plan.controls.iter().find(|p| p.parameter_id == ID).unwrap();
    assert_eq!(writer.owner, owner);
    let fixed = match &startup {
        MixerStartup::Effects(fixed) | MixerStartup::Routing(_, Some(fixed), _) => fixed,
        MixerStartup::Routing(_, None, _) => panic!("a Master gain has a fixed fallback"),
    };
    let mut delivery = Delivery::default();
    let targets = || vec![(owner.clone(), ID.to_owned(), 0.25)];
    let preview = |pass: &Pass| {
        pass.player
            .preview(&plan.document, pass.doc.revision(), targets())
    };
    let stale = preview(&pass).unwrap();
    automate(
        &mut pass,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: ID.into(),
            enable: true,
        },
    );
    assert_eq!(
        pass.notice(),
        None,
        "unexpected deferral with routed={routed}"
    );
    assert!(!stale.update(targets()));
    assert!(preview(&pass).is_none());
    drop(stale);

    // Assignment seeds one fixed point. There is no curve yet, but the
    // installed gain's channel belongs to automation after the receipt.
    let drain = |worker: &mut Delivery, reject: bool| {
        let mut writes = vec![];
        worker
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Delete(channel) => {
                        assert_eq!(channel, writer.channel);
                        writes.push("delete".to_owned());
                        if reject {
                            return Err(DeliveryError::Rejected("refused release".into()));
                        }
                    }
                    Write::Create(entries) => {
                        assert_eq!(entries.len(), 1);
                        assert_eq!(entries[0].channel, writer.channel);
                        writes.push("create".into());
                    }
                    Write::Controls(values) => {
                        assert_eq!(values.len(), 1);
                        assert_eq!(values[0].0, writer.channel);
                        writes.push(format!("write {}", values[0].1));
                    }
                    _ => panic!("gain automation must not replace the rack or its routes"),
                }
                Ok(())
            })
            .unwrap();
        writes
    };
    assert_eq!(drain(&mut delivery, false), ["delete", "write 0.5"]);
    let (owned, definition, _) = delivery.lane(&plan, &writer.channel);
    assert!(owned && definition.is_none());
    assert!(pass.doc.live_mixer_candidate(fixed).is_err());
    if let MixerStartup::Routing(layout, ..) = &startup {
        assert!(
            pass.doc
                .live_mixer_routing_update(layout)
                .unwrap()
                .retain_effect()
        );
    }
    let patch = pass.doc.mixer_patch(master_gain_edit(&owner, 0.75));
    assert_eq!(
        pass.doc.submit(ProjectOperation::Mixer(patch)).unwrap_err(),
        EditError::BsbAutomation
    );
    automate(
        &mut pass,
        AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: ID.into(),
            index: 1,
            time: 2.,
            value: 0.125,
        },
    );
    assert_eq!(drain(&mut delivery, false), ["create"]);
    assert!(delivery.lane(&plan, &writer.channel).1.is_some());
    assert!(preview(&pass).is_none());
    // Refuse both release attempts so the native catalog still has a real
    // definition at the second Undo. Deleting an absent curve is a host no-op.
    pass.undo_to(1);
    let held = drain(&mut delivery, refuse_release);
    if refuse_release {
        assert_eq!(held, ["delete"]);
        assert!(pass.notice().unwrap().contains("was deferred"));
    } else {
        assert_eq!(held, ["delete", "write 0.5"]);
    }
    assert_eq!(
        delivery.lane(&plan, &writer.channel).1.is_some(),
        refuse_release
    );
    assert!(preview(&pass).is_none());

    pass.undo_to(0);
    assert_eq!(
        &pass.doc.live_mixer_candidate(fixed).unwrap(),
        fixed.initial()
    );
    let release = drain(&mut delivery, refuse_release);
    assert_eq!(delivery.lane(&plan, &writer.channel).0, refuse_release);
    if refuse_release {
        assert_eq!(release, ["delete"]);
        assert!(pass.notice().unwrap().contains("was deferred"));
    } else {
        assert_eq!(release, ["delete", "write 0.5"]);
    }

    // The editor can move after Undo. Native writes still require the
    // release receipt, including for a transient preview.
    let restored = preview(&pass).unwrap();
    let expected = if refuse_release {
        vec![]
    } else {
        vec!["write 0.25"]
    };
    assert_eq!(drain(&mut delivery, false), expected);
    pass.apply(master_gain_edit(&owner, 0.375));
    drop(restored);
    let expected = if refuse_release {
        vec![]
    } else {
        vec!["write 0.375"]
    };
    assert_eq!(drain(&mut delivery, false), expected);
}

#[test]
fn master_gain_rejected_hold_after_delete_cannot_seed_repeat() {
    for routed in [false, true] {
        let (mut pass, _, queue) = master_gain_pass(routed);
        let owner = pass.entry("Master", 0);
        let plan = pass.plan.clone();
        let writer = plan.controls.iter().find(|c| c.parameter_id == ID).unwrap();
        let mut worker = Delivery::default();
        automate(
            &mut pass,
            AutomationEdit::Assign {
                owner: owner.clone(),
                id: ID.into(),
                enable: true,
            },
        );
        automate(
            &mut pass,
            AutomationEdit::InsertPoint {
                owner: owner.clone(),
                id: ID.into(),
                index: 1,
                time: 2.,
                value: 0.125,
            },
        );
        worker.drain(&plan, &queue, |_| Ok(())).unwrap();
        assert!(worker.lane(&plan, &writer.channel).1.is_some());

        pass.undo_to(1);
        let same_hold = {
            let desired = queue.lock();
            let Some(Pending::Automation(revision, owners, proposal)) = desired.pending.front()
            else {
                panic!("expected a one-point automation proposal");
            };
            Pending::Automation(*revision, owners.clone(), proposal.clone())
        };
        let mut deleted = false;
        let mut refused = false;
        worker
            .drain(&plan, &queue, |write| match write {
                Write::Delete(channel) => {
                    assert!(!deleted);
                    assert_eq!(channel, writer.channel);
                    deleted = true;
                    Ok(())
                }
                Write::Controls(values) => {
                    assert!(deleted && !refused);
                    assert_eq!(values, [(writer.channel.clone(), 0.5)]);
                    refused = true;
                    Err(DeliveryError::Rejected("refused held value".into()))
                }
                _ => panic!("unexpected handover"),
            })
            .unwrap();
        assert!(deleted && refused);
        let (owned, definition, _) = worker.lane(&plan, &writer.channel);
        assert!(owned && definition.is_none());
        assert!(
            worker.repeat(&plan).is_err(),
            "the deleted curve's last sampled value is unknown"
        );
        worker
            .drain(&plan, &queue, |_| panic!("no blind retry"))
            .unwrap();

        // A fresh matching request must write the value even though the
        // desired seed equals the curve's old start value.
        queue.lock().pending.push_back(same_hold);
        let mut sent = Vec::new();
        worker
            .drain(&plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("deletion already acknowledged")
                };
                sent.extend(values);
                Ok(())
            })
            .unwrap();
        assert_eq!(sent, [(writer.channel.clone(), 0.5)]);
        let repeat = worker.repeat(&plan).unwrap();
        let held = repeat
            .controls
            .iter()
            .find(|c| c.parameter_id == ID)
            .unwrap();
        assert!(held.manual_locked && held.automation.is_none());
        assert_eq!(held.value, 0.5);
    }
}

#[test]
fn master_gain_refused_manual_release_keeps_mute_and_repeat_fenced() {
    for routed in [false, true] {
        check_muted_handoff(routed, Recovery::Manual);
    }
}

#[test]
fn master_gain_corrected_hold_releases_waiting_fixed_unmute() {
    check_muted_handoff(false, Recovery::Hold);
}

#[test]
fn a_corrected_hold_does_not_open_over_a_declined_preview_restore() {
    check_muted_handoff(false, Recovery::AfterPreview);
}

enum Recovery {
    Manual,
    Hold,
    AfterPreview,
}

fn check_muted_handoff(routed: bool, recovery: Recovery) {
    let release = matches!(recovery, Recovery::Manual);
    let competing = matches!(recovery, Recovery::AfterPreview);
    let (mut pass, _, queue) = master_gain_pass(routed);
    let plan = pass.plan.clone();
    let channel = pass.compiled(ID);
    let owner = pass.entry("Master", 0);
    let source = pass.channel("1");
    let mute = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    let mut worker = Delivery::default();
    let initial = worker.current_gates(&plan).unwrap();
    let log = Log::default();
    pass.apply(mute(true));
    worker
        .drain(&plan, &queue, |write| match write {
            Write::Routing(update) if routed => {
                queue.deliver_routing_with(update, &log, |candidate, _| {
                    assert_eq!(candidate.graph().strips[0].gate, 0.);
                    gain_receipt(candidate.revision(), 1)
                })
            }
            Write::Gates(vector) if !routed => {
                assert_ne!(vector, initial);
                Ok(())
            }
            _ => panic!("expected mute"),
        })
        .unwrap();
    let muted = |worker: &Delivery| {
        if routed {
            queue.lock().audible_graph.as_ref().unwrap().strips[0].gate == 0.
        } else {
            worker.current_gates(&plan).unwrap() != initial
        }
    };
    assert!(muted(&worker));
    automate(
        &mut pass,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: ID.into(),
            enable: true,
        },
    );
    automate(
        &mut pass,
        AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: ID.into(),
            index: 1,
            time: 2.,
            value: 0.125,
        },
    );
    worker.drain(&plan, &queue, |_| Ok(())).unwrap();
    assert!(worker.lane(&plan, &channel).1.is_some());

    let decline = |worker: &mut Delivery, expect_delete: bool| {
        let mut deleted = false;
        let mut refused = false;
        worker
            .drain(&plan, &queue, |write| match write {
                Write::Delete(id) => {
                    assert!(expect_delete && !deleted);
                    assert_eq!(id, channel);
                    deleted = true;
                    Ok(())
                }
                Write::Controls(values) => {
                    assert_eq!(deleted, expect_delete);
                    assert_eq!(values, [(channel.clone(), 0.5)]);
                    refused = true;
                    Err(DeliveryError::Rejected("refused seed".into()))
                }
                _ => panic!("unexpected publication during handover"),
            })
            .unwrap();
        assert!(refused);
        assert!(worker.repeat(&plan).is_err(), "refused seed entered repeat");
    };
    pass.undo_to(2);
    decline(&mut worker, true);
    if release {
        pass.undo_to(1);
        decline(&mut worker, false);
    }

    pass.apply(mute(false));
    // Keep declining the original fallback, even if this drain retries it.
    // A transient accepted preview cannot authorize unmute or seed repeat.
    let fenced = |worker: &mut Delivery| {
        worker
            .drain(&plan, &queue, |write| match write {
                Write::Controls(values) if values == [(channel.clone(), 0.5)] => {
                    Err(DeliveryError::Rejected("still refused".into()))
                }
                Write::Controls(values) => {
                    panic!("preview took over an unconfirmed gain: {values:?}")
                }
                Write::Routing(update) if routed => {
                    queue.deliver_routing_with(update, &log, |_, _| {
                        panic!("unconfirmed routed unmute")
                    })
                }
                _ => panic!("unconfirmed fixed unmute"),
            })
            .unwrap();
        assert!(muted(worker));
        assert!(worker.repeat(&plan).is_err());
    };
    fenced(&mut worker);
    let master = pass.compiled("study-gain");
    let preview = if release {
        let preview = pass.player.preview(
            &plan.document,
            pass.doc.revision(),
            vec![(owner.clone(), ID.into(), 0.25)],
        );
        assert!(preview.is_some());
        fenced(&mut worker);
        pass.apply(master_gain_edit(&owner, 0.375));
        preview
    } else {
        let preview = competing.then(|| {
            let shown = pass
                .player
                .preview(
                    &plan.document,
                    pass.doc.revision(),
                    vec![(pass.channel("Master"), "study-gain".into(), 0.)],
                )
                .unwrap();
            let mut heard = false;
            worker
                .drain(&plan, &queue, |write| {
                    let Write::Controls(values) = write else {
                        panic!("preview opened a gate")
                    };
                    assert_eq!(values, [(master.clone(), 0.)]);
                    heard = true;
                    Ok(())
                })
                .unwrap();
            assert!(heard);
            shown
        });
        automate(
            &mut pass,
            AutomationEdit::MovePoint {
                owner,
                id: ID.into(),
                index: 0,
                time: 0.,
                value: 0.375,
            },
        );
        preview
    };
    drop(preview);
    let mut committed = false;
    let mut refused = 0;
    worker
        .drain(&plan, &queue, |write| match write {
            Write::Controls(values) if competing && values == [(master.clone(), -6.)] => {
                refused += 1;
                Err(DeliveryError::Rejected("restore refused".into()))
            }
            Write::Controls(values) => {
                assert_eq!(values, [(channel.clone(), 0.375)]);
                committed = true;
                Ok(())
            }
            Write::Gates(vector) if !routed && !competing => {
                assert!(committed, "unmute preceded gain receipt");
                assert_eq!(vector, initial);
                Ok(())
            }
            _ => panic!("unexpected correction"),
        })
        .unwrap();
    assert!(committed);
    if competing {
        assert!(refused >= 2 && muted(&worker));
        let mut restored = false;
        worker
            .drain(&plan, &queue, |write| match write {
                Write::Controls(values) => {
                    assert_eq!(values, [(master.clone(), -6.)]);
                    restored = true;
                    Ok(())
                }
                Write::Gates(vector) => {
                    assert!(restored);
                    assert_eq!(vector, initial);
                    Ok(())
                }
                _ => panic!("unexpected retry"),
            })
            .unwrap();
        assert!(restored);
    }
    if routed {
        assert!(muted(&worker));
    } else {
        assert!(
            !muted(&worker),
            "fixed unmute still waiting after correction"
        );
    }
    let repeat = worker.repeat(&plan).unwrap();
    let gain = repeat
        .controls
        .iter()
        .find(|c| c.parameter_id == ID)
        .unwrap();
    assert_eq!(gain.manual_locked, !release);
    assert_eq!(gain.value, 0.375);
}

#[test]
fn redirects_around_a_muted_bus_and_pre_fader_moves_can_open_a_path() {
    let pass = Pass::new(true);
    let queue = pass.player.live.as_ref().unwrap().queue();
    let mut old = queue.lock().audible_graph.clone().unwrap();
    let master = old.strips.last().unwrap().slot;
    let bus = old.strips.iter().position(|s| s.role == 1).unwrap();
    old.strips[bus].gate = 0.;
    old.strips[0].gate = 1.;
    old.strips[0].output = old.strips[bus].slot;
    old.sends[0].destination = old.strips[bus].slot;
    old.sends[0].enabled = true;
    old.sends[0].gate = 1.;
    let mut output = old.clone();
    output.strips[0].output = master;
    assert!(opens_gate(&old, &output));
    output.strips[0].gate = 0.;
    assert!(!opens_gate(&old, &output));
    let mut redirected = old.clone();
    redirected.sends[0].destination = master;
    assert!(opens_gate(&old, &redirected));
    redirected.sends[0].enabled = false;
    assert!(!opens_gate(&old, &redirected));
    let mut moved = old.clone();
    let token = old.sends[0].token;
    let site = moved
        .chains
        .iter()
        .position(|slot| slot.contains(&token))
        .unwrap();
    moved.chains[site].retain(|value| *value != token);
    moved.chains[site ^ 1].push(token);
    assert!(opens_gate(&old, &moved));
    moved.sends[0].enabled = false;
    assert!(!opens_gate(&old, &moved));
}
