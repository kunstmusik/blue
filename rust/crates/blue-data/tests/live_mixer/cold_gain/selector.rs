use super::*;
use blue_data::project::{BsbWidgetType, EnginePlan, LiveMixerRoutingStartup};

const XML: &str = include_str!("../../../../../fixtures/live-selector.blue");

// Start with no effects, then restore the original Master Pre key and both
// widget IDs. A saved selector is not a supported startup processor.
fn study(xml: &str) -> (ProjectDocument, EnginePlan, LiveMixerRoutingStartup, String) {
    let mut doc = load(xml, "selector");
    let target = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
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
    (doc, plan, cold, target)
}

fn file(value: &str) -> BsbEdit {
    BsbEdit::SetText {
        widget: "selector".into(),
        value: value.into(),
    }
}

fn widgets(doc: &mut ProjectDocument, target: &str, edits: Vec<BsbEdit>) -> ProjectChange {
    edit(
        doc,
        MixerEdit::EditEffect {
            target: target.into(),
            edits: edits
                .into_iter()
                .map(|edit| EffectEdit::Widget { edit })
                .collect(),
        },
    )
}

#[test]
fn the_string_changes_the_complete_image_but_not_the_owner_or_numeric_handle() {
    let (mut doc, plan, cold, key) = study(XML);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let mut stale = first.clone();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let old = Some((key.as_str(), "old.wav"));
    let new = Some((key.as_str(), "new.wav"));
    assert_eq!(first.cold_selector(), old);
    assert_eq!(installed.cold_selector(), old);
    assert_eq!(
        first.cold_placements(),
        [(key.clone(), cold.post_site - 1, 0)]
    );
    let (binding, value) = installed.cold_manual_gain().unwrap();
    assert!(binding.has_selector());
    assert_eq!(value, 0.25);
    assert!(first.effect().processors[0].cold_definition().is_none());
    let change = widgets(&mut doc, &key, vec![file("new.wav")]);
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let state = cold.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        state.manual_gain_preview(&key, "master-pre-gain", 0.75),
        Some((binding, value))
    );
    assert!(state.manual_gain_preview(&key, "selector", 0.75).is_none());
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(next.cold_selector(), new);
    assert_eq!(first.effect(), next.effect());
    assert_eq!(next.cold_manual_gain(), first.cold_manual_gain());
    assert!(!installed.matches_cold_inserts(&next));
    let mut gate = doc.live_mixer_routing_gates(&cold).unwrap();
    assert_eq!(gate.cold_selector(), None);
    assert!(gate.resolve_dynamic(&installed, 16, 16).is_err());
    let heard = next.resolve_dynamic(&installed, 16, 16).unwrap();
    assert_eq!(heard.cold_selector(), new);
    assert!(stale.resolve_dynamic(&heard, 16, 16).is_err());
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let mut undo = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(installed.matches_cold_inserts(&undo));
    let restored = undo.resolve_dynamic(&heard, 16, 16).unwrap();
    assert_eq!(restored.cold_selector(), old);
    doc.replay(&redo.inverse).unwrap();
    assert!(heard.matches_cold_inserts(&doc.live_mixer_routing_update(&cold).unwrap()));
    // Replaying the saved project compiles the literal comparison. This
    // does not install live ports into an already occupied startup bank.
    let replay = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_cold_mixer_routing(&replay).is_err());
}

#[test]
fn safety_mute_preserves_both_values_and_cannot_reopen_across_a_pending_selector() {
    let (mut doc, _, cold, key) = study(XML);
    let installed = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let switched = widgets(
        &mut doc,
        &key,
        vec![
            file("new.wav"),
            BsbEdit::SetValue {
                widget: "pre-knob".into(),
                value: 0.5,
            },
        ],
    );
    assert_eq!(switched.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let pending = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(pending.cold_selector(), Some((key.as_str(), "new.wav")));
    assert_eq!(pending.cold_manual_gain().unwrap().1, 0.5);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let gate = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    edit(&mut doc, gate(true));
    let muted = doc
        .live_mixer_routing_gates(&cold)
        .unwrap()
        .resolve_dynamic(&installed, 16, 16)
        .unwrap();
    assert_eq!(muted.cold_selector(), installed.cold_selector());
    assert_eq!(muted.cold_manual_gain(), installed.cold_manual_gain());
    edit(&mut doc, gate(false));
    assert!(
        doc.live_mixer_routing_gates(&cold)
            .unwrap()
            .resolve_dynamic(&muted, 16, 16)
            .is_err()
    );
}

#[test]
fn recreating_a_selector_with_the_same_id_requires_a_confirmed_removal() {
    let (mut doc, _, cold, key) = study(XML);
    let installed = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let before = doc.project().unwrap().save_xml();
    let effect = doc.effect_snapshot(&key).unwrap();
    let definition = |code| MixerEdit::EditEffect {
        target: key.clone(),
        edits: vec![EffectEdit::Definition {
            name: effect.name.clone(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code,
            comments: effect.comments.clone(),
        }],
    };
    // The designer protects replacement keys referenced in code.
    let release = edit(
        &mut doc,
        definition(effect.code.replace("<filePath>", "\"old.wav\"")),
    );
    let replaced = widgets(
        &mut doc,
        &key,
        vec![
            BsbEdit::RemoveWidgets {
                widgets: vec!["selector".into()],
            },
            BsbEdit::AddWidget {
                parent: None,
                widget: "selector".into(),
                kind: BsbWidgetType::FileSelector,
                x: 100,
                y: 36,
            },
            BsbEdit::RenameWidget {
                widget: "selector".into(),
                name: "filePath".into(),
            },
            file("old.wav"),
        ],
    );
    let restore = edit(&mut doc, definition(effect.code));
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(next.cold_selector(), installed.cold_selector());
    assert_ne!(next.cold_manual_gain(), installed.cold_manual_gain());
    assert!(next.resolve_dynamic(&installed, 16, 16).is_err());
    doc.replay(&restore.inverse).unwrap();
    doc.replay(&replaced.inverse).unwrap();
    doc.replay(&release.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert!(installed.matches_cold_inserts(&doc.live_mixer_routing_update(&cold).unwrap()));
}

#[test]
fn other_code_strings_sites_controls_and_automation_are_not_selector_updates() {
    for xml in [
        XML.replace("aout2 = ain2", "aout2 = ain2\nprints \"extra\""),
        XML.replace("aout1 = ain2", "aout1 = ain1"),
        XML.replace("<stringChannelEnabled>true", "<stringChannelEnabled>false"),
        XML.replace("filePath</objectName>", "other</objectName>"),
        XML.replace("aTone poscil", "chnset 0.5, \"foreign\"\naTone poscil"),
        XML.replace("<maximum>1</maximum>", "<maximum>2</maximum>")
            .replace("max=\"1\" value=", "max=\"2\" value="),
    ] {
        let (doc, _, cold, _) = study(&xml);
        assert!(doc.live_mixer_routing_update(&cold).is_err(), "{xml}");
    }
    let (mut doc, plan, cold, key) = study(XML);
    for change in [
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    ] {
        let applied = edit(&mut doc, change);
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&applied.inverse).unwrap();
    }
    for value in ["../new.wav", "new.wav\"", "OTHER.WAV"] {
        let invalid = widgets(&mut doc, &key, vec![file(value)]);
        assert_eq!(invalid.inverse.live_edit(), Some(LiveEdit::Compiled));
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&invalid.inverse).unwrap();
    }
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: key,
            id: "master-pre-gain".into(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
}

#[test]
fn startup_cannot_claim_logical_or_physical_selector_ports() {
    for symbol in ["gS_blueRustMixerGain_0", "gS_BlueMixerRack0_0"] {
        let xml = XML.replace(
            "aTone poscil",
            &format!("{symbol} init \"foreign\"\naTone poscil"),
        );
        let mut doc = load(&xml, "conflict");
        let target = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        edit(&mut doc, MixerEdit::RemoveEntry { target });
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    }
}

#[test]
fn adding_a_selector_to_an_ordinary_effect_cannot_borrow_the_old_gain_writer() {
    let xml = XML
        .replace("<stringChannelEnabled>true", "<stringChannelEnabled>false")
        .replace("&lt;filePath&gt;", "&quot;old.wav&quot;");
    let mut doc = load(&xml, "ordinary");
    let key = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let compiled = plan.running_state(&doc).unwrap();
    let preview = |doc: &ProjectDocument| {
        plan.running_state(doc)
            .unwrap()
            .manual_preview(&key, "master-pre-gain", 0.5)
    };
    assert!(preview(&doc).is_ok());
    let enabled = widgets(
        &mut doc,
        &key,
        vec![BsbEdit::SetProperty {
            widget: "selector".into(),
            property: blue_data::project::BsbProperty::StringChannelEnabled { value: true },
        }],
    );
    assert!(preview(&doc).is_err());
    for label in ["new.wav", "invalid.wav"] {
        let edit = widgets(
            &mut doc,
            &key,
            vec![
                file(label),
                BsbEdit::SetValue {
                    widget: "pre-knob".into(),
                    value: 0.75,
                },
            ],
        );
        let changed = plan.running_state(&doc).unwrap();
        let update = compiled.update_to(&changed).unwrap();
        assert!(update.values.is_empty());
        assert!(update.deferred.is_some());
        assert!(preview(&doc).is_err());
        doc.replay(&edit.inverse).unwrap();
    }
    doc.replay(&enabled.inverse).unwrap();
    assert!(preview(&doc).is_ok());
}
