mod sample;
use super::*;
use blue_data::project::{BsbWidgetType, EnginePlan, LiveMixerRoutingStartup};

const XML: &str = include_str!("../../../../../fixtures/live-selector.blue");
const SLIDER: &str = include_str!("../../../../../fixtures/live-selector-slider.blue");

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
fn horizontal_slider_uses_the_widget_grid_even_with_a_continuous_parameter() {
    let (mut doc, plan, cold, key) = study(SLIDER);
    let installed = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let (binding, value) = installed.cold_manual_gain().unwrap();
    assert_eq!(value, 0.2);
    assert_eq!(binding.resolution(), "-1");
    let state = cold.installed_controls(&plan, &doc).unwrap();
    let preview = |next| state.manual_gain_preview(&key, binding.parameter_id(), next);
    for next in [0.0, 0.1, 0.8, 1.0] {
        assert!(binding.accepts_manual_value(next));
        assert_eq!(preview(next), Some((binding, value)));
    }
    for next in [-0.1, 0.25, 0.8000000000000002, 1.1, f64::NAN] {
        assert!(!binding.accepts_manual_value(next));
        assert!(preview(next).is_none());
    }

    let change = widgets(
        &mut doc,
        &key,
        vec![
            BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.81,
            },
            file("new.wav"),
        ],
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(next.cold_manual_gain(), Some((binding, 0.8)));
    assert_eq!(next.cold_selectors(), [(key.as_str(), "new.wav")]);
    assert!(!installed.matches_cold_inserts(&next));
    let heard = next.resolve_dynamic(&installed, 16, 16).unwrap();
    let changed = cold.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        changed.manual_gain_preview(&key, binding.parameter_id(), 0.4),
        Some((binding, 0.8))
    );
    let saved = doc.project().unwrap().save_xml();
    let (reopened, _, startup, _) = study(&saved);
    let fresh = reopened.live_mixer_routing_update(&startup).unwrap();
    assert_eq!(fresh.cold_manual_gain().unwrap().1, 0.8);
    assert_ne!(fresh.cold_manual_gain(), heard.cold_manual_gain());
    assert_eq!(fresh.cold_selectors()[0].1, "new.wav");
    doc.replay(&change.inverse).unwrap();
    let mut undo = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(installed.matches_cold_inserts(&undo));
    let restored = undo.resolve_dynamic(&heard, 16, 16).unwrap();
    assert_eq!(restored.cold_manual_gain(), Some((binding, value)));
}

#[test]
fn nonpositive_slider_steps_allow_continuous_preview_within_the_authored_range() {
    for step in ["0", "-1"] {
        let xml = SLIDER.replace("<bdresolution>0.1", &format!("<bdresolution>{step}"));
        let (doc, plan, cold, key) = study(&xml);
        let state = cold.installed_controls(&plan, &doc).unwrap();
        let preview = |value| state.manual_gain_preview(&key, "master-pre-gain", value);
        assert!(preview(0.37).is_some());
        assert!(preview(1.01).is_none());
    }
}

#[test]
fn recreating_a_horizontal_slider_with_identical_serialized_ids_requires_retirement() {
    const ID: &str = "bsb-design-slider-parameter-0";
    let xml = SLIDER
        .replace("master-pre-gain", ID)
        .replace(r#"bdresolution="-1""#, r#"bdresolution="0.1""#);
    let (mut doc, _, cold, key) = study(&xml);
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
    let release = edit(&mut doc, definition(effect.code.replace("<gain>", "0.2")));
    // Separate edits let the designer reuse the released parameter ID.
    // In one batch it would still be reserved by the original widget.
    let removed = widgets(
        &mut doc,
        &key,
        vec![BsbEdit::RemoveWidgets {
            widgets: vec!["slider".into()],
        }],
    );
    let replaced = widgets(
        &mut doc,
        &key,
        vec![
            BsbEdit::AddWidget {
                parent: None,
                widget: "slider".into(),
                kind: BsbWidgetType::HSlider,
                x: 12,
                y: 36,
            },
            BsbEdit::RenameWidget {
                widget: "slider".into(),
                name: "gain".into(),
            },
            BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.2,
            },
        ],
    );
    let restore = edit(&mut doc, definition(effect.code));
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    let (old, value) = installed.cold_manual_gain().unwrap();
    let (new, retained) = next.cold_manual_gain().unwrap();
    assert_eq!(old.parameter_id(), ID);
    assert_eq!(new.parameter_id(), ID);
    assert_eq!(old.resolution(), new.resolution());
    assert_eq!(value, retained);
    assert_ne!(old, new);
    assert!(next.resolve_dynamic(&installed, 16, 16).is_err());
    doc.replay(&restore.inverse).unwrap();
    doc.replay(&replaced.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    doc.replay(&release.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert!(installed.matches_cold_inserts(&doc.live_mixer_routing_update(&cold).unwrap()));
}

#[test]
fn the_slider_requires_an_unambiguous_manual_horizontal_binding() {
    for xml in [
        SLIDER
            .replace("BSBHSlider", "BSBVSlider")
            .replace("sliderWidth", "sliderHeight"),
        SLIDER.replace("<automationAllowed>true", "<automationAllowed>false"),
        SLIDER.replace("<value>0.2</value>", "<value>0.3</value>"),
    ] {
        let (doc, _, cold, _) = study(&xml);
        assert!(doc.live_mixer_routing_update(&cold).is_err(), "{xml}");
    }
}

#[test]
fn the_string_changes_the_complete_image_but_not_the_owner_or_numeric_handle() {
    let (mut doc, plan, cold, key) = study(XML);
    let mut first = doc.live_mixer_routing_update(&cold).unwrap();
    let mut stale = first.clone();
    let installed = first
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let old = [(key.as_str(), "old.wav")];
    let new = [(key.as_str(), "new.wav")];
    assert_eq!(first.cold_selectors(), old);
    assert_eq!(installed.cold_selectors(), old);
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
    assert_eq!(next.cold_selectors(), new);
    assert_eq!(first.effect(), next.effect());
    assert_eq!(next.cold_manual_gain(), first.cold_manual_gain());
    assert!(!installed.matches_cold_inserts(&next));
    let mut gate = doc.live_mixer_routing_gates(&cold).unwrap();
    assert!(gate.cold_selectors().is_empty());
    assert!(gate.resolve_dynamic(&installed, 16, 16).is_err());
    let heard = next.resolve_dynamic(&installed, 16, 16).unwrap();
    assert_eq!(heard.cold_selectors(), new);
    assert!(stale.resolve_dynamic(&heard, 16, 16).is_err());
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let mut undo = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(installed.matches_cold_inserts(&undo));
    let restored = undo.resolve_dynamic(&heard, 16, 16).unwrap();
    assert_eq!(restored.cold_selectors(), old);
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
    assert_eq!(pending.cold_selectors(), [(key.as_str(), "new.wav")]);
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
    assert_eq!(muted.cold_selectors(), installed.cold_selectors());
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
    assert_eq!(next.cold_selectors(), installed.cold_selectors());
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
    let disabled = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    doc.replay(&disabled.inverse).unwrap();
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
    for symbol in [
        "gS_blueRustMixerGain_0",
        "gS_BlueMixerRack0_0",
        "gS_blueRustMixerSample_0",
    ] {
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

#[test]
fn duplicate_keeps_both_controls_private_across_moves_removal_and_history() {
    independent_controls(XML, 0.25, 0.75);
}

#[test]
fn duplicate_keeps_the_slider_and_its_grid_private_across_moves_removal_and_history() {
    independent_controls(SLIDER, 0.2, 0.8);
}

fn independent_controls(xml: &str, initial: f64, updated: f64) {
    let (mut doc, plan, cold, key) = study(xml);
    let first = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    );
    let pair = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&first, 16, 16)
        .unwrap();
    let [(a, left, _), (b, right, _)] = pair.cold_manual_gains()[..] else {
        panic!("expected a selector pair")
    };
    assert_eq!(a, key);
    assert_ne!(a, b);
    assert_ne!(left.parameter_id(), right.parameter_id());
    assert_eq!(pair.cold_selectors(), [(a, "old.wav"), (b, "old.wav")]);
    let copy = doc.effect_snapshot(b).unwrap();
    let controls = &copy.interface.widgets;
    assert_ne!(controls[1].id, "slider");
    assert_ne!(controls[2].id, "selector");
    let changed = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: b.into(),
            edits: vec![
                EffectEdit::Widget {
                    edit: BsbEdit::SetText {
                        widget: controls[2].id.clone(),
                        value: "new.wav".into(),
                    },
                },
                EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: controls[1].id.clone(),
                        value: updated,
                    },
                },
                EffectEdit::Definition {
                    name: copy.name,
                    inputs: copy.inputs,
                    outputs: copy.outputs,
                    modern: copy.modern,
                    code: copy.code,
                    comments: copy.comments,
                },
            ],
        },
    );
    assert_eq!(changed.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let heard = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&pair, 16, 16)
        .unwrap();
    assert_eq!(heard.cold_selectors(), [(a, "old.wav"), (b, "new.wav")]);
    assert_eq!(
        heard.cold_manual_gains(),
        [(a, left, initial), (b, right, updated)]
    );
    let redo = doc.replay(&changed.inverse).unwrap();
    let undone = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&heard, 16, 16)
        .unwrap();
    assert_eq!(undone.cold_selectors(), pair.cold_selectors());
    assert_eq!(undone.cold_manual_gains(), pair.cold_manual_gains());
    doc.replay(&redo.inverse).unwrap();
    let restored = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&undone, 16, 16)
        .unwrap();
    assert_eq!(restored.cold_selectors(), heard.cold_selectors());
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: b.into(),
            channel: source,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert_eq!(moved.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let upstream = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&restored, 16, 16)
        .unwrap();
    assert_eq!(upstream.cold_selectors(), [(b, "new.wav"), (a, "old.wav")]);
    assert_eq!(
        upstream.cold_manual_gains(),
        [(b, right, updated), (a, left, initial)]
    );
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        controls.manual_gain_preview(b, right.parameter_id(), 0.5),
        Some((right, updated))
    );
    assert!(
        controls
            .manual_gain_preview(a, right.parameter_id(), 0.5)
            .is_none()
    );
    let post = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: a.into(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert_eq!(post.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    let downstream = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&upstream, 16, 16)
        .unwrap();
    assert_eq!(downstream.cold_selectors(), upstream.cold_selectors());
    assert_eq!(
        downstream.cold_placements()[1],
        (a.to_owned(), cold.post_site, 0)
    );
    let changed = widgets(&mut doc, a, vec![file("new.wav")]);
    assert_eq!(changed.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    doc.replay(&changed.inverse).unwrap();
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target: b.into() });
    let remaining = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&downstream, 16, 16)
        .unwrap();
    assert_eq!(remaining.cold_selectors(), [(a, "old.wav")]);
    assert_eq!(remaining.cold_manual_gain(), Some((left, initial)));
    doc.replay(&removal.inverse).unwrap();
    let revived = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&remaining, 16, 16)
        .unwrap();
    assert_eq!(revived.cold_selectors(), downstream.cold_selectors());
    assert_eq!(revived.cold_manual_gains(), downstream.cold_manual_gains());
}

#[test]
fn selector_bank_rejects_other_taps_a_third_owner_and_an_ordinary_gain() {
    let (mut doc, _, cold, key) = study(XML);
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let bus = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    for (channel, tap) in [
        (source, MixerTap::Post),
        (bus.clone(), MixerTap::Pre),
        (bus, MixerTap::Post),
    ] {
        let moved = edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target: key.clone(),
                channel,
                tap,
                index: 0,
            },
        );
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&moved.inverse).unwrap();
    }
    let (_, gain) = empty(&manual_gain_study());
    let gain = doc.detached_effect_transfer(&gain.xml()).unwrap();
    let mixed = paste(&mut doc, gain);
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    doc.replay(&mixed.inverse).unwrap();
    let duplicate = || MixerEdit::DuplicateEffect {
        target: key.clone(),
    };
    edit(&mut doc, duplicate());
    assert_eq!(
        doc.live_mixer_routing_update(&cold)
            .unwrap()
            .cold_selectors()
            .len(),
        2
    );
    edit(&mut doc, duplicate());
    assert!(doc.live_mixer_routing_update(&cold).is_err());
}

#[test]
fn restoring_a_legacy_master_send_after_a_selector_cannot_authorize_reopening() {
    for enabled in [false, true] {
        let xml = XML.replacen("</effectsChain>",&format!(
            "<send><sendChannel>Bus</sendChannel><level>0.25</level><enabled>{enabled}</enabled></send></effectsChain>"
        ),1);
        let mut doc = load(&xml, "legacy master");
        let master = doc.mixer_snapshot().channels.pop().unwrap();
        let send = edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: master.pre[1].id.clone(),
            },
        );
        let effect = edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: master.pre[0].id.clone(),
            },
        );
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
        doc.replay(&effect.inverse).unwrap();
        let installed = doc
            .live_mixer_routing_update(&startup)
            .unwrap()
            .resolve_dynamic(&startup.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        doc.replay(&send.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let gate = |muted| MixerEdit::SetChannelGates {
            target: source.clone(),
            muted: Some(muted),
            solo: None,
        };
        edit(&mut doc, gate(true));
        let muted = doc
            .live_mixer_routing_gates(&startup)
            .unwrap()
            .resolve_dynamic(&installed, 16, 16)
            .unwrap();
        assert_eq!(muted.cold_selectors(), installed.cold_selectors());
        edit(&mut doc, gate(false));
        assert!(
            doc.live_mixer_routing_gates(&startup)
                .unwrap()
                .resolve_dynamic(&muted, 16, 16)
                .is_err(),
            "enabled {enabled}"
        );
    }
}
