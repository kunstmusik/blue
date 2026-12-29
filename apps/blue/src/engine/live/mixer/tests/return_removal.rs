//! Removing a return is one routing decision, even when a later
//! gesture has to use a different path after refusal.
use super::*;
use crate::engine::live::{Delivery, Write};

#[test]
fn terminal_return_follows_audible_paths_through_history() {
    exercise(false, false, false);
}

#[test]
fn editing_an_amount_cannot_retry_a_refused_master_fallback() {
    exercise(true, false, false);
}

#[test]
fn a_newer_amount_cannot_replace_the_pending_removal_decision() {
    for reject in [false, true] {
        exercise(reject, true, false);
    }
}

#[test]
fn a_slow_engine_applies_the_removal_before_the_last_gate() {
    exercise(false, true, true);
}

fn exercise(reject: bool, queued: bool, slow: bool) {
    let fixture = include_str!("../../../../../../../rust/fixtures/live-terminal-return.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "room.blue", "room").ok);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, ..) = &startup else {
        panic!("expected native routing")
    };
    let mut live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let channels = doc.mixer_snapshot().channels;
    let mut delivery = Delivery::default();
    let mut tick = |reject| {
        let mut graphs = Vec::new();
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected routing update")
                };
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    graphs.push((candidate.master_fallback(), candidate.graph().clone()));
                    if reject && candidate.master_fallback() {
                        Err(DeliveryError::Rejected("refused fallback".into()))
                    } else {
                        gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                    }
                })
            })
            .unwrap();
        graphs
    };
    let mut master = layout.graph.clone();
    assert_eq!(master.strips[0].output, 1);
    assert_eq!(master.sends[0].destination, 1);
    master.strips[0].output = 2;
    master.sends[0].destination = 2;

    let removed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::RemoveSubchannel {
                target: channels[1].id.clone(),
            },
        )))
        .unwrap()
        .unwrap();
    assert!(
        !live.commit(&doc, removed.inverse.live_edit().unwrap()),
        "{:?}",
        queue.take_notice()
    );
    if slow {
        for press in 0..9 {
            mute(&mut doc, &mut live, &channels[0].id, press % 2 == 0);
        }
        // A fallback plus alternating close and authorized reopen
        // decisions cannot be coalesced as ordinary snapshots.
        assert_eq!(queued_routes(&live).len(), 10);
        let graphs = tick(false);
        assert_eq!(graphs.first(), Some(&(true, master.clone())));
        let last = queue.lock().audible_graph.clone().unwrap();
        assert_eq!(last.strips[0].gate, 0.);
        assert_eq!(last.strips[0].output, 2);
        assert_eq!(last.sends[0].destination, 2);

        // Confirmed source mute, then five queued actions. Evicting
        // the first would hold the source shut after all five succeed.
        mute(&mut doc, &mut live, &channels[0].id, false);
        mute(&mut doc, &mut live, &channels[2].id, true);
        mute(&mut doc, &mut live, &channels[2].id, false);
        for enabled in [false, true] {
            let patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
                target: channels[0].post[0].id.clone(),
                enabled,
            });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        }
        assert_eq!(tick(false).len(), 5);
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&master));
        return;
    }
    let heard = if reject { &layout.graph } else { &master };
    if !queued {
        assert_eq!(tick(reject), [(true, master.clone())]);
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(heard));
    }
    let amount = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetSendAmount {
                target: channels[0].post[0].id.clone(),
                amount: 0.375,
            },
        )))
        .unwrap()
        .unwrap();
    assert!(
        !live.commit(&doc, amount.inverse.live_edit().unwrap()),
        "{:?}",
        queue.take_notice()
    );
    let mut adjusted = heard.clone();
    adjusted.sends[0].amount = 0.375;
    if queued {
        assert_eq!(
            tick(reject),
            [(true, master.clone()), (false, adjusted.clone())]
        );
    } else {
        assert_eq!(tick(false), [(false, adjusted.clone())]);
    }
    if reject {
        assert!(queue.take_notice().unwrap().contains("refused fallback"));
    }
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&adjusted));
    let restored = doc.replay(&amount.inverse).unwrap();
    assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
    assert_eq!(tick(false), [(false, heard.clone())]);
    let undone = doc.replay(&removed.inverse).unwrap();
    assert!(!live.commit(&doc, undone.inverse.live_edit().unwrap()));
    let back = tick(false);
    if !reject {
        assert_eq!(back, [(false, layout.graph.clone())]);
    }
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&layout.graph));
    let redone = doc.replay(&undone.inverse).unwrap();
    assert!(!live.commit(&doc, redone.inverse.live_edit().unwrap()));
    assert_eq!(tick(false), [(true, master.clone())]);
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&master));
}
