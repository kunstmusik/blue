use super::*;

// Electron's live-routing-controls.integration.test.ts uses 0.75 as the
// stored amount and 0.5 as the sounding value. Here the Send and its
// automation are installed during playback, after the launcher is bound.
#[test]
fn manual_duplicate_keeps_the_confirmed_send_curve_through_amount_history() {
    let mut doc = study();
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let (initial, _) = expand(&mut doc, &shared);
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: initial.owner.clone(),
            amount: 0.75,
        },
    );
    let installed = doc
        .live_mixer_routing_update(&shared)
        .unwrap()
        .resolve_dynamic(&shared.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    let original = installed
        .controls()
        .iter()
        .find(|c| c.owner == initial.owner)
        .unwrap();
    assert_eq!(original.amount, 0.75);
    let manual = shared.installed_controls(&plan, &doc).unwrap();
    assign(&mut doc, original);
    let point = |value| AutomationEdit::MovePoint {
        owner: original.owner.clone(),
        id: original.parameter_id.clone(),
        index: 0,
        time: 0.,
        value,
    };
    edit(&mut doc, point(0.5));
    let active = shared.installed_controls(&plan, &doc).unwrap();
    let curve = manual
        .dynamic_automation_to(&active, original)
        .unwrap()
        .unwrap();
    assert_eq!(curve.points, [(0., 0.5), (1., 0.5)]);
    // A new launcher still cannot acquire this saved Score automation.
    let saved = doc.project().unwrap().save_xml();
    let refusal = load(&saved)
        .prepare_clips(false, Default::default())
        .unwrap_err();
    assert_eq!(refusal.path, "/blueData/clips");
    assert_eq!(
        refusal.message,
        "Clip playback does not run Score automation. Turn automation off or use Score playback."
    );

    mix(
        &mut doc,
        MixerEdit::DuplicateSend {
            target: original.owner.clone(),
        },
    );
    let duplicate_state = doc.history_state();
    let copy = &doc.mixer_snapshot().channels[0].post[1];
    let parameter = &copy.send.as_ref().unwrap().parameter_id;
    assert_ne!(copy.id, original.owner);
    assert_ne!(parameter, &original.parameter_id);
    let proposal = |doc: &ProjectDocument| {
        doc.shared_live_mixer_routing_with_automation(&shared, &plan)
            .unwrap()
    };
    let project = |doc: &ProjectDocument, previous: &LiveMixerRoutingOwners, amount: f64| {
        let entries = &doc.mixer_snapshot().channels[0].post;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, original.owner);
        assert_eq!(entries[1].id, copy.id);
        let old = entries[0].send.as_ref().unwrap();
        let new = entries[1].send.as_ref().unwrap();
        assert_eq!(old.parameter_id, original.parameter_id);
        assert_eq!(&new.parameter_id, parameter);
        assert_eq!(old.destination, new.destination);
        assert!(old.amount_automated && !new.amount_automated);
        assert_eq!((old.amount, new.amount), (0.75, amount));

        assert!(doc.live_mixer_routing_update(&shared).is_err());
        let mut candidate = proposal(doc);
        let next = candidate.resolve_dynamic(previous, 8, 8).unwrap();
        assert_eq!(next.required_automation(), std::slice::from_ref(original));
        assert!(next.retains_automation_site(previous, original));
        let sibling = next.controls().iter().find(|t| t.owner == copy.id).unwrap();
        assert_eq!(&sibling.parameter_id, parameter);
        assert_eq!(sibling.amount, amount);
        assert_ne!(sibling.token, original.token);
        if let Some(prior) = previous.controls().iter().find(|t| t.owner == copy.id) {
            assert_eq!(
                (sibling.token, sibling.incarnation),
                (prior.token, prior.incarnation)
            );
        }
        assert_eq!(candidate.graph().chains[1], [original.token, sibling.token]);
        let state = shared.shared_state_with_automation(&plan, doc).unwrap();
        assert_eq!(state.enabled_dynamic_automation(original).unwrap(), curve);
        assert!(state.enabled_dynamic_automation(sibling).is_err());
        assert!(state.dynamic_preview(&copy.id, parameter, 0.375));
        assert!(!state.dynamic_preview(&original.owner, &original.parameter_id, 0.375));
        assert!(!state.dynamic_preview(&copy.id, &original.parameter_id, 0.375));
        assert!(active.changed_automation_ids(&state).unwrap().is_empty());
        next
    };
    let copied = project(&doc, &installed, 0.75);
    let mut stale = proposal(&doc);
    let edit_amount = mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: copy.id.clone(),
            amount: 0.25,
        },
    );
    let adjusted_state = doc.history_state();
    let adjusted = project(&doc, &copied, 0.25);
    assert!(stale.resolve_dynamic(&adjusted, 8, 8).is_err());
    let mut before_undo = proposal(&doc);
    let mut before_round_trip = proposal(&doc);
    let redo = doc.replay(&edit_amount.inverse).unwrap();
    assert_eq!(doc.history_state(), duplicate_state);
    let undone = project(&doc, &adjusted, 0.75);
    assert!(before_undo.resolve_dynamic(&undone, 8, 8).is_err());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), adjusted_state);
    let restored = project(&doc, &undone, 0.25);
    // Redo restores the same amount and history state, but not the old receipt.
    assert!(before_round_trip.resolve_dynamic(&restored, 8, 8).is_err());

    let before = shared.installed_controls(&plan, &doc).unwrap();
    edit(&mut doc, point(0.125));
    let after = shared.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        before.changed_automation_ids(&after).unwrap(),
        std::collections::BTreeSet::from([original.parameter_id.clone()])
    );
    let changed = before
        .dynamic_automation_to(&after, original)
        .unwrap()
        .unwrap();
    assert_eq!(changed.points, [(0., 0.125), (1., 0.125)]);
    let updated = proposal(&doc).resolve_dynamic(&restored, 8, 8).unwrap();
    assert!(updated.retains_automation_site(&restored, original));
    assert_eq!(updated.controls(), restored.controls());
    assert_eq!(
        updated.required_automation(),
        std::slice::from_ref(original)
    );
    assert_eq!(after.enabled_dynamic_automation(original).unwrap(), changed);
}
