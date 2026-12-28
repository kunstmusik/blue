//! Exact private-port writes, including the absence of a cancellation bounce.
use super::*;

pub(super) const COMMIT: &str = "routing-gain-automated-preview-commit";
const REFUSE: &str = "routing-gain-automated-preview-refused";
const RESTORE: &str = "routing-gain-automated-preview-restore-refused";
const CANCEL_FAILED: &str = "routing-gain-automated-preview-cancel-refused";
const BAD_ACK: &str = "routing-gain-automated-preview-bad-ack";

pub(super) fn reply(mode: &str, stage: &mut Stage, slot: u16, payload: &[u8]) -> (u8, Vec<u8>) {
    // The decimal case edits and undoes a point before releasing the pair.
    // Other scripts release first. Each preview writes only the amount.
    let values: &[f64] = match mode {
        COMMIT => &[0.5, 0.75, 0.25, 0.5, 0.25, 0.5, 0.75, 0.5],
        DECIMAL => &[0.375, 0.75],
        GATES => &[0.5, 0.75, 0.5],
        REFUSE | RESTORE => &[0.5, 0.25, 0.75],
        CANCEL_FAILED => &[0.5, 0.75],
        BAD_ACK => &[0.5],
        _ => unreachable!(),
    };
    let after_release = if mode == DECIMAL { 3 } else { 1 };
    let value = values[stage.updates - after_release];
    let curve = Curve {
        kind: CurveKind::Linear,
        resolution: "-1".into(),
        points: vec![(0., value), (1., value)],
    };
    assert_eq!(payload, protocol::automate(&alias(slot), &curve));
    stage.updates += 1;
    match (mode, stage.updates) {
        (REFUSE | RESTORE | CANCEL_FAILED, 3) | (RESTORE, 4) => {
            (1, b"[AUTOMATION_BUSY] refused".to_vec())
        }
        (BAD_ACK, _) => (0, vec![1]),
        _ => (0, vec![]),
    }
}

fn release(
    doc: &mut ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    plan: &EnginePlan,
    run: &mut EngineSession,
) -> ProjectChange {
    insert(doc);
    publish(run, doc, startup, plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    assert!(
        run.preview_inserted_gain_amount(&original, Some(0.5))
            .is_err()
    );
    let (_, removed) = assign_then_edit(doc, run, true);
    let release = doc.live_mixer_inserted_gain_mode(startup, plan).unwrap();
    run.replace_inserted_gain_mode(&original, release).unwrap();
    assert!(run.preview_inserted_gain_amount(&original, None).is_err());
    assert!(run.confirmed_manual_gains().is_empty());
    removed
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn cancel_matching_commit_changed_commit_undo_and_reassignment_use_the_sounding_amount() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, COMMIT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let removed = release(&mut doc, &startup, &plan, &mut run);
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    for invalid in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            run.preview_inserted_gain_amount(&fixed, Some(invalid)),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    run.preview_inserted_gain_amount(&fixed, Some(0.5)).unwrap();
    run.preview_inserted_gain_amount(&fixed, Some(0.5)).unwrap();
    assert_eq!(
        run.confirmed_inserted_gain().unwrap().lane().manual_value,
        Some(0.75)
    );
    assert_private_writers(&mut run);
    run.preview_inserted_gain_amount(&fixed, None).unwrap();
    run.preview_inserted_gain_amount(&fixed, None).unwrap();

    let amount = |doc: &ProjectDocument| {
        doc.live_mixer_inserted_gain_amount(&startup, &plan)
            .unwrap()
    };
    run.preview_inserted_gain_amount(&fixed, Some(0.25))
        .unwrap();
    // An already superseded gate request must leave the preview in
    // place. A matching commit must not bounce back to the old value.
    let mut competing = doc.clone();
    let target = competing.mixer_snapshot().channels[0].id.clone();
    capacity::edit(
        &mut competing,
        blue_data::project::MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    let gates = competing
        .live_mixer_gates_with_inserted_gain(&startup, &plan)
        .unwrap();
    let superseded = Arc::new(AtomicU32::new(competing.revision() + 1));
    assert!(matches!(
        run.publish_current_routing_and_effect(gates, superseded),
        Err(DeliveryError::Fenced)
    ));
    assert_eq!(&mutations(&trace)[4..], [0x21, 0x21, 0x21]);
    let edit = edit_released_amount(&mut doc);
    let older = amount(&doc);
    run.replace_inserted_gain_amount(&fixed, older.clone())
        .unwrap();
    assert_eq!(
        mutations(&trace),
        [0x27, 0x48, 0x49, 0x28, 0x21, 0x21, 0x21]
    );

    // Coalesced Undo/Redo leaves the committed value unchanged. The new
    // receipt must still displace a different preview on that same owner.
    let changed = run.confirmed_inserted_gain().unwrap().clone();
    run.preview_inserted_gain_amount(&changed, Some(0.5))
        .unwrap();
    assert!(run.preview_inserted_gain_amount(&fixed, None).is_err());
    // Even on the new receipt an older revision cannot cancel this drag.
    assert!(matches!(
        run.replace_inserted_gain_amount(&changed, older),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert_eq!(&mutations(&trace)[4..], [0x21, 0x21, 0x21, 0x21]);
    let redo = doc.replay(&edit.inverse).unwrap();
    let undo = doc.replay(&redo.inverse).unwrap();
    run.replace_inserted_gain_amount(&changed, amount(&doc))
        .unwrap();
    let renewed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(renewed.lane(), changed.lane());
    run.preview_inserted_gain_amount(&renewed, Some(0.5))
        .unwrap();
    doc.replay(&undo.inverse).unwrap();
    run.replace_inserted_gain_amount(&renewed, amount(&doc))
        .unwrap();
    let undone = run.confirmed_inserted_gain().unwrap().clone();
    run.preview_inserted_gain_amount(&undone, Some(0.5))
        .unwrap();
    doc.replay(&removed.inverse).unwrap();
    let restore = doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    run.replace_inserted_gain_mode(&undone, restore).unwrap();
    let automatic = run.confirmed_inserted_gain().unwrap().clone();
    for old in [&fixed, &changed, &renewed, &undone, &automatic] {
        assert!(run.preview_inserted_gain_amount(old, Some(0.5)).is_err());
    }
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(
        &mutations(&trace)[4..],
        [0x21, 0x21, 0x21, 0x21, 0x21, 0x21, 0x21, 0x21, 0x28]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn gates_restore_before_replacing_the_handle_and_stop_retires_the_new_preview() {
    use blue_data::project::MixerEdit;
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, GATES);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    release(&mut doc, &startup, &plan, &mut run);
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    run.preview_inserted_gain_amount(&fixed, Some(0.5)).unwrap();
    let target = doc.mixer_snapshot().channels[0].id.clone();
    capacity::edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    let gates = doc
        .live_mixer_gates_with_inserted_gain(&startup, &plan)
        .unwrap();
    run.publish_current_routing_and_effect(gates, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    let renewed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(renewed.lane(), fixed.lane());
    run.preview_inserted_gain_amount(&renewed, Some(0.5))
        .unwrap();
    assert!(run.preview_inserted_gain_amount(&fixed, None).is_err());
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(&mutations(&trace)[4..], [0x21, 0x21, 0x48, 0x49, 0x21]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn definitive_refusal_restores_but_lost_authority_or_failed_restoration_retires_the_pass() {
    for mode in [REFUSE, RESTORE, CANCEL_FAILED, BAD_ACK, RENEW_FOREIGN] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        release(&mut doc, &startup, &plan, &mut run);
        let fixed = run.confirmed_inserted_gain().unwrap().clone();
        let first = run.preview_inserted_gain_amount(&fixed, Some(0.5));
        let result = match mode {
            BAD_ACK | RENEW_FOREIGN => first,
            CANCEL_FAILED => {
                first.unwrap();
                run.preview_inserted_gain_amount(&fixed, None)
            }
            REFUSE => {
                first.unwrap();
                run.preview_inserted_gain_amount(&fixed, Some(0.25))
            }
            RESTORE => {
                first.unwrap();
                edit_released_amount(&mut doc);
                let amount = doc
                    .live_mixer_inserted_gain_amount(&startup, &plan)
                    .unwrap();
                run.replace_inserted_gain_amount(&fixed, amount)
            }
            _ => unreachable!(),
        };
        if mode == REFUSE {
            assert!(
                matches!(result, Err(DeliveryError::Rejected(_))),
                "{result:?}"
            );
            run.preview_inserted_gain_amount(&fixed, None).unwrap();
            assert_eq!(run.confirmed_inserted_gain().unwrap().lane(), fixed.lane());
            run.stop().unwrap();
        } else {
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{result:?}"
            );
            assert!(run.confirmed_inserted_gain().is_none());
        }
        assert_reaped(&trace);
        let count = match mode {
            RENEW_FOREIGN => 0,
            BAD_ACK => 1,
            CANCEL_FAILED => 2,
            _ => 3,
        };
        assert_eq!(&mutations(&trace)[4..], vec![0x21; count]);
    }
}
