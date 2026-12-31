use super::*;

pub(super) fn reopened(tap: MixerTap) -> ProjectDocument {
    let mut doc = study();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap,
            destination: sub.id,
        },
    );
    let source = &doc.mixer_snapshot().channels[0];
    let target = source
        .pre
        .iter()
        .chain(&source.post)
        .next()
        .unwrap()
        .id
        .clone();
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.375,
        },
    );
    load(&doc.project().unwrap().save_xml())
}

#[test]
fn shared_saved_send_takes_project_beats_then_returns_to_its_manual_amount() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let mut doc = reopened(tap);
        let ordinary_plan = doc.to_realtime_engine_plan().unwrap();
        let ordinary = doc.prepare_dynamic_mixer_routing(&ordinary_plan).unwrap();
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let other = doc
            .prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap();
        let owners = shared.dynamic_owners().unwrap();
        let [send] = owners.controls() else {
            panic!("one saved Send")
        };
        assert_eq!(
            (send.token, send.incarnation, send.amount),
            (1024, 1, 0.375)
        );
        let before = shared.live_state(&plan, &doc).unwrap();
        let score_before = ordinary.live_state(&ordinary_plan, &doc).unwrap();
        assert!(before.dynamic_preview(&send.owner, &send.parameter_id, 0.25));
        assign(&mut doc, send);
        let held = shared.installed_controls(&plan, &doc).unwrap();
        let hold = before.dynamic_automation_to(&held, send).unwrap().unwrap();
        assert_eq!(hold.points, [(0., 0.375), (1., 0.375)]);
        assert!(before.automation_updates_to(&held).is_err());
        assert!(!held.dynamic_preview(&send.owner, &send.parameter_id, 0.875));
        assert!(shared.live_state(&plan, &doc).is_err());
        let foreign = other.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            before.dynamic_automation_to(&foreign, send),
            Err(LiveControlError::StaleDocument)
        );
        let score_after = ordinary.installed_controls(&ordinary_plan, &doc).unwrap();
        assert!(
            score_before
                .dynamic_automation_to(&score_after, send)
                .is_err()
        );
        assert!(
            ordinary
                .state_with_automation(&ordinary_plan, &doc)
                .is_err()
        );
        for wrong in [
            DynamicMixerTarget {
                kind: DynamicMixerKind::Level,
                ..send.clone()
            },
            DynamicMixerTarget {
                incarnation: 2,
                ..send.clone()
            },
            DynamicMixerTarget {
                token: 1025,
                incarnation: 2,
                ..send.clone()
            },
            DynamicMixerTarget {
                parameter_id: "study-gain".into(),
                ..send.clone()
            },
            DynamicMixerTarget {
                amount: 0.75,
                ..send.clone()
            },
        ] {
            assert!(before.dynamic_automation_to(&held, &wrong).is_err());
            assert!(held.enabled_dynamic_automation(&wrong).is_err());
        }
        edit(
            &mut doc,
            AutomationEdit::InsertPoint {
                owner: send.owner.clone(),
                id: send.parameter_id.clone(),
                index: 1,
                time: 4.,
                value: 0.75,
            },
        );
        let moving = shared.installed_controls(&plan, &doc).unwrap();
        let curve = held.dynamic_automation_to(&moving, send).unwrap().unwrap();
        assert_eq!(curve.points, [(0., 0.375), (4., 0.75)]);
        let saved = doc.project().unwrap().save_xml();
        assert!(
            load(&saved)
                .prepare_clips(false, Default::default())
                .is_err()
        );

        mix(
            &mut doc,
            MixerEdit::DuplicateSend {
                target: send.owner.clone(),
            },
        );
        let mut proposed = doc
            .shared_live_mixer_routing_with_automation(&shared, &plan)
            .unwrap();
        let next = proposed.resolve_dynamic(&owners, 8, 8).unwrap();
        assert_eq!(next.required_automation(), std::slice::from_ref(send));
        assert!(next.retains_automation_site(&owners, send));
        assert!(!next.retains_automation_site(&other.dynamic_owners().unwrap(), send));
        let copy = next
            .controls()
            .iter()
            .find(|t| t.owner != send.owner)
            .unwrap();
        let parallel = shared.shared_state_with_automation(&plan, &doc).unwrap();
        assert_eq!(parallel.enabled_dynamic_automation(send).unwrap(), curve);
        assert!(parallel.dynamic_preview(&copy.owner, &copy.parameter_id, 0.25));
        let release = edit(
            &mut doc,
            AutomationEdit::Remove {
                owner: send.owner.clone(),
                id: send.parameter_id.clone(),
            },
        );
        let manual = shared.installed_controls(&plan, &doc).unwrap();
        assert_eq!(parallel.dynamic_automation_to(&manual, send).unwrap(), None);
        assert!(manual.dynamic_preview(&send.owner, &send.parameter_id, 0.25));
        let graph = doc.live_mixer_routing_update(&shared).unwrap();
        assert_eq!(graph.graph().sends[0].amount, 0.375);
        let redo = doc.replay(&release.inverse).unwrap();
        let restored = shared.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            manual.dynamic_automation_to(&restored, send).unwrap(),
            Some(curve)
        );
        doc.replay(&redo.inverse).unwrap();
        let released = shared.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            restored.dynamic_automation_to(&released, send).unwrap(),
            None
        );
    }
}

#[test]
fn a_saved_send_cannot_lend_automation_to_a_changed_attachment_or_returned_token() {
    let mut doc = reopened(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let shared = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let owners = shared.dynamic_owners().unwrap();
    let send = &owners.controls()[0];
    let before = shared.installed_controls(&plan, &doc).unwrap();
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    for change in [
        MixerEdit::MoveEntry {
            target: send.owner.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::SetSendDestination {
            target: send.owner.clone(),
            destination: master,
        },
        MixerEdit::SetEntryEnabled {
            target: send.owner.clone(),
            enabled: false,
        },
    ] {
        let mut altered = doc.clone();
        assign(&mut altered, send);
        mix(&mut altered, change);
        let rejected = shared.installed_controls(&plan, &altered).unwrap();
        assert!(before.dynamic_automation_to(&rejected, send).is_err());
        assert!(
            altered
                .shared_live_mixer_routing_with_automation(&shared, &plan)
                .is_err()
        );
    }
    let remove = mix(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: send.owner.clone(),
        },
    );
    let gone = doc
        .live_mixer_routing_update(&shared)
        .unwrap()
        .resolve_dynamic(&owners, 8, 8)
        .unwrap();
    doc.replay(&remove.inverse).unwrap();
    let back = doc
        .live_mixer_routing_update(&shared)
        .unwrap()
        .resolve_dynamic(&gone, 8, 8)
        .unwrap();
    let revived = &back.controls()[0];
    assert_eq!(revived.token, send.token);
    assert_ne!(revived.incarnation, send.incarnation);
    let returned = shared.installed_controls(&plan, &doc).unwrap();
    assign(&mut doc, revived);
    let after = shared.installed_controls(&plan, &doc).unwrap();
    assert!(returned.dynamic_automation_to(&after, revived).is_err());
    assert!(
        doc.shared_live_mixer_routing_with_automation(&shared, &plan)
            .unwrap()
            .resolve_dynamic(&back, 8, 8)
            .is_err()
    );
}

#[test]
fn a_confirmed_manual_change_replaces_the_startup_amount_before_assignment() {
    let mut doc = reopened(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let initial = shared.dynamic_owners().unwrap();
    let original = &initial.controls()[0];
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: original.owner.clone(),
            amount: 0.625,
        },
    );
    let current = doc
        .live_mixer_routing_update(&shared)
        .unwrap()
        .resolve_dynamic(&initial, 8, 8)
        .unwrap();
    let updated = &current.controls()[0];
    assert_eq!(updated.amount, 0.625);
    let before = shared.installed_controls(&plan, &doc).unwrap();
    let change = assign(&mut doc, updated);
    let active = shared.installed_controls(&plan, &doc).unwrap();
    assert!(before.dynamic_automation_to(&active, original).is_err());
    assert!(
        before
            .dynamic_automation_to(&active, updated)
            .unwrap()
            .is_some()
    );
    doc.replay(&change.inverse).unwrap();
    let released = shared.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        active.dynamic_automation_to(&released, updated).unwrap(),
        None
    );
    assert_eq!(
        doc.live_mixer_routing_update(&shared)
            .unwrap()
            .graph()
            .sends[0]
            .amount,
        0.625
    );
}

#[test]
fn retained_saved_send_can_release_after_a_deferred_addition_without_restoring_previews() {
    let mut doc = reopened(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let other = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let owners = shared.dynamic_owners().unwrap();
    let send = &owners.controls()[0];
    let before = shared.installed_controls(&plan, &doc).unwrap();
    assign(&mut doc, send);
    let active = shared.installed_controls(&plan, &doc).unwrap();
    assert!(
        before
            .retained_dynamic_automation_to(&active, send)
            .is_err()
    );
    let retained = active.clone().told(&active);
    mix(&mut doc, MixerEdit::AddSubchannel {});
    edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: send.owner.clone(),
            id: send.parameter_id.clone(),
        },
    );
    let released = shared.installed_controls(&plan, &doc).unwrap();
    assert!(retained.dynamic_automation_to(&released, send).is_err());
    assert_eq!(
        retained
            .retained_dynamic_automation_to(&released, send)
            .unwrap(),
        None
    );
    assert!(!retained.dynamic_preview(&send.owner, &send.parameter_id, 0.5));
    assert!(released.dynamic_preview(&send.owner, &send.parameter_id, 0.5));
    let stale = released.clone().told(&released);
    assert!(
        retained
            .retained_dynamic_automation_to(&stale, send)
            .is_err()
    );
    let foreign = other.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        retained.retained_dynamic_automation_to(&foreign, send),
        Err(LiveControlError::StaleDocument)
    );
    for wrong in [
        DynamicMixerTarget {
            token: send.token + 1,
            ..send.clone()
        },
        DynamicMixerTarget {
            incarnation: send.incarnation + 1,
            ..send.clone()
        },
    ] {
        assert!(
            retained
                .retained_dynamic_automation_to(&released, &wrong)
                .is_err()
        );
    }
}
