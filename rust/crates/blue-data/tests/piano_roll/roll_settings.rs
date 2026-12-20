use super::{
    CUSTOM, EXAMPLE, add_note, append_to_nested_layer, csd, load, operation, set_properties, xml,
};
use blue_data::project::{ChangeKind, EditError, PianoRollEdit, PianoRollPatch};
use serde_json::json;

#[test]
fn edits_and_replays_roll_settings_preserving_scale_notes_and_named_instrument_text() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let original = doc.piano_roll(target).unwrap();
    let sibling_roll = doc.piano_roll(sibling).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_csd = csd(&doc);
    let initial_state = doc.history_state();
    assert_eq!(original.instrument_id, "1");
    assert_eq!(original.scale_name, "bohlen-p_et.scl");
    assert_eq!(original.base_frequency, 261.62558);
    assert_eq!(original.pch_generation_method, 0);
    assert_eq!(original.transposition, 0);

    let instrument = " \u{feff}Lead Voice \r\n";
    let template = " i <INSTR_ID> <START> <DUR> <FREQ> 900 \r\n";
    let settings = set_properties(instrument, template, 196., 2, 2);
    assert_eq!(settings.label(), "Edit Piano Roll Properties");
    let change = doc
        .submit(operation(&doc, target, settings))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 1);
    let edited = doc.piano_roll(target).unwrap();
    assert_eq!(edited.instrument_id, instrument);
    assert_eq!(edited.template, template);
    assert_eq!(edited.base_frequency, 196.);
    assert_eq!(edited.pch_generation_method, 2);
    assert_eq!(edited.transposition, 2);
    assert_eq!(edited.scale_name, original.scale_name);
    assert_eq!(edited.notes, original.notes);
    assert!(edited.midi);
    assert_eq!(edited.degrees, 12);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_roll);
    let edited_xml = xml(&doc);
    let scales = |text: &str| -> Vec<String> {
        text.split("<ratios>")
            .skip(1)
            .map(|part| part.split_once("</ratios>").unwrap().0.to_owned())
            .collect()
    };
    assert_eq!(scales(&edited_xml), scales(&initial_xml));
    assert!(edited_xml.contains("Lead Voice &#13;\n</instrumentId>"));
    let edited_csd = csd(&doc);
    assert_ne!(edited_csd, initial_csd);
    assert!(
        edited_csd
            .iter()
            .all(|profile| profile.contains("i\"Lead Voice\"\t5.0\t3\t98\t900"))
    );

    let reopened = load(&edited_xml);
    let reopened_target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(
        reopened.piano_roll(reopened_target).unwrap(),
        blue_data::project::PianoRollProjection {
            id: reopened_target.clone(),
            ..edited
        }
    );
    assert_eq!(xml(&reopened), edited_xml);
    assert_eq!(csd(&reopened), edited_csd);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), initial_state);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(doc.piano_roll(target).unwrap(), original);
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(csd(&doc), initial_csd);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), edited_xml);
    assert_eq!(csd(&doc), edited_csd);
}

#[test]
fn named_instrument_delimiters_do_not_truncate_generated_notes() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let initial = doc.piano_roll(target).unwrap();
    let named = set_properties(
        "Lead; Voice // 2",
        &initial.template,
        initial.base_frequency,
        0,
        0,
    );
    doc.submit(operation(&doc, target, named)).unwrap().unwrap();
    assert!(csd(&doc).iter().all(|profile| {
        profile.contains("i\"Lead; Voice // 2\"\t5.0\t3\t261.62558\t261.62558\t80\t0\t1")
    }));

    for instrument in ["Lead\" 0 1 ;", "2 0 1 //", "Lead\nVoice", "Lead\\"] {
        let invalid = set_properties(instrument, &initial.template, initial.base_frequency, 0, 0);
        doc.submit(operation(&doc, target, invalid))
            .unwrap()
            .unwrap();
        assert_eq!(
            doc.to_csd().unwrap_err().message,
            "Piano roll instrument ID cannot be rendered as a single score field."
        );
    }
}

#[test]
fn invalid_and_unchanged_roll_settings_leave_revision_and_redo_intact() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let initial = doc.piano_roll(target).unwrap();
    let stay = set_properties(
        &initial.instrument_id,
        &initial.template,
        initial.base_frequency,
        initial.pch_generation_method,
        initial.transposition,
    );
    let stale = operation(&doc, target, stay.clone());
    let change = doc
        .submit(operation(
            &doc,
            target,
            set_properties("2", &initial.template, 440., 1, 5),
        ))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&change.inverse).unwrap();
    let before_xml = xml(&doc);
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_revision = doc.revision();
    let before_state = doc.history_state();

    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert!(doc.submit(operation(&doc, target, stay)).unwrap().is_none());
    for (edit, error) in [
        (
            set_properties("bad\0", "i1 0 1", 100., 1, 2),
            EditError::InvalidProjectText,
        ),
        (
            set_properties("2", "i1\x0b", 100., 1, 2),
            EditError::InvalidProjectText,
        ),
        (
            set_properties("2", "i1 0 1", 0., 1, 2),
            EditError::InvalidPianoRollBaseFrequency,
        ),
        (
            set_properties("2", "i1 0 1", -1., 1, 2),
            EditError::InvalidPianoRollBaseFrequency,
        ),
        (
            set_properties("2", "i1 0 1", f64::NAN, 1, 2),
            EditError::InvalidPianoRollBaseFrequency,
        ),
        (
            set_properties("2", "i1 0 1", f64::INFINITY, 1, 2),
            EditError::InvalidPianoRollBaseFrequency,
        ),
        (
            set_properties("2", "i1 0 1", 100., -1, 2),
            EditError::InvalidPianoRollPitchMethod,
        ),
        (
            set_properties("2", "i1 0 1", 100., 3, 2),
            EditError::InvalidPianoRollPitchMethod,
        ),
        (
            set_properties("2", "i1 0 1", 100., 1, i64::from(i32::MAX) + 1),
            EditError::InvalidPianoRollTransposition,
        ),
        (
            set_properties("2", "i1 0 1", 100., 1, i64::from(i32::MIN) - 1),
            EditError::InvalidPianoRollTransposition,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, target, edit)).unwrap_err(),
            error
        );
    }
    assert_eq!(doc.revision(), before_revision);
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(doc.piano_roll(target).unwrap(), initial);
    assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
    assert_eq!(xml(&doc), before_xml);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap().instrument_id, "2");
}

#[test]
fn roll_template_collision_rejects_instead_of_losing_the_override_on_reload() {
    let mut doc = load(&append_to_nested_layer(CUSTOM));
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, add_note(2., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let initial = doc.piano_roll(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_keys = doc.piano_note_keys(target).unwrap();
    let initial_state = doc.history_state();
    let initial_revision = doc.revision();
    let override_template = "i2 <START> <DUR> <FREQ> <AMP>";
    let edit = set_properties("2", override_template, 440., 2, -2);
    assert_eq!(
        doc.submit(operation(&doc, target, edit)).unwrap_err(),
        EditError::PianoNoteTemplateCollision
    );
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), initial_keys);
    assert_eq!(doc.history_state(), initial_state);
    assert_eq!(doc.revision(), initial_revision);

    let new_template = "i3 <START> <DUR> <FREQ> <AMP>";
    let change = doc
        .submit(operation(
            &doc,
            target,
            set_properties("1", new_template, 440., 1, 0),
        ))
        .unwrap()
        .unwrap();
    let changed_xml = xml(&doc);
    let mut reopened = load(&changed_xml);
    assert_eq!(xml(&reopened), changed_xml);
    let reopened_target = &reopened.piano_roll_targets()[0].id;
    reopened
        .submit(operation(
            &reopened,
            reopened_target,
            set_properties("1", "i4 <START> <DUR> <FREQ> <AMP>", 220., 0, 0),
        ))
        .unwrap()
        .unwrap();
    let roll = reopened.piano_roll(reopened_target).unwrap();
    // Copy each note separately so the historical pitch can anchor to a valid cell.
    let inherited = reopened
        .copy_piano_notes(reopened_target, &[1])
        .unwrap()
        .paste_at(&roll, 3., 8, 0)
        .unwrap();
    let explicit = reopened
        .copy_piano_notes(reopened_target, &[0])
        .unwrap()
        .paste_at(&roll, 3., 8, 0)
        .unwrap();
    let PianoRollEdit::PasteNotes { notes: inherited } = inherited else {
        unreachable!()
    };
    let PianoRollEdit::PasteNotes { notes: explicit } = explicit else {
        unreachable!()
    };
    assert_eq!(inherited[0].note_template, None);
    assert_eq!(
        explicit[0].note_template.as_deref(),
        Some(override_template)
    );

    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap(), initial);
    assert_eq!(doc.piano_note_keys(target).unwrap(), initial_keys);
    assert_eq!(xml(&doc), initial_xml);
}

#[test]
fn signed_transposition_limits_reload_and_frequency_overflow_is_a_compile_error() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let original = doc.piano_roll(target).unwrap();
    for (transposition, first_pitch) in [
        (i64::from(i32::MAX), "2147483743"),
        (i64::from(i32::MIN), "-2147483552"),
    ] {
        doc.submit(operation(
            &doc,
            target,
            set_properties("1", &original.template, 261.62558, 2, transposition),
        ))
        .unwrap()
        .unwrap();
        let saved = xml(&doc);
        let reopened = load(&saved);
        let reopened_target = &reopened.piano_roll_targets()[0].id;
        assert_eq!(
            reopened.piano_roll(reopened_target).unwrap().transposition,
            transposition
        );
        assert_eq!(xml(&reopened), saved);
        assert!(csd(&reopened).iter().all(|profile| {
            profile.contains(&format!("i1\t5.0\t3\t{first_pitch}\t{first_pitch}"))
        }));
    }
    doc.submit(operation(
        &doc,
        target,
        set_properties("1", &original.template, 261.62558, 0, i64::from(i32::MAX)),
    ))
    .unwrap()
    .unwrap();
    assert_eq!(doc.to_csd().unwrap_err().message, "Frequency overflow.");
    assert_eq!(
        doc.to_disk_csd().unwrap_err().message,
        "Frequency overflow."
    );
    assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
}

#[test]
fn roll_settings_patch_accepts_only_the_five_named_editable_values() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let patch = doc.piano_roll_patch(target, set_properties("2", "i2 0 1", 196., 1, 3));
    let value = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        value["op"],
        json!({
            "type": "setProperties", "instrumentId": "2", "template": "i2 0 1",
            "baseFrequency": 196.0, "pchGenerationMethod": 1, "transposition": 3
        })
    );
    assert_eq!(
        serde_json::from_value::<PianoRollPatch>(value.clone()).unwrap(),
        patch
    );

    let mut missing = value["op"].clone();
    missing.as_object_mut().unwrap().remove("template");
    let mut extra = value["op"].clone();
    extra["scaleName"] = json!("some other scale");
    let mut fractional = value["op"].clone();
    fractional["transposition"] = json!(0.5);
    for op in [
        missing,
        extra,
        fractional,
        json!(["setProperties", "2", "i2 0 1", 196, 1, 3]),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(rejected).is_err());
    }
}

#[test]
fn raw_instrument_name_preserves_spaces_and_rejects_unsafe_field_text() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let initial = doc.piano_roll(target).unwrap();
    let raw_template = r#"i "<INSTR_NAME>" <START> <DUR> <FREQ> 900"#;
    let safe = set_properties(" Lead Voice ", raw_template, initial.base_frequency, 0, 0);
    doc.submit(operation(&doc, target, safe)).unwrap().unwrap();
    assert!(
        csd(&doc)
            .iter()
            .all(|profile| { profile.contains("i\" Lead Voice \"\t5.0\t3\t261.62558\t900") })
    );

    for (instrument, template) in [
        ("Lead\" 0 1 ;", raw_template),
        ("Lead\nVoice", raw_template),
        ("Lead\\", raw_template),
        ("Lead\tVoice", raw_template),
        ("2 0 1 ;", "i <INSTR_NAME> <START> <DUR> <FREQ>"),
        ("2 0 1 //", "i<INSTR_NAME> <START> <DUR> <FREQ>"),
        ("Lead\rVoice", raw_template),
        ("Lead\u{0085}Voice", raw_template),
        ("Lead <INSTR_NAME>\n", initial.template.as_str()),
    ] {
        let edit = set_properties(instrument, template, initial.base_frequency, 0, 0);
        doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(
            doc.to_csd().unwrap_err().message,
            "Piano roll instrument name cannot be rendered as a single score field."
        );
    }
}

#[test]
fn note_template_rejects_oversized_direct_and_introduced_substitutions() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let initial = doc.piano_roll(target).unwrap();
    let long_name = "Lead".repeat(2048);
    let id_template = "<INSTR_ID>".repeat(2048);
    let raw_template = "<INSTR_NAME>".repeat(2100);
    let cascading_name = "<INSTR_NAME>".repeat(1300);
    for (instrument, template) in [
        (long_name.as_str(), id_template.as_str()),
        (long_name.as_str(), raw_template.as_str()),
        (cascading_name.as_str(), initial.template.as_str()),
    ] {
        let edit = set_properties(instrument, template, initial.base_frequency, 0, 0);
        doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(
            doc.to_csd().unwrap_err().message,
            "Piano roll note template expansion exceeds 16 MiB."
        );
    }
}

#[test]
fn template_expansion_preserves_later_builtin_and_custom_placeholders() {
    let source = EXAMPLE.replacen(
        "<pianoNote>",
        r#"<fieldDef name="SOUND" fieldType="CONTINUOUS" min="0" max="10" default="7"/><pianoNote>"#,
        1,
    );
    let mut doc = load(&source);
    let target = &doc.piano_roll_targets()[0].id;
    let initial = doc.piano_roll(target).unwrap();
    let settings = set_properties(
        "Voice <START> <FREQ> <SOUND>",
        "i <INSTR_ID> <START> <DUR> <FREQ> <SOUND>",
        initial.base_frequency,
        0,
        0,
    );
    doc.submit(operation(&doc, target, settings))
        .unwrap()
        .unwrap();
    assert!(
        csd(&doc)
            .iter()
            .all(|profile| { profile.contains("i\"Voice 0 261.62558 7\"\t5.0\t3\t261.62558\t7") })
    );
}
