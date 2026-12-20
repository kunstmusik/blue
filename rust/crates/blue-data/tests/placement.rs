use blue_data::project::{
    ChangeKind, KeyedTimelineObject, PlacementEdit, PlacementPatch, ProjectChange, ProjectDocument,
    ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "placement.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn phrase(geometry: &str, pitch: u32) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.GenericScore">
            <name>Sine Phrase</name>{geometry}<score>i1 0 2 {pitch} 0.2</score>
        </soundObject>"#
    )
}

fn replace_first_phrase(replacement: &str) -> String {
    let mut xml = XML.to_owned();
    let from = xml
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let end_tag = "</soundObject>";
    let to = from + xml[from..].find(end_tag).unwrap() + end_tag.len();
    xml.replace_range(from..to, replacement);
    xml
}

fn submit(document: &mut ProjectDocument, target: &str, edit: PlacementEdit) -> ProjectChange {
    let patch = document.placement_patch(target.into(), edit);
    let change = document
        .submit(ProjectOperation::Placement(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::Placement);
    change
}

fn root_objects(document: &ProjectDocument) -> Vec<KeyedTimelineObject> {
    document
        .keyed_score_timeline()
        .remove(0)
        .layers
        .remove(0)
        .objects
}

fn bounds(object: &KeyedTimelineObject) -> (f64, f64) {
    (object.start_beat, object.duration_beats)
}

#[test]
fn same_layer_move_changes_only_the_addressed_equal_name_placement() {
    let geometry = "<startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>";
    let xml = replace_first_phrase(&format!(
        "{}{}",
        phrase(geometry, 440),
        phrase(geometry, 660)
    ));
    let mut document = load(&xml);
    let original = save(&document);
    let csd = document.to_csd().unwrap();
    let before = root_objects(&document);
    let targets = document.score_targets();
    assert_eq!(targets[0].name, targets[1].name);
    assert_ne!(before[0].key, before[1].key);
    let target = &targets[1].id;

    let moved = submit(&mut document, target, PlacementEdit::Move { start: 1.5 });
    let after = root_objects(&document);
    assert_eq!(bounds(&after[1]), (1.5, 2.));
    assert_eq!(after[1].key, before[1].key);
    assert_eq!(after[1].target.as_ref(), Some(target));
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(targets, document.score_targets());
    let moved_xml = save(&document);
    let moved_csd = document.to_csd().unwrap();
    assert_ne!(moved_csd, csd);
    assert_eq!(load(&moved_xml).to_csd().unwrap(), moved_csd);

    let redo = document.replay(&moved.inverse).unwrap();
    assert_eq!(root_objects(&document), before);
    assert_eq!(save(&document), original);
    assert_eq!(document.to_csd().unwrap(), csd);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(root_objects(&document), after);
    assert_eq!(save(&document), moved_xml);
    assert_eq!(document.to_csd().unwrap(), moved_csd);
}

#[test]
fn nested_resizes_use_local_beats_and_preserve_the_opposite_edge() {
    let mut document = load(XML);
    let before = root_objects(&document);
    let target = before[1].layers[0].objects[0].target.as_deref().unwrap();
    let initial = document.history_state();
    let right = submit(
        &mut document,
        target,
        PlacementEdit::ResizeRight { end: 1.5 },
    );
    let right_state = document.history_state();
    let left = submit(
        &mut document,
        target,
        PlacementEdit::ResizeLeft { start: 0.25 },
    );

    let after = root_objects(&document);
    let child = &after[1].layers[0].objects[0];
    assert_eq!(bounds(child), (0.25, 1.25));
    assert_eq!(child.key, before[1].layers[0].objects[0].key);
    assert_eq!(after[1].key, before[1].key);
    assert_eq!(bounds(&after[1]), bounds(&before[1]));
    assert_eq!(after[0], before[0]);
    assert!(document.replay(&right.inverse).is_err());

    let redo_left = document.replay(&left.inverse).unwrap();
    assert_eq!(document.history_state(), right_state);
    assert_eq!(
        bounds(&root_objects(&document)[1].layers[0].objects[0]),
        (0., 1.5)
    );
    let redo_right = document.replay(&right.inverse).unwrap();
    assert_eq!(document.history_state(), initial);
    assert_eq!(root_objects(&document), before);
    document.replay(&redo_right.inverse).unwrap();
    document.replay(&redo_left.inverse).unwrap();
    assert_eq!(root_objects(&document), after);
}

#[test]
fn clock_position_and_frame_duration_follow_a_ramped_tempo_and_restore_exact_xml() {
    let source = phrase(
        r#"<startTime type="SECONDS"><totalSeconds>0</totalSeconds></startTime>
           <subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>"#,
        440,
    );
    let xml = replace_first_phrase(&source).replacen(
        "<score>",
        r#"<score><timeContext><tempoMap><enabled>true</enabled>
          <tempoPoint beat="0" tempo="60" curve="LINEAR"/><tempoPoint beat="4" tempo="120"/>
        </tempoMap></timeContext>"#,
        1,
    );
    let mut document = load(&xml);
    let original = save(&document);
    let csd = document.to_csd().unwrap();
    let root = root_objects(&document).remove(0);
    let target = root.target.as_deref().unwrap();

    let moved = submit(&mut document, target, PlacementEdit::Move { start: 2. });
    let moved_xml = save(&document);
    assert!(moved_xml.contains("<totalSeconds>1.75</totalSeconds>"));
    assert!(moved_xml.contains("<frameCount>44100</frameCount>"));
    let right = submit(
        &mut document,
        target,
        PlacementEdit::ResizeRight { end: 4. },
    );
    let right_xml = save(&document);
    assert!(right_xml.contains("<frameCount>77175</frameCount>"));
    let left = submit(
        &mut document,
        target,
        PlacementEdit::ResizeLeft { start: 1. },
    );
    let edit_xml = save(&document);
    let edit_csd = document.to_csd().unwrap();
    let placed = root_objects(&document).remove(0);
    assert_eq!(placed.key, root.key);
    assert!((placed.start_beat - 1.).abs() < 1e-12);
    assert!((placed.start_beat + placed.duration_beats - 4.).abs() < 1e-4);
    assert!(edit_xml.contains("<totalSeconds>0.9375</totalSeconds>"));
    assert!(edit_xml.contains("<frameCount>107494</frameCount>"));
    let reloaded = load(&edit_xml);
    assert_eq!(bounds(&root_objects(&reloaded)[0]), bounds(&placed));
    assert_eq!(reloaded.to_csd().unwrap(), edit_csd);

    let redo_left = document.replay(&left.inverse).unwrap();
    assert_eq!(save(&document), right_xml);
    let redo_right = document.replay(&right.inverse).unwrap();
    assert_eq!(save(&document), moved_xml);
    let redo_move = document.replay(&moved.inverse).unwrap();
    assert_eq!(save(&document), original);
    assert_eq!(document.to_csd().unwrap(), csd);
    for redo in [redo_move, redo_right, redo_left] {
        document.replay(&redo.inverse).unwrap();
    }
    assert_eq!(save(&document), edit_xml);
    assert_eq!(document.to_csd().unwrap(), edit_csd);
}

#[test]
fn musical_duration_uses_the_first_meter_even_after_a_meter_change() {
    let source = phrase(
        r#"<startTime type="BBT"><bar>2</bar><beat>1</beat><ticks>0</ticks></startTime>
           <subjectiveDuration type="BBF"><bars>0</bars><beats>1</beats><fraction>0</fraction></subjectiveDuration>"#,
        440,
    );
    let xml = replace_first_phrase(&source).replacen(
        "<score>",
        r#"<score><timeContext><meterMap>
           <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>3</numBeats><beatLength>8</beatLength></meter></measureMeterPair>
           <measureMeterPair><measureNumber>2</measureNumber><meter><numBeats>4</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
        </meterMap></timeContext>"#,
        1,
    );
    let mut document = load(&xml);
    let before = save(&document);
    let root = root_objects(&document).remove(0);
    assert_eq!(bounds(&root), (1.5, 0.5));
    let change = submit(
        &mut document,
        root.target.as_deref().unwrap(),
        PlacementEdit::ResizeRight { end: 3.25 },
    );
    let after = save(&document);
    assert!(after.contains("<subjectiveDuration type=\"BBF\">"));
    assert!(after.contains("<bars>1</bars>"));
    assert!(after.contains("<fraction>50</fraction>"));
    assert_eq!(bounds(&root_objects(&load(&after))[0]), (1.5, 1.75));
    document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);
}

#[test]
fn mixed_track_keeps_interleaved_clips_in_authored_order() {
    let audio = |name| {
        format!(r#"<audioClip><audioFile>{name}.wav</audioFile><duration>1</duration></audioClip>"#)
    };
    let extra = format!(
        r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="mixed">
           {}{}{}{}{}
        </track></tracks></trackLayerGroup></score>"#,
        audio("before"),
        phrase("<name>First track phrase</name>", 660).replace("<name>Sine Phrase</name>", ""),
        audio("between"),
        phrase("<name>Second track phrase</name>", 770).replace("<name>Sine Phrase</name>", ""),
        audio("after"),
    );
    let mut document =
        load(&XML.replacen("</score>\n</blueData>", &format!("{extra}\n</blueData>"), 1));
    let before = save(&document);
    let groups = document.keyed_score_timeline();
    let layer = &groups[1].layers[0];
    let target = layer.objects[0].target.as_deref().unwrap();
    let change = submit(&mut document, target, PlacementEdit::Move { start: 5. });
    let after = save(&document);
    let prior = [
        "before.wav",
        "First track phrase",
        "between.wav",
        "Second track phrase",
        "after.wav",
    ];
    let slots = prior.map(|name| after.find(name).unwrap());
    assert!(slots.windows(2).all(|pair| pair[0] < pair[1]));
    let current = document.keyed_score_timeline();
    assert_eq!(current[1].layers[0].audio_clip_count, 3);
    assert_eq!(current[1].layers[0].objects[0].key, layer.objects[0].key);
    assert_eq!(current[1].layers[0].objects[1], layer.objects[1]);
    document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);
}

#[test]
fn malformed_patches_cannot_construct_a_restore_or_coerce_arrays() {
    let mut document = load(XML);
    let target = document.score_targets().remove(0).id;
    let valid = document.placement_patch(target, PlacementEdit::ResizeLeft { start: 0.25 });
    let wire = serde_json::to_value(&valid).unwrap();
    assert_eq!(
        wire["op"],
        serde_json::json!({"type":"resizeLeft","start":0.25})
    );
    assert_eq!(
        serde_json::from_value::<PlacementPatch>(wire).unwrap(),
        valid
    );
    for input in [
        r#"["doc",0,"target",{"type":"move","start":1}]"#,
        r#"{"document":"doc","revision":0,"target":"x","op":["move",1]}"#,
        r#"{"document":"doc","revision":0,"target":"x","op":{"type":"restore","start":1}}"#,
        r#"{"document":"doc","revision":0,"target":"x","op":{"type":"move","start":1,"end":2}}"#,
        r#"{"document":"doc","revision":0,"target":"x","op":{"type":"move","start":1,"start":2}}"#,
        r#"{"document":"doc","revision":0,"target":"x","op":{"type":"resizeRight","end":null}}"#,
        r#"{"document":"doc","revision":0,"target":"x","extra":0,"op":{"type":"move","start":1}}"#,
    ] {
        assert!(
            serde_json::from_str::<PlacementPatch>(input).is_err(),
            "{input}"
        );
    }

    let before = save(&document);
    let op = document.placement_patch(valid.target.clone(), PlacementEdit::Move { start: 0.5 });
    document.submit(ProjectOperation::Placement(op)).unwrap();
    let revision = document.revision();
    let after = save(&document);
    assert!(document.submit(ProjectOperation::Placement(valid)).is_err());
    assert_ne!(after, before);
    assert_eq!(save(&document), after);
    assert_eq!(document.revision(), revision);
}

#[test]
fn no_ops_and_rejection_preserve_revision_state_and_geometry() {
    let mut document = load(XML);
    let target = document.score_targets()[0].id.clone();
    let before = save(&document);
    let revision = document.revision();
    let state = document.history_state();
    for op in [
        PlacementEdit::Move { start: 0. },
        PlacementEdit::ResizeLeft { start: 0. },
        PlacementEdit::ResizeRight { end: 2. },
    ] {
        let request = document.placement_patch(target.clone(), op);
        assert!(
            document
                .submit(ProjectOperation::Placement(request))
                .unwrap()
                .is_none()
        );
    }
    for op in [
        PlacementEdit::Move { start: -1. },
        PlacementEdit::Move { start: 1e20 },
        PlacementEdit::ResizeLeft { start: 2. },
        PlacementEdit::ResizeLeft { start: 2.1 },
        PlacementEdit::ResizeRight { end: 0. },
        PlacementEdit::ResizeRight { end: f64::INFINITY },
        PlacementEdit::ResizeRight { end: f64::NAN },
    ] {
        let request = document.placement_patch(target.clone(), op);
        assert!(
            document
                .submit(ProjectOperation::Placement(request))
                .is_err()
        );
    }
    let foreign = load(XML);
    for bad_target in [
        foreign.score_targets()[0].id.clone(),
        document.instrument_targets()[0].id.clone(),
        root_objects(&document)[1].key.to_opaque_id(),
    ] {
        let request = document.placement_patch(bad_target, PlacementEdit::Move { start: 1. });
        assert!(
            document
                .submit(ProjectOperation::Placement(request))
                .is_err()
        );
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(save(&document), before);
}

#[test]
fn pattern_source_placement_edits_are_rejected() {
    let pattern = format!(
        r#"<patternsLayerGroup><patternLayers><patternLayer>
          {}<patternData>101</patternData>
        </patternLayer></patternLayers></patternsLayerGroup></score>"#,
        phrase("", 770),
    );
    let xml = XML.replacen(
        "</score>\n</blueData>",
        &format!("{pattern}\n</blueData>"),
        1,
    );
    let mut document = load(&xml);
    let source = document.score_targets().pop().unwrap();
    let xml = save(&document);
    let patch = document.placement_patch(source.id, PlacementEdit::Move { start: 1. });
    assert!(document.submit(ProjectOperation::Placement(patch)).is_err());
    assert_eq!(document.revision(), 0);
    assert_eq!(save(&document), xml);
}

#[test]
fn preview_obeys_fractional_resolution_and_never_publishes() {
    let xml = replace_first_phrase(&phrase(
        r#"<startTime type="BBF"><bar>1</bar><beat>1</beat><fraction>0</fraction></startTime>
        <subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>"#,
        440,
    ));
    let mut document = load(&xml);
    let saved = save(&document);
    let state = document.history_state();
    let target = root_objects(&document).remove(0).target.unwrap();
    let edit = PlacementEdit::ResizeLeft { start: 0.006 };
    assert_eq!(
        document
            .preview_placement(&target, PlacementEdit::ResizeLeft { start: 0.004 })
            .unwrap(),
        None
    );
    let preview = document.preview_placement(&target, edit).unwrap().unwrap();
    assert_eq!(preview, (0.01, 1.99));
    assert_eq!(save(&document), saved);
    assert_eq!(document.history_state(), state);
    submit(&mut document, &target, edit);
    assert_eq!(bounds(&root_objects(&document)[0]), preview);
}
