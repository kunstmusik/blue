//! A pasted control is a new owner. It must never claim a startup writer.
mod automation;
mod selector;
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
    set_knob(doc, target, 1, value)
}

fn set_knob(doc: &mut ProjectDocument, target: &str, index: usize, value: f64) -> ProjectChange {
    let widget = doc.effect_snapshot(target).unwrap().interface.widgets[index]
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
fn extra_effect_automation_and_untrusted_definitions_fail_closed() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let candidate = doc.live_mixer_routing_update(&cold).unwrap();
    let target = &candidate.effect().processors[0].key;
    let change = MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code: "aout1 = ain1 * <gain>\naout2 = ain2 * <gain>\nprints \"extra\"".into(),
            comments: String::new(),
        }],
    };
    let applied = edit(&mut doc, change);
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    doc.replay(&applied.inverse).unwrap();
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

#[test]
fn same_name_gains_keep_their_own_values_and_previews_across_duplicate_paste_and_history() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy.clone());
    let mut single = doc.live_mixer_routing_update(&cold).unwrap();
    let initial = single
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let first = single.effect().processors[0].key.clone();
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let mut pair = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = pair.resolve_dynamic(&initial, 16, 16).unwrap();
    let gains = installed.cold_manual_gains();
    let [(a, left, _), (b, right, _)] = gains[..] else {
        panic!("expected two gains")
    };
    assert_eq!(a, first);
    assert_ne!(a, b);
    assert_ne!(left.parameter_id(), right.parameter_id());
    let source = doc.effect_snapshot(a).unwrap();
    let duplicate = doc.effect_snapshot(b).unwrap();
    assert_eq!(source.name, duplicate.name);
    assert_ne!(
        source.interface.widgets[1].id,
        duplicate.interface.widgets[1].id
    );
    assert_eq!(pair.cold_manual_gains(), gains);
    assert!(pair.cold_manual_gain().is_none() && installed.cold_manual_gain().is_none());
    let before = cold.installed_controls(&plan, &doc).unwrap();
    set(&mut doc, a, 0.125);
    let changed = set(&mut doc, b, 0.5);
    let after = cold.installed_controls(&plan, &doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert!(update.values.is_empty() && update.deferred.is_none());
    for (key, binding, fixed, other) in [(a, left, 0.125, right), (b, right, 0.5, left)] {
        assert_eq!(
            after.manual_gain_preview(key, binding.parameter_id(), 0.3),
            Some((binding, fixed))
        );
        assert!(
            after
                .manual_gain_preview(key, other.parameter_id(), 0.3)
                .is_none()
        );
        assert!(
            after
                .manual_preview(key, binding.parameter_id(), 0.3)
                .is_err()
        );
    }
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(next.effect(), pair.effect());
    assert!(!installed.matches_cold_inserts(&next));
    let heard = next.resolve_dynamic(&installed, 16, 16).unwrap();
    assert_eq!(
        heard.cold_manual_gains(),
        [(a, left, 0.125), (b, right, 0.5)]
    );
    doc.replay(&changed.inverse).unwrap();
    let undone = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&heard, 16, 16)
        .unwrap();
    assert_eq!(
        undone.cold_manual_gains(),
        [(a, left, 0.125), (b, right, 0.75)]
    );
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target: a.into() });
    let remaining = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&undone, 16, 16)
        .unwrap();
    assert_eq!(remaining.cold_manual_gain(), Some((right, 0.75)));
    doc.replay(&removal.inverse).unwrap();
    let restored = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&remaining, 16, 16)
        .unwrap();
    assert_eq!(restored.cold_manual_gains(), undone.cold_manual_gains());
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: b.into(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let moved = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&restored, 16, 16)
        .unwrap();
    assert_eq!(
        moved.cold_manual_gains(),
        [(b, right, 0.75), (a, left, 0.125)]
    );
    for _ in 0..4 {
        paste(&mut doc, copy.clone());
    }
    let bank = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&moved, 16, 16)
        .unwrap();
    let gains = bank.cold_manual_gains();
    assert_eq!(gains.len(), 6);
    let mut ids = std::collections::HashSet::new();
    for (key, gain, _) in gains {
        assert!(ids.insert(gain.parameter_id()));
        assert_eq!(doc.effect_snapshot(key).unwrap().name, source.name);
    }
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: a.into(),
            id: left.parameter_id().into(),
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
fn bypass_defers_only_the_disabled_owners_and_never_masks_a_replacement() {
    let (mut doc, copy) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy.clone());
    paste(&mut doc, copy.clone());
    let pair = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let gains = pair.cold_manual_gains();
    let [(a, left, _), (b, right, _)] = gains[..] else {
        panic!("expected two gains")
    };
    let enable = |target: &str, enabled| MixerEdit::SetEntryEnabled {
        target: target.into(),
        enabled,
    };
    edit(&mut doc, enable(a, false));
    let muted = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&pair, 16, 16)
        .unwrap();
    set(&mut doc, a, 0.25);
    set(&mut doc, b, 0.5);
    paste(&mut doc, copy.clone());
    let third = doc
        .mixer_snapshot()
        .channels
        .pop()
        .unwrap()
        .post
        .into_iter()
        .find(|entry| entry.id != a && entry.id != b)
        .unwrap()
        .id;
    edit(&mut doc, enable(&third, false));
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    assert!(
        controls
            .manual_gain_preview(a, left.parameter_id(), 0.3)
            .is_none()
    );
    assert_eq!(
        controls.manual_gain_preview(b, right.parameter_id(), 0.3),
        Some((right, 0.5))
    );
    let mut gates = doc.live_mixer_routing_gates(&cold).unwrap();
    assert!(gates.cold_manual_gains().is_empty());
    assert!(gates.resolve_dynamic(&muted, 16, 16).is_err());
    let mut pending = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(pending.hold_bypassed_gain(&muted));
    assert!(!pending.hold_bypassed_gain(&muted));
    assert_eq!(pending.effect().processors.len(), 2);
    assert_eq!(
        pending.cold_manual_gains(),
        [(a, left, 0.75), (b, right, 0.5)]
    );
    assert!(pending.resolve_dynamic(&pair, 16, 16).is_err());
    let heard = pending.resolve_dynamic(&muted, 16, 16).unwrap();
    assert_eq!(heard.cold_manual_gains(), pending.cold_manual_gains());
    let gated = doc
        .live_mixer_routing_gates(&cold)
        .unwrap()
        .resolve_dynamic(&heard, 16, 16)
        .unwrap();
    assert_eq!(gated.cold_manual_gains(), heard.cold_manual_gains());
    edit(&mut doc, enable(a, true));
    edit(&mut doc, enable(&third, true));
    let mut active = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(!active.hold_bypassed_gain(&gated));
    let all = active.resolve_dynamic(&gated, 16, 16).unwrap();
    assert!(all.cold_manual_gains().contains(&(a, left, 0.25)));
    assert_eq!(all.cold_manual_gains().len(), 3);
    edit(&mut doc, MixerEdit::RemoveEntry { target: b.into() });
    paste(&mut doc, copy);
    let mut replacement = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(replacement.resolve_dynamic(&all, 16, 16).is_err());
    let key = replacement
        .effect()
        .processors
        .iter()
        .find(|p| p.key != a && p.key != third)
        .unwrap()
        .key
        .clone();
    edit(&mut doc, enable(&key, false));
    let mut replacement = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(!replacement.hold_bypassed_gain(&all));
    assert!(replacement.resolve_dynamic(&all, 16, 16).is_err());
    add(&mut doc, MixerTap::Post, GAIN);
    assert!(doc.live_mixer_routing_update(&cold).is_err());
}

const STEREO: &str = include_str!("../../../../fixtures/mixer-stereo-gain.blue");

#[test]
fn stereo_ports_follow_the_code_and_hold_both_committed_values_during_bypass() {
    let startup = load(STEREO, "startup-pair");
    let stock = startup.to_realtime_engine_plan().unwrap();
    assert!(startup.prepare_live_mixer_startup(&stock).is_err());
    assert!(startup.prepare_cold_mixer_routing(&stock).is_err());

    let (mut doc, copy) = empty(STEREO);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    assert_eq!(first.effect().processors.len(), 1);
    assert!(first.cold_manual_gain().is_none() && installed.cold_manual_gain().is_none());
    let gains = installed.cold_manual_gains();
    let [(key, left, 0.75), (other, right, 0.25)] = gains[..] else {
        panic!("expected independent left and right knobs")
    };
    assert_eq!(key, other);
    assert_ne!(left.parameter_id(), right.parameter_id());
    let ports = first.effect().processors[0].manual_bindings();
    assert_eq!(ports, &[left.clone(), right.clone()]);
    assert_eq!(
        installed.cold_manual_processors(),
        [(key, ports, &[0.75, 0.25][..])]
    );

    let before = cold.installed_controls(&plan, &doc).unwrap();
    let change = set_knob(&mut doc, key, 2, 0.5);
    let after = cold.installed_controls(&plan, &doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert!(update.values.is_empty() && update.deferred.is_none());
    for (port, value) in [(left, 0.75), (right, 0.5)] {
        assert_eq!(
            after.manual_gain_preview(key, port.parameter_id(), 0.4),
            Some((port, value))
        );
    }
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(first.effect(), next.effect());
    let heard = next.resolve_dynamic(&installed, 16, 16).unwrap();
    assert_eq!(
        heard.cold_manual_gains(),
        [(key, left, 0.75), (key, right, 0.5)]
    );
    doc.replay(&change.inverse).unwrap();
    let mut restored = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(
        restored
            .resolve_dynamic(&heard, 16, 16)
            .unwrap()
            .cold_manual_gains(),
        gains
    );

    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: key.into(),
        enabled,
    };
    edit(&mut doc, switch(false));
    let muted = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&installed, 16, 16)
        .unwrap();
    set(&mut doc, key, 0.125);
    set_knob(&mut doc, key, 2, 0.875);
    let mut held = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(held.hold_bypassed_gain(&muted));
    assert_eq!(held.cold_manual_gains(), gains);
    let pending = held.resolve_dynamic(&muted, 16, 16).unwrap();
    edit(&mut doc, switch(true));
    let mut open = doc.live_mixer_routing_update(&cold).unwrap();
    let active = open.resolve_dynamic(&pending, 16, 16).unwrap();
    assert_eq!(
        active.cold_manual_gains(),
        [(key, left, 0.125), (key, right, 0.875)]
    );
}

#[test]
fn a_stereo_gain_requires_two_distinct_exact_lanes_and_preserves_the_ordered_pair() {
    let (mut doc, copy) = empty(STEREO);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let target = first.effect().processors[0].key.clone();
    let definition = |code: &str| MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code: code.into(),
            comments: String::new(),
        }],
    };
    for code in [
        "aout1 = ain1 * <gain>\naout2 = ain2 * <gain>",
        "aout1 = ain1 * <gain>\naout2 = ain1 * <rightGain>",
        "aout1 = ain1 * <gain>\naout2 = ain2 * <rightGain> + 0.1",
        "aout1 = ain1 * <gain>\naout2 = ain2 * <rightGain>\nprints \"extra\"",
    ] {
        let change = edit(&mut doc, definition(code));
        assert!(doc.live_mixer_routing_update(&cold).is_err(), "{code}");
        doc.replay(&change.inverse).unwrap();
    }
    edit(
        &mut doc,
        definition("aout1 = ain1 * <rightGain>\naout2 = ain2 * <gain>"),
    );
    let mut swapped = doc.live_mixer_routing_update(&cold).unwrap();
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    for (owner, gain, _) in installed.cold_manual_gains() {
        let (port, _) = controls
            .manual_gain_preview(owner, gain.parameter_id(), 0.2)
            .unwrap();
        assert_ne!(port, gain);
    }
    assert_ne!(first.effect(), swapped.effect());
    assert!(swapped.resolve_dynamic(&installed, 16, 16).is_err());
}

#[test]
fn a_bad_right_port_refuses_the_entire_processor() {
    let xml = STEREO
        .replace(
            "<maximum>1</maximum><value>0.25",
            "<maximum>2</maximum><value>0.25",
        )
        .replace(r#"max="1" value="0.25""#, r#"max="2" value="0.25""#);
    let (mut doc, copy) = empty(&xml);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    assert!(doc.live_mixer_routing_update(&cold).is_err());
}

#[test]
fn recreating_the_right_knob_invalidates_both_port_previews() {
    use blue_data::project::BsbWidgetType;
    const ID: &str = "bsb-design-replacement-parameter-1";
    let xml = STEREO
        .replace("master-post-rightGain", ID)
        .replace("post-right-knob", "replacement");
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
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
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
            definition("aout1 = ain1 * <gain>\naout2 = ain2 * 0.75"),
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
                name: "rightGain".into(),
            }),
            definition("aout1 = ain1 * <gain>\naout2 = ain2 * <rightGain>"),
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
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    let old = installed.cold_manual_gains();
    assert_eq!(old[1].1.parameter_id(), ID);
    let replacements = next.cold_manual_gains();
    assert_eq!(replacements.len(), 2);
    for ((owner, binding, _), (next_owner, port, _)) in old.into_iter().zip(replacements) {
        assert_eq!(owner, next_owner);
        assert_eq!(port.parameter_id(), binding.parameter_id());
        assert_ne!(port, binding);
        let (preview, _) = controls
            .manual_gain_preview(owner, binding.parameter_id(), 0.2)
            .unwrap();
        assert_eq!(preview, port);
    }
    assert!(next.resolve_dynamic(&installed, 16, 16).is_err());
}

#[test]
fn automating_just_the_right_knob_disqualifies_both_lanes() {
    let (mut doc, copy) = empty(STEREO);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let candidate = doc.live_mixer_routing_update(&cold).unwrap();
    let target = &candidate.effect().processors[0].key;
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: target.clone(),
            id: candidate.cold_manual_gains()[1].1.parameter_id().to_owned(),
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
fn a_held_pair_keeps_both_values_while_a_shared_sibling_changes() {
    let (mut doc, copy) = empty(STEREO);
    let (_, single) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    paste(&mut doc, copy);
    let sibling = doc.detached_effect_transfer(&single.xml()).unwrap();
    paste(&mut doc, sibling);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let groups = installed.cold_manual_processors();
    let pair = groups.iter().find(|g| g.1.len() == 2).unwrap().0;
    let scalar = groups.iter().find(|g| g.1.len() == 1).unwrap().0;
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pair.into(),
            enabled: false,
        },
    );
    set_knob(&mut doc, pair, 2, 0.625);
    set(&mut doc, scalar, 0.375);
    let mut proposal = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(proposal.hold_bypassed_gain(&installed));
    let muted = proposal.resolve_dynamic(&installed, 16, 16).unwrap();
    for (key, _, values) in muted.cold_manual_processors() {
        if key == pair {
            assert_eq!(values, [0.75, 0.25]);
        } else {
            assert_eq!(key, scalar);
            assert_eq!(values, [0.375]);
        }
    }
}

#[test]
fn source_pre_gains_cross_enabled_and_disabled_sends_without_rebinding_on_replay() {
    let mono = manual_gain_study();
    for xml in [mono.as_str(), STEREO] {
        let (mut doc, copy) = empty(xml);
        let source = doc
            .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
            .unwrap();
        let bus = doc
            .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
            .unwrap();
        edit(
            &mut doc,
            MixerEdit::AddSend {
                channel: source.clone(),
                tap: MixerTap::Pre,
                destination: bus.clone(),
            },
        );
        if xml == STEREO {
            let send = doc.mixer_snapshot().channels[0].pre[0].id.clone();
            edit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target: send,
                    enabled: false,
                },
            );
        }
        let plan = doc.to_realtime_engine_plan().unwrap();
        let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
        paste(&mut doc, copy);
        let installed = doc
            .live_mixer_routing_update(&cold)
            .unwrap()
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        let bindings = installed.cold_manual_gains();
        let key = bindings[0].0;
        let master = doc.mixer_snapshot().channels.pop().unwrap().id;
        for (channel, tap, site) in [
            (source.clone(), MixerTap::Post, 1),
            (bus.clone(), MixerTap::Pre, 2),
            (bus, MixerTap::Post, 3),
            (master, MixerTap::Pre, cold.post_site - 1),
        ] {
            let moved = edit(
                &mut doc,
                MixerEdit::MoveEntryTo {
                    target: key.into(),
                    channel,
                    tap,
                    index: 0,
                },
            );
            let relocated = doc
                .live_mixer_routing_update(&cold)
                .unwrap()
                .resolve_dynamic(&installed, 16, 16)
                .unwrap();
            assert_eq!(relocated.cold_placements(), [(key.to_owned(), site, 0)]);
            assert_eq!(relocated.cold_manual_gains(), bindings);
            doc.replay(&moved.inverse).unwrap();
            let restored = doc
                .live_mixer_routing_update(&cold)
                .unwrap()
                .resolve_dynamic(&relocated, 16, 16)
                .unwrap();
            assert_eq!(restored.cold_placements(), installed.cold_placements());
            assert_eq!(restored.cold_manual_gains(), bindings);
        }
        edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target: key.into(),
                channel: source,
                tap: MixerTap::Pre,
                index: 0,
            },
        );
        let mut before = doc.live_mixer_routing_update(&cold).unwrap();
        assert!(!installed.matches_cold_inserts(&before));
        let upstream = before.resolve_dynamic(&installed, 16, 16).unwrap();
        assert_eq!(upstream.cold_placements(), [(key.to_owned(), 0, 0)]);
        assert_eq!(upstream.cold_manual_gains(), bindings);

        let movement = edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target: key.into(),
                tap: MixerTap::Pre,
                index: 2,
            },
        );
        let mut gates = doc.live_mixer_routing_gates(&cold).unwrap();
        assert!(gates.resolve_dynamic(&upstream, 16, 16).is_err());
        let mut after = doc.live_mixer_routing_update(&cold).unwrap();
        assert_eq!(before.effect(), after.effect());
        assert!(!upstream.matches_cold_inserts(&after));
        let downstream = after.resolve_dynamic(&upstream, 16, 16).unwrap();
        assert_eq!(downstream.cold_placements(), [(key.to_owned(), 0, 1)]);
        assert_eq!(downstream.cold_manual_gains(), bindings);
        let controls = cold.installed_controls(&plan, &doc).unwrap();
        for &(owner, binding, value) in &bindings {
            assert_eq!(
                controls.manual_gain_preview(owner, binding.parameter_id(), 0.5),
                Some((binding, value))
            );
        }

        let redo = doc.replay(&movement.inverse).unwrap();
        let undone = doc
            .live_mixer_routing_update(&cold)
            .unwrap()
            .resolve_dynamic(&downstream, 16, 16)
            .unwrap();
        assert_eq!(undone.cold_placements(), upstream.cold_placements());
        assert_eq!(undone.cold_manual_gains(), bindings);
        doc.replay(&redo.inverse).unwrap();
        let restored = doc
            .live_mixer_routing_update(&cold)
            .unwrap()
            .resolve_dynamic(&undone, 16, 16)
            .unwrap();
        assert_eq!(restored.cold_placements(), downstream.cold_placements());
        assert_eq!(restored.cold_manual_gains(), bindings);

        let replacement = doc.copy_effect(key).unwrap();
        edit(&mut doc, MixerEdit::RemoveEntry { target: key.into() });
        paste(&mut doc, replacement);
        let mut stale = doc.live_mixer_routing_update(&cold).unwrap();
        assert!(stale.resolve_dynamic(&restored, 16, 16).is_err());
        let current = cold.installed_controls(&plan, &doc).unwrap();
        assert!(current.update_to(&controls).is_err());
        for (owner, binding, _) in bindings {
            assert!(
                current
                    .manual_gain_preview(owner, binding.parameter_id(), 0.5)
                    .is_none()
            );
        }
    }
}
