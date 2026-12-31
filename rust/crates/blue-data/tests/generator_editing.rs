use blue_data::project::{
    ChangeKind, EditError, JMaskGenerationMode, JMaskGenerator, JMaskParameter,
    ObjectPropertiesKind, ProjectDocument, ProjectOperation, SoundObjectContent as Content,
    SoundObjectEdit, SoundObjectPatch, StructureChange, StructureEdit, TimeBehavior, TrackerColumn,
    TrackerColumnKind, TrackerTrack,
};
use serde_json::json;

const PROJECT: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "generators.blue", "generators");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn create(document: &mut ProjectDocument, kind: ObjectPropertiesKind) -> String {
    let layer = document.editable_score_layers()[0].id.clone();
    let op = match kind {
        ObjectPropertiesKind::JMask => StructureEdit::CreateJMask { layer, start: 2. },
        ObjectPropertiesKind::TrackerObject => {
            StructureEdit::CreateTrackerObject { layer, start: 2. }
        }
        _ => panic!("not a generator editor"),
    };
    let patch = document.structure_patch(op);
    let change = document
        .submit(ProjectOperation::Structure(patch))
        .unwrap()
        .unwrap();
    let ChangeKind::Structure(StructureChange::Added { target }) = change.kind else {
        panic!("expected a new placement");
    };
    assert_eq!(
        document
            .structure_placement_key(&target)
            .unwrap()
            .to_opaque_id(),
        target
    );
    assert_eq!(document.object_properties(&target).unwrap().kind, kind);
    target
}

fn patch(doc: &ProjectDocument, target: &str, content: Content) -> SoundObjectPatch {
    doc.sound_object_patch(target.into(), SoundObjectEdit::SetContent { content })
}

#[test]
fn jmask_edits_change_generation_and_preserve_redo_on_invalid_or_noop_requests() {
    let mut doc = load(PROJECT);
    let target = create(&mut doc, ObjectPropertiesKind::JMask);
    let Content::JMask { mut settings } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    assert_eq!(settings.generation_mode, JMaskGenerationMode::Current);
    assert_eq!(settings.seed, "0");
    assert_eq!(
        settings
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["Instrument ID", "Start", "Duration"]
    );
    let before = xml(&doc);
    let csd = doc.to_csd().unwrap();
    let savepoint = doc.history_state();

    settings.seed_used = true;
    settings.seed = "17".into();
    settings.generation_mode = JMaskGenerationMode::Legacy;
    settings.parameters[1].generator = JMaskGenerator::Constant { value: 0.5 };
    settings.parameters.push(JMaskParameter {
        name: "Frequency <Hz>".into(),
        visible: false,
        generator: JMaskGenerator::Random {
            min: 200.,
            max: 400.,
        },
        ..JMaskParameter::default()
    });
    let op = patch(
        &doc,
        &target,
        Content::JMask {
            settings: settings.clone(),
        },
    );
    let change = doc
        .submit(ProjectOperation::SoundObject(op.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::SoundObject);
    assert!(doc.submit(ProjectOperation::SoundObject(op)).is_err());
    let edited_csd = doc.to_csd().unwrap();
    assert_ne!(edited_csd, csd);
    assert!(!doc.test_score_object(&target).unwrap().is_empty());
    let stored = xml(&doc);
    let reopened = load(&stored);
    assert_eq!(reopened.to_csd().unwrap(), edited_csd);
    assert_eq!(xml(&reopened), stored);
    assert!(stored.contains("Frequency &lt;Hz&gt;"));

    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(xml(&doc), before);
    assert_eq!(doc.to_csd().unwrap(), csd);
    let Content::JMask { mut settings } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    let revision = doc.revision();
    settings.seed = "+00".into();
    let op = patch(
        &doc,
        &target,
        Content::JMask {
            settings: settings.clone(),
        },
    );
    assert!(
        doc.submit(ProjectOperation::SoundObject(op))
            .unwrap()
            .is_none()
    );
    settings.seed = "9223372036854775808".into();
    let op = patch(
        &doc,
        &target,
        Content::JMask {
            settings: settings.clone(),
        },
    );
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidJMaskSeed
    );
    settings.seed = "0".into();
    settings.parameters[1].generator = JMaskGenerator::Random { min: 0., max: 1. };
    let op = patch(&doc, &target, Content::JMask { settings });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidJMaskGenerator
    );
    assert_eq!(doc.revision(), revision);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(xml(&doc), stored);
}

#[test]
fn jmask_modifiers_and_tables_are_an_atomic_replayable_edit() {
    use blue_data::project::{JMaskAccumulator, JMaskMask, JMaskQuantizer, JMaskTable};
    let mut doc = load(PROJECT);
    let target = create(&mut doc, ObjectPropertiesKind::JMask);
    let before = xml(&doc);
    let saved = doc.history_state();
    let Content::JMask { mut settings } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    settings.parameters.push(JMaskParameter {
        name: "Frequency".into(),
        generator: JMaskGenerator::oscillator(),
        mask: Some(Box::new(JMaskMask {
            low: 100.,
            high: 500.,
            high_table_enabled: true,
            enabled: true,
            high_table: JMaskTable::with_endpoints(300., 500., 500., 300.),
            ..Default::default()
        })),
        quantizer: Some(Box::new(JMaskQuantizer {
            enabled: true,
            grid_size: 10.,
            ..Default::default()
        })),
        accumulator: Some(Box::new(JMaskAccumulator {
            enabled: true,
            initial_value: 50.,
            ..Default::default()
        })),
        ..Default::default()
    });
    let op = patch(
        &doc,
        &target,
        Content::JMask {
            settings: settings.clone(),
        },
    );
    let forward = doc
        .submit(ProjectOperation::SoundObject(op))
        .unwrap()
        .unwrap();
    let after = xml(&doc);
    let notes = doc.test_score_object(&target).unwrap();
    assert!(!notes.is_empty());
    assert_ne!(doc.history_state(), saved);
    let reopened = load(&after);
    assert_eq!(xml(&reopened), after);
    assert_eq!(doc.to_csd().unwrap(), reopened.to_csd().unwrap());
    let back = doc.replay(&forward.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), before);
    let rev = doc.revision();
    settings.parameters[3]
        .mask
        .as_mut()
        .unwrap()
        .high_table
        .points
        .reverse();
    let op = patch(&doc, &target, Content::JMask { settings });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidJMaskGenerator
    );
    assert_eq!(doc.revision(), rev);
    doc.replay(&back.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    assert_eq!(doc.test_score_object(&target).unwrap(), notes);
}

#[test]
fn nested_jmask_refuses_an_unreopenable_probability_table_and_preserves_redo() {
    let opening = r#"<soundObject type="PolyObject"><soundLayer>"#.repeat(27);
    let closing = "</soundLayer></soundObject>".repeat(27);
    let mut doc = load(&format!(
        r#"<blueData><score><soundObject type="PolyObject"><soundLayer>
        {opening}<soundObject type="JMask"/>{closing}
    </soundLayer></soundObject></score></blueData>"#
    ));
    let timeline = doc.keyed_score_timeline();
    let mut item = &timeline[0].layers[0].objects[0];
    for _ in 0..27 {
        item = &item.layers[0].objects[0];
    }
    let target = item.key.to_opaque_id();
    let before = xml(&doc);
    let Content::JMask { mut settings } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    settings.seed = i64::MIN.to_string();
    let op = patch(
        &doc,
        &target,
        Content::JMask {
            settings: settings.clone(),
        },
    );
    let edit = doc
        .submit(ProjectOperation::SoundObject(op))
        .unwrap()
        .unwrap();
    let expected = xml(&doc);
    let undo = doc.replay(&edit.inverse).unwrap();
    let rev = doc.revision();
    settings.parameters.push(JMaskParameter {
        generator: JMaskGenerator::Probability {
            settings: Default::default(),
        },
        ..Default::default()
    });
    let op = patch(&doc, &target, Content::JMask { settings });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::JMaskXmlLimit
    );
    assert_eq!(doc.revision(), rev);
    assert_eq!(xml(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(xml(&doc), expected);
}

#[test]
fn tracker_authoring_sets_columns_cells_templates_and_undoes_together() {
    let mut doc = load(PROJECT);
    let target = create(&mut doc, ObjectPropertiesKind::TrackerObject);
    let props = doc.object_properties(&target).unwrap();
    assert_eq!(props.time_behavior, TimeBehavior::Repeat);
    assert_eq!(props.repeat_point.unwrap().beats, 16.);
    let Content::TrackerObject { mut grid } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    assert_eq!((grid.steps, grid.steps_per_beat), (64, 4));
    assert!(grid.tracks.is_empty());
    let before = xml(&doc);
    let empty_csd = doc.to_csd().unwrap();
    grid.steps = 8;
    let mut track = TrackerTrack::authored(grid.steps).unwrap();
    assert_eq!(track.columns[0].kind, TrackerColumnKind::Pitch);
    assert_eq!(track.columns[1].name, "db");
    assert_eq!(track.columns[1].range_max, 90.);
    track.name = "Notes".into();
    track.note_template = "i <INSTR_ID> <START> <DUR> <pch> <db>".into();
    track.notes[0].cells = vec!["8.00".into(), "70".into()];
    track.notes[0].tied = true;
    track.notes[4].off = true;
    track.columns[1].using_range = true;
    grid.tracks.push(track);
    let content = Content::TrackerObject { grid: grid.clone() };
    let op = patch(&doc, &target, content.clone());
    let change = doc
        .submit(ProjectOperation::SoundObject(op))
        .unwrap()
        .unwrap();
    let saved = xml(&doc);
    let csd = doc.to_csd().unwrap();
    assert_ne!(csd, empty_csd);
    assert!(doc.test_score_object(&target).unwrap().contains("8.00"));
    assert!(csd.contains("\t8.00\t70"));
    let reopened = load(&saved);
    assert_eq!(reopened.to_csd().unwrap(), csd);
    assert_eq!(xml(&reopened), saved);

    let mut bad = grid.clone();
    bad.tracks[0].notes[0].cells[1] = "90.01".into();
    let op = patch(&doc, &target, Content::TrackerObject { grid: bad });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidTrackerCell {
            track: 0,
            step: 0,
            column: 1,
        }
    );
    grid.tracks[0].notes[0].cells.pop();
    let op = patch(&doc, &target, Content::TrackerObject { grid });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidTrackerDimensions
    );
    assert_eq!(doc.sound_object_content(&target).unwrap(), content);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), saved);
}

#[test]
fn tracker_local_edits_preserve_legacy_duration_surplus_and_scale() {
    let extra = r#"<soundObject type="blue.soundObject.TrackerObject">
      <duration>23</duration><stepsPerBeat>4</stepsPerBeat>
      <trackList><steps>1</steps><track><name>Legacy</name>
        <columns><column><name>pitch</name><type>1</type><outputFrequency>false</outputFrequency>
          <scale><scaleName>Two degree</scaleName><baseFrequency>261.625</baseFrequency>
          <octave>2</octave><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale>
        </column></columns>
        <trackerNotes><trackerNote><field val="8.1"/><field val="Retained &amp; ordered"/></trackerNote></trackerNotes>
      </track></trackList>
    </soundObject>"#;
    let mut doc = load(&PROJECT.replace(
        "      </soundLayer>\n    </soundObject>",
        &format!("{extra}</soundLayer>\n    </soundObject>"),
    ));
    let target = doc
        .object_properties_targets()
        .into_iter()
        .find(|p| p.kind == ObjectPropertiesKind::TrackerObject)
        .unwrap()
        .id;
    let Content::TrackerObject { mut grid } = doc.sound_object_content(&target).unwrap() else {
        panic!()
    };
    let before = xml(&doc);
    let old = grid.tracks[0].clone();
    assert_eq!(old.notes[0].cells, ["8.1", "Retained & ordered"]);
    assert_eq!(old.columns[0].scale.ratios, [1., 1.5]);
    grid.tracks[0].note_template = "i <INSTR_ID> <START> <DUR> <pitch>".into();
    // Shift the legacy track to a new slot while an independent track is added.
    grid.tracks
        .insert(0, TrackerTrack::authored(grid.steps).unwrap());
    let op = patch(&doc, &target, Content::TrackerObject { grid });
    let changed = doc
        .submit(ProjectOperation::SoundObject(op))
        .unwrap()
        .unwrap();
    let saved = xml(&doc);
    assert!(saved.contains("<duration>23.0</duration>"));
    assert!(saved.contains("Retained &amp; ordered"));
    assert_eq!(xml(&load(&saved)), saved);
    doc.replay(&changed.inverse).unwrap();
    assert_eq!(xml(&doc), before);
}

#[test]
fn editor_wire_rejects_unsupported_variants_positional_fields_and_unknown_members() {
    let mut doc = load(PROJECT);
    let id = create(&mut doc, ObjectPropertiesKind::JMask);
    let mut wire =
        serde_json::to_value(patch(&doc, &id, doc.sound_object_content(&id).unwrap())).unwrap();
    assert_eq!(wire["op"]["content"]["kind"], "jMask");
    assert!(serde_json::from_value::<SoundObjectPatch>(wire.clone()).is_ok());
    wire["op"]["content"]["settings"]["parameters"][0]["generator"] = json!({"kind":"oscillator"});
    assert!(serde_json::from_value::<SoundObjectPatch>(wire.clone()).is_err());
    wire["op"]["content"]["settings"]["parameters"][0] =
        json!(["Name", true, {"kind":"constant", "value": 1}]);
    assert!(serde_json::from_value::<SoundObjectPatch>(wire).is_err());

    let id = create(&mut doc, ObjectPropertiesKind::TrackerObject);
    let Content::TrackerObject { mut grid } = doc.sound_object_content(&id).unwrap() else {
        panic!()
    };
    grid.steps = 1;
    grid.tracks.push(TrackerTrack::authored(1).unwrap());
    grid.tracks[0].columns.push(TrackerColumn::default());
    grid.tracks[0].notes[0].cells.push(String::new());
    let mut wire = serde_json::to_value(patch(&doc, &id, Content::TrackerObject { grid })).unwrap();
    assert!(serde_json::from_value::<SoundObjectPatch>(wire.clone()).is_ok());
    wire["op"]["content"]["grid"]["tracks"][0]["columns"][0]["scale"]["extra"] = json!(true);
    assert!(serde_json::from_value::<SoundObjectPatch>(wire).is_err());
}
