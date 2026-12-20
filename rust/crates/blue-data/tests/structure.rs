use blue_data::project::{
    ChangeKind, EditError, PatternCell, PatternGridEdit, PianoFieldType, PianoRollEdit,
    ProjectChange, ProjectDocument, ProjectEdit, ProjectOperation, StructureChange, StructureEdit,
    StructurePatch,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const LAYER_START: &str = r#"<soundLayer name="Layer 1">"#;
const TRACK: &str = r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="mixed">"#;
const END_TRACK: &str = "</track></tracks></trackLayerGroup>";

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "structure.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn layer_contents(contents: &str) -> String {
    let mut xml = XML.to_owned();
    let start = xml.find(LAYER_START).unwrap() + LAYER_START.len();
    let end = xml.rfind("</soundLayer>").unwrap();
    xml.replace_range(start..end, contents);
    xml
}

fn append_group(group: &str) -> String {
    let score_end = XML.rfind("</score>").unwrap();
    let mut xml = XML.to_owned();
    xml.insert_str(score_end, group);
    xml
}

fn phrase(name: &str, timing: &str, pitch: u32) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.GenericScore">
             <name>{name}</name>{timing}<score>i1 0 2 {pitch} 0.2</score>
           </soundObject>"#
    )
}

fn operation(document: &ProjectDocument, op: StructureEdit) -> ProjectOperation {
    ProjectOperation::Structure(document.structure_patch(op))
}

fn submit(document: &mut ProjectDocument, op: StructureEdit) -> ProjectChange {
    let operation = operation(document, op);
    document.submit(operation).unwrap().unwrap()
}

fn added(change: &ProjectChange) -> &str {
    let ChangeKind::Structure(StructureChange::Added { target }) = &change.kind else {
        panic!("expected an added target");
    };
    target
}

fn removed(change: &ProjectChange) -> &str {
    let ChangeKind::Structure(StructureChange::Removed { target }) = &change.kind else {
        panic!("expected a removed target");
    };
    target
}

#[test]
fn create_in_an_empty_layer_matches_defaults_and_restores_exact_key() {
    let mut document = load(&layer_contents(
        "<backgroundColor>1193046</backgroundColor>",
    ));
    let layer = document.editable_score_layers().remove(0);
    let view = document.keyed_score_timeline();
    assert_eq!(layer.path, [0, 0]);
    assert_eq!(layer.id, view[0].layers[0].key.to_opaque_id());
    assert!(document.score_targets().is_empty());
    let before = save(&document);
    let csd = document.to_csd().unwrap();

    let change = submit(
        &mut document,
        StructureEdit::Create {
            layer: layer.id,
            start: 1.25,
        },
    );
    let target = added(&change);
    let targets = document.score_targets();
    assert_eq!(targets[0].id, target);
    assert_eq!(targets[0].name, "GenericScore");
    assert_eq!(targets[0].text, "i1 0 2 3 4 5");
    let timeline = document.keyed_score_timeline();
    let phrase = &timeline[0].layers[0].objects[0];
    assert_eq!(phrase.start_beat, 1.25);
    assert_eq!(phrase.duration_beats, 4.);
    assert_eq!(phrase.color, 0x0012_3456);
    let after = save(&document);
    assert_eq!(
        after
            .matches("<backgroundColor>1193046</backgroundColor>")
            .count(),
        2
    );
    assert!(after.contains("<timeBehavior>0</timeBehavior>"));
    let after_csd = document.to_csd().unwrap();
    assert_ne!(after_csd, csd);
    let reloaded = load(&after);
    assert_ne!(reloaded.score_targets()[0].id, target);
    assert_eq!(reloaded.score_targets()[0].text, targets[0].text);
    assert_eq!(save(&reloaded), after);
    assert_eq!(reloaded.to_csd().unwrap(), after_csd);

    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(removed(&redo), target);
    assert_eq!(document.keyed_score_timeline(), view);
    assert_eq!(save(&document), before);
    assert_eq!(document.to_csd().unwrap(), csd);
    let restored = document.replay(&redo.inverse).unwrap();
    assert_eq!(added(&restored), target);
    assert_eq!(document.keyed_score_timeline(), timeline);
    assert_eq!(save(&document), after);
}

#[test]
fn duplicate_follows_source_end_preserves_authored_units_and_edits_independently() {
    let timing = r#"<startTime type="FRAME"><frameNumber>11025</frameNumber></startTime>
                    <subjectiveDuration type="SECONDS"><totalSeconds>1.75</totalSeconds></subjectiveDuration>"#;
    let mut document = load(&layer_contents(&phrase("Source", timing, 440)));
    let source = document.score_targets().remove(0);
    let original_xml = save(&document);
    let original_csd = document.to_csd().unwrap();

    let change = submit(
        &mut document,
        StructureEdit::Duplicate {
            target: source.id.clone(),
        },
    );
    let target = added(&change);
    let timeline = document.keyed_score_timeline();
    let siblings = &timeline[0].layers[0].objects;
    assert_eq!(
        siblings[1].start_beat,
        siblings[0].start_beat + siblings[0].duration_beats
    );
    assert_eq!(siblings[1].duration_beats, 1.75);
    assert_eq!(siblings[1].name, "Source");
    assert_ne!(siblings[1].key, siblings[0].key);
    assert_eq!(siblings[1].target.as_deref(), Some(target));
    let duplicates = document.score_targets();
    assert_eq!(duplicates[0], source);
    assert_eq!(duplicates[1].text, source.text);
    let duplicate_xml = save(&document);
    assert!(duplicate_xml.contains("<frameNumber>88200</frameNumber>"));
    assert_eq!(
        duplicate_xml
            .matches("<totalSeconds>1.75</totalSeconds>")
            .count(),
        2
    );

    let modified = document.patch(
        Some(target.into()),
        ProjectEdit {
            score_text: Some("i1 0 2 660 0.2".into()),
            ..Default::default()
        },
    );
    let modified = document
        .submit(ProjectOperation::Text(modified))
        .unwrap()
        .unwrap();
    assert_eq!(document.score_targets()[0], source);
    assert_eq!(document.score_targets()[1].id, target);
    assert!(document.score_targets()[1].text.contains("660"));
    assert_eq!(document.keyed_score_timeline(), timeline);
    assert!(document.replay(&change.inverse).is_err());

    let redo_text = document.replay(&modified.inverse).unwrap();
    let redo_duplicate = document.replay(&change.inverse).unwrap();
    assert_eq!(removed(&redo_duplicate), target);
    assert_eq!(save(&document), original_xml);
    assert_eq!(document.to_csd().unwrap(), original_csd);
    let restored = document.replay(&redo_duplicate.inverse).unwrap();
    assert_eq!(added(&restored), target);
    assert_eq!(save(&document), duplicate_xml);
    document.replay(&redo_text.inverse).unwrap();
    assert_eq!(document.score_targets()[0], source);
    assert!(document.to_csd().unwrap().contains("660"));
}

#[test]
fn nested_create_and_delete_reconcile_only_the_addressed_phrase() {
    let mut document = load(XML);
    let layers = document.editable_score_layers();
    assert_eq!(
        layers
            .iter()
            .map(|layer| layer.path.as_slice())
            .collect::<Vec<_>>(),
        [&[0, 0][..], &[0, 0, 1, 0][..]]
    );
    let before = document.keyed_score_timeline();
    assert_eq!(
        layers[1].id,
        before[0].layers[0].objects[1].layers[0].key.to_opaque_id()
    );
    let original = save(&document);

    let created = submit(
        &mut document,
        StructureEdit::Create {
            layer: layers[1].id.clone(),
            start: 0.5,
        },
    );
    let made = added(&created);
    let with_new = document.keyed_score_timeline();
    assert_eq!(
        with_new[0].layers[0].objects[0],
        before[0].layers[0].objects[0]
    );
    let nested = &with_new[0].layers[0].objects[1].layers[0].objects;
    assert_eq!(nested[1].target.as_deref(), Some(made));
    let target = nested[0].target.clone().unwrap();
    let with_created = save(&document);
    let csd = document.to_csd().unwrap();

    let deleted = submit(
        &mut document,
        StructureEdit::Delete {
            target: target.clone(),
        },
    );
    assert_eq!(removed(&deleted), target);
    let stale = document.patch(
        Some(target.clone()),
        ProjectEdit {
            score_text: Some("must not reach another phrase".into()),
            ..Default::default()
        },
    );
    assert!(document.submit(ProjectOperation::Text(stale)).is_err());
    let after_delete = document.keyed_score_timeline();
    assert_eq!(
        after_delete[0].layers[0].objects[1].layers[0].objects,
        [nested[1].clone()]
    );

    let redo_delete = document.replay(&deleted.inverse).unwrap();
    assert_eq!(added(&redo_delete), target);
    assert_eq!(document.keyed_score_timeline(), with_new);
    assert_eq!(save(&document), with_created);
    assert_eq!(document.to_csd().unwrap(), csd);
    assert_eq!(removed(&document.replay(&created.inverse).unwrap()), made);
    assert_eq!(save(&document), original);
}

#[test]
fn deleting_middle_track_phrase_restores_multiple_clips_on_both_sides() {
    let audio = |name| {
        format!(r#"<audioClip><audioFile>{name}.wav</audioFile><duration>1</duration></audioClip>"#)
    };
    let parts = [
        audio("opening"),
        phrase("Alpha", "", 330),
        audio("front1"),
        audio("front2"),
        phrase("Middle", "", 440),
        audio("back1"),
        audio("back2"),
        phrase("Omega", "", 550),
        audio("closing"),
    ];
    let xml = append_group(&format!("{TRACK}{}{END_TRACK}", parts.concat()));
    let mut document = load(&xml);
    let editable = document.editable_score_layers();
    assert_eq!(editable[2].path, [1, 0]);
    let before = save(&document);
    let timeline = document.keyed_score_timeline();
    let track = &timeline[1].layers[0];
    let generic = &track.objects[1];
    let target = generic.target.clone().unwrap();

    let deleted = submit(
        &mut document,
        StructureEdit::Delete {
            target: target.clone(),
        },
    );
    assert_eq!(removed(&deleted), target);
    let after = save(&document);
    assert!(!after.contains("<name>Middle</name>"));
    let ordered = [
        "opening.wav",
        "Alpha",
        "front1.wav",
        "front2.wav",
        "back1.wav",
        "back2.wav",
        "Omega",
        "closing.wav",
    ];
    let slots = ordered.map(|name| after.find(name).unwrap());
    assert!(slots.windows(2).all(|pair| pair[0] < pair[1]));
    let current = document.keyed_score_timeline();
    assert_eq!(
        current[1].layers[0].audio_clip_count,
        track.audio_clip_count
    );
    assert_eq!(
        current[1].layers[0].objects,
        [track.objects[0].clone(), track.objects[2].clone()]
    );

    let redo = document.replay(&deleted.inverse).unwrap();
    assert_eq!(added(&redo), target);
    assert_eq!(save(&document), before);
    assert_eq!(document.keyed_score_timeline(), timeline);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), after);
    let created = submit(
        &mut document,
        StructureEdit::Create {
            layer: editable[2].id.clone(),
            start: 6.,
        },
    );
    let appended = save(&document);
    assert!(
        appended.find("closing.wav").unwrap() < appended.find("<name>GenericScore</name>").unwrap()
    );
    assert_eq!(
        appended.matches("<audioClip>").count(),
        track.audio_clip_count
    );
    document.replay(&created.inverse).unwrap();
    assert_eq!(save(&document), after);
}

#[test]
fn newly_allocated_keys_are_never_reused_across_abandoned_history_or_snapshot_branches() {
    let mut document = load(XML);
    let mut snapshot = document.clone();
    let layer = document.editable_score_layers().remove(0).id;
    let op = StructureEdit::Create { layer, start: 5. };

    let first = submit(&mut document, op.clone());
    let first_target = added(&first).to_owned();
    let second = submit(&mut snapshot, op.clone());
    assert_ne!(added(&second), first_target);
    assert!(
        !document
            .score_targets()
            .iter()
            .any(|t| t.id == added(&second))
    );

    let redo = document.replay(&first.inverse).unwrap();
    assert_eq!(removed(&redo), first_target);
    let current = submit(&mut document, op);
    assert_ne!(added(&current), first_target);
    assert_ne!(added(&current), added(&second));
    assert!(document.replay(&redo.inverse).is_err());
}

#[test]
fn invalid_and_stale_requests_preserve_xml_and_history() {
    let pattern = format!(
        r#"<patternsLayerGroup><patternLayers><patternLayer name="Pattern">{}
            <patternData>1</patternData></patternLayer></patternLayers></patternsLayerGroup>"#,
        phrase("Source", "", 880),
    );
    let mut document = load(&append_group(&pattern));
    let layers = document.editable_score_layers();
    assert_eq!(layers.len(), 2);
    let timeline = document.keyed_score_timeline();
    let pattern_layer = &timeline[1].layers[0];
    let wrong_kind = timeline[0].layers[0].objects[1]
        .key
        .to_opaque_id()
        .strip_prefix("placement:")
        .unwrap()
        .to_owned();
    let foreign = load(XML);
    let foreign_layer = foreign.editable_score_layers().remove(0).id;
    let foreign_target = foreign.score_targets().remove(0).id;
    let source = pattern_layer.objects[0].target.clone().unwrap();
    let original = save(&document);
    let state = document.history_state();
    let revision = document.revision();

    for edit in [
        StructureEdit::Create {
            layer: pattern_layer.key.to_opaque_id(),
            start: 0.,
        },
        StructureEdit::Create {
            layer: foreign_layer,
            start: 0.,
        },
        StructureEdit::Create {
            layer: layers[0].id.clone(),
            start: -1.,
        },
        StructureEdit::Create {
            layer: layers[0].id.clone(),
            start: f64::INFINITY,
        },
        StructureEdit::Duplicate {
            target: source.clone(),
        },
        StructureEdit::Delete { target: source },
        StructureEdit::Delete { target: wrong_kind },
        StructureEdit::Delete {
            target: foreign_target,
        },
    ] {
        let rejected = operation(&document, edit);
        assert!(document.submit(rejected).is_err());
    }
    assert_eq!(save(&document), original);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);

    let edit = StructureEdit::Create {
        layer: layers[0].id.clone(),
        start: 0.,
    };
    let stale = operation(&document, edit.clone());
    submit(&mut document, edit);
    let edited = save(&document);
    assert!(document.submit(stale).is_err());
    assert_eq!(save(&document), edited);
}

#[test]
fn structure_wire_rejects_ambiguous_and_forged_operations() {
    let doc = load(XML);
    let layer = doc.editable_score_layers().remove(0).id;
    let patch = doc.structure_patch(StructureEdit::Create {
        layer: layer.clone(),
        start: 0.5,
    });
    let wire = serde_json::to_value(patch).unwrap();
    assert_eq!(
        wire["op"],
        serde_json::json!({"type":"create","layer":layer,"start":0.5})
    );
    let parsed = serde_json::from_value::<StructurePatch>(wire).unwrap();
    assert!(
        matches!(parsed.op, StructureEdit::Create { layer: id, start } if id == layer && start == 0.5)
    );
    for (op, name) in [
        (
            StructureEdit::CreatePianoRoll {
                layer: layer.clone(),
                start: 0.5,
            },
            "createPianoRoll",
        ),
        (
            StructureEdit::CreatePatternObject {
                layer: layer.clone(),
                start: 0.5,
            },
            "createPatternObject",
        ),
        (
            StructureEdit::CreatePolyObject {
                layer: layer.clone(),
                start: 0.5,
            },
            "createPolyObject",
        ),
    ] {
        let wire = serde_json::to_value(doc.structure_patch(op)).unwrap();
        assert_eq!(
            wire["op"],
            serde_json::json!({"type":name,"layer":layer,"start":0.5})
        );
        let parsed = serde_json::from_value::<StructurePatch>(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for wire in [
        r#"["d",0,{"type":"delete","target":"x"}]"#,
        r#"{"document":"d","revision":0,"op":["delete","x"]}"#,
        r#"{"document":"d","revision":0,"op":{"type":"restore","target":"x"}}"#,
        r#"{"document":"d","revision":0,"op":{"type":"create","layer":"x","start":0,"target":"x"}}"#,
        r#"{"document":"d","revision":0,"op":{"type":"create","layer":"x","start":0,"start":1}}"#,
        r#"{"document":"d","revision":0,"op":{"type":"duplicate","target":null}}"#,
    ] {
        assert!(
            serde_json::from_str::<StructurePatch>(wire).is_err(),
            "{wire}"
        );
    }
}

#[test]
fn a_layer_without_room_for_another_xml_level_cannot_accept_a_phrase() {
    let nested = |depth| {
        format!(
            "{}{}",
            r#"<soundObject type="blue.soundObject.PolyObject"><soundLayer>"#.repeat(depth),
            "</soundLayer></soundObject>".repeat(depth)
        )
    };
    let mut doc = load(&layer_contents(&nested(30)));
    let before = doc.project().unwrap().checked_save_xml().unwrap();
    let copy = load(&before);
    assert_eq!(save(&copy), before);
    let groups = doc.keyed_score_timeline();
    let mut layer = &groups[0].layers[0];
    while let Some(object) = layer.objects.first() {
        layer = &object.layers[0];
    }
    let id = layer.key.to_opaque_id();
    assert!(!layer.accepts_new_phrase);
    assert!(!doc.editable_score_layers().iter().any(|l| l.id == id));
    let state = doc.history_state();
    let op = operation(
        &doc,
        StructureEdit::Create {
            layer: id,
            start: 0.,
        },
    );
    assert!(doc.submit(op).is_err());
    assert_eq!(doc.history_state(), state);
    assert_eq!(save(&doc), before);
    let deepest = doc.editable_score_layers().pop().unwrap();
    assert_eq!(deepest.path.len(), 60);
    for edit in [
        StructureEdit::CreatePianoRoll {
            layer: deepest.id.clone(),
            start: 0.,
        },
        StructureEdit::CreatePatternObject {
            layer: deepest.id.clone(),
            start: 0.,
        },
    ] {
        let patch = operation(&doc, edit);
        assert_eq!(doc.submit(patch).unwrap_err(), EditError::LayerXmlLimit);
        assert_eq!(doc.history_state(), state);
        assert_eq!(save(&doc), before);
    }
    submit(
        &mut doc,
        StructureEdit::Create {
            layer: deepest.id,
            start: 0.,
        },
    );
    let after = doc.project().unwrap().checked_save_xml().unwrap();
    assert_eq!(save(&load(&after)), after);
}

#[test]
fn new_sound_objects_are_editable_and_nested_removal_restores_every_key() {
    let mut document = load(&layer_contents(
        "<backgroundColor>1193046</backgroundColor>",
    ));
    let before = document.history_state();
    let root_layer = document.editable_score_layers().remove(0).id;
    let poly_edit = StructureEdit::CreatePolyObject {
        layer: root_layer,
        start: 1.25,
    };
    assert_eq!(poly_edit.label(), "Add PolyObject");
    let poly = submit(&mut document, poly_edit);
    assert_ne!(document.history_state(), before);
    let poly_id = added(&poly);
    let groups = document.keyed_score_timeline();
    let container = &groups[0].layers[0].objects[0];
    assert_eq!(container.key.to_opaque_id(), poly_id);
    assert_eq!(
        document.structure_placement_key(poly_id),
        Some(container.key.clone())
    );
    assert_eq!(container.name, "PolyObject");
    assert_eq!(container.start_beat, 1.25);
    assert_eq!(container.duration_beats, 4.);
    assert_eq!(container.color, 0x0012_3456);
    assert_eq!(container.layers.len(), 1);
    assert_eq!(container.layers[0].name, "");
    let nested_layer = container.layers[0].key.to_opaque_id();

    let piano = submit(
        &mut document,
        StructureEdit::CreatePianoRoll {
            layer: nested_layer.clone(),
            start: 0.5,
        },
    );
    let piano_id = added(&piano);
    let roll = document.piano_roll(piano_id).unwrap();
    assert!(roll.notes.is_empty());
    assert_eq!(roll.template, "i <INSTR_ID> <START> <DUR> <FREQ> <AMP>");
    assert_eq!(roll.instrument_id, "1");
    assert_eq!(roll.scale_name, "12TET");
    assert_eq!(roll.duration_beats, 4.);
    assert_eq!(roll.field_definitions.len(), 1);
    let amp = &roll.field_definitions[0];
    assert_eq!(amp.field_name, "AMP");
    assert_eq!(amp.field_type, PianoFieldType::Continuous);
    assert_eq!(
        (amp.min_value, amp.max_value, amp.default_value),
        (0., 1., 1.)
    );
    let add_note = document.piano_roll_patch(
        piano_id.into(),
        PianoRollEdit::AddNote {
            start: 0.,
            duration: 0.5,
            octave: 8,
            scale_degree: 0,
        },
    );
    document
        .submit(ProjectOperation::PianoRoll(add_note))
        .unwrap()
        .unwrap();
    let note_keys = document.piano_note_keys(piano_id).unwrap();
    assert_eq!(note_keys.len(), 1);

    let pattern = submit(
        &mut document,
        StructureEdit::CreatePatternObject {
            layer: nested_layer,
            start: 2.,
        },
    );
    let pattern_id = added(&pattern);
    let grid = document.pattern_grid(pattern_id).unwrap();
    assert_eq!((grid.beats, grid.subdivisions), (4, 4));
    assert!(grid.rows.is_empty());
    for edit in [
        PatternGridEdit::AddRow {},
        PatternGridEdit::SetRowScore {
            row: 0,
            score: "i1 0 0.5 551 0.25".into(),
        },
        PatternGridEdit::SetSteps {
            cells: vec![PatternCell { row: 0, step: 0 }],
            enabled: true,
        },
    ] {
        let patch = document.pattern_grid_patch(pattern_id.into(), edit);
        document
            .submit(ProjectOperation::PatternGrid(patch))
            .unwrap()
            .unwrap();
    }

    let saved = document.project().unwrap().checked_save_xml().unwrap();
    let saved_state = document.history_state();
    let saved_views = document.keyed_score_timeline();
    let saved_csd = [document.to_csd().unwrap(), document.to_disk_csd().unwrap()];
    assert!(saved_csd.iter().all(|csd| csd.contains("551")));
    let reloaded = load(&saved);
    assert_eq!(save(&reloaded), saved);
    assert_eq!(reloaded.to_csd().unwrap(), saved_csd[0]);
    assert_eq!(reloaded.to_disk_csd().unwrap(), saved_csd[1]);
    assert!(reloaded.structure_placement_key(poly_id).is_none());
    assert_eq!(reloaded.piano_roll_targets().len(), 1);
    assert_eq!(reloaded.pattern_grid_targets().len(), 1);

    let delete = StructureEdit::Delete {
        target: poly_id.into(),
    };
    assert_eq!(delete.label(), "Remove SoundObject");
    let revision = document.revision();
    let deleted = submit(&mut document, delete.clone());
    assert_eq!(removed(&deleted), poly_id);
    assert!(document.structure_placement_key(poly_id).is_none());
    assert!(document.piano_roll(piano_id).is_err());
    assert!(document.pattern_grid(pattern_id).is_err());
    assert!(
        document.keyed_score_timeline()[0].layers[0]
            .objects
            .is_empty()
    );
    assert_ne!(document.history_state(), saved_state);

    let restore = document.replay(&deleted.inverse).unwrap();
    assert_eq!(added(&restore), poly_id);
    assert_eq!(document.history_state(), saved_state);
    assert!(document.revision() > revision);
    assert_eq!(document.keyed_score_timeline(), saved_views);
    assert_eq!(document.piano_note_keys(piano_id).unwrap(), note_keys);
    assert_eq!(save(&document), saved);
    assert_eq!(document.to_csd().unwrap(), saved_csd[0]);
    let redo = document.replay(&restore.inverse).unwrap();
    assert_eq!(removed(&redo), poly_id);
    let rejected = operation(&document, delete);
    assert_eq!(
        document.submit(rejected).unwrap_err(),
        EditError::InvalidStructurePlacement
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), saved_views);
}

#[test]
fn tracks_accept_piano_rolls_and_patterns_but_not_poly_objects() {
    let mut document = load(&append_group(&format!("{TRACK}{END_TRACK}")));
    let groups = document.keyed_score_timeline();
    let track = &groups[1].layers[0];
    assert!(track.accepts_new_piano_roll);
    assert!(track.accepts_new_pattern_object);
    assert!(!track.accepts_new_poly_object);
    let layer = track.key.to_opaque_id();
    let initial = document.history_state();
    let revision = document.revision();
    let rejected = operation(
        &document,
        StructureEdit::CreatePolyObject {
            layer: layer.clone(),
            start: 0.,
        },
    );
    assert_eq!(
        document.submit(rejected).unwrap_err(),
        EditError::TrackPolyObject
    );
    assert_eq!(document.history_state(), initial);
    assert_eq!(document.revision(), revision);

    for edit in [
        StructureEdit::CreatePianoRoll {
            layer: layer.clone(),
            start: 0.,
        },
        StructureEdit::CreatePatternObject { layer, start: 0.75 },
    ] {
        let created = submit(&mut document, edit);
        let redo = document.replay(&created.inverse).unwrap();
        assert_eq!(removed(&redo), added(&created));
        let restored = document.replay(&redo.inverse).unwrap();
        assert_eq!(added(&restored), added(&created));
    }
    let saved = document.project().unwrap().checked_save_xml().unwrap();
    assert_eq!(save(&load(&saved)), saved);
}

#[test]
fn a_nested_automation_link_blocks_placement_deletion() {
    let gain = include_str!("../../../fixtures/automation-gain.blue");
    let xml = gain.replacen(LAYER_START, &format!(
        r#"{LAYER_START}<soundObject type="PolyObject"><soundLayer>
        <soundObject type="PolyObject"><soundLayer><parameterId>study-gain</parameterId></soundLayer></soundObject>
        </soundLayer></soundObject>"#
    ), 1);
    let mut document = load(&xml);
    let groups = document.keyed_score_timeline();
    let poly = &groups[0].layers[0].objects[0];
    assert_eq!(poly.kind, "blue.soundObject.PolyObject");
    assert!(!poly.can_remove_object);
    let initial = document.history_state();
    let before = save(&document);
    let delete = operation(
        &document,
        StructureEdit::Delete {
            target: poly.key.to_opaque_id(),
        },
    );
    assert_eq!(
        document.submit(delete).unwrap_err(),
        EditError::LinkedScoreStructure
    );
    assert_eq!(document.history_state(), initial);
    assert_eq!(save(&document), before);
}
