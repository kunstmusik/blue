//! Only a confirmed private writer can release and restore its Score line.
mod amount;
use super::*;
use blue_data::project::{
    EnginePlan, LiveMixerGainAutomation, LiveMixerRoutingOwners, LiveMixerRoutingStartup,
};

fn change(doc: &mut ProjectDocument, op: AutomationEdit) -> ProjectChange {
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(layer, op);
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap()
}

fn remove(doc: &mut ProjectDocument, lane: &LiveMixerGainAutomation) -> ProjectChange {
    change(
        doc,
        AutomationEdit::Remove {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
        },
    )
}

fn installed() -> (
    ProjectDocument,
    EnginePlan,
    LiveMixerRoutingStartup,
    LiveMixerRoutingOwners,
    ProjectChange,
) {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    // Neither the first authored point nor the value at the render cut
    // should be confused with the fixed parameter and knob.
    let gain = automated(&doc, &manual_gain_study().replace("0.75", "0.875"));
    let paste = paste(&mut doc, gain);
    let mut install = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = install
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    (doc, plan, cold, active, paste)
}

fn assign(doc: &mut ProjectDocument, lane: &LiveMixerGainAutomation) -> ProjectChange {
    assert_eq!(lane.manual_value, None);
    change(
        doc,
        AutomationEdit::Assign {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
            enable: true,
        },
    )
}

fn assigned() -> (
    ProjectDocument,
    EnginePlan,
    LiveMixerRoutingStartup,
    LiveMixerRoutingOwners,
) {
    let (mut doc, plan, cold, active, _) = installed();
    assign(&mut doc, active.inserted_gain_automation().unwrap());
    (doc, plan, cold, active)
}

#[test]
fn release_matches_the_saved_fixed_writer_and_undo_restores_the_exact_curve() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
    let id = lane.binding.parameter_id();
    let assigned_xml = doc.project().unwrap().save_xml();
    let removal = remove(&mut doc, lane);
    let saved = doc.project().unwrap().save_xml();
    let project = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    let release = project(&doc);
    let mut expected = lane.clone();
    expected.manual_value = Some(0.875);
    assert_eq!(release.inserted_gain_automation(), Some(&expected));
    let reopened = load(&saved, "released-copy");
    for document in [&doc, &reopened] {
        let fresh = document.to_realtime_engine_plan().unwrap();
        let writer = fresh
            .controls
            .iter()
            .find(|c| c.parameter_id == id)
            .unwrap();
        assert_eq!(Some(writer.value), expected.manual_value);
        assert!(!writer.manual_locked && writer.automation.is_none());
        let snapshot = document.automation_snapshot();
        let retained = snapshot.parameters.iter().find(|p| p.id == id).unwrap();
        assert!(!retained.enabled);
        assert_eq!(retained.points, [(0., 0.75), (4., 0.25)]);
    }
    assert!(
        reopened
            .live_mixer_inserted_gain_mode(&cold, &plan)
            .is_err()
    );
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    assert!(doc.live_mixer_inserted_gain_curve(&cold, &plan).is_err());
    let released = active
        .with_inserted_gain_mode(release.clone(), 16, 16)
        .unwrap();
    assert_eq!(released.inserted_gain_automation(), Some(&expected));
    assert_eq!(active.inserted_gain_automation(), Some(lane));
    assert_eq!(released.cold_placements(), active.cold_placements());
    assert!(released.cold_manual_gains().is_empty());
    assert!(
        released
            .with_inserted_gain_mode(release.clone(), 16, 16)
            .is_err()
    );

    let redo = doc.replay(&removal.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), assigned_xml);
    let curve = doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap();
    assert!(
        released
            .with_inserted_gain_curve(curve.clone(), 16, 16)
            .is_err()
    );
    assert!(released.with_inserted_gain_mode(curve, 16, 16).is_err());
    let mut install = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert!(install.resolve_dynamic(&released, 16, 16).is_err());
    assert!(released.with_inserted_gain_mode(install, 16, 16).is_err());
    let restored = released
        .with_inserted_gain_mode(project(&doc), 16, 16)
        .unwrap();
    assert_eq!(restored.inserted_gain_automation(), Some(lane));
    assert!(restored.with_inserted_gain_mode(release, 16, 16).is_err());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    let again = restored
        .with_inserted_gain_mode(project(&doc), 16, 16)
        .unwrap();
    assert_eq!(again.inserted_gain_automation(), Some(&expected));
}

#[test]
fn mode_proof_cannot_install_replace_write_or_claim_a_different_pass() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
    remove(&mut doc, lane);
    let proposal = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    assert!(proposal.inserted_gain_mode_only() && proposal.inserted_gain_control_only());
    assert!(!proposal.inserted_gain_curve_only() && !proposal.gates_only());
    assert!(proposal.cold_manual_gains().is_empty());
    let initial = cold.dynamic_owners().unwrap();
    for owners in [&initial, &active] {
        assert!(proposal.clone().resolve_dynamic(owners, 16, 16).is_err());
        assert!(
            owners
                .with_inserted_gain_curve(proposal.clone(), 16, 16)
                .is_err()
        );
    }
    assert!(
        initial
            .with_inserted_gain_mode(proposal.clone(), 16, 16)
            .is_err()
    );
    assert!(
        active
            .with_inserted_gain_mode(proposal.clone(), 1, 16)
            .is_err()
    );
    let (_, _, _, foreign) = assigned();
    assert!(
        foreign
            .with_inserted_gain_mode(proposal.clone(), 16, 16)
            .is_err()
    );
    let mut manual = doc.live_mixer_routing_update(&cold).unwrap();
    let unrelated = manual.resolve_dynamic(&initial, 16, 16).unwrap();
    assert!(
        unrelated
            .with_inserted_gain_mode(proposal.clone(), 16, 16)
            .is_err()
    );
    assert!(active.with_inserted_gain_mode(manual, 16, 16).is_err());
    let released = active
        .with_inserted_gain_mode(proposal.clone(), 16, 16)
        .unwrap();
    assert!(!released.matches_cold_inserts(&proposal));
    set(&mut doc, &lane.owner, 0.375);
    let write = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    assert!(released.with_inserted_gain_mode(write, 16, 16).is_err());
    assert_eq!(
        released.inserted_gain_automation().unwrap().manual_value,
        Some(0.875)
    );
}

#[test]
fn moving_the_score_start_cannot_retarget_an_installed_gain_on_release() {
    let (mut doc, plan, cold, active) = assigned();
    assert_eq!(plan.render_start, 1.);
    let lane = active.inserted_gain_automation().unwrap();
    remove(&mut doc, lane);

    let mut patch = doc.transport().unwrap().patch;
    patch.range.start = 1.5;
    let cut = doc
        .submit(ProjectOperation::Transport(patch))
        .unwrap()
        .unwrap();
    let fresh = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(fresh.render_start, 1.5);
    // Editing the public start cannot transplant the new cut onto the old clock.
    let mut retargeted = plan.clone();
    retargeted.render_start = fresh.render_start;
    for wrong in [&plan, &fresh, &retargeted] {
        assert!(doc.live_mixer_inserted_gain_mode(&cold, wrong).is_err());
    }

    doc.replay(&cut.inverse).unwrap();
    let release = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    let released = active.with_inserted_gain_mode(release, 16, 16).unwrap();
    let fixed = released.inserted_gain_automation().unwrap();
    assert_eq!(fixed.manual_value, Some(0.875));
    assert_eq!(fixed.automation, lane.automation);
}

#[test]
fn changed_retained_points_even_outside_the_cut_and_clock_changes_require_new_proof() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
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
    let curve = doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap();
    let edited = active.with_inserted_gain_curve(curve, 16, 16).unwrap();
    remove(&mut doc, lane);
    let release = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    assert_eq!(
        release.inserted_gain_automation().unwrap().automation,
        lane.automation
    );
    assert!(
        active
            .with_inserted_gain_mode(release.clone(), 16, 16)
            .is_err()
    );
    assert!(edited.with_inserted_gain_mode(release, 16, 16).is_ok());
    let patch = doc.score_timing_patch(ScoreTimingEdit::SetTempoEnabled { enabled: false });
    doc.submit(ProjectOperation::ScoreTiming(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_inserted_gain_mode(&cold, &plan).is_err());
}

#[test]
fn release_uses_confirmed_switches_and_the_released_owner_can_witness_its_own_gate() {
    let (mut doc, plan, cold, active) = assigned();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let gate = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    edit(&mut doc, gate(true));
    let witness = |doc: &ProjectDocument| {
        doc.live_mixer_gates_with_inserted_gain(&cold, &plan)
            .unwrap()
    };
    let muted = witness(&doc).resolve_dynamic(&active, 16, 16).unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -6.,
        },
    );
    remove(&mut doc, active.inserted_gain_automation().unwrap());
    let proposal = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    assert!(!witness(&doc).witnesses_queued_gain(&proposal));
    assert!(
        active
            .with_inserted_gain_mode(proposal.clone(), 16, 16)
            .is_err()
    );
    assert!(
        muted
            .with_inserted_gain_mode(witness(&doc), 16, 16)
            .is_err()
    );
    let released = muted.with_inserted_gain_mode(proposal, 16, 16).unwrap();
    assert!(released.same_switches(&muted));
    assert_eq!(released.controls(), muted.controls());
    edit(&mut doc, gate(false));
    let opening = doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    assert!(muted.with_inserted_gain_mode(opening, 16, 16).is_err());
    assert!(witness(&doc).resolve_dynamic(&muted, 16, 16).is_err());
    let reopened = witness(&doc).resolve_dynamic(&released, 16, 16).unwrap();
    assert_eq!(
        reopened.inserted_gain_automation(),
        released.inserted_gain_automation()
    );
}

#[test]
fn a_moved_or_replaced_knob_cannot_release_the_installed_one() {
    let (mut doc, plan, cold, active, added) = installed();
    let lane = active.inserted_gain_automation().unwrap();
    let assigned = assign(&mut doc, lane);
    let removed = remove(&mut doc, lane);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: lane.owner.clone(),
            channel: source,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let project = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    let other_site = project(&doc);
    assert_ne!(
        other_site.inserted_gain_automation().unwrap().site,
        lane.site
    );
    assert!(active.with_inserted_gain_mode(other_site, 16, 16).is_err());
    doc.replay(&moved.inverse).unwrap();
    let copy = doc.copy_effect(&lane.owner).unwrap();
    // A disabled curve is still authored data. Normal entry removal
    // protects it, so undo through the original paste before replacing it.
    doc.replay(&removed.inverse).unwrap();
    doc.replay(&assigned.inverse).unwrap();
    doc.replay(&added.inverse).unwrap();
    paste(&mut doc, copy);
    let replacement = project(&doc);
    assert_ne!(
        replacement.inserted_gain_automation().unwrap().owner,
        lane.owner
    );
    assert!(active.with_inserted_gain_mode(replacement, 16, 16).is_err());
}

#[test]
fn undo_redo_can_fence_an_undelivered_transition_in_either_direction() {
    let (mut doc, plan, cold, active) = assigned();
    let lane = active.inserted_gain_automation().unwrap();
    let mode = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap();
    let removal = remove(&mut doc, lane);
    let release = mode(&doc);
    let released = active
        .with_inserted_gain_mode(release.clone(), 16, 16)
        .unwrap();
    let redo = doc.replay(&removal.inverse).unwrap();
    let restore = mode(&doc);
    let still_active = active
        .with_inserted_gain_mode(restore.clone(), 16, 16)
        .unwrap();
    assert_eq!(still_active.inserted_gain_automation(), Some(lane));
    assert!(
        still_active
            .with_inserted_gain_mode(release, 16, 16)
            .is_err()
    );
    doc.replay(&redo.inverse).unwrap();
    let still_fixed = released
        .with_inserted_gain_mode(mode(&doc), 16, 16)
        .unwrap();
    assert_eq!(
        still_fixed.inserted_gain_automation(),
        released.inserted_gain_automation()
    );
    assert!(
        still_fixed
            .with_inserted_gain_mode(restore, 16, 16)
            .is_err()
    );
}

#[test]
fn a_released_subchannel_knob_needs_its_original_placement_and_pass() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let other = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let channel = doc.mixer_snapshot().channels[1].id.clone();
    let effect = automated(&doc, &manual_gain_study());
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let active = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let lane = active.inserted_gain_automation().unwrap();
    assign(&mut doc, lane);
    remove(&mut doc, lane);
    let preview = |state: blue_data::project::EngineLiveState| {
        state
            .manual_gain_preview(&lane.owner, lane.binding.parameter_id(), 0.3)
            .map(|(_, amount)| amount)
    };
    // As on Master Post, a disabled line can describe an ordinary insert
    // on an empty bank. It cannot replace the installed private writer.
    let manual = doc.live_mixer_routing_update(&cold).unwrap();
    let released = active
        .with_inserted_gain_mode(
            doc.live_mixer_inserted_gain_mode(&cold, &plan).unwrap(),
            16,
            16,
        )
        .unwrap();
    for owners in [&active, &released] {
        assert!(manual.clone().resolve_dynamic(owners, 16, 16).is_err());
        assert!(owners.cold_manual_gains().is_empty());
    }
    assert!(
        manual
            .clone()
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .is_ok()
    );
    // An identical startup on another companion cannot borrow that receipt.
    assert_eq!(
        preview(other.installed_gain_controls(&plan, &doc, &active).unwrap()),
        None
    );
    assert_eq!(
        preview(cold.installed_gain_controls(&plan, &doc, &active).unwrap()),
        Some(0.75)
    );
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: lane.owner.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    for owners in [&active, &released] {
        assert_eq!(
            preview(cold.installed_gain_controls(&plan, &doc, owners).unwrap()),
            None
        );
        let mut moved = doc.live_mixer_routing_update(&cold).unwrap();
        assert!(moved.resolve_dynamic(owners, 16, 16).is_err());
    }
}
