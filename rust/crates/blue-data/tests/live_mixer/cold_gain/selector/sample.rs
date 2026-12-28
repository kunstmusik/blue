use super::*;

const SAMPLE: &str = include_str!("../../../../../../fixtures/live-mixer-sample.blue");

#[test]
fn sample_is_only_a_request_after_a_dry_start_and_reloads_without_a_grant() {
    let (doc, _, cold, _) = study(SAMPLE);
    let saved = doc.project().unwrap().save_xml();
    for xml in [SAMPLE, &saved] {
        let (doc, plan, cold, _) = study(xml);
        assert!(!plan.playback.csd_text.contains("present.wav"));
        assert!(doc.to_csd().is_err());
        assert!(doc.to_disk_csd().is_err());
        assert!(doc.to_realtime_engine_plan().is_err());
        let mut candidate = doc.live_mixer_routing_update(&cold).unwrap();
        assert!(!candidate.retain_effect());
        assert!(candidate.cold_selectors().is_empty());
        let reader = &candidate.effect().processors[0];
        assert_eq!(reader.sample_request(), Some(("present.wav", 48000)));
        assert!(reader.cold_definition().is_none());
        let receipt = candidate
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        assert_eq!(receipt.cold_placements().len(), 1);
    }
    let original = doc.live_mixer_routing_update(&cold).unwrap();
    let (other, _, fresh, _) = study(&saved);
    let reopened = other.live_mixer_routing_update(&fresh).unwrap();
    assert!(!original.effect().processors[0].matches_owner(&reopened.effect().processors[0]));
}

#[test]
fn sample_history_distinguishes_changed_paths_and_reused_selector_ids() {
    let (mut doc, _, cold, key) = study(SAMPLE);
    let mut original = doc.live_mixer_routing_update(&cold).unwrap();
    let installed = original
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let changed = widgets(&mut doc, &key, vec![file("folder/other.wav")]);
    let mut next = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(
        next.effect().processors[0].sample_request(),
        Some(("folder/other.wav", 48000))
    );
    assert!(next.resolve_dynamic(&installed, 16, 16).is_err());
    let redo = doc.replay(&changed.inverse).unwrap();
    assert!(installed.matches_cold_inserts(&doc.live_mixer_routing_update(&cold).unwrap()));
    let undo = doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_update(&cold)
            .unwrap()
            .effect()
            .processors[0]
            .sample_request(),
        Some(("folder/other.wav", 48000))
    );
    doc.replay(&undo.inverse).unwrap();

    let effect = doc.effect_snapshot(&key).unwrap();
    let definition = |code| MixerEdit::EditEffect {
        target: key.clone(),
        edits: vec![EffectEdit::Definition {
            name: effect.name.clone(),
            inputs: 2,
            outputs: 2,
            modern: effect.modern,
            code,
            comments: effect.comments.clone(),
        }],
    };
    let release = edit(
        &mut doc,
        definition(effect.code.replace("<samplePath>", "\"present.wav\"")),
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
                x: 96,
                y: 36,
            },
            BsbEdit::RenameWidget {
                widget: "selector".into(),
                name: "samplePath".into(),
            },
            file("present.wav"),
        ],
    );
    let restore = edit(&mut doc, definition(effect.code));
    let mut replacement = doc.live_mixer_routing_update(&cold).unwrap();
    let reader = &replacement.effect().processors[0];
    assert_eq!(reader.sample_request(), Some(("present.wav", 48000)));
    assert_eq!(reader.key, key);
    assert!(!installed.matches_cold_inserts(&replacement));
    assert!(replacement.resolve_dynamic(&installed, 16, 16).is_err());
    doc.replay(&restore.inverse).unwrap();
    doc.replay(&replaced.inverse).unwrap();
    doc.replay(&release.inverse).unwrap();
    assert!(installed.matches_cold_inserts(&doc.live_mixer_routing_update(&cold).unwrap()));
}

#[test]
fn sample_refuses_other_code_controls_clocks_and_sites() {
    for xml in [
        SAMPLE.replace("1, 0, 1", "1, 0, 0"),
        SAMPLE.replace("aout2 = ain2", "aout2 = ain2\nprints \"unexpected\""),
        SAMPLE.replace("samplePath", "filePath"),
        SAMPLE.replace("<stringChannelEnabled>true", "<stringChannelEnabled>false"),
        SAMPLE.replace("present.wav", ""),
        SAMPLE.replace("<numOuts>2", "<numOuts>1"),
    ] {
        let (doc, _, cold, _) = study(&xml);
        assert!(doc.live_mixer_routing_update(&cold).is_err(), "{xml}");
    }
    let (mut doc, _, cold, key) = study(SAMPLE);
    for operation in [
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        MixerEdit::DuplicateEffect { target: key },
    ] {
        let change = edit(&mut doc, operation);
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    let patch = doc.project_properties_patch(blue_data::project::ProjectPropertiesEdit {
        sample_rate: Some("44100".into()),
        ..Default::default()
    });
    doc.submit(ProjectOperation::ProjectProperties(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&cold).is_err());
}

#[test]
fn a_dry_pass_requires_the_unpanned_cold_bank_before_a_sample_request() {
    for panning in [false, true] {
        let xml = SAMPLE.replace(
            r#"panningEnabled="false""#,
            &format!(r#"panningEnabled="{panning}""#),
        );
        let mut doc = load(&xml, "reader");
        let target = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        let removed = edit(&mut doc, MixerEdit::RemoveEntry { target });
        let plan = doc.to_realtime_engine_plan().unwrap();
        if panning {
            assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
        } else {
            let fixed = doc.prepare_live_mixer_routing(&plan).unwrap();
            doc.replay(&removed.inverse).unwrap();
            // A fixed pass can retain its dry rack for unrelated routing edits.
            let routes = doc.live_mixer_routing_update(&fixed).unwrap();
            assert!(routes.effect().processors.is_empty());
        }
    }
}

#[test]
fn a_new_automation_lane_may_close_but_cannot_reopen_a_sample_gate() {
    let (mut doc, _, cold, _) = study(SAMPLE);
    let installed = doc
        .live_mixer_routing_update(&cold)
        .unwrap()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let snapshot = doc.automation_snapshot();
    let parameter = snapshot
        .parameters
        .iter()
        .find(|p| p.owner == source && p.eligible)
        .unwrap();
    let patch = doc.automation_patch(
        snapshot.layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: source.clone(),
            id: parameter.id.clone(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert_only_mute(&mut doc, &cold, &installed, source);
}

#[test]
fn a_reader_reserves_its_logical_and_physical_string_ports() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    for probe in [
        "gS_BlueMixerRack1_0 init \"x\"",
        "gS_blueRustMixerSample_0 init \"x\"",
        "SReader chnget SName",
    ] {
        let (mut doc, _, cold, _) = study(SAMPLE);
        let installed = doc
            .live_mixer_routing_update(&cold)
            .unwrap()
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let owner = doc.instrument_targets().remove(0);
        let patch = doc.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: owner.id,
                    text: format!("{probe}\n{}", owner.text.unwrap()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert!(doc.live_mixer_routing_update(&cold).is_err(), "{probe}");
        assert_only_mute(&mut doc, &cold, &installed, source);
    }
}

fn assert_only_mute(
    doc: &mut ProjectDocument,
    cold: &LiveMixerRoutingStartup,
    installed: &blue_data::project::LiveMixerRoutingOwners,
    source: String,
) {
    let gate = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    edit(doc, gate(true));
    let muted = doc
        .live_mixer_routing_gates(cold)
        .unwrap()
        .resolve_dynamic(installed, 16, 16)
        .unwrap();
    edit(doc, gate(false));
    assert!(
        doc.live_mixer_routing_gates(cold)
            .unwrap()
            .resolve_dynamic(&muted, 16, 16)
            .is_err()
    );
}
