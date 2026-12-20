use blue_data::project::{
    ArrangementActionKind, ArrangementEdit, ArrangementPatch, BlueX7Control, BlueX7Edit,
    BlueX7SysexError, BlueX7SysexPreview, ChangeKind, EditError, InstrumentClipboard,
    InstrumentEdit, ProjectChange, ProjectDocument, ProjectEdit, ProjectOperation,
    inspect_blue_x7_sysex,
};
use std::collections::HashSet;

const XML: &str = include_str!("../../../fixtures/targets.blue");
const CLASS: &str = "blue.orchestra.BlueX7";
const POST: &str = "blueMixerOut aout, aout";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "BlueX7 authoring", "voice");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn rows(doc: &ProjectDocument) -> Vec<blue_data::project::InstrumentTarget> {
    doc.instrument_targets()
        .into_iter()
        .filter(|row| row.kind == CLASS)
        .collect()
}

fn arrangement(doc: &ProjectDocument, op: ArrangementEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(doc.arrangement_patch(op))
}

fn apply(doc: &mut ProjectDocument, op: ArrangementEdit) -> ProjectChange {
    doc.submit(arrangement(doc, op)).unwrap().unwrap()
}

fn add(doc: &mut ProjectDocument) -> String {
    let change = apply(doc, ArrangementEdit::AddBlueX7 {});
    let ChangeKind::Arrangement(change) = change.kind else {
        panic!("{:?}", change.kind)
    };
    assert_eq!(change.action, ArrangementActionKind::Add);
    change.target
}

fn voice(target: &str, edit: BlueX7Edit) -> ArrangementEdit {
    ArrangementEdit::BlueX7 {
        target: target.into(),
        edit,
    }
}

fn set(target: &str, key: &str, value: i64) -> ArrangementEdit {
    voice(
        target,
        BlueX7Edit::SetControl {
            key: key.into(),
            value,
        },
    )
}

fn projected(doc: &ProjectDocument, target: &str, key: &str) -> BlueX7Control {
    doc.blue_x7(target)
        .unwrap()
        .controls
        .into_iter()
        .find(|control| control.key == key)
        .unwrap()
}

fn edit_text(doc: &mut ProjectDocument, target: &str) -> ProjectChange {
    let edit = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: target.into(),
            text: "aResult = aout * 0.5\nouts aResult, aResult".into(),
            comment: Some("Unrelated <note>\n\texact whitespace".into()),
            ..InstrumentEdit::default()
        }),
        ..ProjectEdit::default()
    };
    doc.submit(ProjectOperation::Text(doc.patch(None, edit)))
        .unwrap()
        .unwrap()
}

fn reject(doc: &mut ProjectDocument, op: ProjectOperation, error: EditError) {
    let before = save(doc);
    let revision = doc.revision();
    let state = doc.history_state();
    assert_eq!(doc.submit(op).unwrap_err(), error);
    assert_eq!(save(doc), before);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
}

#[test]
fn default_voice_to_every_control_to_text_csd_and_reload() {
    let mut doc = load(&XML.replace("i1 0 2 440 0.2", "i2 0 2 440 90"));
    let target = add(&mut doc);
    let original = doc.blue_x7(&target).unwrap();
    assert_eq!(original.controls.len(), 151);
    assert_eq!(projected(&doc, &target, "common.algorithm").value, 19);
    assert_eq!(original.operator_sync, [1; 6]);
    assert_eq!(original.operator_pms, [0; 6]);
    assert_eq!(rows(&doc)[0].text.as_deref(), Some(POST));

    for field in &original.controls {
        let value = if field.value == field.max {
            field.min
        } else {
            field.max
        };
        apply(&mut doc, set(&target, &field.key, value));
        assert_eq!(projected(&doc, &target, &field.key).value, value);
    }
    assert_eq!(doc.blue_x7(&target).unwrap().operator_sync, [0; 6]);
    assert_eq!(doc.blue_x7(&target).unwrap().operator_pms, [7; 6]);
    let before = save(&doc);
    let savepoint = doc.history_state();
    let text = edit_text(&mut doc, &target);
    let authored = save(&doc);
    assert_ne!(doc.history_state(), savepoint);
    assert!(doc.to_disk_csd().unwrap().contains("aResult = aout * 0.5"));
    let reopened = load(&authored);
    let reopened_row = &rows(&reopened)[0];
    let authored_row = &rows(&doc)[0];
    assert_eq!(reopened_row.comment, authored_row.comment);
    assert_eq!(reopened_row.text, authored_row.text);
    assert_eq!(reopened_row.global_orc, None);
    assert_eq!(reopened_row.always_on, None);
    assert_eq!(doc.blue_x7(&target), reopened.blue_x7(&reopened_row.id));
    assert_eq!(save(&reopened), authored);
    assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
    assert_eq!(doc.to_csd().unwrap(), reopened.to_csd().unwrap());

    let redo = doc.replay(&text.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.history_state(), savepoint);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
    assert_eq!(rows(&doc)[0].id, target);
}

#[test]
fn atomic_envelope_edits_preserve_redo_and_use_the_owning_assignment() {
    let mut doc = load(XML);
    let first = add(&mut doc);
    let second = add(&mut doc);
    let original = save(&doc);
    let history = doc.history_state();
    let point = |target: &str, level: i64| {
        voice(
            target,
            BlueX7Edit::SetEnvelopePoint {
                operator: Some(1),
                stage: 2,
                rate: 19,
                level,
            },
        )
    };
    let before = doc.revision();
    let change = apply(&mut doc, point(&second, 70));
    assert_eq!(doc.revision(), before + 1);
    let authored = save(&doc);
    assert_eq!(
        projected(&doc, &second, "operator.2.envelope.3.level").value,
        70
    );
    assert_eq!(
        projected(&doc, &first, "operator.2.envelope.3.rate").value,
        25
    );

    let stale = arrangement(&doc, point(&second, 72));
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), history);
    reject(&mut doc, stale, EditError::StaleRevision);
    let bad = arrangement(&doc, point(&second, 100));
    reject(&mut doc, bad, EditError::InvalidBlueX7Value);
    let empty = arrangement(&doc, set(&second, "common.feedback", 6));
    assert!(doc.submit(empty).unwrap().is_none());
    assert_eq!(save(&doc), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);

    let foreign = rows(&load(&authored))[0].id.clone();
    let wrong = arrangement(&doc, point(&foreign, 70));
    reject(&mut doc, wrong, EditError::InvalidInstrumentTarget);
}

#[test]
fn automation_rejects_manual_edits_and_survives_voice_replacement_and_transfer() {
    let mut doc = load(XML);
    let target = add(&mut doc);
    apply(&mut doc, set(&target, "common.feedback", 2));
    let feedback = projected(&doc, &target, "common.feedback");
    let xml = save(&doc).replacen(
        "automationEnabled=\"false\" value=\"2.0\"",
        "automationEnabled=\"true\" value=\"2.0\"",
        1,
    );
    let mut doc = load(&xml);
    let target = rows(&doc)[0].id.clone();
    let row = projected(&doc, &target, "common.feedback");
    assert!(row.automated);
    assert_eq!(row.parameter_id, feedback.parameter_id);
    let manual = arrangement(&doc, set(&target, "common.feedback", 5));
    reject(&mut doc, manual, EditError::AutomatedBlueX7Control);
    let reset = apply(&mut doc, voice(&target, BlueX7Edit::ResetVoice {}));
    let row = projected(&doc, &target, "common.feedback");
    assert!(row.automated);
    assert_eq!(row.value, 6);
    assert_eq!(row.parameter_id, feedback.parameter_id);
    doc.replay(&reset.inverse).unwrap();
    assert_eq!(projected(&doc, &target, "common.feedback").value, 2);

    let copy = doc.copy_library_instrument(&target).unwrap();
    assert_eq!(
        copy,
        InstrumentClipboard::from_library_xml(copy.xml()).unwrap()
    );
    assert_eq!(copy, doc.copy_instrument(&target).unwrap());
    let before = save(&doc);
    let import = apply(
        &mut doc,
        ArrangementEdit::ImportInstrument {
            insert_after: target.clone(),
            xml: copy.xml().into(),
        },
    );
    let inserted = rows(&doc).into_iter().find(|row| row.id != target).unwrap();
    let active = doc.blue_x7(&target).unwrap();
    let duplicate = doc.blue_x7(&inserted.id).unwrap();
    let ids: HashSet<_> = active
        .controls
        .iter()
        .map(|parameter| &parameter.parameter_id)
        .collect();
    for (a, b) in active.controls.iter().zip(duplicate.controls.iter()) {
        assert_eq!(
            (&a.key, a.value, a.automated),
            (&b.key, b.value, b.automated)
        );
        assert!(!ids.contains(&b.parameter_id));
    }
    assert_eq!(save(&load(&save(&doc))), save(&doc));
    let redo = doc.replay(&import.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.blue_x7(&inserted.id).unwrap(), duplicate);
}

fn frame(mut payload: Vec<u8>, bank: bool) -> Vec<u8> {
    let (format, count) = if bank { (9, 32) } else { (0, 1) };
    let checksum = payload
        .iter()
        .copied()
        .fold(0u8, u8::wrapping_add)
        .wrapping_neg()
        & 127;
    let mut data = vec![0xf0, 0x43, 4, format, count, 0];
    data.append(&mut payload);
    data.extend([checksum, 0xf7]);
    data
}

fn single() -> Vec<u8> {
    let mut payload = vec![0; 155];
    // Distinct values at opposite ends test reverse operator ordering.
    payload[16] = 61;
    payload[121] = 91;
    payload[125] = 14;
    payload[134] = 31;
    payload[135] = 2;
    payload[136] = 1;
    payload[141] = 1;
    payload[142] = 5;
    payload[143] = 3;
    payload[145..].copy_from_slice(b"TEST\x00NAME ");
    frame(payload, false)
}

fn bank(velocity_packed: u8) -> Vec<u8> {
    let mut payload = vec![0; 4096];
    // Slot 31 (the last), operator 1 (last within the slot).
    let offset = 31 * 128;
    payload[offset + 97] = 0x2b;
    payload[offset + 98] = velocity_packed;
    payload[offset + 99] = 88;
    payload[offset + 110] = 23;
    payload[offset + 111] = 13;
    payload[offset + 116] = 0x5b;
    payload[offset + 117] = 48;
    payload[offset + 118..].copy_from_slice(b"LAST VOICE");
    frame(payload, true)
}

#[test]
fn single_and_bank_apply_as_independent_undoable_voice_replacements() {
    let mut doc = load(XML);
    let target = add(&mut doc);
    let second = add(&mut doc);
    let second_voice = doc.blue_x7(&second).unwrap();
    edit_text(&mut doc, &target);
    apply(&mut doc, set(&target, "operator.6.enabled", 0));
    let before = save(&doc);
    let data = single();
    assert_eq!(
        inspect_blue_x7_sysex(&data),
        Ok(BlueX7SysexPreview::Single {
            name: "TEST NAME ".into()
        })
    );
    let committed = apply(
        &mut doc,
        voice(
            &target,
            BlueX7Edit::ImportSysex {
                bytes: data,
                slot: None,
            },
        ),
    );
    let expected = [
        ("common.algorithm", 32),
        ("common.feedback", 2),
        ("operator.1.outputLevel", 91),
        ("operator.1.detune", 7),
        ("operator.6.outputLevel", 61),
        ("operator.6.enabled", 1),
        ("lfo.wave", 5),
    ];
    for (key, value) in expected {
        assert_eq!(projected(&doc, &target, key).value, value);
    }
    let first = &rows(&doc)[0];
    assert_eq!(first.name, "BlueX7");
    assert_eq!(first.text.as_deref(), Some(POST));
    assert_eq!(
        first.comment.as_deref(),
        Some("Unrelated <note>\n\texact whitespace")
    );
    let redo = doc.replay(&committed.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(projected(&doc, &target, "common.algorithm").value, 32);

    apply(&mut doc, set(&target, "operator.6.enabled", 0));
    let data = bank(0x18);
    let Ok(BlueX7SysexPreview::Bank { names }) = inspect_blue_x7_sysex(&data) else {
        panic!("Expected bank names")
    };
    assert_eq!(names.len(), 32);
    assert_eq!(names[0], "          ");
    assert_eq!(names[31], "LAST VOICE");
    apply(
        &mut doc,
        voice(
            &target,
            BlueX7Edit::ImportSysex {
                bytes: data,
                slot: Some(31),
            },
        ),
    );
    for (key, value) in [
        ("common.algorithm", 24),
        ("common.feedback", 5),
        ("common.transpose", 48),
        ("operator.1.outputLevel", 88),
        ("operator.1.velocitySensitivity", 6),
        ("operator.1.detune", -3),
        ("operator.1.keyboardRateScaling", 3),
        ("operator.6.enabled", 0),
        ("lfo.wave", 5),
    ] {
        assert_eq!(projected(&doc, &target, key).value, value);
    }
    assert_eq!(doc.blue_x7(&target).unwrap().operator_pms, [5; 6]);
    assert_eq!(doc.blue_x7(&second).unwrap(), second_voice);
    assert_eq!(save(&load(&save(&doc))), save(&doc));
}

#[test]
fn invalid_sysex_and_unnamed_wire_fields_fail_without_mutating() {
    let mut doc = load(XML);
    let target = add(&mut doc);
    let mut bad_checksum = single();
    bad_checksum[6] ^= 1;
    assert!(matches!(
        inspect_blue_x7_sysex(&bad_checksum),
        Err(BlueX7SysexError::Checksum { .. })
    ));
    for (bytes, slot, expected) in [
        (vec![], None, BlueX7SysexError::Size { actual: 0 }),
        (
            single(),
            Some(0),
            BlueX7SysexError::Slot {
                slot: Some(0),
                bank: false,
            },
        ),
        (
            bank(0),
            Some(32),
            BlueX7SysexError::Slot {
                slot: Some(32),
                bank: true,
            },
        ),
        (
            bank(0x20),
            Some(31),
            BlueX7SysexError::Control {
                index: 34,
                actual: 8,
            },
        ),
    ] {
        let op = arrangement(
            &doc,
            voice(&target, BlueX7Edit::ImportSysex { bytes, slot }),
        );
        reject(&mut doc, op, EditError::BlueX7Sysex(expected));
    }

    let patch = doc.arrangement_patch(voice(&target, BlueX7Edit::ResetVoice {}));
    let valid = serde_json::to_value(patch).unwrap();
    assert_eq!(valid["op"]["type"], "blueX7");
    for invalid in [
        serde_json::json!(["common.feedback", 2]),
        serde_json::json!({"type":"setControl","key":"common.feedback","value":2,"extra":false}),
        serde_json::json!({"type":"setControl","key":"common.feedback","value":2.5}),
    ] {
        let mut wire = valid.clone();
        wire["op"]["edit"] = invalid;
        assert!(serde_json::from_value::<ArrangementPatch>(wire).is_err());
    }
}

#[test]
fn legacy_mixed_controls_and_pitch_envelope_restore_their_original_values() {
    let mut doc = load(XML);
    add(&mut doc);
    let xml = save(&doc);
    // Change operator 6 while keeping the shared parameter and operator 1 untouched.
    let mixed = xml
        .rsplit_once("<sync>1</sync>")
        .map(|(before, after)| format!("{before}<sync>0</sync>{after}"))
        .unwrap();
    let mut doc = load(&mixed);
    let target = rows(&doc)[0].id.clone();
    let before = doc.blue_x7(&target).unwrap();
    assert_eq!(before.operator_sync, [1, 1, 1, 1, 1, 0]);
    // Resetting the shared value is still a real edit when one copy differs.
    let reset = apply(
        &mut doc,
        voice(
            &target,
            BlueX7Edit::ResetControl {
                key: "common.oscillatorKeySync".into(),
            },
        ),
    );
    assert_eq!(doc.blue_x7(&target).unwrap().operator_sync, [1; 6]);
    let redo = doc.replay(&reset.inverse).unwrap();
    assert_eq!(doc.blue_x7(&target).unwrap(), before);
    doc.replay(&redo.inverse).unwrap();

    let pitch = apply(
        &mut doc,
        voice(
            &target,
            BlueX7Edit::SetEnvelopePoint {
                operator: None,
                stage: 3,
                rate: 35,
                level: 61,
            },
        ),
    );
    assert_eq!(projected(&doc, &target, "pitchEnvelope.4.rate").value, 35);
    assert_eq!(projected(&doc, &target, "pitchEnvelope.4.level").value, 61);
    doc.replay(&pitch.inverse).unwrap();
    assert_eq!(projected(&doc, &target, "pitchEnvelope.4.rate").value, 50);
    assert_eq!(projected(&doc, &target, "pitchEnvelope.4.level").value, 50);
}
