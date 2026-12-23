//! BlueX7 voice edits against a running performance.
use blue_data::project::{
    ArrangementEdit, AutomationEdit, BlueX7Edit, ChangeKind, EditError, EngineControlPolicy,
    EngineLiveState, EnginePlan, InstrumentEdit, LiveControlError, LiveEdit, ProjectChange,
    ProjectDocument, ProjectEdit, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "BlueX7 live", "voice");
    assert!(report.ok, "{report:?}");
    doc
}

fn apply(doc: &mut ProjectDocument, op: ArrangementEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(op)))
        .unwrap()
        .unwrap()
}

fn added() -> (ProjectDocument, String) {
    let mut doc = load(XML);
    let ChangeKind::Arrangement(change) = apply(&mut doc, ArrangementEdit::AddBlueX7 {}).kind
    else {
        panic!("expected an arrangement change")
    };
    (doc, change.target)
}

fn voice(doc: &mut ProjectDocument, target: &str, edit: BlueX7Edit) -> ProjectChange {
    apply(
        doc,
        ArrangementEdit::BlueX7 {
            target: target.into(),
            edit,
        },
    )
}

fn set(key: &str, value: i64) -> BlueX7Edit {
    BlueX7Edit::SetControl {
        key: key.into(),
        value,
    }
}

/// A single-voice dump that differs from the default voice almost everywhere.
fn import() -> BlueX7Edit {
    let mut payload = vec![1; 155];
    payload[134] = 4;
    payload[145..].copy_from_slice(b"LIVE VOICE");
    let checksum = payload
        .iter()
        .copied()
        .fold(0u8, u8::wrapping_add)
        .wrapping_neg()
        & 127;
    let mut bytes = vec![0xf0, 0x43, 0, 0, 1, 0];
    bytes.append(&mut payload);
    bytes.extend([checksum, 0xf7]);
    BlueX7Edit::ImportSysex { bytes, slot: None }
}

fn channel(doc: &ProjectDocument, plan: &EnginePlan, target: &str, key: &str) -> String {
    let id = doc
        .blue_x7(target)
        .unwrap()
        .controls
        .into_iter()
        .find(|c| c.key == key)
        .unwrap()
        .parameter_id;
    plan.controls
        .iter()
        .find(|c| c.parameter_id == id)
        .unwrap()
        .channel
        .clone()
}

/// The channel/value batch one committed change sends.
fn delivered(
    plan: &EnginePlan,
    state: &mut EngineLiveState,
    doc: &ProjectDocument,
) -> Vec<(String, f64)> {
    let next = plan.live_state(doc).unwrap();
    let update = state.update_to(&next).unwrap();
    assert!(update.gates.is_none());
    *state = next;
    update
        .values
        .into_iter()
        .map(|v| (v.channel, v.value))
        .collect()
}

#[test]
fn value_only_edits_are_live_through_undo_and_redo() {
    let (mut doc, target) = added();
    for edit in [
        set("operator.1.outputLevel", 40),
        set("common.algorithm", 5),
        BlueX7Edit::SetEnvelopePoint {
            operator: Some(0),
            stage: 1,
            rate: 12,
            level: 34,
        },
        BlueX7Edit::ResetControl {
            key: "operator.1.outputLevel".into(),
        },
        import(),
        BlueX7Edit::ResetVoice {},
    ] {
        let change = voice(&mut doc, &target, edit);
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
        let undo = doc.replay(&change.inverse).unwrap();
        assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Manual));
        let redo = doc.replay(&undo.inverse).unwrap();
        assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Manual));
    }
}

#[test]
fn text_enablement_and_post_code_replacement_require_replay() {
    let (mut doc, target) = added();
    let text = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: target.clone(),
            text: "aout = aout * 0.5\nblueMixerOut aout, aout".into(),
            ..InstrumentEdit::default()
        }),
        ..ProjectEdit::default()
    };
    let change = doc
        .submit(ProjectOperation::Text(doc.patch(None, text)))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), None);

    // Both whole-voice edits restore the default post code.
    for edit in [BlueX7Edit::ResetVoice {}, import()] {
        let change = voice(&mut doc, &target, edit);
        assert_eq!(change.inverse.live_edit(), None);
        let undo = doc.replay(&change.inverse).unwrap();
        assert_eq!(undo.inverse.live_edit(), None);
    }
    let change = voice(&mut doc, &target, set("common.feedback", 2));
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));

    let change = apply(
        &mut doc,
        ArrangementEdit::SetEnabled {
            target,
            enabled: false,
        },
    );
    assert_eq!(change.inverse.live_edit(), None);
}

#[test]
fn ordinary_and_powered_plans_write_every_blue_x7_value() {
    let (mut doc, target) = added();
    let ordinary = doc.to_realtime_engine_plan().unwrap();
    let powered = doc.prepare_live_input_plan().unwrap().1;
    for plan in [ordinary, powered] {
        let mut state = plan.live_state(&doc).unwrap();
        assert!(state.requires_ordinary_writer());
        let parameters = doc.blue_x7(&target).unwrap().controls;
        assert_eq!(parameters.len(), 151);
        let csd = &plan.playback.csd_text;
        let changed = csd
            .lines()
            .find(|line| line.starts_with("kBlueX7CoordinatorChanged changed "))
            .unwrap();
        for parameter in &parameters {
            let control = plan
                .controls
                .iter()
                .find(|c| c.parameter_id == parameter.parameter_id)
                .unwrap();
            state
                .manual_preview(&control.owner, &control.parameter_id, parameter.min as f64)
                .unwrap();
            // Every value is read when a note starts. Sounding notes also
            // watch the active-note values at control rate.
            let name = &control.channel;
            assert!(csd.contains(&format!("i({name})")), "{}", parameter.key);
            assert_eq!(
                changed
                    .split([' ', ','])
                    .any(|symbol| symbol == name.as_str()),
                control.policy == EngineControlPolicy::ActiveNote,
                "{}",
                parameter.key
            );
        }

        for (key, value) in [
            ("operator.1.outputLevel", 40),
            ("operator.1.frequencyCoarse", 3),
        ] {
            let change = voice(&mut doc, &target, set(key, value));
            let name = channel(&doc, &plan, &target, key);
            assert_eq!(
                delivered(&plan, &mut state, &doc),
                [(name.clone(), value as f64)]
            );
            let undo = doc.replay(&change.inverse).unwrap();
            assert_eq!(delivered(&plan, &mut state, &doc).len(), 1);
            doc.replay(&undo.inverse).unwrap();
            assert_eq!(delivered(&plan, &mut state, &doc), [(name, value as f64)]);
        }

        let before = doc.blue_x7(&target).unwrap();
        let change = voice(&mut doc, &target, import());
        let after = doc.blue_x7(&target).unwrap();
        let expected = before
            .controls
            .iter()
            .zip(&after.controls)
            .filter(|(a, b)| a.value != b.value)
            .count();
        assert!(expected > 100 && expected <= 151, "{expected}");
        let batch = delivered(&plan, &mut state, &doc);
        assert_eq!(batch.len(), expected);
        doc.replay(&change.inverse).unwrap();
        assert_eq!(delivered(&plan, &mut state, &doc).len(), expected);
        voice(&mut doc, &target, BlueX7Edit::ResetVoice {});
        assert!(!delivered(&plan, &mut state, &doc).is_empty());
    }
}

#[test]
fn a_repeated_pass_starts_from_the_delivered_voice() {
    let (mut doc, target) = added();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    let key = "operator.1.frequencyCoarse";
    voice(&mut doc, &target, set(key, 3));
    let update = state.update_to(&plan.live_state(&doc).unwrap()).unwrap();
    let next = plan.restage(&update.values, None).unwrap();
    let name = channel(&doc, &plan, &target, key);
    assert!(next.playback.csd_text.contains(&format!("{name} init 3\n")));
}

#[test]
fn automated_blue_x7_values_are_never_written() {
    let (mut doc, target) = added();
    voice(&mut doc, &target, set("common.feedback", 2));
    let xml = doc.project().unwrap().checked_save_xml().unwrap().replacen(
        "automationEnabled=\"false\" value=\"2.0\"",
        "automationEnabled=\"true\" value=\"2.0\"",
        1,
    );
    let mut doc = load(&xml);
    let target = doc
        .instrument_targets()
        .into_iter()
        .find(|row| row.kind == "blue.orchestra.BlueX7")
        .unwrap()
        .id;
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut state = plan.live_state(&doc).unwrap();
    let locked = channel(&doc, &plan, &target, "common.feedback");

    let manual = doc.arrangement_patch(ArrangementEdit::BlueX7 {
        target: target.clone(),
        edit: set("common.feedback", 5),
    });
    assert_eq!(
        doc.submit(ProjectOperation::Arrangement(manual))
            .unwrap_err(),
        EditError::AutomatedBlueX7Control
    );
    let control = plan.controls.iter().find(|c| c.channel == locked).unwrap();
    assert_eq!(
        state
            .manual_preview(&control.owner, &control.parameter_id, 1.)
            .unwrap_err(),
        LiveControlError::Automated
    );

    // A whole voice moves the automated fallback but leaves its channel alone.
    let change = voice(&mut doc, &target, import());
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    let batch = delivered(&plan, &mut state, &doc);
    assert!(batch.len() > 100 && batch.iter().all(|(name, _)| name != &locked));
    doc.replay(&change.inverse).unwrap();
    assert!(
        delivered(&plan, &mut state, &doc)
            .iter()
            .all(|(name, _)| name != &locked)
    );
}

/// Enables or removes automation on `common.feedback` through history.
fn automate(doc: &mut ProjectDocument, target: &str, enable: bool) {
    let id = doc
        .blue_x7(target)
        .unwrap()
        .controls
        .into_iter()
        .find(|c| c.key == "common.feedback")
        .unwrap()
        .parameter_id;
    let snapshot = doc.automation_snapshot();
    let owner = snapshot
        .parameters
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .owner
        .clone();
    let edit = if enable {
        AutomationEdit::Assign {
            owner,
            id,
            enable: true,
        }
    } else {
        AutomationEdit::Remove { owner, id }
    };
    let patch = doc.automation_patch(snapshot.layers[0].id.clone(), edit);
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
}

/// The automation change stays in the document only. The pass defers it.
fn defer(plan: &EnginePlan, state: &mut EngineLiveState, doc: &ProjectDocument) {
    let next = plan.live_state(doc).unwrap();
    assert_eq!(
        state.automation_updates_to(&next).unwrap_err(),
        LiveControlError::AutomationDefinitionChanged
    );
    *state = next;
}

#[test]
fn a_voice_writes_a_channel_the_running_pass_has_not_locked() {
    let (mut doc, target) = added();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut state = plan.live_state(&doc).unwrap();
    let name = channel(&doc, &plan, &target, "common.feedback");
    let seeded = |batch: &[(String, f64)], value: f64| {
        assert!(batch.contains(&(name.clone(), value)), "{batch:?}");
    };
    automate(&mut doc, &target, true);
    defer(&plan, &mut state, &doc);

    // The dump holds feedback 1; the default voice holds 6.
    let change = voice(&mut doc, &target, import());
    let next = plan.live_state(&doc).unwrap();
    let update = state.update_to(&next).unwrap();
    state = next;
    let csd = plan
        .restage(&update.values, None)
        .unwrap()
        .playback
        .csd_text;
    assert!(csd.contains(&format!("{name} init 1\n")));
    let batch: Vec<_> = update
        .values
        .iter()
        .map(|v| (v.channel.clone(), v.value))
        .collect();
    seeded(&batch, 1.);
    let undo = doc.replay(&change.inverse).unwrap();
    seeded(&delivered(&plan, &mut state, &doc), 6.);
    doc.replay(&undo.inverse).unwrap();
    seeded(&delivered(&plan, &mut state, &doc), 1.);
}

#[test]
fn a_voice_skips_a_channel_the_running_pass_has_locked() {
    let (mut doc, target) = added();
    automate(&mut doc, &target, true);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut state = plan.live_state(&doc).unwrap();
    let name = channel(&doc, &plan, &target, "common.feedback");
    automate(&mut doc, &target, false);
    defer(&plan, &mut state, &doc);

    let change = voice(&mut doc, &target, import());
    let next = plan.live_state(&doc).unwrap();
    let update = state.update_to(&next).unwrap();
    state = next;
    assert!(update.values.len() > 100);
    assert!(update.values.iter().all(|v| v.channel != name));
    let repeated = plan.restage(&update.values, None).unwrap();
    let seed = |plan: &EnginePlan| plan.controls.iter().find(|c| c.channel == name).cloned();
    assert_eq!(seed(&repeated), seed(&plan));
    let untouched = |batch: Vec<(String, f64)>| {
        assert!(batch.iter().all(|(channel, _)| channel != &name));
    };
    let undo = doc.replay(&change.inverse).unwrap();
    untouched(delivered(&plan, &mut state, &doc));
    doc.replay(&undo.inverse).unwrap();
    untouched(delivered(&plan, &mut state, &doc));
    // The removed automation still sounds, so it also outlasts a single edit.
    voice(&mut doc, &target, set("common.feedback", 4));
    assert!(delivered(&plan, &mut state, &doc).is_empty());
}

#[test]
fn editing_a_disabled_blue_x7_instrument_requires_replay() {
    let (mut doc, target) = added();
    apply(
        &mut doc,
        ArrangementEdit::SetEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    voice(&mut doc, &target, set("common.feedback", 2));
    assert_eq!(
        state
            .update_to(&plan.live_state(&doc).unwrap())
            .unwrap_err(),
        LiveControlError::Unsupported
    );
}

#[test]
fn track_instruments_are_writable_and_the_shared_score_still_refuses() {
    let (doc, target) = added();
    let clipboard = doc.copy_library_instrument(&target).unwrap();
    let instrument = clipboard.xml();
    let instrument = &instrument[instrument.find("<instrument").unwrap()..];
    let xml = XML.replace(
        "  </score>",
        &format!(
            r#"<trackLayerGroup name="Tracks" uniqueId="group"><tracks><track uniqueId="t" name="Voice">{instrument}</track></tracks></trackLayerGroup></score>"#
        ),
    );
    let doc = load(&xml);
    for plan in [
        doc.to_realtime_engine_plan().unwrap(),
        doc.prepare_live_input_plan().unwrap().1,
    ] {
        let state = plan.live_state(&doc).unwrap();
        let writable = plan
            .controls
            .iter()
            .filter(|c| {
                state
                    .manual_preview(&c.owner, &c.parameter_id, c.min)
                    .is_ok()
            })
            .count();
        assert_eq!(writable, 151);
    }
    assert!(doc.prepare_scheduled_score().is_err());
}
