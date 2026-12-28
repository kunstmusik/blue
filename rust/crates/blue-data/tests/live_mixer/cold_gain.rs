//! A pasted control is a new owner. It must never claim a startup writer.
use super::*;
use blue_data::project::{AutomationEdit, BsbEdit, EffectTransfer};

fn empty(xml: &str) -> (ProjectDocument, EffectTransfer) {
    let mut doc = load(xml, "cold-gain");
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    let target = master.post[0].id.clone();
    let copy = doc.copy_effect(&target).unwrap();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    (doc, copy)
}

fn paste(doc: &mut ProjectDocument, effect: EffectTransfer) -> ProjectChange {
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    )
}

fn set(doc: &mut ProjectDocument, target: &str, value: f64) -> ProjectChange {
    let widget = doc.effect_snapshot(target).unwrap().interface.widgets[1]
        .id
        .clone();
    edit(
        doc,
        MixerEdit::EditEffect {
            target: target.into(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue { widget, value },
            }],
        },
    )
}

#[test]
fn only_the_enabled_manual_gain_projects_a_bounded_preview_and_restore_value() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let candidate = doc.live_mixer_routing_update(&cold).unwrap();
    let key = &candidate.effect().processors[0].key;
    let (binding, fixed) = candidate.cold_manual_gain().unwrap();
    let id = binding.parameter_id();
    let state = cold.installed_controls(&plan, &doc).unwrap();
    for value in [0.0, 0.5, 1.0] {
        assert_eq!(
            state.manual_gain_preview(key, id, value),
            Some((binding, fixed))
        );
    }
    for value in [-0.01, 1.01, f64::INFINITY, f64::NAN] {
        assert!(state.manual_gain_preview(key, id, value).is_none());
    }
    assert!(state.manual_gain_preview("other", id, 0.5).is_none());
    assert!(state.manual_gain_preview(key, "other", 0.5).is_none());
    set(&mut doc, key, 0.25);
    let changed = cold.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        changed.manual_gain_preview(key, id, 0.5),
        Some((binding, 0.25))
    );
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    let bypassed = cold.installed_controls(&plan, &doc).unwrap();
    assert!(bypassed.manual_gain_preview(key, id, 0.5).is_none());
    assert_eq!(
        state.manual_gain_preview(key, id, 0.5),
        Some((binding, fixed))
    );
}

#[test]
fn the_routing_receipt_owns_the_knob_but_its_value_is_not_a_definition() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let startup = cold.dynamic_owners().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert!(startup.cold_manual_gain().is_none());
    let insert = paste(&mut doc, copy);
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    let mut candidate = doc.live_mixer_routing_update(&cold).unwrap();
    let processor = gain(candidate.effect().clone());
    let binding = processor.binding.as_ref().unwrap();
    let id = binding.parameter_id();
    assert_ne!(id, "master-post-gain");
    assert!(processor.cold_definition().is_none());
    assert_eq!(candidate.cold_manual_gain(), Some((binding, 0.75)));
    assert!(candidate.cold_private_gain_owner().is_none());
    assert_eq!(
        candidate.cold_placements(),
        [(processor.key.clone(), cold.post_site, 0)]
    );
    let initial = candidate.resolve_dynamic(&startup, 16, 16).unwrap();
    assert_eq!(initial.cold_manual_gain(), Some((binding, 0.75)));
    let before = cold.installed_controls(&plan, &doc).unwrap();
    assert!(before.manual_preview(&processor.key, id, 0.5).is_err());
    assert!(!before.dynamic_preview(&processor.key, id, 0.5));

    let changed = set(&mut doc, &processor.key, 0.25);
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(next.effect(), candidate.effect());
    assert_eq!(next.cold_manual_gain(), Some((binding, 0.25)));
    assert!(!initial.matches_cold_inserts(&next));
    let mut gate = doc.live_mixer_routing_gates(&cold).unwrap();
    assert!(gate.cold_manual_gain().is_none());
    assert!(gate.resolve_dynamic(&initial, 16, 16).is_err());
    let after = cold.installed_controls(&plan, &doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert!(update.deferred.is_none() && update.values.is_empty());
    let heard = next.resolve_dynamic(&initial, 16, 16).unwrap();
    assert_eq!(heard.cold_manual_gain(), Some((binding, 0.25)));
    assert_eq!(initial.cold_manual_gain(), Some((binding, 0.75)));

    doc.replay(&changed.inverse).unwrap();
    let mut undo = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(undo.cold_manual_gain(), Some((binding, 0.75)));
    let restored = undo.resolve_dynamic(&heard, 16, 16).unwrap();
    let redo = doc.replay(&insert.inverse).unwrap();
    let mut remove = doc.live_mixer_routing_update(&cold).unwrap();
    let vacant = remove.resolve_dynamic(&restored, 16, 16).unwrap();
    assert!(vacant.cold_manual_gain().is_none());
    doc.replay(&redo.inverse).unwrap();
    let mut replay = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(
        replay
            .resolve_dynamic(&vacant, 16, 16)
            .unwrap()
            .cold_manual_gain(),
        Some((binding, 0.75))
    );

    // A replay of the project compiles a real writer instead.
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    let warm = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    assert!(
        doc.live_mixer_routing_update(&warm)
            .unwrap()
            .cold_manual_gain()
            .is_none()
    );
    assert!(
        warm.installed_controls(&plan, &doc)
            .unwrap()
            .manual_preview(&processor.key, id, 0.5)
            .is_ok()
    );
}

#[test]
fn the_same_name_and_value_cannot_replace_a_confirmed_owner() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let initial = cold.dynamic_owners().unwrap();
    paste(&mut doc, copy.clone());
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first.resolve_dynamic(&initial, 16, 16).unwrap();
    let target = first.effect().processors[0].key.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    let mut removal = doc.live_mixer_routing_update(&cold).unwrap();
    paste(&mut doc, copy);
    let mut replacement = doc.live_mixer_routing_update(&cold).unwrap();
    assert_ne!(replacement.cold_manual_gain(), installed.cold_manual_gain());
    let target = replacement.effect().processors[0].key.clone();
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let mut unrelated = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(!unrelated.hold_bypassed_gain(&installed));
    assert!(unrelated.resolve_dynamic(&installed, 16, 16).is_err());
    doc.replay(&bypass.inverse).unwrap();
    replacement = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(replacement.resolve_dynamic(&installed, 16, 16).is_err());
    assert!(!replacement.dynamic_routes_resolved());
    let empty = removal.resolve_dynamic(&installed, 16, 16).unwrap();
    let next = replacement.resolve_dynamic(&empty, 16, 16).unwrap();
    assert_eq!(next.cold_manual_gain(), replacement.cold_manual_gain());
}

#[test]
fn wrong_site_extra_effect_automation_and_untrusted_definitions_fail_closed() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let candidate = doc.live_mixer_routing_update(&cold).unwrap();
    let target = &candidate.effect().processors[0].key;
    for change in [
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Gain".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 * <gain>\naout2 = ain2 * <gain>\nprints \"extra\"".into(),
                comments: String::new(),
            }],
        },
    ] {
        let applied = edit(&mut doc, change);
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&applied.inverse).unwrap();
    }
    let extra = add(&mut doc, MixerTap::Pre, GAIN);
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    doc.replay(&extra.inverse).unwrap();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: target.clone(),
            id: candidate
                .cold_manual_gain()
                .unwrap()
                .0
                .parameter_id()
                .to_owned(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    assert!(
        doc.live_mixer_routing_with_automation(&cold, &plan)
            .is_err()
    );
}

#[test]
fn neither_a_wider_domain_nor_an_existing_channel_writer_can_claim_a_private_port() {
    let xml = manual_gain_study();
    for input in [
        xml.replace("<maximum>1</maximum>", "<maximum>2</maximum>")
            .replace(r#"max="1" value="0.75""#, r#"max="2" value="0.75""#),
        xml.replace("aTone poscil", "chnset 0.5, \"arbitrary\"\naTone poscil"),
    ] {
        let (mut doc, copy) = empty(&input);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
        paste(&mut doc, copy);
        assert!(doc.live_mixer_routing_update(&cold).is_err());
    }
}

#[test]
fn recreating_the_same_knob_and_parameter_on_the_same_entry_requires_retirement() {
    use blue_data::project::BsbWidgetType;
    const ID: &str = "bsb-design-replacement-parameter-0";
    let xml = manual_gain_study()
        .replace("master-post-gain", ID)
        .replace("post-knob", "replacement");
    let mut doc = load(&xml, "recreated-control");
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let cold = doc
        .prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    doc.replay(&removed.inverse).unwrap();
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let widget = |edit| EffectEdit::Widget { edit };
    let definition = |code: &str| EffectEdit::Definition {
        name: "Gain".into(),
        inputs: 2,
        outputs: 2,
        modern: false,
        code: code.into(),
        comments: String::new(),
    };
    for edits in [
        vec![
            definition("aout1 = ain1 * 0.75\naout2 = ain2 * 0.75"),
            widget(BsbEdit::RemoveWidgets {
                widgets: vec!["replacement".into()],
            }),
        ],
        vec![
            widget(BsbEdit::AddWidget {
                parent: None,
                widget: "replacement".into(),
                kind: BsbWidgetType::Knob,
                x: 12,
                y: 36,
            }),
            widget(BsbEdit::RenameWidget {
                widget: "replacement".into(),
                name: "gain".into(),
            }),
            definition("aout1 = ain1 * <gain>\naout2 = ain2 * <gain>"),
        ],
    ] {
        edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits,
            },
        );
    }
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    let (old, _) = installed.cold_manual_gain().unwrap();
    let (new, _) = next.cold_manual_gain().unwrap();
    assert_eq!(old.parameter_id(), ID);
    assert_eq!(new.parameter_id(), ID);
    assert_ne!(old, new);
    assert_eq!(next.effect().processors[0].key, target);
    assert!(next.resolve_dynamic(&installed, 16, 16).is_err());
}

#[test]
fn a_held_disabled_paste_cannot_be_rebased_into_an_installed_owner_removal() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let vacant = cold.dynamic_owners().unwrap();
    paste(&mut doc, copy);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first.resolve_dynamic(&vacant, 16, 16).unwrap();
    let target = first.effect().processors[0].key.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let mut pending = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(pending.hold_bypassed_gain(&vacant));
    assert!(pending.resolve_dynamic(&installed, 16, 16).is_err());
    assert!(!pending.dynamic_routes_resolved());
    let confirmed = pending.resolve_dynamic(&vacant, 16, 16).unwrap();
    assert!(confirmed.cold_manual_gain().is_none());

    let mut bypass = doc.live_mixer_routing_update(&cold).unwrap();
    let muted = bypass.resolve_dynamic(&installed, 16, 16).unwrap();
    set(&mut doc, &target, 0.25);
    let mut held = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(held.hold_bypassed_gain(&muted));
    assert_eq!(held.cold_manual_gain(), muted.cold_manual_gain());
    assert!(held.resolve_dynamic(&installed, 16, 16).is_err());
    assert!(held.resolve_dynamic(&muted, 16, 16).is_ok());

    let source = doc.mixer_snapshot().channels[0].id.clone();
    let switch = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    edit(&mut doc, switch(true));
    let mut close = doc.live_mixer_routing_gates(&cold).unwrap();
    let closed = close.resolve_dynamic(&muted, 16, 16).unwrap();
    edit(&mut doc, switch(false));
    let mut open = doc.live_mixer_routing_gates(&cold).unwrap();
    let mut limited = open.clone();
    limited.restrict_gate_openings();
    assert!(limited.resolve_dynamic(&closed, 16, 16).is_err());
    let reopened = open.resolve_dynamic(&closed, 16, 16).unwrap();
    assert_eq!(reopened.cold_manual_gain(), muted.cold_manual_gain());
}
