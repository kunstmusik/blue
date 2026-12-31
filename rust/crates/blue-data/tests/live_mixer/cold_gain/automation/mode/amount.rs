//! The released processor stays on its private pair even for fixed edits.
use super::*;

#[test]
fn fixed_amount_history_and_renewal_keep_the_original_writer_and_curve() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
    let mode = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    let amount = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_amount(&cold, &plan).unwrap();
    assert!(doc.live_mixer_inserted_gain_amount(&cold, &plan).is_err());
    remove(&mut doc, lane);
    let released = active.with_inserted_gain_mode(mode(&doc), 16, 16).unwrap();
    let fixed = released.inserted_gain_automation();
    let change = set(&mut doc, &lane.owner, 0.375);
    let request = amount(&doc);
    assert!(request.inserted_gain_amount_only() && request.inserted_gain_control_only());
    assert!(!request.inserted_gain_mode_only() && !request.inserted_gain_curve_only());
    assert!(!request.gates_only() && !request.proves_inserted_gain_gate());
    assert!(request.cold_manual_gains().is_empty());
    assert!(request.clone().resolve_dynamic(&released, 16, 16).is_err());
    assert!(
        active
            .with_inserted_gain_amount(request.clone(), 16, 16)
            .is_err()
    );
    assert!(
        released
            .with_inserted_gain_amount(mode(&doc), 16, 16)
            .is_err()
    );
    assert!(
        released
            .with_inserted_gain_curve(request.clone(), 16, 16)
            .is_err()
    );
    assert!(
        released
            .with_inserted_gain_mode(request.clone(), 16, 16)
            .is_err()
    );
    let updated = released
        .with_inserted_gain_amount(request.clone(), 16, 16)
        .unwrap();
    let mut expected = lane.clone();
    expected.manual_value = Some(0.375);
    assert_eq!(updated.inserted_gain_automation(), Some(&expected));
    assert!(!updated.matches_cold_inserts(&request));
    assert!(updated.cold_manual_gains().is_empty());
    assert_eq!(updated.cold_placements(), released.cold_placements());
    assert_eq!(updated.controls(), released.controls());
    assert!(updated.same_switches(&released));
    assert!(
        updated
            .with_inserted_gain_amount(request.clone(), 16, 16)
            .is_err()
    );

    let redo = doc.replay(&change.inverse).unwrap();
    // Undo after delivery, or Undo before delivery with no change in sound.
    let undone = updated
        .with_inserted_gain_amount(amount(&doc), 16, 16)
        .unwrap();
    let renewed = released
        .with_inserted_gain_amount(amount(&doc), 16, 16)
        .unwrap();
    for receipt in [&undone, &renewed] {
        assert_eq!(receipt.inserted_gain_automation(), fixed);
        assert!(
            receipt
                .with_inserted_gain_amount(request.clone(), 16, 16)
                .is_err()
        );
    }
    doc.replay(&redo.inverse).unwrap();
    let redone = undone
        .with_inserted_gain_amount(amount(&doc), 16, 16)
        .unwrap();
    assert_eq!(redone.inserted_gain_automation(), Some(&expected));
    assign(&mut doc, lane);
    assert!(doc.live_mixer_inserted_gain_amount(&cold, &plan).is_err());
    let restored = redone.with_inserted_gain_mode(mode(&doc), 16, 16).unwrap();
    assert_eq!(restored.inserted_gain_automation(), Some(lane));
}

#[test]
fn amount_cannot_adopt_a_moved_or_replaced_owner_or_change_a_gate() {
    let (mut doc, plan, cold, active, added) = installed();
    let lane = active.inserted_gain_automation().unwrap();
    let assignment = assign(&mut doc, lane);
    let removal = remove(&mut doc, lane);
    let released = active
        .with_inserted_gain_mode(
            doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap(),
            16,
            16,
        )
        .unwrap();
    let reject = |doc: &ProjectDocument| {
        let amount = doc.live_mixer_inserted_gain_amount(&cold, &plan).unwrap();
        assert!(released.with_inserted_gain_amount(amount, 16, 16).is_err());
    };
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let muted = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    reject(&doc);
    doc.replay(&muted.inverse).unwrap();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: lane.owner.clone(),
            channel: source,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    reject(&doc);
    doc.replay(&moved.inverse).unwrap();
    let copy = doc.copy_effect(&lane.owner).unwrap();
    doc.replay(&removal.inverse).unwrap();
    doc.replay(&assignment.inverse).unwrap();
    doc.replay(&added.inverse).unwrap();
    paste(&mut doc, copy);
    reject(&doc);
}

#[test]
fn an_amount_update_cannot_hide_changed_points_outside_the_playback_cut() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
    let removal = remove(&mut doc, lane);
    let released = active
        .with_inserted_gain_mode(
            doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap(),
            16,
            16,
        )
        .unwrap();
    doc.replay(&removal.inverse).unwrap();
    change(
        &mut doc,
        AutomationEdit::InsertPoint {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
            index: 2,
            time: 5.,
            value: 0.375,
        },
    );
    remove(&mut doc, lane);
    set(&mut doc, &lane.owner, 0.375);
    let request = doc.live_mixer_inserted_gain_amount(&cold, &plan).unwrap();
    assert_eq!(
        request.inserted_gain_automation().unwrap().automation,
        lane.automation
    );
    assert!(released.with_inserted_gain_amount(request, 16, 16).is_err());
}
