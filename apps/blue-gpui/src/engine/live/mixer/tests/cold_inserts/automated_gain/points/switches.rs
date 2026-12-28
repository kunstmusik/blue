use super::*;

fn source_gate(queue: &Queue) -> f64 {
    queue.lock().audible_graph.as_ref().unwrap().strips[0].gate
}

fn mute_and_confirm(
    doc: &mut ProjectDocument,
    live: &mut Live,
    source: &str,
    original: &LiveMixerGainAutomation,
) {
    let queue = live.queue();
    mute(doc, live, source, true);
    assert_eq!(receive(&queue, false).as_ref(), Some(original));
    // The simulated inner receipt leaves the outer worker fence set.
    queue.lock().dynamic_pending = false;
    assert_eq!(source_gate(&queue), 0.);
}

#[test]
fn muted_curve_and_undo_preserve_the_independent_fader_and_switch() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let (mut doc, mut live, original) = setup(tap);
        let queue = live.queue();
        let mut delivery = Delivery::default();
        let source = doc.mixer_snapshot().channels[0].id.clone();
        mute_and_confirm(&mut doc, &mut live, &source, &original);

        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -3.,
            },
        );
        assert!(!live.commit(&doc, kind));
        let mut levels = Vec::new();
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("expected only the independent fader");
                };
                levels.extend(values);
                Ok(())
            })
            .unwrap();
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0].1, -3.);
        let change = point(&mut doc, &mut live, &original);
        let changed = acknowledge(&live, &mut delivery, &original);
        assert_ne!(changed.automation.points, original.automation.points);
        assert_eq!(source_gate(&queue), 0.);
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &changed), original);
        assert_eq!(source_gate(&queue), 0.);
        assert_eq!(
            delivery
                .committed
                .values()
                .find(|v| v.owner == source && v.level)
                .unwrap()
                .value,
            -3.
        );
        mute(&mut doc, &mut live, &source, false);
        assert_eq!(receive(&queue, false).as_ref(), Some(&original));
        assert_eq!(source_gate(&queue), 1.);
    }
}

#[test]
fn queued_reopening_requires_the_workers_confirmed_curve() {
    check_reopening(point);
}

#[test]
fn queued_reopening_requires_the_confirmed_gain_mode() {
    check_reopening(|doc, live, lane| {
        submit(
            doc,
            live,
            AutomationEdit::Remove {
                owner: lane.owner.clone(),
                id: lane.binding.parameter_id().into(),
            },
        )
    });
}

fn check_reopening(
    change: fn(&mut ProjectDocument, &mut Live, &LiveMixerGainAutomation) -> ProjectChange,
) {
    for reject in [false, true] {
        let (mut doc, mut live, original) = setup(MixerTap::Pre);
        let queue = live.queue();
        let source = doc.mixer_snapshot().channels[0].id.clone();
        mute_and_confirm(&mut doc, &mut live, &source, &original);
        change(&mut doc, &mut live, &original);
        mute(&mut doc, &mut live, &source, false);

        let mut requests = Vec::new();
        Delivery::default()
            .drain(&live.plan, &queue, |write| {
                assert_eq!(source_gate(&queue), 0.);
                match write {
                    Write::InsertedCurve(_) => {
                        requests.push("curve");
                        assert_eq!(sounding(&queue), original);
                        if reject {
                            return Err(DeliveryError::Rejected("curve refused".into()));
                        }
                        Ok(())
                    }
                    Write::Routing(update) => {
                        requests.push("reopen");
                        assert_eq!(sounding(&queue) == original, reject);
                        let owners = queue.lock().gate_owners.clone().unwrap();
                        queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                            assert!(candidate.gates_only());
                            let result = candidate.resolve_dynamic(&owners, 256, 1024);
                            if reject {
                                assert!(result.is_err());
                                return Err(DeliveryError::Rejected("writer mismatch".into()));
                            }
                            assert_eq!(
                                result.unwrap().inserted_gain_automation(),
                                Some(&sounding(&queue))
                            );
                            assert_eq!(candidate.graph().strips[0].gate, 1.);
                            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                        })
                    }
                    _ => panic!("unexpected write during queued reopening"),
                }
            })
            .unwrap();
        assert_eq!(requests, ["curve", "reopen"]);
        assert_eq!(source_gate(&queue), if reject { 0. } else { 1. });
        assert_eq!(sounding(&queue) == original, reject);
        assert_eq!(queue.take_notice().is_some(), reject);
        assert!(queue.lock().pending.is_empty());
    }
}
