use blue_data::project::{
    EditError, ProjectChange, ProjectDocument, ProjectOperation, SelectionEdit, SelectionTransform,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn fixture() -> String {
    let (header, _) = SINE.split_once("<score>").unwrap();
    format!(
        r#"{header}
    <soundObjectLibrary>
      <soundObject type="GenericScore" objRefId="shared">
        <name>Shared source</name>
        <subjectiveDuration>3</subjectiveDuration>
        <score>i1 0 1 440 0.1</score>
      </soundObject>
    </soundObjectLibrary>
    <score><soundObject type="PolyObject"><soundLayer name="Mixed">
      <soundObject type="GenericScore">
        <name>Phrase</name>
        <startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>
        <subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration>
        <timeBehavior>2</timeBehavior>
        <score>f1 0 1024 10 1&#10;/* excluded&#10;i1 90 1 440 0.1&#10;*/&#10;i1 0 1 440 0.1&#10;i1 2.5 -1.5&#10;660 0.1</score>
      </soundObject>
      <soundObject type="Comment">
        <name>Caption</name><startTime>3</startTime><subjectiveDuration>1</subjectiveDuration>
        <commentText>Retain text</commentText>
      </soundObject>
      <soundObject type="PolyObject">
        <name>Composite</name><startTime>5</startTime><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>2</timeBehavior>
        <soundLayer name="Solo" solo="true">
          <soundObject type="GenericScore"><name>First</name><score>i1 0 1 440 0.1</score>
            <timeBehavior>2</timeBehavior>
          </soundObject>
        </soundLayer>
        <soundLayer name="Unsoloed">
          <soundObject type="GenericScore"><name>Longest</name><startTime>4</startTime>
            <timeBehavior>2</timeBehavior><score>i1 0 1 440 0.1</score>
          </soundObject>
        </soundLayer>
        <soundLayer name="Muted" muted="true">
          <soundObject type="GenericScore"><name>Muted</name><startTime>12</startTime>
            <timeBehavior>2</timeBehavior><score>i1 0 1 440 0.1</score>
          </soundObject>
        </soundLayer>
      </soundObject>
      <soundObject type="Instance">
        <name>Placement</name><startTime>10</startTime>
        <subjectiveDuration type="FRAME"><frameCount>88200</frameCount></subjectiveDuration>
        <soundObjectReference soundObjectLibraryID="shared"/>
      </soundObject>
    </soundLayer></soundObject></score>
    <renderStartTime>40</renderStartTime>
    <renderEndTime>41</renderEndTime>
    </blueData>"#,
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "objective-duration.blue", "mixed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn edit(doc: &mut ProjectDocument, op: SelectionEdit) -> Result<Option<ProjectChange>, EditError> {
    let patch = doc.selection_patch(op);
    doc.submit(ProjectOperation::Selection(patch))
}

fn targets(doc: &ProjectDocument) -> Vec<String> {
    doc.keyed_score_timeline()[0].layers[0]
        .objects
        .iter()
        .map(|object| {
            object
                .target
                .clone()
                .unwrap_or_else(|| object.key.to_opaque_id())
        })
        .collect()
}

#[test]
fn mixed_family_transforms_preserve_keys_units_and_descendants() {
    use SelectionTransform::*;

    let mut doc = load(&fixture());
    let targets = targets(&doc)[..3].to_vec();
    let original = doc.keyed_score_timeline();
    let original_row = &original[0].layers[0].objects;
    let before = xml(&doc);
    let state = doc.history_state();
    for (transform, expected) in [
        (AlignLeft, [1., 1., 1.]),
        (AlignCenter, [3., 3.5, 3.]),
        (AlignRight, [5., 6., 5.]),
        (FollowTheLeader, [1., 3., 4.]),
        (Reverse, [5., 3., 1.]),
        (Shift { beats: 1. }, [2., 4., 6.]),
    ] {
        let op = SelectionEdit::Transform {
            targets: targets.clone(),
            transform,
        };
        let stale = doc.selection_patch(op.clone());
        let change = edit(&mut doc, op).unwrap().unwrap();
        let after = doc.keyed_score_timeline();
        let row = &after[0].layers[0].objects;
        assert_eq!(
            [row[0].start_beat, row[1].start_beat, row[2].start_beat],
            expected
        );
        for (first, changed) in original_row.iter().zip(row) {
            assert_eq!(first.key, changed.key);
            assert_eq!(first.duration_beats, changed.duration_beats);
            assert_eq!(first.layers, changed.layers);
        }
        assert!(xml(&doc).contains(r#"<startTime type="FRAME">"#));
        assert!(doc.submit(ProjectOperation::Selection(stale)).is_err());
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), before);
        let undo = doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), after);
        doc.replay(&undo.inverse).unwrap();
    }
}

#[test]
fn objective_duration_uses_raw_note_ends_generated_poly_and_direct_instance_definition() {
    let mut doc = load(&fixture());
    let targets = targets(&doc);
    let op = SelectionEdit::SetSubjectiveDurationToObjective {
        targets: targets.clone(),
    };
    let original = doc.keyed_score_timeline();
    let before = xml(&doc);
    let definition = doc.project_sound_object_xml("shared").unwrap();
    let stale = doc.selection_patch(op.clone());
    let change = edit(&mut doc, op.clone()).unwrap().unwrap();
    assert!(matches!(&change.kind,
        blue_data::project::ChangeKind::Selection(blue_data::project::SelectionChange::Moved { targets: selected }) if selected == &targets
    ));
    let timeline = doc.keyed_score_timeline();
    let row = &timeline[0].layers[0].objects;
    assert_eq!(
        row.iter()
            .map(|object| object.duration_beats)
            .collect::<Vec<_>>(),
        [4., 1., 5., 3.]
    );
    for (new, previous) in row.iter().zip(&original[0].layers[0].objects) {
        assert_eq!(new.key, previous.key);
        assert_eq!(new.start_beat, previous.start_beat);
        assert_eq!(new.layers, previous.layers);
    }
    let after = xml(&doc);
    assert!(after.contains("<totalSeconds>4</totalSeconds>"));
    assert!(after.contains("<frameCount>132300</frameCount>"));
    assert_eq!(doc.project_sound_object_xml("shared").unwrap(), definition);
    assert_eq!(xml(&load(&after)), after);
    assert!(doc.submit(ProjectOperation::Selection(stale)).is_err());

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    let revision = doc.revision();
    assert!(edit(&mut doc, op).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
}

#[test]
fn unavailable_poly_or_empty_phrase_leaves_other_selected_durations_untouched() {
    for (other, expected) in [
        (
            r#"<soundObject type="PolyObject">
               <name>Needs host</name><startTime>2</startTime>
               <soundLayer><soundObject type="JavaScriptObject">
               <javaScriptCode>score = "i1 0 3";</javaScriptCode>
               </soundObject></soundLayer>
               </soundObject>"#,
            EditError::ObjectiveDurationUnavailable,
        ),
        (
            r#"<soundObject type="GenericScore">
               <name>No notes</name><startTime>2</startTime><score>; comment only</score>
               </soundObject>"#,
            EditError::InvalidPlacementBounds,
        ),
    ] {
        let source = fixture().replacen(
            "<soundLayer name=\"Mixed\">",
            &format!(
                r#"<soundLayer name="Mixed"><soundObject type="GenericScore">
                <name>Valid first</name><subjectiveDuration>4</subjectiveDuration>
                <score>i1 0 2 440 0.1</score>
            </soundObject>{other}"#,
            ),
            1,
        );
        let mut doc = load(&source);
        let targets = targets(&doc)[..2].to_vec();
        let before = xml(&doc);
        let revision = doc.revision();
        assert_eq!(
            edit(
                &mut doc,
                SelectionEdit::SetSubjectiveDurationToObjective { targets }
            )
            .unwrap_err(),
            expected,
        );
        assert_eq!(xml(&doc), before);
        assert_eq!(doc.revision(), revision);
    }
}

#[test]
fn grouping_mixed_families_rekeys_children_but_preserves_shared_references() {
    let mut doc = load(&fixture());
    let original = doc.keyed_score_timeline();
    let before = xml(&doc);
    let op = SelectionEdit::ConvertToPolyObject {
        targets: targets(&doc),
        layer: original[0].layers[0].key.to_opaque_id(),
    };
    let change = edit(&mut doc, op).unwrap().unwrap();
    let current = doc.keyed_score_timeline();
    let [group] = current[0].layers[0].objects.as_slice() else {
        panic!("one grouped replacement");
    };
    let children = &group.layers[0].objects;
    let first = &original[0].layers[0].objects;
    assert_eq!(group.start_beat, 1.);
    assert_eq!(children.len(), first.len());
    for (child, source) in children.iter().zip(first) {
        assert_eq!(child.name, source.name);
        assert_ne!(child.key, source.key);
        assert_eq!(child.start_beat, source.start_beat - 1.);
        assert_eq!(child.duration_beats, source.duration_beats);
    }
    let after = xml(&doc);
    assert_eq!(doc.project_sound_objects()[0].linked_instance_count, 1);
    assert_eq!(xml(&load(&after)), after);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), current);
    assert_eq!(xml(&doc), after);
}
