//! A route receipt identifies each new control. Projecting its lane alone must not
//! publish a graph, assign a startup channel, or change unrelated controls.
use super::*;
use blue_data::project::{
    AutomationEdit, DynamicMixerKind, DynamicMixerTarget, EngineCurve, EnginePlan,
    LiveControlError, LiveMixerRoutingStartup,
};

fn added_send(
    xml: &str,
) -> (
    ProjectDocument,
    EnginePlan,
    LiveMixerRoutingStartup,
    DynamicMixerTarget,
) {
    let mut doc = load(xml, "dynamic-automation");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id,
        },
    );
    let owner = doc.mixer_snapshot().channels[0].post[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: owner.clone(),
            amount: 0.75,
        },
    );
    let owners = doc
        .live_mixer_routing_update(&startup)
        .unwrap()
        .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    let target = owners
        .controls()
        .iter()
        .find(|t| t.owner == owner)
        .unwrap()
        .clone();
    assert_eq!(target.kind, DynamicMixerKind::Send);
    assert_eq!(target.amount, 0.75);
    (doc, plan, startup, target)
}

fn edit(doc: &mut ProjectDocument, op: AutomationEdit) -> ProjectChange {
    let layer = doc.automation_snapshot().layers[0].id.clone();
    doc.submit(ProjectOperation::Automation(
        doc.automation_patch(layer, op),
    ))
    .unwrap()
    .unwrap()
}

fn assign(doc: &mut ProjectDocument, target: &DynamicMixerTarget) -> ProjectChange {
    edit(
        doc,
        AutomationEdit::Assign {
            owner: target.owner.clone(),
            id: target.parameter_id.clone(),
            enable: true,
        },
    )
}

#[test]
fn one_point_holds_the_send_through_history_without_authorizing_a_graph() {
    let (mut doc, plan, startup, target) = added_send(PROJECT);
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let before = startup.installed_controls(&plan, &doc).unwrap();
    let change = assign(&mut doc, &target);
    let after = startup.installed_controls(&plan, &doc).unwrap();
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(startup.live_state(&plan, &doc).is_err());
    assert!(doc.live_mixer_routing_gates(&startup).unwrap().gates_only());
    assert!(
        before
            .update_for_edit(&after, LiveEdit::Automation)
            .unwrap()
            .deferred
            .is_none()
    );
    assert_eq!(
        before.changed_automation_ids(&after).unwrap(),
        [target.parameter_id.clone()].into()
    );
    assert_eq!(
        before.automation_updates_to(&after).unwrap_err(),
        LiveControlError::BindingChanged
    );
    assert!(!after.dynamic_preview(&target.owner, &target.parameter_id, 0.1));
    let level = doc.mixer_control_parameter_id(&room.id, None).unwrap();
    assert!(after.dynamic_preview(&room.id, level, -9.));
    assert!(after.manual_preview(&master.id, "study-gain", -9.).is_ok());
    let hold = before
        .dynamic_automation_to(&after, &target)
        .unwrap()
        .unwrap();
    assert_eq!(hold.curve, EngineCurve::Linear);
    assert_eq!(hold.points, [(0., 0.75), (1., 0.75)]);
    let redo = doc.replay(&change.inverse).unwrap();
    let undone = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(after.dynamic_automation_to(&undone, &target).unwrap(), None);
    doc.replay(&redo.inverse).unwrap();
    let redone = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        undone.dynamic_automation_to(&redone, &target).unwrap(),
        Some(hold)
    );
    edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: target.owner.clone(),
            id: target.parameter_id.clone(),
        },
    );
    let released = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        redone.dynamic_automation_to(&released, &target).unwrap(),
        None
    );
    assert!(released.dynamic_preview(&target.owner, &target.parameter_id, 0.1));
}

#[test]
fn previews_during_send_automation_do_not_silently_consume_committed_level_and_balance() {
    use blue_data::project::MixerPanControl;
    let (mut doc, plan, startup, target) =
        added_send(&PROJECT.replace("<mixer>", r#"<mixer panningEnabled="true">"#));
    assign(&mut doc, &target);
    let room = doc.mixer_snapshot().channels[1].id.clone();
    for (control, value, op) in [
        (
            None,
            -9.,
            MixerEdit::SetChannelLevel {
                target: room.clone(),
                level: -9.,
            },
        ),
        (
            Some(MixerPanControl::Position),
            0.75,
            MixerEdit::SetPanValue {
                target: room.clone(),
                control: MixerPanControl::Position,
                value: 0.75,
            },
        ),
    ] {
        let state = startup.installed_controls(&plan, &doc).unwrap();
        let id = doc.mixer_control_parameter_id(&room, control).unwrap();
        assert!(state.dynamic_preview(&room, id, value));
        mix(&mut doc, op);
        let after = startup.installed_controls(&plan, &doc).unwrap();
        let update = state.update_for_edit(&after, LiveEdit::Manual).unwrap();
        assert_eq!(update.deferred, Some(LiveControlError::Unsupported));
        assert!(update.values.is_empty());
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        assert!(
            after
                .update_for_edit(&after, LiveEdit::Manual)
                .unwrap()
                .deferred
                .is_none()
        );
    }
}

#[test]
fn retained_send_projection_can_release_without_restoring_stale_previews() {
    let (mut doc, plan, startup, target) = added_send(PROJECT);
    let before = startup.installed_controls(&plan, &doc).unwrap();
    let assignment = assign(&mut doc, &target);
    let active = startup.installed_controls(&plan, &doc).unwrap();
    assert!(
        before
            .retained_dynamic_automation_to(&active, &target)
            .is_err()
    );
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let change = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: target.owner.clone(),
            destination: master,
        },
    );
    let moved = startup.installed_controls(&plan, &doc).unwrap();
    doc.replay(&change.inverse).unwrap();
    let restored = startup.installed_controls(&plan, &doc).unwrap();
    let retained = moved.told(&restored);
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let id = doc.mixer_control_parameter_id(&room, None).unwrap();
    assert!(!retained.dynamic_preview(&room, id, -3.));
    doc.replay(&assignment.inverse).unwrap();
    let released = startup.installed_controls(&plan, &doc).unwrap();
    assert!(retained.dynamic_automation_to(&released, &target).is_err());
    assert_eq!(
        retained
            .retained_dynamic_automation_to(&released, &target)
            .unwrap(),
        None
    );
    let stale = released.clone().told(&released);
    assert!(
        retained
            .retained_dynamic_automation_to(&stale, &target)
            .is_err()
    );
}

#[test]
fn clipped_send_curve_keeps_the_score_tempo_step_and_first_point_beyond_the_cut() {
    let xml = PROJECT
        .replace(
            "<score>\n",
            r#"<score>
       <timeContext><tempoMap><enabled>true</enabled>
       <tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
       <tempoPoint beat="2" tempo="120"/></tempoMap></timeContext>"#,
        )
        .replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
        );
    let (mut doc, plan, startup, target) = added_send(&xml);
    assign(&mut doc, &target);
    let held = startup.installed_controls(&plan, &doc).unwrap();
    let change = edit(
        &mut doc,
        AutomationEdit::InsertPoint {
            owner: target.owner.clone(),
            id: target.parameter_id.clone(),
            index: 1,
            time: 4.,
            value: 0.25,
        },
    );
    let moving = startup.installed_controls(&plan, &doc).unwrap();
    let curve = held
        .dynamic_automation_to(&moving, &target)
        .unwrap()
        .unwrap();
    assert_eq!(curve.points, [(0., 0.625), (1., 0.5), (2., 0.25)]);
    doc.replay(&change.inverse).unwrap();
    let undone = startup.installed_controls(&plan, &doc).unwrap();
    let hold = moving
        .dynamic_automation_to(&undone, &target)
        .unwrap()
        .unwrap();
    assert_eq!(hold.points, [(0., 0.75), (1., 0.75)]);
}

#[test]
fn wrong_targets_disabled_sends_and_other_passes_cannot_take_the_lane() {
    let (mut doc, plan, startup, target) = added_send(PROJECT);
    let before = startup.installed_controls(&plan, &doc).unwrap();
    let other = doc.to_realtime_engine_plan().unwrap();
    let compiled = doc.prepare_dynamic_mixer_routing(&other).unwrap();
    let original = compiled.installed_controls(&other, &doc).unwrap();
    assign(&mut doc, &target);
    let after = startup.installed_controls(&plan, &doc).unwrap();
    let foreign = compiled.installed_controls(&other, &doc).unwrap();
    assert_eq!(
        before.dynamic_automation_to(&foreign, &target),
        Err(LiveControlError::StaleDocument)
    );
    assert_eq!(
        after.dynamic_automation_to(&before, &target),
        Err(LiveControlError::StaleDocument)
    );
    assert!(original.dynamic_automation_to(&foreign, &target).is_err());
    assert!(
        before
            .clone()
            .told(&after)
            .dynamic_automation_to(&after, &target)
            .is_err()
    );
    for wrong in [
        DynamicMixerTarget {
            owner: "another-project".into(),
            ..target.clone()
        },
        DynamicMixerTarget {
            parameter_id: "study-gain".into(),
            ..target.clone()
        },
        DynamicMixerTarget {
            kind: DynamicMixerKind::Pan,
            ..target.clone()
        },
        DynamicMixerTarget {
            amount: 0.2,
            ..target.clone()
        },
        DynamicMixerTarget {
            amount: f64::NAN,
            ..target.clone()
        },
        DynamicMixerTarget {
            incarnation: 1,
            ..target.clone()
        },
        DynamicMixerTarget {
            token: 0,
            ..target.clone()
        },
    ] {
        assert!(before.dynamic_automation_to(&after, &wrong).is_err());
    }
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.owner.clone(),
            enabled: false,
        },
    );
    let disabled = startup.installed_controls(&plan, &doc).unwrap();
    assert!(before.dynamic_automation_to(&disabled, &target).is_err());
}

fn panned_routes() -> (
    ProjectDocument,
    EnginePlan,
    LiveMixerRoutingStartup,
    DynamicMixerTarget,
    DynamicMixerTarget,
    DynamicMixerTarget,
) {
    use blue_data::project::MixerPanControl;
    let xml = PROJECT
        .replace("<mixer>", r#"<mixer panningEnabled="true">"#)
        .replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime></blueData>",
        );
    let (mut doc, plan, startup, send) = added_send(&xml);
    let room = doc.mixer_snapshot().channels[1].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -12.,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetPanValue {
            target: room,
            control: MixerPanControl::Position,
            value: 0.25,
        },
    );
    let owners = doc
        .live_mixer_routing_update(&startup)
        .unwrap()
        .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    let get = |kind| {
        owners
            .controls()
            .iter()
            .find(|t| t.kind == kind)
            .unwrap()
            .clone()
    };
    let level = get(DynamicMixerKind::Level);
    let pan = get(DynamicMixerKind::Pan);
    assert_eq!(level.token, pan.token);
    assert_eq!(level.incarnation, pan.incarnation);
    assert_eq!(level.owner, pan.owner);
    assert_ne!(level.parameter_id, pan.parameter_id);
    assert_eq!(send, get(DynamicMixerKind::Send));
    (doc, plan, startup, send, level, pan)
}

#[test]
fn independent_curves_share_the_pass_offset_but_release_only_their_own_control() {
    let (mut doc, plan, startup, send, level, pan) = panned_routes();
    let mut state = startup.installed_controls(&plan, &doc).unwrap();
    for (target, start, end, at_one) in [
        (&level, -12., 12., -6.),
        (&pan, 0.25, 0.75, 0.375),
        (&send, 0.75, 0.25, 0.625),
    ] {
        assert_eq!(target.amount, start);
        assert!(state.dynamic_preview(&target.owner, &target.parameter_id, end));
        assign(&mut doc, target);
        let held = startup.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            state
                .dynamic_automation_to(&held, target)
                .unwrap()
                .unwrap()
                .points,
            [(0., start), (1., start)]
        );
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        assert!(startup.live_state(&plan, &doc).is_err());
        assert!(!held.dynamic_preview(&target.owner, &target.parameter_id, end));
        edit(
            &mut doc,
            AutomationEdit::InsertPoint {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
                index: 1,
                time: 4.,
                value: end,
            },
        );
        state = startup.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            held.dynamic_automation_to(&state, target)
                .unwrap()
                .unwrap()
                .points,
            [(0., at_one), (3., end)]
        );
        assert_eq!(
            held.changed_automation_ids(&state).unwrap(),
            [target.parameter_id.clone()].into()
        );
    }
    let saved = doc.project().unwrap().save_xml();
    let reopened = load(&saved, "reopened");
    assert_eq!(reopened.project().unwrap().save_xml(), saved);
    let remove = edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: pan.owner.clone(),
            id: pan.parameter_id.clone(),
        },
    );
    let released = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(state.dynamic_automation_to(&released, &pan).unwrap(), None);
    assert!(released.dynamic_preview(&pan.owner, &pan.parameter_id, 0.5));
    for untouched in [&level, &send] {
        assert!(!released.dynamic_preview(&untouched.owner, &untouched.parameter_id, 0.5));
        assert!(state.dynamic_automation_to(&released, untouched).is_err());
    }
    let redo = doc.replay(&remove.inverse).unwrap();
    let restored = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        released
            .dynamic_automation_to(&restored, &pan)
            .unwrap()
            .unwrap()
            .points,
        [(0., 0.375), (3., 0.75)]
    );
    doc.replay(&redo.inverse).unwrap();
    let redone = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(restored.dynamic_automation_to(&redone, &pan).unwrap(), None);
}

#[test]
fn balance_rejects_inactive_fields_and_only_a_confirmed_owner_can_resume_after_refusal() {
    use blue_data::project::{MixerPanControl, MixerPanMode};
    let (mut doc, plan, startup, _, level, pan) = panned_routes();
    let before = startup.installed_controls(&plan, &doc).unwrap();
    let assigned = assign(&mut doc, &pan);
    let active = startup.installed_controls(&plan, &doc).unwrap();
    for wrong in [
        DynamicMixerTarget {
            kind: DynamicMixerKind::Level,
            ..pan.clone()
        },
        DynamicMixerTarget {
            parameter_id: level.parameter_id.clone(),
            ..pan.clone()
        },
        DynamicMixerTarget {
            amount: 0.5,
            ..pan.clone()
        },
        DynamicMixerTarget {
            token: 0,
            ..pan.clone()
        },
        DynamicMixerTarget {
            token: 1024,
            ..pan.clone()
        },
        DynamicMixerTarget {
            incarnation: 1,
            ..pan.clone()
        },
    ] {
        assert!(before.dynamic_automation_to(&active, &wrong).is_err());
    }
    assert!(
        before
            .retained_dynamic_automation_to(&active, &pan)
            .is_err()
    );
    let mode = mix(
        &mut doc,
        MixerEdit::SetPanMode {
            target: pan.owner.clone(),
            mode: MixerPanMode::DualPan,
        },
    );
    let declined = startup.installed_controls(&plan, &doc).unwrap();
    assert!(before.dynamic_automation_to(&declined, &pan).is_err());
    doc.replay(&mode.inverse).unwrap();
    let restored = startup.installed_controls(&plan, &doc).unwrap();
    let retained = declined.told(&restored);
    doc.replay(&assigned.inverse).unwrap();
    let released = startup.installed_controls(&plan, &doc).unwrap();
    assert!(retained.dynamic_automation_to(&released, &pan).is_err());
    assert_eq!(
        retained
            .retained_dynamic_automation_to(&released, &pan)
            .unwrap(),
        None
    );
    let width = DynamicMixerTarget {
        parameter_id: doc
            .mixer_control_parameter_id(&pan.owner, Some(MixerPanControl::Width))
            .unwrap()
            .to_owned(),
        amount: 1.,
        ..pan
    };
    assign(&mut doc, &width);
    let inactive = startup.installed_controls(&plan, &doc).unwrap();
    assert!(released.dynamic_automation_to(&inactive, &width).is_err());
    assert!(!inactive.dynamic_preview(&level.owner, &level.parameter_id, -2.));
}

#[test]
fn compiled_master_curve_keeps_its_writer_while_a_new_level_releases() {
    let (mut doc, plan, startup, send, level, pan) = panned_routes();
    let original = startup.installed_controls(&plan, &doc).unwrap();
    assign(&mut doc, &level);
    let held = startup.installed_controls(&plan, &doc).unwrap();
    assert!(
        original
            .dynamic_automation_to(&held, &level)
            .unwrap()
            .is_some()
    );

    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    edit(
        &mut doc,
        AutomationEdit::Assign {
            owner: master.clone(),
            id: "study-gain".into(),
            enable: true,
        },
    );
    let both = startup.installed_controls(&plan, &doc).unwrap();
    let updates = held.automation_updates_to(&both).unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].owner, master);
    assert_eq!(updates[0].parameter_id, "study-gain");
    assert!(updates[0].owned);
    let forged = DynamicMixerTarget {
        owner: master.clone(),
        parameter_id: "study-gain".into(),
        amount: -6.,
        ..level.clone()
    };
    assert!(held.dynamic_automation_to(&both, &forged).is_err());
    assert!(!both.dynamic_preview(&level.owner, &level.parameter_id, -3.));
    assert!(both.dynamic_preview(&pan.owner, &pan.parameter_id, 0.5));
    assert!(both.dynamic_preview(&send.owner, &send.parameter_id, 0.5));

    edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: level.owner.clone(),
            id: level.parameter_id.clone(),
        },
    );
    let released = startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(both.dynamic_automation_to(&released, &level).unwrap(), None);
    assert!(released.dynamic_preview(&level.owner, &level.parameter_id, -3.));
    assert!(released.manual_preview(&master, "study-gain", -3.).is_err());
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(startup.live_state(&plan, &doc).is_err());
}
