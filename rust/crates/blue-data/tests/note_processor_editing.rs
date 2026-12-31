use blue_data::project::{
    ChangeKind, EditError, MidiInputScale, NoteProcessor as Processor, NoteProcessorEdit,
    NoteProcessorKind, NoteProcessorPatch, NoteProcessorTarget as Target, NoteProcessorTuning,
    ProjectDocument, ProjectOperation,
};
use serde_json::json;

const PROJECT: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "processors.blue", "processors");
    assert!(report.ok, "{report:?}");
    doc
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn patch(
    doc: &ProjectDocument,
    target: Target,
    processors: Vec<Processor>,
    save_preset: Option<&str>,
) -> NoteProcessorPatch {
    doc.note_processor_patch(
        target,
        NoteProcessorEdit::Replace {
            processors,
            save_preset: save_preset.map(str::to_owned),
        },
    )
}

fn add(value: f64) -> Processor {
    Processor::Add { field: 4, value }
}

#[test]
fn scopes_preserve_order_and_change_only_the_targeted_phrases() {
    let mut doc = load(PROJECT);
    let timeline = doc.keyed_score_timeline();
    let group = &timeline[0];
    let outer = &group.layers[0];
    let group_target = Target::Group {
        target: group.key.to_opaque_id(),
    };
    let layer_target = Target::Layer {
        target: outer.key.to_opaque_id(),
    };
    let phrase = Target::Placement {
        target: outer.objects[0].key.to_opaque_id(),
    };
    let nested_group = Target::Group {
        target: outer.objects[1].key.to_opaque_id(),
    };
    let nested_phrase = Target::Placement {
        target: outer.objects[1].layers[0].objects[0].key.to_opaque_id(),
    };
    let original = xml(&doc);
    let chain = vec![
        Processor::Multiply {
            field: 4,
            value: 2.,
        },
        add(10.),
    ];
    let first = doc
        .submit(ProjectOperation::NoteProcessors(patch(
            &doc,
            phrase.clone(),
            chain.clone(),
            None,
        )))
        .unwrap()
        .unwrap();
    assert_eq!(first.kind, ChangeKind::NoteProcessors);
    assert_eq!(doc.note_processor_chain(&phrase).unwrap(), chain);
    assert_eq!(doc.note_processor_count(&nested_phrase).unwrap(), 0);
    let result = doc.to_csd().unwrap();
    assert!(result.contains("\t890\t0.2"));
    assert!(result.contains("\t550\t0.2"));

    let scoped = [
        (layer_target.clone(), 5.),
        (nested_group.clone(), 7.),
        (group_target.clone(), 11.),
        (Target::Score, 13.),
    ];
    let mut history = vec![first];
    for (target, delta) in &scoped {
        let edit = patch(&doc, target.clone(), vec![add(*delta)], None);
        history.push(
            doc.submit(ProjectOperation::NoteProcessors(edit))
                .unwrap()
                .unwrap(),
        );
        assert_eq!(doc.note_processor_chain(target).unwrap(), [add(*delta)]);
    }
    assert_eq!(doc.note_processor_count(&phrase).unwrap(), 2);
    assert_eq!(doc.note_processor_count(&nested_phrase).unwrap(), 0);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    let saved = xml(&doc);
    let reopened = load(&saved);
    assert_eq!(reopened.to_csd().unwrap(), doc.to_csd().unwrap());
    assert_eq!(xml(&reopened), saved);
    for change in history.iter().rev() {
        doc.replay(&change.inverse).unwrap();
    }
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.keyed_score_timeline(), timeline);
}

#[test]
fn preset_save_and_chain_replace_publish_as_one_reversible_edit() {
    let mut doc = load(PROJECT);
    let baseline = doc.history_state();
    let initial = xml(&doc);
    let first = doc
        .submit(ProjectOperation::NoteProcessors(patch(
            &doc,
            Target::Score,
            vec![add(1.)],
            Some("Bright"),
        )))
        .unwrap()
        .unwrap();
    let original = xml(&doc);
    let same = patch(&doc, Target::Score, vec![add(1.)], Some("Bright"));
    assert!(
        doc.submit(ProjectOperation::NoteProcessors(same))
            .unwrap()
            .is_none()
    );
    let changed = doc
        .submit(ProjectOperation::NoteProcessors(patch(
            &doc,
            Target::Score,
            vec![add(2.)],
            Some("Bright"),
        )))
        .unwrap()
        .unwrap();
    assert_eq!(doc.note_processor_presets()[0].processors, [add(2.)]);
    let overwritten = doc.replay(&changed.inverse).unwrap();
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.note_processor_presets()[0].processors, [add(1.)]);
    let added = doc.replay(&first.inverse).unwrap();
    assert!(doc.note_processor_presets().is_empty());
    assert_eq!(doc.history_state(), baseline);
    assert_eq!(xml(&doc), initial);
    let redo = doc.replay(&added.inverse).unwrap();
    doc.replay(&overwritten.inverse).unwrap();
    assert_eq!(doc.note_processor_chain(&Target::Score).unwrap(), [add(2.)]);
    assert_eq!(doc.note_processor_presets()[0].processors, [add(2.)]);
    assert!(doc.replay(&redo.inverse).is_err());
}

#[test]
fn preserving_tuning_and_retained_sublist_when_other_rows_change() {
    let payload = r#"<noteProcessorChain>
      <noteProcessor type="blue.noteProcessor.TuningProcessor"><pfield>4</pfield><scale>legacy.scl</scale><baseFrequency>442</baseFrequency></noteProcessor>
      <noteProcessor type="blue.noteProcessor.TuningProcessor"><pfield>5</pfield><scale><scaleName>Legacy</scaleName><octave>2</octave><ratios>1 1.5</ratios></scale></noteProcessor>
      <noteProcessor type="blue.noteProcessor.SubListProcessor"><start>3</start><end>2</end></noteProcessor>
      <noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>5</pfield><value>  2.00  </value></noteProcessor>
    </noteProcessorChain>"#;
    let mut doc = load(&PROJECT.replacen("<score>", &format!("<score>{payload}"), 1));
    let original = doc.note_processor_chain(&Target::Score).unwrap();
    assert!(matches!(&original[0], Processor::Tuning {
        field: 4, tuning: NoteProcessorTuning::External { filename, base_frequency: Some(442.) },
    } if filename == "legacy.scl"));
    assert!(matches!(&original[1], Processor::Tuning {
        field: 5, tuning: NoteProcessorTuning::Embedded { scale },
    } if scale.name == "Legacy" && scale.ratios == [1., 1.5]));
    let mut changed = original.clone();
    changed.swap(0, 1);
    changed.push(add(3.));
    let op = patch(&doc, Target::Score, changed.clone(), Some("Legacy"));
    let history = doc
        .submit(ProjectOperation::NoteProcessors(op))
        .unwrap()
        .unwrap();
    let canonical = xml(&doc);
    let reopened = load(&canonical);
    assert_eq!(
        reopened.note_processor_chain(&Target::Score).unwrap(),
        changed
    );
    assert_eq!(reopened.note_processor_presets()[0].processors, changed);
    doc.replay(&history.inverse).unwrap();
    assert_eq!(doc.note_processor_chain(&Target::Score).unwrap(), original);
}

#[test]
fn track_layer_and_pattern_group_are_eligible_but_wrong_kinds_are_rejected() {
    let mut input = PROJECT.to_owned();
    let end = input.rfind("</score>").unwrap();
    input.insert_str(end, r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="track1"/></tracks></trackLayerGroup><patternsLayerGroup name="Patterns"><patternBeatsLength>4</patternBeatsLength><patternLayers/></patternsLayerGroup>"#);
    let mut doc = load(&input);
    let groups = doc.keyed_score_timeline();
    let track_group = Target::Group {
        target: groups[1].key.to_opaque_id(),
    };
    let track_layer = Target::Layer {
        target: groups[1].layers[0].key.to_opaque_id(),
    };
    let pattern_group = Target::Group {
        target: groups[2].key.to_opaque_id(),
    };
    assert_eq!(
        doc.note_processor_count(&track_group).unwrap_err(),
        EditError::UnsupportedNoteProcessorTarget
    );
    assert_eq!(
        doc.note_processor_count(&Target::Layer {
            target: groups[0].key.to_opaque_id()
        })
        .unwrap_err(),
        EditError::InvalidNoteProcessorTarget
    );
    for target in [track_layer, pattern_group] {
        let check = patch(&doc, target.clone(), vec![add(2.)], None);
        assert!(
            doc.submit(ProjectOperation::NoteProcessors(check))
                .unwrap()
                .is_some()
        );
        assert_eq!(doc.note_processor_chain(&target).unwrap(), [add(2.)]);
    }
}

#[test]
fn defaults_round_trip_and_bad_wire_and_parameters_leave_the_document_unchanged() {
    let mut doc = load(PROJECT);
    let baseline = xml(&doc);
    let revision = doc.revision();
    for processor in [
        Processor::Add {
            field: 0,
            value: 1.,
        },
        Processor::Multiply {
            field: 4,
            value: f64::NAN,
        },
        Processor::Equals {
            field: 4,
            value: "N/A".into(),
        },
        Processor::SubList { start: 2, end: 1 },
        Processor::Tuning {
            field: 3,
            tuning: NoteProcessorTuning::Embedded {
                scale: MidiInputScale::default(),
            },
        },
        Processor::Tuning {
            field: 4,
            tuning: NoteProcessorTuning::External {
                filename: "test.scl".into(),
                base_frequency: Some(0.),
            },
        },
        Processor::Python { code: "\0".into() },
    ] {
        let invalid = patch(&doc, Target::Score, vec![processor], None);
        assert_eq!(
            doc.submit(ProjectOperation::NoteProcessors(invalid))
                .unwrap_err(),
            EditError::InvalidNoteProcessor { index: 0 }
        );
    }
    let invalid = patch(&doc, Target::Score, vec![add(1.)], Some("   "));
    assert_eq!(
        doc.submit(ProjectOperation::NoteProcessors(invalid))
            .unwrap_err(),
        EditError::InvalidNoteProcessorPresetName
    );
    assert_eq!(xml(&doc), baseline);
    assert_eq!(doc.revision(), revision);
    let all = NoteProcessorKind::ALL
        .map(NoteProcessorKind::authored)
        .to_vec();
    let input = patch(&doc, Target::Score, all.clone(), None);
    let wire = serde_json::to_value(input.clone()).unwrap();
    assert_eq!(
        serde_json::from_value::<NoteProcessorPatch>(wire.clone()).unwrap(),
        input
    );
    for (pointer, value) in [
        ("/target", json!(["score"])),
        (
            "/op/processors/0",
            json!({"kind":"retrograde","extra":true}),
        ),
        (
            "/op/processors/0",
            json!({"kind":"tuning","field":4,"tuning":["external","test.scl",null]}),
        ),
    ] {
        let mut malformed = wire.clone();
        *malformed.pointer_mut(pointer).unwrap() = value;
        assert!(serde_json::from_value::<NoteProcessorPatch>(malformed).is_err());
    }
    doc.submit(ProjectOperation::NoteProcessors(input))
        .unwrap()
        .unwrap();
    assert_eq!(doc.note_processor_chain(&Target::Score).unwrap(), all);
    assert_eq!(
        load(&xml(&doc))
            .note_processor_chain(&Target::Score)
            .unwrap(),
        all
    );
    assert!(doc.to_csd().unwrap_err().message.contains("enabled seed"));
    let python = patch(
        &doc,
        Target::Score,
        vec![NoteProcessorKind::Python.authored()],
        None,
    );
    doc.submit(ProjectOperation::NoteProcessors(python))
        .unwrap()
        .unwrap();
    assert!(
        doc.to_csd()
            .unwrap_err()
            .message
            .contains("PythonProcessor requires a Python host")
    );
}
#[test]
fn save_as_publishes_only_the_detached_preset_and_preserves_history() {
    let mut doc = load(PROJECT);
    let current = xml(&doc);
    let before = doc.to_csd().unwrap();
    let preset = |doc: &ProjectDocument, processors| {
        ProjectOperation::NoteProcessors(doc.note_processor_patch(
            Target::Score,
            NoteProcessorEdit::SavePreset {
                name: "Distant".into(),
                processors,
            },
        ))
    };
    assert!(doc.submit(preset(&doc, Vec::new())).is_err());
    let saved = doc.submit(preset(&doc, vec![add(2.)])).unwrap().unwrap();
    let after = xml(&doc);
    assert!(doc.note_processor_chain(&Target::Score).unwrap().is_empty());
    assert_eq!(doc.to_csd().unwrap(), before);
    assert_eq!(
        load(&after).note_processor_presets()[0].processors,
        [add(2.)]
    );
    assert!(doc.submit(preset(&doc, vec![add(2.)])).unwrap().is_none());
    let overwritten = doc.submit(preset(&doc, vec![add(3.)])).unwrap().unwrap();
    assert_eq!(doc.note_processor_presets()[0].processors, [add(3.)]);
    doc.replay(&overwritten.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    let undo = doc.replay(&saved.inverse).unwrap();
    assert_eq!(xml(&doc), current);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(xml(&doc), after);
}

#[test]
fn equivalent_seed_text_keeps_chain_preset_and_redo_intact() {
    let mut doc = load(PROJECT);
    let random = |seed: &str| {
        vec![Processor::RandomAdd {
            field: 4,
            min: 0.,
            max: 1.,
            seed: seed.into(),
            seed_used: true,
        }]
    };
    let edit = |doc: &ProjectDocument, seed: &str| {
        ProjectOperation::NoteProcessors(patch(doc, Target::Score, random(seed), Some("Noise")))
    };
    doc.submit(edit(&doc, "0")).unwrap().unwrap();
    let changed = doc.submit(edit(&doc, "42")).unwrap().unwrap();
    let redo = doc.replay(&changed.inverse).unwrap();
    let before = (doc.revision(), doc.history_state(), xml(&doc));
    assert!(doc.submit(edit(&doc, "+000")).unwrap().is_none());
    let preset = doc.note_processor_patch(
        Target::Score,
        NoteProcessorEdit::SavePreset {
            name: "Noise".into(),
            processors: random(" 0 "),
        },
    );
    assert!(
        doc.submit(ProjectOperation::NoteProcessors(preset))
            .unwrap()
            .is_none()
    );
    assert_eq!(before, (doc.revision(), doc.history_state(), xml(&doc)));
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.note_processor_chain(&Target::Score).unwrap(),
        random("42")
    );
    assert_eq!(doc.note_processor_presets()[0].processors, random("42"));
}

#[test]
fn historical_equals_text_survives_sibling_edits_and_presets_without_relaxing_authoring() {
    let payload = r#"<score><noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.EqualsProcessor">
            <pfield>5</pfield><value>&quot;Flute&quot;</value>
        </noteProcessor>
    </noteProcessorChain>"#;
    let source = include_str!("../../../fixtures/sine.blue").replacen("<score>", payload, 1);
    let mut doc = load(&source);
    let baseline = xml(&doc);
    let literal = Processor::Equals {
        field: 5,
        value: r#""Flute""#.into(),
    };
    assert_eq!(
        doc.note_processor_chain(&Target::Score).unwrap(),
        std::slice::from_ref(&literal)
    );
    assert!(doc.to_csd().is_err());
    assert!(doc.to_disk_csd().is_err());
    let rows = vec![literal.clone(), add(1.)];
    let op = patch(&doc, Target::Score, rows.clone(), Some("Legacy"));
    let changed = doc
        .submit(ProjectOperation::NoteProcessors(op))
        .unwrap()
        .unwrap();
    let reopened = load(&xml(&doc));
    assert_eq!(reopened.note_processor_chain(&Target::Score).unwrap(), rows);
    assert_eq!(reopened.note_processor_presets()[0].processors, rows);
    let undo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(xml(&doc), baseline);
    for (field, value) in [(4, r#""Flute""#), (5, "N/A"), (5, "2\n3")] {
        let op = patch(
            &doc,
            Target::Score,
            vec![Processor::Equals {
                field,
                value: value.into(),
            }],
            None,
        );
        assert_eq!(
            doc.submit(ProjectOperation::NoteProcessors(op))
                .unwrap_err(),
            EditError::InvalidNoteProcessor { index: 0 }
        );
        assert_eq!(xml(&doc), baseline);
    }
    doc.replay(&undo.inverse).unwrap();
    let fix = patch(&doc, Target::Score, vec![add(2.)], None);
    doc.submit(ProjectOperation::NoteProcessors(fix))
        .unwrap()
        .unwrap();
    assert!(doc.to_csd().is_ok());
    let import = patch(&doc, Target::Score, vec![literal], None);
    doc.submit(ProjectOperation::NoteProcessors(import))
        .unwrap()
        .unwrap();
    assert!(doc.to_csd().is_err());
}

fn sublist_source(start: &str, end: &str) -> String {
    let chain = format!(
        r#"<score><noteProcessorChain>
      <noteProcessor type="blue.noteProcessor.SubListProcessor">
        <start>{start}</start><end>{end}</end>
      </noteProcessor>
    </noteProcessorChain>"#
    );
    include_str!("../../../fixtures/sine.blue")
        .replacen("<score>", &chain, 1)
        .replace("i1 0 2 440 0.2", "i1 0.5 0.25 440 0.2\ni1 1 1 220 0.4")
}

#[test]
fn signed_sublist_xml_preserves_the_authored_start_and_normalizes_execution_only() {
    let first = load(&sublist_source("1", "1"));
    for start in [0, -1, i32::MIN] {
        let mut doc = load(&sublist_source(&start.to_string(), "1"));
        let saved = xml(&doc);
        assert!(saved.contains(&format!("<start>{start}</start>")));
        assert_eq!(xml(&load(&saved)), saved);
        assert_eq!(doc.to_csd().unwrap(), first.to_csd().unwrap());
        assert_eq!(doc.to_disk_csd().unwrap(), first.to_disk_csd().unwrap());
        let row = Processor::SubList { start, end: 1 };
        assert_eq!(
            doc.note_processor_chain(&Target::Score).unwrap(),
            std::slice::from_ref(&row)
        );
        let wire = serde_json::to_value(&row).unwrap();
        assert_eq!(wire, json!({"kind":"subList","start":start,"end":1}));
        assert_eq!(serde_json::from_value::<Processor>(wire).unwrap(), row);
        let rows = vec![row, add(10.)];
        let op = patch(&doc, Target::Score, rows.clone(), Some("Legacy"));
        let changed = doc
            .submit(ProjectOperation::NoteProcessors(op))
            .unwrap()
            .unwrap();
        let after = xml(&doc);
        let reopened = load(&after);
        assert_eq!(reopened.note_processor_chain(&Target::Score).unwrap(), rows);
        assert_eq!(reopened.note_processor_presets()[0].processors, rows);
        let undo = doc.replay(&changed.inverse).unwrap();
        assert_eq!(xml(&doc), saved);
        let bad = patch(
            &doc,
            Target::Score,
            vec![Processor::SubList { start, end: 2 }],
            None,
        );
        assert!(doc.submit(ProjectOperation::NoteProcessors(bad)).is_err());
        assert_eq!(xml(&doc), saved);
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(xml(&doc), after);
    }
}

#[test]
fn signed_sublist_still_rejects_bad_bounds_and_new_nonpositive_edits() {
    let mut doc = load(&sublist_source("2147483647", "2147483647"));
    let saved = xml(&doc);
    assert_eq!(
        doc.note_processor_chain(&Target::Score).unwrap(),
        [Processor::SubList {
            start: i32::MAX,
            end: i32::MAX as u32
        }]
    );
    assert!(
        doc.to_csd()
            .unwrap()
            .lines()
            .all(|line| !line.starts_with("i1\t"))
    );
    for start in [0, -1, i32::MIN] {
        let op = patch(
            &doc,
            Target::Score,
            vec![Processor::SubList { start, end: 2 }],
            None,
        );
        assert_eq!(
            doc.submit(ProjectOperation::NoteProcessors(op))
                .unwrap_err(),
            EditError::InvalidNoteProcessor { index: 0 }
        );
        assert_eq!(xml(&doc), saved);
    }
    for (start, end) in [
        ("-2147483649", "1"),
        ("2147483648", "1"),
        ("1", "0"),
        ("1", "-1"),
        ("1", "2147483648"),
        ("1.5", "1"),
    ] {
        assert!(
            !doc.load_xml(&sublist_source(start, end), "invalid", "invalid")
                .ok
        );
        assert_eq!(xml(&doc), saved);
    }
}

#[test]
fn historical_equals_keeps_whitespace_in_xml_only() {
    let source = include_str!("../../../fixtures/sine.blue").replacen(
        "<score>",
        r#"<score><noteProcessorChain><noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>5</pfield><value>&#9;2.50&#13;&#10;</value></noteProcessor></noteProcessorChain>"#,
        1,
    );
    let doc = load(&source);
    let saved = xml(&doc);
    let reopened = load(&saved);
    assert_eq!(xml(&reopened), saved);
    assert_eq!(
        reopened.note_processor_chain(&Target::Score).unwrap(),
        [Processor::Equals {
            field: 5,
            value: "\t2.50\r\n".into()
        }]
    );
    for csd in [reopened.to_csd().unwrap(), reopened.to_disk_csd().unwrap()] {
        assert!(csd.contains("i1\t0.0\t2\t440\t2.50\n"));
    }
}
