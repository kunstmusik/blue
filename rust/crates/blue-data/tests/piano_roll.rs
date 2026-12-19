use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, PianoFieldDefinition, PianoFieldType,
    PianoFieldValue, PianoNoteDetails, PianoNoteMove, PianoNotePaste, PianoNoteProjection,
    PianoNoteResize, PianoRollEdit, PianoRollPatch, ProjectDocument, ProjectOperation,
};
use serde_json::json;

const EXAMPLE: &str = include_str!("../../../../examples/soundObjects/pianoRoll.blue");
const NESTED: &str = include_str!("targets.blue");

fn load(source: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(source, "piano-roll.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn csd(doc: &ProjectDocument) -> [String; 2] {
    [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()]
}

fn move_note(index: usize, start: f64, octave: i64, scale_degree: i64) -> PianoRollEdit {
    PianoRollEdit::MoveNote {
        index,
        start,
        octave,
        scale_degree,
    }
}

fn resize_note(index: usize, start: f64, duration: f64) -> PianoRollEdit {
    PianoRollEdit::ResizeNote {
        index,
        start,
        duration,
    }
}

fn add_note(start: f64, duration: f64, octave: i64, scale_degree: i64) -> PianoRollEdit {
    PianoRollEdit::AddNote {
        start,
        duration,
        octave,
        scale_degree,
    }
}

fn operation(doc: &ProjectDocument, target: &str, op: PianoRollEdit) -> ProjectOperation {
    ProjectOperation::PianoRoll(doc.piano_roll_patch(target.into(), op))
}

#[test]
fn moves_one_authored_note_on_a_thirteen_degree_roll_and_replays_xml_and_csd() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let [first, second, third] = targets.as_slice() else {
        panic!("expected three same-name placements")
    };
    assert_eq!(first.name, second.name);
    assert_eq!(first.name, third.name);
    assert_ne!(first.id, second.id);
    let id = &first.id;
    let other_rolls = [&second.id, &third.id].map(|id| doc.piano_roll(id).unwrap());
    let timeline = doc.keyed_score_timeline();
    let properties = doc.object_properties(id).unwrap();
    assert_eq!(properties.kind, ObjectPropertiesKind::PianoRoll);
    assert_eq!(properties.start.beats, 5.);
    let before = doc.piano_roll(id).unwrap();
    assert_eq!((before.degrees, before.midi), (13, false));
    assert_eq!(
        (
            before.duration_beats,
            before.pixel_second,
            before.note_height
        ),
        (6., 64, 15)
    );
    assert!(before.snap_enabled);
    assert_eq!(
        (before.snap_value.as_str(), before.snap_beats),
        ("BEAT", Some(1.))
    );
    assert_eq!(before.notes.len(), 11);
    assert_eq!(
        before.notes[0],
        PianoNoteProjection {
            start: 0.,
            duration: 4.,
            octave: 8,
            scale_degree: 0
        }
    );
    let before_xml = xml(&doc);
    let before_csd = csd(&doc);
    let before_state = doc.history_state();

    let command = operation(&doc, id, move_note(0, 0.5, 9, 1));
    let change = doc.submit(command).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::PianoRoll);
    let mut expected = before.clone();
    expected.notes[0] = PianoNoteProjection {
        start: 0.5,
        duration: 4.,
        octave: 9,
        scale_degree: 1,
    };
    assert_eq!(doc.piano_roll(id).unwrap(), expected);
    assert_eq!(
        [&second.id, &third.id].map(|id| doc.piano_roll(id).unwrap()),
        other_rolls
    );
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    assert_eq!(doc.object_properties(id).unwrap(), properties);

    let after_xml = xml(&doc);
    let first_note = before_xml.find("<pianoNote>").unwrap();
    let last_field = first_note + before_xml[first_note..].find("</pianoNote>").unwrap();
    let replacement = before_xml[first_note..last_field]
        .replace("<octave>8</octave>", "<octave>9</octave>")
        .replace(
            "<scaleDegree>0</scaleDegree>",
            "<scaleDegree>1</scaleDegree>",
        )
        .replace("<start>0</start>", "<start>0.5</start>");
    let mut expected_xml = before_xml.clone();
    expected_xml.replace_range(first_note..last_field, &replacement);
    assert_eq!(after_xml, expected_xml);
    let after_csd = csd(&doc);
    let old_event = "i1\t5.0\t3\t261.62558\t261.62558\t80\t0\t1";
    let moved_event = "i1\t5.375\t3\t854.0888976620281\t854.0888976620281\t80\t0\t1";
    for (before, after) in before_csd.iter().zip(&after_csd) {
        assert_eq!(before.lines().filter(|line| *line == old_event).count(), 1);
        let mut expected_lines: Vec<_> = before
            .lines()
            .map(|line| if line == old_event { moved_event } else { line })
            .collect();
        expected_lines.sort_unstable();
        let mut actual: Vec<_> = after.lines().collect();
        actual.sort_unstable();
        assert_eq!(actual, expected_lines);
    }

    let reopened = load(&after_xml);
    let copy_id = &reopened.piano_roll_targets()[0].id;
    assert_ne!(copy_id, id);
    assert_eq!(reopened.piano_roll(copy_id).unwrap().notes, expected.notes);
    assert_eq!(xml(&reopened), after_xml);
    assert_eq!(csd(&reopened), after_csd);

    let after_state = doc.history_state();
    assert_ne!(before_state, after_state);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(doc.piano_roll(id).unwrap(), before);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(csd(&doc), before_csd);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), after_state);
    assert_eq!(doc.piano_roll(id).unwrap(), expected);
    assert_eq!(xml(&doc), after_xml);
    assert_eq!(csd(&doc), after_csd);
}

#[test]
fn midi_note_bounds_use_twelve_degrees_and_rejected_edits_preserve_redo() {
    let source = EXAMPLE.replacen(
        "<pchGenerationMethod>0</pchGenerationMethod>",
        "<pchGenerationMethod>2</pchGenerationMethod>",
        1,
    );
    let mut doc = load(&source);
    let id = doc.piano_roll_targets().remove(0).id;
    let before = doc.piano_roll(&id).unwrap();
    assert!(before.midi);
    assert_eq!(before.degrees, 12);
    let before_xml = xml(&doc);

    let good = operation(&doc, &id, move_note(0, -0.25, 10, 7));
    let moved = doc.submit(good.clone()).unwrap().unwrap();
    let after = doc.piano_roll(&id).unwrap();
    assert_eq!(
        after.notes[0],
        PianoNoteProjection {
            start: -0.25,
            duration: 4.,
            octave: 10,
            scale_degree: 7
        }
    );
    let redo = doc.replay(&moved.inverse).unwrap();
    let revision = doc.revision();
    let state = doc.history_state();
    assert_eq!(doc.submit(good).unwrap_err(), EditError::StaleRevision);

    for (op, error) in [
        (move_note(11, 0., 8, 0), EditError::PianoNoteIndex),
        (
            move_note(0, f64::NAN, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            move_note(0, f64::INFINITY, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (move_note(0, 1., 8, 12), EditError::InvalidPianoNotePitch),
        (move_note(0, 1., 10, 8), EditError::InvalidPianoNotePitch),
        (move_note(0, 1., 0, -1), EditError::InvalidPianoNotePitch),
        (
            move_note(0, 1., i64::MAX, 0),
            EditError::InvalidPianoNotePitch,
        ),
    ] {
        let command = operation(&doc, &id, op);
        assert_eq!(doc.submit(command).unwrap_err(), error);
    }
    let command = operation(&doc, "PianoRoll", move_note(0, 0.5, 8, 0));
    assert_eq!(
        doc.submit(command).unwrap_err(),
        EditError::InvalidPianoRollTarget
    );
    let (document_part, _) = id.rsplit_once(':').unwrap();
    let missing = format!("{document_part}:{}", u64::MAX);
    let command = operation(&doc, &missing, move_note(0, 0.5, 8, 0));
    assert_eq!(
        doc.submit(command).unwrap_err(),
        EditError::MissingPianoRollTarget
    );
    let unchanged = operation(&doc, &id, move_note(0, 0., 8, 0));
    assert!(doc.submit(unchanged).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.piano_roll(&id).unwrap(), before);
    assert_eq!(xml(&doc), before_xml);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.piano_roll(&id).unwrap(), after);
}

const CUSTOM: &str = r#"<soundObject type="blue.soundObject.PianoRoll">
  <name>Roll</name>
  <snapValueEnum>FRAME</snapValueEnum>
  <noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>
  <fieldDef name="AMP" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>
  <pianoNote>
    <start>-1.25</start><duration>1.5</duration><octave>20</octave><scaleDegree>-2</scaleDegree>
    <noteTemplate>i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>
    <field name="AMP" val="0.25"/>
  </pianoNote>
</soundObject>"#;

fn append_to_nested_layer(object: &str) -> String {
    NESTED.replace(
        "</soundLayer>\n        </soundObject>",
        &format!("{object}</soundLayer>\n        </soundObject>"),
    )
}

#[test]
fn nested_roll_keeps_authored_fields_and_can_restore_historical_pitch() {
    let source = append_to_nested_layer(CUSTOM);
    let mut doc = load(&source);
    let target = &doc.piano_roll_targets()[0].id;
    let original = doc.piano_roll(target).unwrap();
    assert_eq!(original.snap_beats, Some(1. / 24.));
    let initial_xml = xml(&doc);

    let x_only = operation(&doc, target, move_note(0, -2.5, 20, -2));
    let time_move = doc.submit(x_only).unwrap().unwrap();
    let after_time = doc.piano_roll(target).unwrap();
    assert_eq!(
        after_time.notes[0],
        PianoNoteProjection {
            start: -2.5,
            ..original.notes[0].clone()
        }
    );
    let pitch_only = operation(&doc, target, move_note(0, -2.5, 0, 11));
    let pitch_move = doc.submit(pitch_only).unwrap().unwrap();
    let moved_xml = xml(&doc);
    assert!(moved_xml.contains("<field name=\"AMP\" val=\"0.25\"/>"));
    assert!(moved_xml.contains(
        "<noteTemplate>i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>"
    ));
    doc.replay(&pitch_move.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap(), after_time);
    doc.replay(&time_move.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap(), original);
    assert_eq!(xml(&doc), initial_xml);
}

#[test]
fn discovers_tracks_but_not_pattern_sources_and_rejects_infinite_end() {
    let track = format!(
        r#"<trackLayerGroup uniqueId="piano-group"><tracks><track uniqueId="piano-track">{CUSTOM}
        </track></tracks></trackLayerGroup>"#
    );
    let group = format!(
        r#"<patternsLayerGroup><patternLayers><patternLayer>{CUSTOM}
        <patternData>1</patternData></patternLayer></patternLayers></patternsLayerGroup>"#
    );
    let source = NESTED
        .replace("\n  </score>", &format!("{track}{group}\n  </score>"))
        .replace("<duration>1.5</duration>", "<duration>1.7e308</duration>");
    let mut doc = load(&source);
    let timeline = doc.keyed_score_timeline();
    let target = &doc.piano_roll_targets()[0].id;
    assert_eq!(*target, timeline[1].layers[0].objects[0].key.to_opaque_id());
    assert_eq!(doc.piano_roll_targets().len(), 1);
    for object in [
        &timeline[0].layers[0].objects[0],
        &timeline[2].layers[0].objects[0],
    ] {
        let key = object.key.to_opaque_id();
        assert_eq!(
            doc.piano_roll(&key).unwrap_err(),
            EditError::UnsupportedPianoRollTarget
        );
    }
    let before = xml(&doc);
    let command = operation(&doc, target, move_note(0, 1e308, 8, 0));
    assert_eq!(
        doc.submit(command).unwrap_err(),
        EditError::InvalidPianoNoteTime
    );
    assert_eq!(xml(&doc), before);
}

#[test]
fn wire_shape_is_strictly_named() {
    let doc = load(EXAMPLE);
    let id = doc.piano_roll_targets().remove(0).id;
    let patch = doc.piano_roll_patch(id, move_note(0, 0.5, 9, 1));
    let value = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        value["op"],
        json!({ "type": "moveNote", "index": 0, "start": 0.5, "octave": 9, "scaleDegree": 1 })
    );
    assert_eq!(
        serde_json::from_value::<PianoRollPatch>(value.clone()).unwrap(),
        patch
    );
    for bad in [
        json!(["moveNote", 0, 0.5, 9, 1]),
        json!(["resizeNote", 0, 0, 3]),
        json!({ "type": "restore", "index": 0, "start": 0.5, "octave": 9, "scaleDegree": 1 }),
        json!({ "type": "restorePosition", "index": 0, "start": 0.5, "octave": 9, "scaleDegree": 1 }),
        json!({ "type": "restoreSpan", "index": 0, "start": 0, "duration": 3 }),
        json!({ "type": "moveNote", "index": -1, "start": 0.5, "octave": 9, "scaleDegree": 1 }),
        json!({ "type": "moveNote", "index": 0, "start": 0.5, "octave": 9, "scale_degree": 1 }),
        json!({ "type": "moveNote", "index": 0, "start": 0.5, "octave": 9, "scaleDegree": 1, "duration": 4 }),
        json!({ "type": "resizeNote", "index": -1, "start": 0, "duration": 3 }),
        json!({ "type": "resizeNote", "index": 0, "start": 0 }),
        json!({ "type": "resizeNote", "index": 0, "duration": 3 }),
        json!({ "type": "resizeNote", "index": 0, "start": 0, "duration": 3, "octave": 8 }),
        json!({ "type": "resizeNote", "index": 0, "start": 0, "duration": 3, "scaleDegree": 0 }),
        json!({ "type": "resizeNote", "index": 0, "start": 0, "duration": 3, "extra": true }),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = bad;
        assert!(serde_json::from_value::<PianoRollPatch>(rejected).is_err());
    }
    let resize_patch = doc.piano_roll_patch(
        value["target"].as_str().unwrap().into(),
        resize_note(0, 0., 3.),
    );
    let resize_value = serde_json::to_value(&resize_patch).unwrap();
    assert_eq!(
        resize_value["op"],
        json!({ "type": "resizeNote", "index": 0, "start": 0.0, "duration": 3.0 })
    );
    assert_eq!(
        serde_json::from_value::<PianoRollPatch>(resize_value).unwrap(),
        resize_patch
    );
}

#[test]
fn resizes_one_note_from_both_edges_and_replays_exact_xml_and_csd() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let [first, second, third] = targets.as_slice() else {
        panic!("expected three same-name placements")
    };
    let id = &first.id;
    let other_rolls = [&second.id, &third.id].map(|id| doc.piano_roll(id).unwrap());
    let timeline = doc.keyed_score_timeline();
    let properties = doc.object_properties(id).unwrap();
    let before = doc.piano_roll(id).unwrap();
    let before_xml = xml(&doc);
    let before_csd = csd(&doc);
    let before_state = doc.history_state();
    let before_revision = doc.revision();

    let trim_right = resize_note(0, 0., 3.);
    assert_eq!(trim_right.label(), "Resize Piano Roll Note");
    let first_change = doc
        .submit(operation(&doc, id, trim_right))
        .unwrap()
        .unwrap();
    assert_eq!(first_change.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), before_revision + 1);
    let after_right_state = doc.history_state();
    let after_right_xml = xml(&doc);
    let after_right_csd = csd(&doc);
    let mut expected_right = before.clone();
    expected_right.notes[0].duration = 3.;
    assert_eq!(doc.piano_roll(id).unwrap(), expected_right);
    assert_eq!(
        [&second.id, &third.id].map(|id| doc.piano_roll(id).unwrap()),
        other_rolls
    );
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    assert_eq!(doc.object_properties(id).unwrap(), properties);

    let first_note = before_xml.find("<pianoNote>").unwrap();
    let first_end = first_note + before_xml[first_note..].find("</pianoNote>").unwrap();
    let mut expected_right_xml = before_xml.clone();
    expected_right_xml.replace_range(
        first_note..first_end,
        &before_xml[first_note..first_end]
            .replace("<duration>4</duration>", "<duration>3</duration>"),
    );
    assert_eq!(after_right_xml, expected_right_xml);
    let old_event = "i1\t5.0\t3\t261.62558\t261.62558\t80\t0\t1";
    let right_event = "i1\t5.0\t2.25\t261.62558\t261.62558\t80\t0\t1";
    let left_event = "i1\t5.75\t1.5\t261.62558\t261.62558\t80\t0\t1";
    for (prev, next) in before_csd.iter().zip(&after_right_csd) {
        assert_eq!(prev.lines().filter(|line| *line == old_event).count(), 1);
        let mut expected_lines: Vec<_> = prev
            .lines()
            .map(|line| if line == old_event { right_event } else { line })
            .collect();
        expected_lines.sort_unstable();
        let mut actual: Vec<_> = next.lines().collect();
        actual.sort_unstable();
        assert_eq!(actual, expected_lines);
    }
    let reopened_right = load(&after_right_xml);
    assert_eq!(xml(&reopened_right), after_right_xml);
    assert_eq!(csd(&reopened_right), after_right_csd);

    let second_change = doc
        .submit(operation(&doc, id, resize_note(0, 1., 2.)))
        .unwrap()
        .unwrap();
    assert_eq!(second_change.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), before_revision + 2);
    let after_left_state = doc.history_state();
    let after_left_xml = xml(&doc);
    let after_left_csd = csd(&doc);
    let mut expected_left = expected_right.clone();
    expected_left.notes[0].start = 1.;
    expected_left.notes[0].duration = 2.;
    assert_eq!(doc.piano_roll(id).unwrap(), expected_left);
    for (prev, next) in after_right_csd.iter().zip(&after_left_csd) {
        assert_eq!(prev.lines().filter(|line| *line == right_event).count(), 1);
        let mut expected_lines: Vec<_> = prev
            .lines()
            .map(|line| {
                if line == right_event {
                    left_event
                } else {
                    line
                }
            })
            .collect();
        expected_lines.sort_unstable();
        let mut actual: Vec<_> = next.lines().collect();
        actual.sort_unstable();
        assert_eq!(actual, expected_lines);
    }
    let reopened_left = load(&after_left_xml);
    assert_eq!(xml(&reopened_left), after_left_xml);
    assert_eq!(csd(&reopened_left), after_left_csd);

    let redo_left = doc.replay(&second_change.inverse).unwrap();
    assert_eq!(doc.history_state(), after_right_state);
    assert_eq!(doc.piano_roll(id).unwrap(), expected_right);
    assert_eq!(xml(&doc), after_right_xml);
    assert_eq!(csd(&doc), after_right_csd);
    let redo_right = doc.replay(&first_change.inverse).unwrap();
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(doc.piano_roll(id).unwrap(), before);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(csd(&doc), before_csd);
    doc.replay(&redo_right.inverse).unwrap();
    assert_eq!(doc.history_state(), after_right_state);
    assert_eq!(xml(&doc), after_right_xml);
    doc.replay(&redo_left.inverse).unwrap();
    assert_eq!(doc.history_state(), after_left_state);
    assert_eq!(xml(&doc), after_left_xml);
    assert_eq!(csd(&doc), after_left_csd);
}

#[test]
fn resize_preserves_nested_fields_historical_zero_signed_short_spans_and_rejects_atomically() {
    let source = append_to_nested_layer(CUSTOM)
        .replace("<start>-1.25</start>", "<start>0.25</start>")
        .replace("<duration>1.5</duration>", "<duration>0</duration>");
    let mut doc = load(&source);
    let target = doc.piano_roll_targets().remove(0).id;
    let initial = doc.piano_roll(&target).unwrap();
    assert_eq!(initial.pixel_second, 64);
    assert_eq!(
        (initial.notes[0].start, initial.notes[0].duration),
        (0.25, 0.)
    );
    let initial_xml = xml(&doc);
    let initial_rev = doc.revision();
    let initial_state = doc.history_state();

    // Exact repeat of a loaded zero duration is a no-op.
    assert!(
        doc.submit(operation(&doc, &target, resize_note(0, 0.25, 0.)))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), initial_rev);
    assert_eq!(doc.history_state(), initial_state);
    assert_eq!(xml(&doc), initial_xml);

    // Resize away from zero, then verify undo restores the exact historical zero.
    let short_cmd = operation(&doc, &target, resize_note(0, -0.25, 1. / 64.));
    let short_change = doc.submit(short_cmd.clone()).unwrap().unwrap();
    let short_xml = xml(&doc);
    assert!(short_xml.contains("<field name=\"AMP\" val=\"0.25\"/>"));
    assert!(short_xml.contains(
        "<noteTemplate>i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>"
    ));
    let reopened_short = load(&short_xml);
    let reopened_id = reopened_short.piano_roll_targets().remove(0).id;
    let reopened_note = &reopened_short.piano_roll(&reopened_id).unwrap().notes[0];
    assert_eq!(
        (reopened_note.start, reopened_note.duration),
        (-0.25, 1. / 64.)
    );
    assert_eq!(xml(&reopened_short), short_xml);

    let redo_short = doc.replay(&short_change.inverse).unwrap();
    assert_eq!(doc.piano_roll(&target).unwrap(), initial);
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(doc.history_state(), initial_state);

    let rev = doc.revision();
    let state = doc.history_state();
    assert_eq!(doc.submit(short_cmd).unwrap_err(), EditError::StaleRevision);

    // Wrong document, invalid/missing targets, and bad indices/times/durations.
    let other_doc = load(EXAMPLE);
    let mut wrong_doc = doc.piano_roll_patch(target.clone(), resize_note(0, 0., 1.));
    wrong_doc.document = other_doc
        .piano_roll_patch(
            other_doc.piano_roll_targets()[0].id.clone(),
            resize_note(0, 0., 1.),
        )
        .document;
    assert_eq!(
        doc.submit(ProjectOperation::PianoRoll(wrong_doc))
            .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!(
        doc.submit(operation(&doc, "PianoRoll", resize_note(0, 0., 1.)))
            .unwrap_err(),
        EditError::InvalidPianoRollTarget
    );
    let (doc_part, _) = target.rsplit_once(':').unwrap();
    let missing = format!("{doc_part}:{}", u64::MAX);
    assert_eq!(
        doc.submit(operation(&doc, &missing, resize_note(0, 0., 1.)))
            .unwrap_err(),
        EditError::MissingPianoRollTarget
    );
    let timeline = doc.keyed_score_timeline();
    let poly_key = timeline[0].layers[0].objects[0].key.to_opaque_id();
    assert_eq!(
        doc.submit(operation(&doc, &poly_key, resize_note(0, 0., 1.)))
            .unwrap_err(),
        EditError::UnsupportedPianoRollTarget
    );
    for (op, expected) in [
        (resize_note(1, 0., 1.), EditError::PianoNoteIndex),
        (
            resize_note(0, f64::NAN, 1.),
            EditError::InvalidPianoNoteTime,
        ),
        (
            resize_note(0, f64::INFINITY, 1.),
            EditError::InvalidPianoNoteTime,
        ),
        (
            resize_note(0, f64::NEG_INFINITY, 1.),
            EditError::InvalidPianoNoteTime,
        ),
        (
            resize_note(0, 0., f64::NAN),
            EditError::InvalidPianoNoteTime,
        ),
        (
            resize_note(0, 0., f64::INFINITY),
            EditError::InvalidPianoNoteTime,
        ),
        (
            resize_note(0, 1e308, 1e308),
            EditError::InvalidPianoNoteTime,
        ),
        (resize_note(0, 0., 0.), EditError::InvalidPianoNoteDuration),
        (resize_note(0, 0., -1.), EditError::InvalidPianoNoteDuration),
        (
            resize_note(0, 1e16, 1.),
            EditError::InvalidPianoNoteDuration,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, &target, op)).unwrap_err(),
            expected
        );
    }
    assert_eq!(doc.revision(), rev);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.piano_roll(&target).unwrap(), initial);
    assert_eq!(xml(&doc), initial_xml);

    // Exact repeat and redo remain intact after every rejection and no-op.
    assert!(
        doc.submit(operation(&doc, &target, resize_note(0, 0.25, 0.)))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), rev);
    assert_eq!(doc.history_state(), state);
    doc.replay(&redo_short.inverse).unwrap();
    assert_eq!(xml(&doc), short_xml);
}

#[test]
fn moved_pch_note_keeps_terminal_degree_at_an_exact_downward_wrap() {
    let source = EXAMPLE
        .replacen(
            "<pchGenerationMethod>0</pchGenerationMethod>",
            "<pchGenerationMethod>1</pchGenerationMethod>",
            1,
        )
        .replacen(
            "<transposition>0</transposition>",
            "<transposition>-17</transposition>",
            1,
        );
    let mut doc = load(&source);
    let id = doc.piano_roll_targets().remove(0).id;
    let command = operation(&doc, &id, move_note(0, 1., 8, 4));
    doc.submit(command).unwrap().unwrap();
    let expected = "i1\t5.75\t3\t6.13\t6.13\t80\t0\t1";
    assert!(
        csd(&doc)
            .iter()
            .all(|csd| csd.lines().any(|line| line == expected))
    );
}

#[test]
fn moved_frequency_note_uses_exact_reciprocal_for_integral_octave_ratios() {
    let mut doc = load(EXAMPLE);
    let id = doc.piano_roll_targets().remove(0).id;
    let command = operation(&doc, &id, move_note(0, 1., 2, 0));
    doc.submit(command).unwrap().unwrap();
    let expected = "i1\t5.75\t3\t0.3588828257887517\t0.3588828257887517\t80\t0\t1";
    assert!(
        csd(&doc)
            .iter()
            .all(|csd| csd.lines().any(|line| line == expected))
    );
}

#[test]
fn note_insertion_and_middle_removal_replay_exact_xml_csd_and_keys() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let original = doc.piano_roll(target).unwrap();
    let original_keys = doc.piano_note_keys(target).unwrap();
    let sibling_keys = doc.piano_note_keys(sibling).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);
    let saved = doc.history_state();

    let add = add_note(5., 1., 8, 0);
    assert_eq!(add.label(), "Add Piano Roll Note");
    let added = doc.submit(operation(&doc, target, add)).unwrap().unwrap();
    assert_eq!(added.kind, ChangeKind::PianoRoll);
    let mut expected = original.clone();
    expected.notes.push(PianoNoteProjection {
        start: 5.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
    });
    expected.note_details.push(PianoNoteDetails {
        note_template: None,
        field_values: vec![],
    });
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    let added_keys = doc.piano_note_keys(target).unwrap();
    let (new_key, old_keys) = added_keys.split_last().unwrap();
    assert_eq!(old_keys, original_keys);
    assert!(!old_keys.contains(new_key));
    assert!(!sibling_keys.contains(new_key));
    let added_xml = xml(&doc);
    let added_csd = csd(&doc);
    assert_ne!(added_csd, original_csd);

    let remove = PianoRollEdit::RemoveNote { index: 4 };
    assert_eq!(remove.label(), "Remove Piano Roll Note");
    let removed = doc
        .submit(operation(&doc, target, remove))
        .unwrap()
        .unwrap();
    assert_eq!(removed.kind, ChangeKind::PianoRoll);
    expected.notes.remove(4);
    expected.note_details.remove(4);
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    let mut removed_keys = added_keys.clone();
    removed_keys.remove(4);
    assert_eq!(doc.piano_note_keys(target).unwrap(), removed_keys);
    let removed_xml = xml(&doc);
    let removed_csd = csd(&doc);
    assert_ne!(removed_csd, added_csd);
    assert_eq!(doc.piano_note_keys(sibling).unwrap(), sibling_keys);
    assert_eq!(doc.piano_roll_targets(), targets);

    for (serialized, scores) in [(&added_xml, &added_csd), (&removed_xml, &removed_csd)] {
        assert!(!serialized.contains("piano-note:"));
        let reopened = load(serialized);
        assert_eq!(xml(&reopened), *serialized);
        assert_eq!(csd(&reopened), *scores);
        let reopened_target = &reopened.piano_roll_targets()[0].id;
        assert!(
            reopened
                .piano_note_keys(reopened_target)
                .unwrap()
                .iter()
                .all(|key| !added_keys.contains(key))
        );
    }

    let redo_remove = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), added_keys);
    assert_eq!(xml(&doc), added_xml);
    assert_eq!(csd(&doc), added_csd);
    let redo_add = doc.replay(&added.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);
    assert_eq!(xml(&doc), original_xml);
    assert_eq!(csd(&doc), original_csd);
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.revision(), 4);

    doc.replay(&redo_add.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), added_keys);
    doc.replay(&redo_remove.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), removed_keys);
    assert_eq!(xml(&doc), removed_xml);
    assert_eq!(csd(&doc), removed_csd);
}

#[test]
fn new_note_inherits_defaults_and_deletion_restores_historical_payload() {
    let authored = CUSTOM.replace(
        "<pianoNote>",
        r#"<fieldDef name="ACCENT" fieldType="DISCRETE" min="-3" max="3" default="-1.5"/>
  <fieldDef name="EDGE" fieldType="DISCRETE" min="0" max="1" default="0.49999999999999994"/>
  <fieldDef name="INTEGER" fieldType="DISCRETE" min="4503599627370497" max="4503599627370497" default="4503599627370497"/>
  <pianoNote>"#,
    );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let original_keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let deletion = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::RemoveNote { index: 0 },
        ))
        .unwrap()
        .unwrap();
    assert!(doc.piano_roll(target).unwrap().notes.is_empty());
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    doc.replay(&deletion.inverse).unwrap();
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);

    doc.submit(operation(&doc, target, add_note(4., 0.5, 7, 2)))
        .unwrap()
        .unwrap();
    let edited_xml = xml(&doc);
    let notes: Vec<_> = edited_xml
        .split("<pianoNote>")
        .skip(1)
        .map(|note| note.split_once("</pianoNote>").unwrap().0)
        .collect();
    let [historical, created] = notes.as_slice() else {
        panic!("expected the authored note followed by the new note")
    };
    assert!(historical.contains("<start>-1.25</start>"));
    assert!(historical.contains("<octave>20</octave>"));
    assert!(historical.contains("<noteTemplate>i2 "));
    assert!(historical.contains(r#"<field name="AMP" val="0.25"/>"#));
    assert!(!created.contains("<noteTemplate>"));
    let amp = created.find(r#"<field name="AMP" val="0.5"/>"#).unwrap();
    let accent = created.find(r#"<field name="ACCENT" val="-1"/>"#).unwrap();
    assert!(amp < accent);
    assert!(created.contains(r#"<field name="EDGE" val="0"/>"#));
    assert!(created.contains(r#"<field name="INTEGER" val="4503599627370497"/>"#));
    assert_eq!(xml(&load(&edited_xml)), edited_xml);
}

fn roll_with_fractional_discrete_bounds() -> String {
    append_to_nested_layer(
        &CUSTOM
            .replace(
                r#"fieldType="CONTINUOUS" min="0" max="1" default="0.5""#,
                r#"fieldType="DISCRETE" min="0" max="0.75" default="0.75""#,
            )
            .replace(
                r#"<field name="AMP" val="0.25"/>"#,
                r#"<field name="AMP" val="0"/>"#,
            ),
    )
}

#[test]
fn adding_a_note_with_a_default_that_rounds_out_of_range_preserves_redo() {
    let mut doc = load(&roll_with_fractional_discrete_bounds());
    let target = &doc.piano_roll_targets()[0].id;
    let removed = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::RemoveNote { index: 0 },
        ))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&removed.inverse).unwrap();
    let before_xml = xml(&doc);
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_revision = doc.revision();
    let before_state = doc.history_state();
    assert_eq!(xml(&load(&before_xml)), before_xml);

    assert_eq!(
        doc.submit(operation(&doc, target, add_note(0., 1., 8, 0)))
            .unwrap_err(),
        EditError::InvalidPianoNoteFieldDefault
    );
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
    assert_eq!(doc.revision(), before_revision);
    assert_eq!(doc.history_state(), before_state);
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
}

#[test]
fn loading_a_note_rejects_explicit_and_missing_values_that_round_out_of_range() {
    let source = roll_with_fractional_discrete_bounds();
    let mut doc = load(&source);
    let before = xml(&doc);
    for (replacement, expected) in [
        (
            r#"<field name="AMP" val="0.75"/>"#,
            "Piano note field value rounds outside its declared range.",
        ),
        (
            "",
            "Missing piano note field has a default that rounds outside its declared range.",
        ),
    ] {
        let rejected = source.replace(r#"<field name="AMP" val="0"/>"#, replacement);
        let report = doc.load_xml(&rejected, "bad-field.blue", "different-seed");
        assert!(!report.ok);
        assert_eq!(report.diagnostics[0].issue.message, expected);
        assert_eq!(xml(&doc), before);
    }

    let exact_value = source.replace(
        r#"<field name="AMP" val="0"/>"#,
        r#"<field name="AMP" val="0.49999999999999994"/>"#,
    );
    assert_eq!(xml(&load(&exact_value)), before);
}

#[test]
fn structural_note_rejections_preserve_redo_and_fresh_branches_get_fresh_keys() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let add = add_note(0., 1., 8, 0);
    let stale = operation(&doc, target, PianoRollEdit::RemoveNote { index: 0 });
    let added = doc
        .submit(operation(&doc, target, add.clone()))
        .unwrap()
        .unwrap();
    let original_add_key = doc.piano_note_keys(target).unwrap().pop().unwrap();
    let undone = doc.replay(&added.inverse).unwrap();
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_xml = xml(&doc);
    let before_revision = doc.revision();
    let before_state = doc.history_state();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    for (op, error) in [
        (
            PianoRollEdit::RemoveNote {
                index: before_keys.len(),
            },
            EditError::PianoNoteIndex,
        ),
        (add_note(-1., 1., 8, 0), EditError::InvalidPianoNoteStart),
        (
            add_note(f64::NAN, 1., 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(0., f64::INFINITY, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(1e308, 1e308, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(1e16, 1., 8, 0),
            EditError::InvalidPianoNoteDuration,
        ),
        (add_note(0., 0., 8, 0), EditError::InvalidPianoNoteDuration),
        (add_note(0., -1., 8, 0), EditError::InvalidPianoNoteDuration),
        (add_note(0., 1., 16, 0), EditError::InvalidPianoNotePitch),
        (add_note(0., 1., 8, 13), EditError::InvalidPianoNotePitch),
    ] {
        assert_eq!(doc.submit(operation(&doc, target, op)).unwrap_err(), error);
    }
    assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.revision(), before_revision);
    assert_eq!(doc.history_state(), before_state);

    let mut clone = doc.clone();
    let redone = doc.replay(&undone.inverse).unwrap();
    assert_eq!(
        doc.piano_note_keys(target).unwrap().last(),
        Some(&original_add_key)
    );
    let old_redo = doc.replay(&redone.inverse).unwrap();

    doc.submit(operation(&doc, target, add.clone()))
        .unwrap()
        .unwrap();
    let branch_keys = doc.piano_note_keys(target).unwrap();
    assert!(!branch_keys.contains(&original_add_key));
    clone
        .submit(operation(&clone, target, add.clone()))
        .unwrap()
        .unwrap();
    let clone_key = clone.piano_note_keys(target).unwrap().pop().unwrap();
    assert!(!branch_keys.contains(&clone_key));

    // Identical authored notes are still two distinct notes on the same branch.
    doc.submit(operation(&doc, target, add)).unwrap().unwrap();
    let duplicate_keys = doc.piano_note_keys(target).unwrap();
    let notes = doc.piano_roll(target).unwrap().notes;
    let [.., first, second] = notes.as_slice() else {
        panic!("expected two appended notes")
    };
    assert_eq!(first, second);
    assert_eq!(duplicate_keys[..branch_keys.len()], branch_keys);
    assert_ne!(duplicate_keys.last(), branch_keys.last());
    assert_eq!(
        doc.replay(&old_redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn structural_note_wire_shape_cannot_author_keys_or_restore_payloads() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (op, expected) in [
        (
            add_note(2., 0.5, 7, 3),
            json!({
                "type": "addNote", "start": 2.0, "duration": 0.5, "octave": 7, "scaleDegree": 3
            }),
        ),
        (
            PianoRollEdit::RemoveNote { index: 2 },
            json!({"type": "removeNote", "index": 2}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), op);
        let value = serde_json::to_value(&patch).unwrap();
        assert_eq!(value["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(value).unwrap(),
            patch
        );
    }
    for op in [
        json!(["addNote", 2, 0.5, 7, 3]),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7}),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7, "scaleDegree": 3, "index": 0}),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7, "scaleDegree": 3, "fieldValues": []}),
        json!({"type": "removeNote", "index": -1}),
        json!({"type": "removeNote", "index": 0, "key": "piano-note:forged"}),
        json!({"type": "removeAttached", "index": 0, "key": "piano-note:forged"}),
        json!({"type": "restoreNote", "index": 0, "event": {}}),
    ] {
        let mut value = serde_json::to_value(
            doc.piano_roll_patch(target.clone(), PianoRollEdit::RemoveNote { index: 0 }),
        )
        .unwrap();
        value["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(value).is_err());
    }
}

#[test]
fn moves_resizes_and_removes_an_unsorted_group_with_exact_history() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let sibling_projection = doc.piano_roll(sibling).unwrap();
    let sibling_keys = doc.piano_note_keys(sibling).unwrap();
    let capture = |doc: &ProjectDocument| {
        (
            doc.piano_roll(target).unwrap(),
            doc.piano_note_keys(target).unwrap(),
            xml(doc),
            csd(doc),
        )
    };
    let initial = capture(&doc);
    let before_state = doc.history_state();
    let mut expected = initial.0.clone();
    let indices = [2, 0];
    let movement = PianoRollEdit::MoveNotes {
        notes: indices
            .iter()
            .map(|&index| {
                let note = &mut expected.notes[index];
                note.start += 1.;
                note.scale_degree += 1;
                PianoNoteMove {
                    index,
                    start: note.start,
                    octave: note.octave,
                    scale_degree: note.scale_degree,
                }
            })
            .collect(),
    };
    assert_eq!(movement.label(), "Move Piano Roll Notes");
    let moved = doc
        .submit(operation(&doc, target, movement))
        .unwrap()
        .unwrap();
    assert_eq!(moved.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 1);
    let after_move = capture(&doc);
    assert_eq!(after_move.0, expected);
    assert_eq!(after_move.1, initial.1);

    let resize = PianoRollEdit::ResizeNotes {
        notes: indices
            .iter()
            .map(|&index| {
                let note = &mut expected.notes[index];
                note.start += 1.;
                note.duration -= 1.;
                PianoNoteResize {
                    index,
                    start: note.start,
                    duration: note.duration,
                }
            })
            .collect(),
    };
    assert_eq!(resize.label(), "Resize Piano Roll Notes");
    let resized = doc
        .submit(operation(&doc, target, resize))
        .unwrap()
        .unwrap();
    assert_eq!(resized.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 2);
    let after_resize = capture(&doc);
    assert_eq!(after_resize.0, expected);
    assert_eq!(after_resize.1, initial.1);

    let removal = PianoRollEdit::RemoveNotes {
        indices: indices.to_vec(),
    };
    assert_eq!(removal.label(), "Remove Piano Roll Notes");
    let removed = doc
        .submit(operation(&doc, target, removal))
        .unwrap()
        .unwrap();
    assert_eq!(removed.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 3);
    let after_removal = capture(&doc);
    let mut expected_keys = initial.1.clone();
    for index in indices {
        expected.notes.remove(index);
        expected.note_details.remove(index);
        expected_keys.remove(index);
    }
    assert_eq!(after_removal.0, expected);
    assert_eq!(after_removal.1, expected_keys);

    for (before, after) in [
        (&initial, &after_move),
        (&after_move, &after_resize),
        (&after_resize, &after_removal),
    ] {
        assert_ne!(after.2, before.2);
        assert_ne!(after.3, before.3);
        let reloaded = load(&after.2);
        assert_eq!(xml(&reloaded), after.2);
        assert_eq!(csd(&reloaded), after.3);
    }

    let mut redo = Vec::new();
    for (inverse, before) in [
        (&removed.inverse, &after_resize),
        (&resized.inverse, &after_move),
        (&moved.inverse, &initial),
    ] {
        redo.push(doc.replay(inverse).unwrap().inverse);
        assert_eq!(&capture(&doc), before);
    }
    assert_eq!(doc.history_state(), before_state);

    for (inverse, after) in redo
        .iter()
        .rev()
        .zip([&after_move, &after_resize, &after_removal])
    {
        doc.replay(inverse).unwrap();
        assert_eq!(&capture(&doc), after);
    }
    assert_eq!(doc.revision(), 9);
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_projection);
    assert_eq!(doc.piano_note_keys(sibling).unwrap(), sibling_keys);
}

#[test]
fn rejects_invalid_groups_atomically_and_no_ops_keep_redo() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let stale = operation(
        &doc,
        target,
        PianoRollEdit::RemoveNotes {
            indices: vec![0, 1],
        },
    );
    let added = doc
        .submit(operation(&doc, target, add_note(0., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&added.inverse).unwrap();
    let initial = doc.piano_roll(target).unwrap();
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_xml = xml(&doc);
    let before_state = doc.history_state();
    let before_revision = doc.revision();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);

    let unchanged_moves: Vec<_> = [2, 0]
        .iter()
        .map(|&index| {
            let note = &initial.notes[index];
            PianoNoteMove {
                index,
                start: note.start,
                octave: note.octave,
                scale_degree: note.scale_degree,
            }
        })
        .collect();
    let unchanged_resizes: Vec<_> = [2, 0]
        .iter()
        .map(|&index| {
            let note = &initial.notes[index];
            PianoNoteResize {
                index,
                start: note.start,
                duration: note.duration,
            }
        })
        .collect();
    let [first_move, last_move] = [unchanged_moves[0], unchanged_moves[1]];
    let [first_resize, last_resize] = [unchanged_resizes[0], unchanged_resizes[1]];

    for (op, error) in [
        (
            PianoRollEdit::MoveNotes { notes: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::ResizeNotes { notes: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::RemoveNotes { indices: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::MoveNotes {
                notes: vec![first_move, first_move],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::ResizeNotes {
                notes: vec![first_resize, first_resize],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::RemoveNotes {
                indices: vec![2, 0, 2],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::RemoveNotes {
                indices: vec![0, initial.notes.len()],
            },
            EditError::PianoNoteIndex,
        ),
        (
            PianoRollEdit::MoveNotes {
                notes: vec![
                    PianoNoteMove {
                        start: first_move.start + 1.,
                        ..first_move
                    },
                    PianoNoteMove {
                        octave: 16,
                        ..last_move
                    },
                ],
            },
            EditError::InvalidPianoNotePitch,
        ),
        (
            PianoRollEdit::ResizeNotes {
                notes: vec![
                    PianoNoteResize {
                        start: first_resize.start + 1.,
                        ..first_resize
                    },
                    PianoNoteResize {
                        duration: 0.,
                        ..last_resize
                    },
                ],
            },
            EditError::InvalidPianoNoteDuration,
        ),
    ] {
        assert_eq!(doc.submit(operation(&doc, target, op)).unwrap_err(), error);
        assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
        assert_eq!(doc.piano_roll(target).unwrap(), initial);
        assert_eq!(doc.revision(), before_revision);
        assert_eq!(doc.history_state(), before_state);
        assert_eq!(xml(&doc), before_xml);
    }
    for op in [
        PianoRollEdit::MoveNotes {
            notes: unchanged_moves,
        },
        PianoRollEdit::ResizeNotes {
            notes: unchanged_resizes,
        },
    ] {
        assert!(doc.submit(operation(&doc, target, op)).unwrap().is_none());
        assert_eq!(doc.revision(), before_revision);
        assert_eq!(doc.history_state(), before_state);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.piano_roll(target).unwrap().notes.len(),
        initial.notes.len() + 1
    );
}

#[test]
fn grouped_edits_preserve_historical_no_ops_and_restore_detached_payloads() {
    let authored = CUSTOM.replace("<duration>1.5</duration>", "<duration>0</duration>");
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, add_note(1., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let original_xml = xml(&doc);
    let original_notes = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let historical = &original_notes.notes[0];
    let new = &original_notes.notes[1];
    let resize = PianoRollEdit::ResizeNotes {
        notes: vec![
            PianoNoteResize {
                index: 1,
                start: new.start,
                duration: 1.5,
            },
            PianoNoteResize {
                index: 0,
                start: historical.start,
                duration: historical.duration,
            },
        ],
    };
    let resized = doc
        .submit(operation(&doc, target, resize))
        .unwrap()
        .unwrap();
    assert_eq!(&doc.piano_roll(target).unwrap().notes[0], historical);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let resized_xml = xml(&doc);
    let removal = PianoRollEdit::RemoveNotes {
        indices: vec![1, 0],
    };
    let removed = doc
        .submit(operation(&doc, target, removal))
        .unwrap()
        .unwrap();
    assert!(doc.piano_roll(target).unwrap().notes.is_empty());
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(xml(&doc), resized_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&resized.inverse).unwrap();
    assert_eq!(xml(&doc), original_xml);
}

#[test]
fn standalone_piano_note_group_members_require_named_fields() {
    let movement = json!({"index": 0, "start": 1.0, "octave": 8, "scaleDegree": 1});
    let decoded = serde_json::from_value::<PianoNoteMove>(movement.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), movement);
    for invalid in [
        json!([0, 1, 8, 1]),
        json!({"index": 0, "start": 1, "octave": 8, "scaleDegree": 1, "duration": 2}),
        json!({"index": 0, "start": 1, "octave": 8, "scale_degree": 1}),
    ] {
        assert!(serde_json::from_value::<PianoNoteMove>(invalid).is_err());
    }

    let resize = json!({"index": 0, "start": 1.0, "duration": 2.0});
    let decoded = serde_json::from_value::<PianoNoteResize>(resize.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), resize);
    for invalid in [
        json!([0, 1, 2]),
        json!({"index": 0, "start": 1, "duration": 2, "octave": 8}),
        json!({"index": 0, "start": 1}),
    ] {
        assert!(serde_json::from_value::<PianoNoteResize>(invalid).is_err());
    }
}

#[test]
fn grouped_note_patches_require_strict_named_members() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let template =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for op in [
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1.0, "octave": 8, "scaleDegree": 1}]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1.0, "duration": 2.0}]}),
        json!({"type": "removeNotes", "indices": [0, 2]}),
    ] {
        let mut value = template.clone();
        value["op"] = op;
        let patch = serde_json::from_value::<PianoRollPatch>(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(patch).unwrap(), value);
    }
    for op in [
        json!({"type": "moveNotes", "notes": [[0, 1, 8, 1]]}),
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1, "octave": 8, "scaleDegree": 1, "duration": 2}]}),
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1, "octave": 8, "scale_degree": 1}]}),
        json!({"type": "resizeNotes", "notes": [[0, 1, 2]]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1, "duration": 2, "octave": 8}]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1}]}),
        json!({"type": "removeNotes", "indices": [-1]}),
        json!({"type": "removeNotes", "notes": [{"index": 0}]}),
        json!({"type": "restoreGroup", "indices": [0, 2]}),
    ] {
        let mut value = template.clone();
        value["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(value).is_err());
    }
}

#[test]
fn detached_phrase_pastes_in_selection_order_with_fresh_keys_and_exact_branch_history() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let source = &targets[0].id;
    let target = &targets[1].id;
    let source_keys = doc.piano_note_keys(source).unwrap();
    let destination = doc.piano_roll(target).unwrap();
    let original_keys = doc.piano_note_keys(target).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);
    let revision = doc.revision();
    let clipboard = doc.copy_piano_notes(source, &[7, 5]).unwrap();
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), original_xml);
    let paste = clipboard.paste_at(&destination, 2., 8, 4).unwrap();
    assert_eq!(paste.label(), "Paste Piano Roll Notes");
    let PianoRollEdit::PasteNotes { notes } = &paste else {
        unreachable!()
    };
    assert_eq!(notes.len(), 2);
    assert_eq!(
        (notes[0].start, notes[0].octave, notes[0].scale_degree),
        (6., 8, 4)
    );
    assert_eq!(
        (notes[1].start, notes[1].octave, notes[1].scale_degree),
        (2., 8, 11)
    );

    let first = doc
        .submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(first.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), revision + 1);
    let first_keys = doc.piano_note_keys(target).unwrap();
    let first_xml = xml(&doc);
    let first_csd = csd(&doc);
    assert_eq!(doc.piano_note_keys(source).unwrap(), source_keys);
    assert_eq!(first_keys[..original_keys.len()], original_keys);
    assert_eq!(first_keys.len(), original_keys.len() + 2);
    assert!(!original_keys.contains(&first_keys[original_keys.len()]));
    assert_ne!(
        first_keys[first_keys.len() - 2],
        first_keys[first_keys.len() - 1]
    );
    assert_ne!(first_csd, original_csd);
    let reopened = load(&first_xml);
    assert_eq!(xml(&reopened), first_xml);
    assert_eq!(csd(&reopened), first_csd);

    let repeat = doc
        .submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    let repeated_keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(repeated_keys[..first_keys.len()], first_keys);
    assert!(
        repeated_keys[first_keys.len()..]
            .iter()
            .all(|key| !first_keys.contains(key))
    );
    let redo_repeat = doc.replay(&repeat.inverse).unwrap();
    let redo_first = doc.replay(&first.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);
    assert_eq!(xml(&doc), original_xml);
    assert_eq!(csd(&doc), original_csd);
    doc.replay(&redo_first.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), first_keys);
    assert_eq!(xml(&doc), first_xml);
    assert_eq!(csd(&doc), first_csd);

    let branch = doc.submit(operation(&doc, target, paste)).unwrap().unwrap();
    let branch_keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(branch_keys[..first_keys.len()], first_keys);
    assert!(
        branch_keys[first_keys.len()..]
            .iter()
            .all(|key| !repeated_keys.contains(key))
    );
    doc.replay(&branch.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), first_keys);
    assert_eq!(
        doc.replay(&redo_repeat.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
}

#[test]
fn copied_values_follow_columns_moved_in_the_same_roll_and_refuse_missing_fields() {
    let authored = CUSTOM.replace(
        "<pianoNote>",
        r#"<fieldDef name="EXTRA" fieldType="CONTINUOUS" min="0" max="1" default="0.75"/><pianoNote>"#,
    );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let clipboard = doc.copy_piano_notes(target, &[0]).unwrap();
    let paste =
        |doc: &ProjectDocument| clipboard.paste_at(&doc.piano_roll(target).unwrap(), 3., 8, 0);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::MoveField { index: 0, to: 1 },
    ))
    .unwrap()
    .unwrap();
    let PianoRollEdit::PasteNotes { notes } = paste(&doc).unwrap() else {
        unreachable!()
    };
    assert_eq!(notes[0].field_values, [0.75, 0.25]);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::RemoveField { index: 0 },
    ))
    .unwrap()
    .unwrap();
    assert_eq!(
        paste(&doc).unwrap_err(),
        EditError::PianoClipboardFieldChanged
    );
}

#[test]
fn pasted_overrides_and_definition_order_survive_xml_with_historical_zero_length() {
    let authored = CUSTOM
        .replace("<pianoNote>", r#"<fieldDef name="EXTRA" fieldType="CONTINUOUS" min="0" max="3" default="1"/><pianoNote>"#)
        .replace("<duration>1.5</duration>", "<duration>0</duration>")
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="EXTRA" val="2.5"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;&#13;\n\t</noteTemplate>",
        );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let destination = doc.piano_roll(target).unwrap();
    let clipboard = doc.copy_piano_notes(target, &[0]).unwrap();
    let paste = clipboard.paste_at(&destination, 3., 8, 0).unwrap();
    let PianoRollEdit::PasteNotes { notes } = &paste else {
        unreachable!()
    };
    assert_eq!(notes[0].start, 3.);
    assert_eq!(notes[0].duration, 0.);
    assert_eq!(notes[0].field_values, [0.25, 2.5]);
    assert_eq!(
        notes[0].note_template.as_deref(),
        Some("i2 <START> <DUR> <FREQ> <AMP>\r\n\t")
    );
    doc.submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    let pasted_xml = xml(&doc);
    assert!(pasted_xml.contains("&lt;AMP&gt;&#13;\n\t</noteTemplate>"));
    let reopened = load(&pasted_xml);
    let target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(xml(&reopened), pasted_xml);
    assert_eq!(
        reopened
            .copy_piano_notes(target, &[1])
            .unwrap()
            .paste_at(&destination, 3., 8, 0)
            .unwrap(),
        paste
    );
}

#[test]
fn phrase_relocation_uses_source_intervals_in_destination_degrees() {
    let source = load(EXAMPLE);
    let source_target = &source.piano_roll_targets()[0].id;
    let clipboard = source.copy_piano_notes(source_target, &[0, 1]).unwrap();
    let midi = CUSTOM.replace(
        "<name>Roll</name>",
        "<name>Roll</name><pchGenerationMethod>2</pchGenerationMethod>",
    );
    let destination = load(&append_to_nested_layer(&midi));
    let target = &destination.piano_roll_targets()[0].id;
    let roll = destination.piano_roll(target).unwrap();
    assert!(roll.midi);
    let result = clipboard.paste_at(&roll, 1., 8, 0).unwrap();
    let PianoRollEdit::PasteNotes { notes } = result else {
        unreachable!()
    };
    assert_eq!((notes[0].octave, notes[0].scale_degree), (8, 0));
    assert_eq!((notes[1].octave, notes[1].scale_degree), (9, 1));
    assert_eq!(
        clipboard.paste_at(&roll, 1., 10, 0).unwrap_err(),
        EditError::InvalidPianoNotePitch
    );

    let far_xml = CUSTOM
        .replace("<start>-1.25</start>", "<start>-1e308</start>")
        .replace(
            "<octave>20</octave><scaleDegree>-2</scaleDegree>",
            "<octave>8</octave><scaleDegree>0</scaleDegree>",
        )
        .replace(
            "</soundObject>",
            "<pianoNote><start>1e308</start><duration>0</duration></pianoNote></soundObject>",
        );
    let far_source = load(&append_to_nested_layer(&far_xml));
    let far_target = &far_source.piano_roll_targets()[0].id;
    let far = far_source.copy_piano_notes(far_target, &[0, 1]).unwrap();
    assert_eq!(
        far.paste_at(&roll, 0., 8, 0).unwrap_err(),
        EditError::InvalidPianoNoteTime
    );
}

#[test]
fn phrase_relocation_rejects_separate_starts_that_round_to_one_beat() {
    let source = CUSTOM
        .replace("<start>-1.25</start><duration>1.5</duration>", "<start>0</start><duration>0</duration>")
        .replace("<octave>20</octave><scaleDegree>-2</scaleDegree>", "<octave>8</octave><scaleDegree>0</scaleDegree>")
        .replace(
            "</soundObject>",
            "<pianoNote><start>3</start><duration>0</duration></pianoNote><pianoNote><start>4</start><duration>0</duration></pianoNote></soundObject>",
        );
    let doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let clipboard = doc.copy_piano_notes(target, &[0, 1, 2]).unwrap();
    let roll = doc.piano_roll(target).unwrap();
    assert_eq!(
        clipboard.paste_at(&roll, 1e16, 8, 0).unwrap_err(),
        EditError::CollapsedPianoNoteInterval
    );
}

#[test]
fn invalid_paste_members_preserve_project_keys_revision_and_redo() {
    let mut doc = load(&append_to_nested_layer(CUSTOM));
    let target = &doc.piano_roll_targets()[0].id;
    for (indices, error) in [
        (vec![], EditError::EmptyPianoNoteSelection),
        (vec![0, 0], EditError::DuplicatePianoNoteIndex),
        (vec![0, 1], EditError::PianoNoteIndex),
    ] {
        assert_eq!(doc.copy_piano_notes(target, &indices).unwrap_err(), error);
    }
    let note = PianoNotePaste {
        start: 2.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
        field_values: vec![],
        note_template: None,
    };
    let valid = PianoRollEdit::PasteNotes {
        notes: vec![note.clone()],
    };
    let stale = operation(&doc, target, valid.clone());
    let added = doc.submit(operation(&doc, target, valid)).unwrap().unwrap();
    assert!(xml(&doc).contains(r#"<field name="AMP" val="0.5"/>"#));
    let redo = doc.replay(&added.inverse).unwrap();
    let initial_keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_state = doc.history_state();
    let initial_revision = doc.revision();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert_eq!(
        doc.submit(operation(
            &doc,
            target,
            PianoRollEdit::PasteNotes { notes: vec![] }
        ))
        .unwrap_err(),
        EditError::EmptyPianoNoteSelection
    );

    for (last, error) in [
        (
            PianoNotePaste {
                start: -0.5,
                ..note.clone()
            },
            EditError::InvalidPianoNoteStart,
        ),
        (
            PianoNotePaste {
                start: 1e308,
                duration: 1e308,
                ..note.clone()
            },
            EditError::InvalidPianoNoteTime,
        ),
        (
            PianoNotePaste {
                start: 1e16,
                duration: 1.,
                ..note.clone()
            },
            EditError::InvalidPianoNoteDuration,
        ),
        (
            PianoNotePaste {
                scale_degree: -1,
                ..note.clone()
            },
            EditError::InvalidPianoNotePitch,
        ),
        (
            PianoNotePaste {
                field_values: vec![0., 0.],
                ..note.clone()
            },
            EditError::PianoNoteFieldCount,
        ),
        (
            PianoNotePaste {
                field_values: vec![1.1],
                ..note.clone()
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoNotePaste {
                field_values: vec![f64::NAN],
                ..note.clone()
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoNotePaste {
                note_template: Some("i2\0".into()),
                ..note.clone()
            },
            EditError::InvalidPianoNoteTemplate,
        ),
        (
            PianoNotePaste {
                note_template: Some("i2\x0b".into()),
                ..note.clone()
            },
            EditError::InvalidPianoNoteTemplate,
        ),
    ] {
        let paste = PianoRollEdit::PasteNotes {
            notes: vec![note.clone(), last],
        };
        assert_eq!(
            doc.submit(operation(&doc, target, paste)).unwrap_err(),
            error
        );
        assert_eq!(doc.piano_note_keys(target).unwrap(), initial_keys);
        assert_eq!(doc.revision(), initial_revision);
        assert_eq!(doc.history_state(), initial_state);
        assert_eq!(xml(&doc), initial_xml);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.piano_note_keys(target).unwrap().len(),
        initial_keys.len() + 1
    );
}

#[test]
fn paste_records_require_six_named_fields_with_an_explicit_nullable_template() {
    let value = json!({
        "start": 1.0, "duration": 2.0, "octave": 8, "scaleDegree": 0,
        "fieldValues": [], "noteTemplate": null
    });
    let note = serde_json::from_value::<PianoNotePaste>(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(note).unwrap(), value);

    let mut missing = value.clone();
    missing.as_object_mut().unwrap().remove("noteTemplate");
    let mut unknown = value.clone();
    unknown["index"] = json!(0);
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let patch =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for invalid in [missing, unknown, json!([1, 2, 8, 0, [], null])] {
        assert!(serde_json::from_value::<PianoNotePaste>(invalid.clone()).is_err());
        let mut bad_patch = patch.clone();
        bad_patch["op"] = json!({ "type": "pasteNotes", "notes": [value, invalid] });
        assert!(serde_json::from_value::<PianoRollPatch>(bad_patch).is_err());
    }
}

#[test]
fn oversized_default_field_expansion_rejects_before_allocating_note_keys() {
    let extra_defs: String = (1..501)
        .map(|index| {
            format!(
                r#"<fieldDef name="extra{index}" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>"#
            )
        })
        .collect();
    let roll = CUSTOM.replace("<pianoNote>", &format!("{extra_defs}<pianoNote>"));
    let source = append_to_nested_layer(&roll);
    let mut doc = load(&source);
    let mut control = load(&source);
    let target = doc.piano_roll_targets().remove(0).id;
    let control_target = control.piano_roll_targets().remove(0).id;
    let note = PianoNotePaste {
        start: 1.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
        field_values: vec![],
        note_template: None,
    };
    let before_xml = xml(&doc);
    let before_keys = doc.piano_note_keys(&target).unwrap();
    let before_state = doc.history_state();
    let before_revision = doc.revision();
    let oversized = PianoRollEdit::PasteNotes {
        notes: vec![note.clone(); 700],
    };
    assert_eq!(
        doc.submit(operation(&doc, &target, oversized)).unwrap_err(),
        EditError::PianoNotePasteXmlLimit
    );
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.piano_note_keys(&target).unwrap(), before_keys);
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(doc.revision(), before_revision);

    let valid = PianoRollEdit::PasteNotes { notes: vec![note] };
    doc.submit(operation(&doc, &target, valid.clone()))
        .unwrap()
        .unwrap();
    control
        .submit(operation(&control, &control_target, valid))
        .unwrap()
        .unwrap();
    let next_key = doc
        .piano_note_keys(&target)
        .unwrap()
        .pop()
        .unwrap()
        .to_opaque_id();
    let control_key = control
        .piano_note_keys(&control_target)
        .unwrap()
        .pop()
        .unwrap()
        .to_opaque_id();
    // Independent loads use distinct namespaces but identical ordinals.
    let (namespace, ordinal) = next_key.rsplit_once(':').unwrap();
    let (control_namespace, control_ordinal) = control_key.rsplit_once(':').unwrap();
    assert_ne!(namespace, control_namespace);
    assert_eq!(ordinal, control_ordinal);
    assert_eq!(xml(&doc), xml(&control));
}

fn set_properties(
    instrument_id: &str,
    template: &str,
    base_frequency: f64,
    pch_generation_method: i64,
    transposition: i64,
) -> PianoRollEdit {
    PianoRollEdit::SetProperties {
        instrument_id: instrument_id.into(),
        template: template.into(),
        base_frequency,
        pch_generation_method,
        transposition,
    }
}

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

fn import_scale(text: impl Into<String>) -> PianoRollEdit {
    PianoRollEdit::ImportScale { text: text.into() }
}

#[test]
fn imports_and_resets_tuning_with_exact_xml_history_and_authored_note_keys() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let before = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let saved = doc.history_state();
    let before_xml = xml(&doc);
    let before_csd = csd(&doc);

    let scala = "\u{feff}   ! comment\r\n  Descending & <Wide> \r3\r-1200. under unison\r3/2 fifth\r3 period\rignored";
    let import = import_scale(scala);
    assert_eq!(import.label(), "Import Piano Roll Scale");
    let imported = doc
        .submit(operation(&doc, target, import))
        .unwrap()
        .unwrap();
    assert_eq!(imported.kind, ChangeKind::PianoRoll);
    let after_import = doc.history_state();
    assert_ne!(after_import, saved);
    let expected = blue_data::project::PianoRollProjection {
        degrees: 3,
        scale_name: "  Descending & <Wide> ".into(),
        base_frequency: 261.625565,
        ..before.clone()
    };
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    assert!(expected.notes.iter().any(|note| note.scale_degree == 5));
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);

    let imported_xml = xml(&doc);
    let scale_start = before_xml.find("<scale>").unwrap();
    let scale_end = before_xml.find("</scale>").unwrap() + "</scale>".len();
    let tuning = concat!(
        "<scale>\n",
        "            <scaleName>  Descending &amp; &lt;Wide&gt; </scaleName>\n",
        "            <baseFrequency>261.625565</baseFrequency>\n",
        "            <octave>3</octave>\n",
        "            <ratios>\n",
        "              <ratio>1</ratio>\n",
        "              <ratio>0.5</ratio>\n",
        "              <ratio>1.5</ratio>\n",
        "            </ratios>\n",
        "          </scale>"
    );
    let mut expected_xml = before_xml.clone();
    expected_xml.replace_range(scale_start..scale_end, tuning);
    assert_eq!(imported_xml, expected_xml);

    let imported_csd = csd(&doc);
    assert_ne!(imported_csd, before_csd);
    // Authored octave 8, degree 5 wraps onto octave 9, degree 2.
    assert!(
        imported_csd
            .iter()
            .all(|csd| csd.contains("\t1177.3150425\t1177.3150425\t"))
    );
    let reopened = load(&imported_xml);
    let reopened_target = reopened.piano_roll_targets().remove(0).id;
    assert_eq!(
        reopened.piano_roll(&reopened_target).unwrap().notes,
        before.notes
    );
    assert_eq!(xml(&reopened), imported_xml);
    assert_eq!(csd(&reopened), imported_csd);

    let reset = PianoRollEdit::ResetScale {};
    assert_eq!(reset.label(), "Reset Piano Roll Scale");
    let reset_change = doc
        .submit(operation(&doc, target, reset.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(reset_change.kind, ChangeKind::PianoRoll);
    assert_eq!(
        doc.piano_roll(target).unwrap(),
        blue_data::project::PianoRollProjection {
            degrees: 12,
            scale_name: "12TET".into(),
            ..expected
        }
    );
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let reset_xml = xml(&doc);
    let reset_csd = csd(&doc);
    assert_ne!(reset_csd, imported_csd);
    assert_eq!(xml(&load(&reset_xml)), reset_xml);
    let reset_revision = doc.revision();
    assert!(
        doc.submit(operation(&doc, target, reset))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), reset_revision);

    let redo_reset = doc.replay(&reset_change.inverse).unwrap();
    assert_eq!(doc.history_state(), after_import);
    assert_eq!(xml(&doc), imported_xml);
    assert_eq!(csd(&doc), imported_csd);
    let redo_import = doc.replay(&imported.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.piano_roll(target).unwrap(), before);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(csd(&doc), before_csd);
    doc.replay(&redo_import.inverse).unwrap();
    doc.replay(&redo_reset.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), reset_xml);
    assert_eq!(csd(&doc), reset_csd);
}

#[test]
fn rejects_invalid_scala_and_preserves_redo_after_equivalent_import() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, import_scale("One degree\n1\n2")))
        .unwrap()
        .unwrap();
    let stale = operation(&doc, target, import_scale("Stale\n1\n2"));
    let change = doc
        .submit(operation(&doc, target, PianoRollEdit::ResetScale {}))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&change.inverse).unwrap();
    let initial = xml(&doc);
    let keys = doc.piano_note_keys(target).unwrap();
    let revision = doc.revision();
    let state = doc.history_state();

    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let no_op = import_scale("  ! comment\nOne degree\n0001\n1200.0 octaves");
    assert!(
        doc.submit(operation(&doc, target, no_op))
            .unwrap()
            .is_none()
    );
    for (text, error) in [
        ("Name\n0", EditError::InvalidScalaIntervalCount),
        ("Name\n+1\n2", EditError::InvalidScalaIntervalCount),
        ("Name\n4097\n2", EditError::InvalidScalaIntervalCount),
        ("Name\n2\n700.0", EditError::InvalidScalaIntervalCount),
        ("Name\n1\n1/0", EditError::InvalidScalaRatio),
        ("Name\n1\n+2", EditError::InvalidScalaRatio),
        ("Name\n1\n9007199254740992/2", EditError::InvalidScalaRatio),
        ("Name\n1\n700.0junk", EditError::InvalidScalaCents),
        ("Name\n1\n1.2e3", EditError::InvalidScalaCents),
        ("Name\n1\n-2000000.0", EditError::InvalidScalaInterval),
        ("Name\n1\n2000000.0", EditError::InvalidScalaInterval),
        ("Name\u{0}\n1\n2", EditError::InvalidProjectText),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, target, import_scale(text)))
                .unwrap_err(),
            error,
            "{text:?}"
        );
    }

    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), initial);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap().scale_name, "12TET");
}

#[test]
fn reimporting_node_cents_values_preserves_saved_xml_and_history() {
    let initial = xml(&load(EXAMPLE));
    let scale_start = initial.find("<scale>").unwrap();
    let scale_end = initial.find("</scale>").unwrap() + "</scale>".len();
    // Values emitted by Blue's TypeScript parser in Node v26.13.1.
    let tuning = concat!(
        "<scale>\n",
        "            <scaleName>Fractional steps</scaleName>\n",
        "            <baseFrequency>261.625565</baseFrequency>\n",
        "            <octave>1.8877486253633868</octave>\n",
        "            <ratios>\n",
        "              <ratio>1</ratio>\n",
        "              <ratio>1.341022397753435</ratio>\n",
        "              <ratio>1.4192482405777722</ratio>\n",
        "              <ratio>1.52250325498859</ratio>\n",
        "            </ratios>\n",
        "          </scale>"
    );
    let scale = "Fractional steps\n4\n508.0\n606.15234375\n727.734375\n1100.0";
    let mut native = load(&initial);
    let target = &native.piano_roll_targets()[0].id;
    native
        .submit(operation(&native, target, import_scale(scale)))
        .unwrap()
        .unwrap();

    let mut expected = initial;
    expected.replace_range(scale_start..scale_end, tuning);
    assert_eq!(xml(&native), expected);

    let mut reopened = load(&expected);
    let target = &reopened.piano_roll_targets()[0].id;
    let state = reopened.history_state();
    let revision = reopened.revision();
    assert!(
        reopened
            .submit(operation(&reopened, target, import_scale(scale)))
            .unwrap()
            .is_none()
    );
    assert_eq!(reopened.history_state(), state);
    assert_eq!(reopened.revision(), revision);
    assert_eq!(xml(&reopened), expected);
    assert_eq!(csd(&reopened), csd(&native));
}

#[test]
fn imports_finite_scala_cents_near_the_underflow_and_overflow_cutoffs() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let scala = "Finite extremes\n3\n-1289999.9999999998\n-1225800.0000002312\n1228799.9999999998";
    doc.submit(operation(&doc, target, import_scale(scala)))
        .unwrap()
        .unwrap();

    let saved = xml(&doc);
    let (_, tuning) = saved
        .split_once("<scaleName>Finite extremes</scaleName>")
        .unwrap();
    let (tuning, _) = tuning.split_once("</scale>").unwrap();
    assert!(tuning.contains("<ratio>5e-324</ratio>"));
    assert!(tuning.contains("<ratio>3.146729627562412e-308</ratio>"));
    assert!(tuning.contains("<octave>1.7976931348620325e+308</octave>"));
    assert_eq!(xml(&load(&saved)), saved);

    let revision = doc.revision();
    let state = doc.history_state();
    for scala in ["Underflow\n1\n-1290000.0", "Overflow\n1\n1228800.0"] {
        assert_eq!(
            doc.submit(operation(&doc, target, import_scale(scala)))
                .unwrap_err(),
            EditError::InvalidScalaInterval
        );
    }
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(xml(&doc), saved);
}

#[test]
fn accepts_scala_size_boundaries_and_keeps_midi_on_its_own_grid() {
    let midi = EXAMPLE.replace(
        "<pchGenerationMethod>0</pchGenerationMethod>",
        "<pchGenerationMethod>2</pchGenerationMethod>",
    );
    let mut doc = load(&midi);
    let target = &doc.piano_roll_targets()[0].id;
    let before = doc.piano_roll(target).unwrap();
    assert!(before.midi);
    let before_csd = csd(&doc);

    let suffix = "\n\n4096\n+.5\n9007199254740991/9007199254740991\n";
    let intervals = "1\n".repeat(4093) + "2";
    let padding = 1024 * 1024 - "!é".len() - suffix.len() - intervals.len();
    let text = format!("!é{}{suffix}{intervals}", " ".repeat(padding));
    assert_eq!(text.len(), 1024 * 1024);
    let oversized = import_scale(format!("{text} "));
    assert_eq!(
        doc.submit(operation(&doc, target, oversized)).unwrap_err(),
        EditError::PianoRollScaleTextLimit
    );

    doc.submit(operation(&doc, target, import_scale(text)))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.piano_roll(target).unwrap(),
        blue_data::project::PianoRollProjection {
            scale_name: String::new(),
            base_frequency: 261.625565,
            ..before
        }
    );
    let saved = xml(&doc);
    let imported = saved.split_once("<scaleName></scaleName>").unwrap().1;
    let imported = imported.split_once("</ratios>").unwrap().0;
    assert_eq!(imported.matches("<ratio>").count(), 4096);
    let cents_ratio = imported
        .split("<ratio>")
        .nth(2)
        .unwrap()
        .split_once("</ratio>")
        .unwrap()
        .0
        .parse::<f64>()
        .unwrap();
    assert!((cents_ratio - 1.0002888530352394).abs() < 1e-15);
    assert_eq!(xml(&load(&saved)), saved);
    assert_eq!(csd(&doc), before_csd);
}

#[test]
fn generates_noninteger_scala_period_pitches_with_one_rounding_per_power() {
    for (period, sixth_period) in [
        ("4/3", "1469.983970150891"),
        ("1100.0", "11839.821513168752"),
    ] {
        let mut doc = load(EXAMPLE);
        let target = &doc.piano_roll_targets()[0].id;
        doc.submit(operation(
            &doc,
            target,
            import_scale(format!("One degree\n1\n{period}")),
        ))
        .unwrap()
        .unwrap();
        doc.submit(operation(&doc, target, move_note(0, 1., 14, 0)))
            .unwrap()
            .unwrap();

        let expected = format!("i1\t5.75\t3\t{sixth_period}\t{sixth_period}\t80\t0\t1");
        let generated = csd(&doc);
        assert!(
            generated
                .iter()
                .all(|profile| profile.lines().any(|line| line == expected))
        );
        assert_eq!(csd(&load(&xml(&doc))), generated);
    }
}

#[test]
fn negative_scala_period_preserves_finite_reciprocal_after_positive_power_overflow() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, import_scale("One degree\n1\n4/3")))
        .unwrap()
        .unwrap();
    // The period raised to +2500 overflows, but the period raised to -2500
    // is still a positive subnormal.
    let roll = doc.piano_roll(target).unwrap();
    doc.submit(operation(
        &doc,
        target,
        set_properties("1", &roll.template, roll.base_frequency, 0, -2500),
    ))
    .unwrap()
    .unwrap();
    let expected = "i1\t5.0\t3\t1.17716857114127e-310\t1.17716857114127e-310\t80\t0\t1";
    assert!(
        csd(&doc)
            .iter()
            .all(|profile| profile.lines().any(|line| line == expected))
    );
}

#[test]
fn scale_patch_accepts_only_named_import_text_and_empty_reset() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (op, wire) in [
        (
            import_scale("Name\n1\n2"),
            json!({"type":"importScale", "text":"Name\n1\n2"}),
        ),
        (PianoRollEdit::ResetScale {}, json!({"type":"resetScale"})),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), op);
        let value = serde_json::to_value(&patch).unwrap();
        assert_eq!(value["op"], wire);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(value).unwrap(),
            patch
        );
    }
    let envelope =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::ResetScale {})).unwrap();
    for op in [
        json!({"type":"importScale"}),
        json!({"type":"importScale", "text":12}),
        json!({"type":"importScale", "text":"Name\n1\n2", "path":"/scale.scl"}),
        json!(["importScale", "Name\n1\n2"]),
        json!({"type":"resetScale", "text":""}),
        json!({"type":"restoreScale"}),
    ] {
        let mut rejected = envelope.clone();
        rejected["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(rejected).is_err());
    }
}

fn field_definition(
    name: &str,
    field_type: PianoFieldType,
    min_value: f64,
    max_value: f64,
    default_value: f64,
) -> PianoFieldDefinition {
    PianoFieldDefinition {
        field_name: name.into(),
        field_type,
        min_value,
        max_value,
        default_value,
    }
}

fn field_rows(source: &str) -> Vec<Vec<(String, f64)>> {
    let parsed = roxmltree::Document::parse(source).unwrap();
    let roll = parsed
        .descendants()
        .find(|node| node.attribute("type") == Some("blue.soundObject.PianoRoll"))
        .unwrap();
    roll.children()
        .filter(|note| note.has_tag_name("pianoNote"))
        .map(|note| {
            note.children()
                .filter(|value| value.has_tag_name("field"))
                .map(|value| {
                    (
                        value.attribute("name").unwrap().to_owned(),
                        value.attribute("val").unwrap().parse::<f64>().unwrap(),
                    )
                })
                .collect()
        })
        .collect()
}

#[test]
fn field_changes_relink_note_values_and_replay_exact_legacy_order() {
    let source = CUSTOM
        .replace(
            "<pianoNote>",
            r#"<fieldDef name="ALT" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote>"#,
        )
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="ALT" val="0.6"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "</soundObject>",
            r#"<pianoNote><start>2</start><field name="AMP" val="0.75"/><field name="ALT" val="0.8"/></pianoNote></soundObject>"#,
        );
    let mut doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let saved = doc.history_state();
    let baseline = xml(&doc);
    let generated = csd(&doc);
    let discrete = field_definition("MIX", PianoFieldType::Discrete, -2., 3., 2.);
    let renamed = field_definition(
        "Tone & \"Pitch\"",
        PianoFieldType::Continuous,
        -1.,
        2.,
        0.75,
    );
    let rename = renamed.field_name.as_str();
    let row = |values: &[(&str, f64)]| {
        values
            .iter()
            .map(|&(name, value)| (name.to_owned(), value))
            .collect::<Vec<_>>()
    };

    let cases = [
        (
            PianoRollEdit::AddField {
                definition: discrete.clone(),
            },
            "Add Piano Roll Field",
            vec![
                roll.field_definitions[0].clone(),
                roll.field_definitions[1].clone(),
                discrete.clone(),
            ],
            vec![
                row(&[("ALT", 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), ("ALT", 0.8), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::UpdateField {
                index: 1,
                definition: renamed.clone(),
            },
            "Edit Piano Roll Field",
            vec![
                roll.field_definitions[0].clone(),
                renamed.clone(),
                discrete.clone(),
            ],
            vec![
                row(&[(rename, 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), (rename, 0.8), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            "Move Piano Roll Field",
            vec![
                renamed.clone(),
                roll.field_definitions[0].clone(),
                discrete.clone(),
            ],
            vec![
                row(&[(rename, 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[(rename, 0.8), ("AMP", 0.75), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::RemoveField { index: 0 },
            "Remove Piano Roll Field",
            vec![roll.field_definitions[0].clone(), discrete],
            vec![
                row(&[("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), ("MIX", 2.)]),
            ],
        ),
    ];
    let mut revisions = vec![(baseline, saved.clone())];
    let mut inverses = Vec::new();
    for (edit, label, definitions, rows) in cases {
        assert_eq!(edit.label(), label);
        let revision = doc.revision();
        let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::PianoRoll);
        assert_eq!(doc.revision(), revision + 1);
        assert_ne!(doc.history_state(), saved);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let edited = doc.piano_roll(target).unwrap();
        assert_eq!(edited.field_definitions, definitions);
        assert_eq!(edited.notes, roll.notes);
        assert_eq!(edited.template, roll.template);
        let snapshot = xml(&doc);
        assert_eq!(field_rows(&snapshot), rows);
        let reopened = load(&snapshot);
        assert_eq!(xml(&reopened), snapshot);
        assert_eq!(csd(&reopened), generated);
        assert_eq!(csd(&doc), generated);
        revisions.push((snapshot, doc.history_state()));
        inverses.push(change.inverse);
    }
    let mut redos = Vec::new();
    for (inverse, (snapshot, state)) in inverses.iter().rev().zip(revisions.iter().rev().skip(1)) {
        redos.push(doc.replay(inverse).unwrap().inverse);
        assert_eq!(xml(&doc), *snapshot);
        assert_eq!(doc.history_state(), *state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
    for (redo, (snapshot, state)) in redos.iter().rev().zip(revisions.iter().skip(1)) {
        doc.replay(redo).unwrap();
        assert_eq!(xml(&doc), *snapshot);
        assert_eq!(doc.history_state(), *state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
}

#[test]
fn updating_a_default_cannot_publish_a_blank_legacy_name() {
    for name in ["   ", "&#9;", "&#65279;"] {
        let source = append_to_nested_layer(&format!(
            r#"<soundObject type="blue.soundObject.PianoRoll">
               <fieldDef name="{name}" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>
            </soundObject>"#
        ));
        let mut doc = load(&source);
        let target = &doc.piano_roll_targets()[0].id;
        let mut definition = doc.piano_roll(target).unwrap().field_definitions.remove(0);
        definition.default_value = 0.75;
        let state = (doc.revision(), doc.history_state(), xml(&doc));
        let edit = PianoRollEdit::UpdateField {
            index: 0,
            definition,
        };
        assert_eq!(
            doc.submit(operation(&doc, target, edit)).unwrap_err(),
            EditError::InvalidPianoFieldName
        );
        assert_eq!((doc.revision(), doc.history_state(), xml(&doc)), state);
    }
}

#[test]
fn updates_legacy_field_settings_in_place_and_replays_exact_xml_and_csd() {
    for (name, escaped) in [
        ("LANE\t\r\nGAIN", "LANE&#9;&#13;&#10;GAIN"),
        ("START", "START"),
    ] {
        let source = append_to_nested_layer(&format!(
            r#"<soundObject type="blue.soundObject.PianoRoll">
              <name>Roll</name>
              <noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;{escaped}&gt; 0.5</noteTemplate>
              <fieldDef name="{escaped}" fieldType="CONTINUOUS" min="0" max="4" default="0.5"/>
              <fieldDef name="AUX" fieldType="CONTINUOUS" min="0" max="1" default="0"/>
              <pianoNote>
                <start>1</start>
                <field name="AUX" val="0.25"/><field name="{escaped}" val="1"/>
              </pianoNote>
              <pianoNote>
                <start>0</start>
                <field name="{escaped}" val="2"/><field name="AUX" val="0.75"/>
              </pianoNote>
            </soundObject>"#,
        ));
        let mut doc = load(&source);
        let target = &doc.piano_roll_targets()[0].id;
        let before = doc.piano_roll(target).unwrap();
        let saved = doc.history_state();
        let revision = doc.revision();
        let baseline = xml(&doc);
        let generated = csd(&doc);
        let keys = doc.piano_note_keys(target).unwrap();
        let rows = vec![
            vec![("AUX".into(), 0.25), (name.into(), 1.)],
            vec![(name.into(), 2.), ("AUX".into(), 0.75)],
        ];
        assert_eq!(before.field_definitions[0].field_name, name);
        assert_eq!(field_rows(&baseline), rows);
        let token = format!("<{name}>");
        assert!(before.template.contains(&token));
        assert!(generated.iter().all(|profile| !profile.contains(&token)));

        let definition = field_definition(name, PianoFieldType::Discrete, -1., 3., 3.);
        let edit = PianoRollEdit::UpdateField {
            index: 0,
            definition: definition.clone(),
        };
        let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::PianoRoll);
        assert_eq!(doc.revision(), revision + 1);
        let changed = doc.history_state();
        assert_ne!(changed, saved);

        let mut expected = before.clone();
        expected.field_definitions[0] = definition;
        assert_eq!(doc.piano_roll(target).unwrap(), expected);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let edited = xml(&doc);
        assert_eq!(
            edited,
            baseline.replacen(
                &format!(
                    r#"name="{escaped}" fieldType="CONTINUOUS" min="0" max="4" default="0.5""#
                ),
                &format!(r#"name="{escaped}" fieldType="DISCRETE" min="-1" max="3" default="3""#),
                1
            )
        );
        assert_eq!(field_rows(&edited), rows);
        assert_eq!(csd(&doc), generated);

        let reopened = load(&edited);
        let reopened_id = reopened.piano_roll_targets().remove(0).id;
        expected.id = reopened_id.clone();
        assert_eq!(reopened.piano_roll(&reopened_id).unwrap(), expected);
        assert_eq!(xml(&reopened), edited);
        assert_eq!(csd(&reopened), generated);

        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), saved);
        assert_eq!(doc.piano_roll(target).unwrap(), before);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        assert_eq!(xml(&doc), baseline);
        let revision = doc.revision();

        for (definition, error) in [
            (
                field_definition(name, PianoFieldType::Discrete, 4., 3., 3.),
                EditError::InvalidPianoFieldDefinition,
            ),
            (
                field_definition(name, PianoFieldType::Discrete, 2., 3., 3.),
                EditError::InvalidPianoNoteFieldValue,
            ),
            (
                field_definition("pasted\tname", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::InvalidPianoFieldName,
            ),
            (
                field_definition("AUX", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::DuplicatePianoFieldName,
            ),
            (
                field_definition("GAIN", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::PianoFieldTemplateReference,
            ),
        ] {
            let edit = PianoRollEdit::UpdateField {
                index: 0,
                definition,
            };
            assert_eq!(
                doc.submit(operation(&doc, target, edit)).unwrap_err(),
                error
            );
        }
        let add = PianoRollEdit::AddField {
            definition: before.field_definitions[0].clone(),
        };
        assert_eq!(
            doc.submit(operation(&doc, target, add)).unwrap_err(),
            EditError::InvalidPianoFieldName,
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), saved);
        assert_eq!(xml(&doc), baseline);

        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), changed);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        assert_eq!(xml(&doc), edited);
        assert_eq!(csd(&doc), generated);
    }
}

#[test]
fn changed_field_defaults_apply_only_to_future_notes_and_zero_is_equivalent() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let index = doc.piano_roll(target).unwrap().field_definitions.len();
    let mut definition = field_definition(" AUX ", PianoFieldType::Continuous, -0., 1., 0.25);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::AddField {
            definition: definition.clone(),
        },
    ))
    .unwrap()
    .unwrap();

    let revision = doc.revision();
    definition.min_value = 0.;
    assert!(
        doc.submit(operation(
            &doc,
            target,
            PianoRollEdit::UpdateField {
                index,
                definition: definition.clone()
            }
        ))
        .unwrap()
        .is_none()
    );
    assert_eq!(doc.revision(), revision);

    definition.default_value = 0.75;
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::UpdateField { index, definition },
    ))
    .unwrap()
    .unwrap();
    doc.submit(operation(&doc, target, add_note(16., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let snapshot = xml(&doc);
    let rows = field_rows(&snapshot);
    let (last, existing) = rows.split_last().unwrap();
    assert!(
        existing
            .iter()
            .all(|row| row[index] == (" AUX ".into(), 0.25))
    );
    assert_eq!(last[index], (" AUX ".into(), 0.75));
    assert_eq!(xml(&load(&snapshot)), snapshot);
}

#[test]
fn invalid_field_edits_and_no_ops_keep_xml_keys_and_redo() {
    // AMP is referenced only by the note override.
    let source = CUSTOM.replacen("&lt;AMP&gt;</noteTemplate>", "0.5</noteTemplate>", 1);
    let mut doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let existing = roll.field_definitions[0].clone();
    let stale = operation(&doc, target, PianoRollEdit::RemoveField { index: 0 });
    let change = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::AddField {
                definition: field_definition("AUX", PianoFieldType::Continuous, 0., 1., 0.25),
            },
        ))
        .unwrap()
        .unwrap();
    let after_add = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let snapshot = xml(&doc);
    let keys = doc.piano_note_keys(target).unwrap();
    let untouched = csd(&doc);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    for (edit, expected) in [
        (
            PianoRollEdit::RemoveField { index: 0 },
            EditError::PianoFieldTemplateReference,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("GAIN", PianoFieldType::Continuous, 0., 1., 0.5),
            },
            EditError::PianoFieldTemplateReference,
        ),
        (
            PianoRollEdit::AddField {
                definition: existing.clone(),
            },
            EditError::DuplicatePianoFieldName,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("AMP", PianoFieldType::Continuous, 0.5, 1., 0.5),
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("AMP", PianoFieldType::Discrete, 0., 1., 1.),
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            EditError::PianoFieldIndex,
        ),
        (
            PianoRollEdit::RemoveField { index: usize::MAX },
            EditError::PianoFieldIndex,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, target, edit)).unwrap_err(),
            expected
        );
    }
    for name in [
        "",
        " ",
        "\t ",
        "\u{feff}",
        " \u{feff}\u{a0} ",
        "BE<LT",
        "X>Y",
        "X\nY",
        "X\0Y",
        "START",
        "DUR",
        "FREQ",
        "INSTR_ID",
        "INSTR_NAME",
    ] {
        let definition = field_definition(name, PianoFieldType::Continuous, 0., 1., 0.);
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::AddField { definition }
            ))
            .unwrap_err(),
            EditError::InvalidPianoFieldName,
            "{name:?}",
        );
    }
    for definition in [
        field_definition("WRONG", PianoFieldType::Discrete, 0., 1., 0.5),
        field_definition("WRONG", PianoFieldType::Continuous, 1., 0., 0.),
        field_definition("WRONG", PianoFieldType::Continuous, 0., 1., 1.5),
        field_definition(
            "WRONG",
            PianoFieldType::Continuous,
            f64::NEG_INFINITY,
            1.,
            0.,
        ),
        field_definition("WRONG", PianoFieldType::Continuous, 0., f64::INFINITY, 0.),
        field_definition("WRONG", PianoFieldType::Continuous, 0., 1., f64::NAN),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::AddField { definition }
            ))
            .unwrap_err(),
            EditError::InvalidPianoFieldDefinition,
        );
    }
    for edit in [
        PianoRollEdit::MoveField { index: 0, to: 0 },
        PianoRollEdit::UpdateField {
            index: 0,
            definition: existing,
        },
    ] {
        assert!(doc.submit(operation(&doc, target, edit)).unwrap().is_none());
    }
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), snapshot);
    assert_eq!(csd(&doc), untouched);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), after_add);
}

#[test]
fn nested_note_template_references_guard_field_rename_removal_and_order() {
    for (instrument, template) in [
        (
            "1",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;route&gt;&gt;",
        ),
        (
            "1",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;START&gt;&gt;",
        ),
        (
            "1",
            r#"i "a&lt;b" &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;route&gt;&gt;"#,
        ),
        (
            "Lead &lt;gain",
            "i \"&lt;INSTR_NAME&gt;&lt;route&gt;&gt;\" &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt;",
        ),
    ] {
        let source = CUSTOM
            .replace("<start>-1.25</start>", "<start>0</start>")
            .replace(
                "<pianoNote>",
                &format!(
                    "<instrumentId>{instrument}</instrumentId>\n{}\n{}\n<pianoNote>",
                    r#"<fieldDef name="route" fieldType="DISCRETE" min="0" max="2" default="0"/>"#,
                    r#"<fieldDef name="gain0" fieldType="CONTINUOUS" min="0" max="80" default="67.5"/>"#,
                ),
            )
            .replace(
                "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;",
                template,
            );
        let mut doc = load(&append_to_nested_layer(&source));
        let target = &doc.piano_roll_targets()[0].id;
        let generated = csd(&doc);
        assert!(
            generated
                .iter()
                .all(|profile| profile.contains("67.5") && !profile.contains("<gain"))
        );
        let snapshot = xml(&doc);
        let state = doc.history_state();
        let revision = doc.revision();
        let mut definition = doc.piano_roll(target).unwrap().field_definitions[2].clone();
        definition.field_name = "gain2".into();

        for edit in [
            PianoRollEdit::RemoveField { index: 2 },
            PianoRollEdit::UpdateField {
                index: 2,
                definition,
            },
            PianoRollEdit::MoveField { index: 2, to: 1 },
        ] {
            assert_eq!(
                doc.submit(operation(&doc, target, edit)).unwrap_err(),
                EditError::PianoFieldTemplateReference,
                "{template}",
            );
        }
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), snapshot);
        assert_eq!(csd(&doc), generated);
    }
}

#[test]
fn field_patch_wire_requires_named_operations_and_complete_definitions() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets()[0].id.clone();
    let definition = field_definition("CHOICE", PianoFieldType::Discrete, 0., 3., 1.);
    let payload = json!({
        "fieldName": "CHOICE",
        "fieldType": "DISCRETE",
        "minValue": 0.,
        "maxValue": 3.,
        "defaultValue": 1.,
    });
    for (edit, expected) in [
        (
            PianoRollEdit::AddField {
                definition: definition.clone(),
            },
            json!({"type":"addField", "definition":payload}),
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition,
            },
            json!({"type":"updateField", "index":0, "definition":payload}),
        ),
        (
            PianoRollEdit::RemoveField { index: 0 },
            json!({"type":"removeField", "index":0}),
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            json!({"type":"moveField", "index":0, "to":1}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let serialized = serde_json::to_value(&patch).unwrap();
        assert_eq!(serialized["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(serialized).unwrap(),
            patch
        );
    }
    let mut envelope =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveField { index: 0 }))
            .unwrap();
    for op in [
        json!(["removeField", 0]),
        json!({"type":"addField", "definition":["CHOICE","DISCRETE",0,3,1]}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"Discrete","minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":{"CONTINUOUS":null},"minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"updateField", "index":0, "definition":{"fieldName":"CHOICE","fieldType":{"DISCRETE":null},"minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"DISCRETE","minValue":0,"maxValue":3}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"DISCRETE","minValue":0,"maxValue":3,"defaultValue":1,"unknown":false}}),
        json!({"type":"updateField", "index":0}),
        json!({"type":"moveField", "index":0, "to":1, "other":0}),
        json!({"type":"restoreField", "index":0}),
    ] {
        envelope["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(envelope.clone()).is_err());
    }
}

fn note_details_project() -> ProjectDocument {
    let source = CUSTOM
        .replace("<start>-1.25</start>", "<start>0</start>")
        .replace("<octave>20</octave><scaleDegree>-2</scaleDegree>", "<octave>8</octave><scaleDegree>0</scaleDegree>")
        .replace("&lt;AMP&gt;</noteTemplate>", "&lt;AMP&gt; &lt;STEP&gt;</noteTemplate>")
        .replace(
            "<pianoNote>",
            r#"<fieldDef name="STEP" fieldType="DISCRETE" min="-2.5" max="2.5" default="0"/><pianoNote>"#,
        )
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="STEP" val="-1"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "</soundObject>",
            r#"<pianoNote><start>0</start><duration>1.5</duration><field name="AMP" val="0.75"/><field name="STEP" val="0"/></pianoNote></soundObject>"#,
        );
    load(&append_to_nested_layer(&source))
}

fn field_value(index: usize, value: f64) -> PianoFieldValue {
    PianoFieldValue { index, value }
}

#[test]
fn note_field_batch_preserves_legacy_slots_and_replays_the_exact_csd() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let original = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let baseline = xml(&doc);
    let before_csd = csd(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    assert_eq!(original.notes[0], original.notes[1]);
    assert_eq!(original.note_details[0].field_values, [0.25, -1.]);
    assert_eq!(original.note_details[1].field_values, [0.75, 0.]);
    assert!(original.note_details[0].note_template.is_some());
    assert!(original.note_details[1].note_template.is_none());

    let edit = PianoRollEdit::SetFieldValues {
        field: 1,
        values: vec![field_value(1, -2.), field_value(0, 2.)],
    };
    assert_eq!(edit.label(), "Edit Piano Roll Field Values");
    let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), revision + 1);
    let after = doc.piano_roll(target).unwrap();
    let mut expected = original;
    expected.note_details[0].field_values[1] = 2.;
    expected.note_details[1].field_values[1] = -2.;
    assert_eq!(after, expected);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let changed_state = doc.history_state();
    assert_ne!(changed_state, state);
    let saved = xml(&doc);
    assert_eq!(
        field_rows(&saved),
        [
            vec![("STEP".into(), 2.), ("AMP".into(), 0.25)],
            vec![("AMP".into(), 0.75), ("STEP".into(), -2.)],
        ],
    );
    let generated = csd(&doc);
    assert_ne!(generated, before_csd);
    assert!(generated.iter().all(|profile| {
        profile
            .lines()
            .any(|line| line.starts_with("i2\t") && line.ends_with("\t0.25\t2"))
            && profile
                .lines()
                .any(|line| line.starts_with("i1\t") && line.ends_with("\t0.75\t-2"))
    }));
    let reopened = load(&saved);
    let reopened_target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(
        reopened.piano_roll(reopened_target).unwrap().note_details,
        expected.note_details
    );
    assert_eq!(xml(&reopened), saved);
    assert_eq!(csd(&reopened), generated);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), state);
    assert_eq!(xml(&doc), baseline);
    assert_eq!(csd(&doc), before_csd);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), changed_state);
    assert_eq!(xml(&doc), saved);
    assert_eq!(csd(&doc), generated);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
}

#[test]
fn note_template_override_replays_and_clears_to_inheritance() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let before = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let baseline = xml(&doc);
    let generated = csd(&doc);
    let state = doc.history_state();
    let template = "  i1 <START> <DUR> <FREQ> <AMP> <STEP> 77  ";
    let change = PianoRollEdit::SetNoteTemplate {
        index: 1,
        template: template.into(),
    };
    assert_eq!(change.label(), "Edit Piano Roll Note Template");

    for inherit in ["", before.template.as_str()] {
        let overridden = doc
            .submit(operation(&doc, target, change.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(overridden.kind, ChangeKind::PianoRoll);
        let override_state = doc.history_state();
        let roll = doc.piano_roll(target).unwrap();
        let mut expected = before.clone();
        expected.note_details[1].note_template = Some(template.into());
        assert_eq!(roll, expected);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let saved = xml(&doc);
        let overridden_csd = csd(&doc);
        assert!(overridden_csd.iter().all(|profile| {
            profile
                .lines()
                .any(|line| line.starts_with("i1\t") && line.ends_with("\t0.75\t0\t77"))
        }));
        let reopened = load(&saved);
        let reopened_target = &reopened.piano_roll_targets()[0].id;
        assert_eq!(
            reopened.piano_roll(reopened_target).unwrap().note_details,
            expected.note_details
        );
        assert_eq!(xml(&reopened), saved);
        assert_eq!(csd(&reopened), overridden_csd);

        let removed = doc
            .submit(operation(
                &doc,
                target,
                PianoRollEdit::SetNoteTemplate {
                    index: 1,
                    template: inherit.into(),
                },
            ))
            .unwrap()
            .unwrap();
        assert_eq!(doc.piano_roll(target).unwrap(), before);
        assert_eq!(xml(&doc), baseline);
        assert_eq!(csd(&doc), generated);
        let removed_state = doc.history_state();
        assert_ne!(removed_state, state);

        let redo_remove = doc.replay(&removed.inverse).unwrap();
        assert_eq!(doc.history_state(), override_state);
        assert_eq!(xml(&doc), saved);
        let redo_override = doc.replay(&overridden.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), baseline);
        doc.replay(&redo_override.inverse).unwrap();
        assert_eq!(csd(&doc), overridden_csd);
        let undo_remove = doc.replay(&redo_remove.inverse).unwrap();
        assert_eq!(doc.history_state(), removed_state);
        assert_eq!(xml(&doc), baseline);

        doc.replay(&undo_remove.inverse).unwrap();
        // Replaying the corresponding undo from the exact same state restores
        // the saved history token before exercising the other inheritance spelling.
        doc.replay(&overridden.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
}

#[test]
fn invalid_note_details_batches_and_no_ops_preserve_redo() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let stale = operation(
        &doc,
        target,
        PianoRollEdit::SetFieldValues {
            field: 1,
            values: vec![field_value(0, 2.)],
        },
    );
    let change = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::MoveField { index: 0, to: 1 },
        ))
        .unwrap()
        .unwrap();
    let edited = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let snapshot = xml(&doc);
    let generated = csd(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    let keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);

    for (field, values, error) in [
        (2, vec![field_value(0, 2.)], EditError::PianoFieldIndex),
        (1, vec![], EditError::EmptyPianoNoteSelection),
        (
            1,
            vec![field_value(0, 2.), field_value(0, 1.)],
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(2, 1.)],
            EditError::PianoNoteIndex,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, 0.5)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, -1.5)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, 3.)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, -0.1)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, f64::NAN)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, f64::INFINITY)],
            EditError::InvalidPianoNoteFieldValue,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::SetFieldValues { field, values }
            ))
            .unwrap_err(),
            error,
        );
    }
    for (index, template, error) in [
        (0, "i1\0", EditError::InvalidPianoNoteTemplate),
        (2, "i1 0 1", EditError::PianoNoteIndex),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::SetNoteTemplate {
                    index,
                    template: template.into(),
                }
            ))
            .unwrap_err(),
            error
        );
    }
    for edit in [
        PianoRollEdit::SetFieldValues {
            field: 1,
            values: vec![field_value(0, -1.), field_value(1, -0.)],
        },
        PianoRollEdit::SetNoteTemplate {
            index: 0,
            template: roll.note_details[0].note_template.clone().unwrap(),
        },
        PianoRollEdit::SetNoteTemplate {
            index: 1,
            template: roll.template.clone(),
        },
    ] {
        assert!(doc.submit(operation(&doc, target, edit)).unwrap().is_none());
    }
    assert_eq!(doc.piano_roll(target).unwrap(), roll);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), snapshot);
    assert_eq!(csd(&doc), generated);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), edited);
}

#[test]
fn note_details_patch_wire_requires_named_bounded_values_and_explicit_template_text() {
    let doc = note_details_project();
    let target = doc.piano_roll_targets()[0].id.clone();
    for (edit, expected) in [
        (
            PianoRollEdit::SetNoteTemplate {
                index: 0,
                template: String::new(),
            },
            json!({"type":"setNoteTemplate", "index":0, "template":""}),
        ),
        (
            PianoRollEdit::SetFieldValues {
                field: 1,
                values: vec![field_value(0, 2.)],
            },
            json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":2.}]}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let wire = serde_json::to_value(&patch).unwrap();
        assert_eq!(wire["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(wire).unwrap(),
            patch
        );
    }
    let mut wire =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for op in [
        json!({"type":"setNoteTemplate", "index":0, "template":null}),
        json!({"type":"setNoteTemplate", "index":0}),
        json!({"type":"setNoteTemplate", "index":0, "template":"", "preserve":true}),
        json!({"type":"setFieldValues", "field":1, "values":[[0,2.]]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":2.,"slot":1}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":"2"}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":-1,"value":2.}]}),
        json!({"type":"restoreNoteDetails", "index":0, "template":""}),
    ] {
        wire["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    }
}

fn set_snap(enabled: bool, value: &str) -> PianoRollEdit {
    PianoRollEdit::SetSnap {
        enabled,
        value: value.into(),
    }
}

fn set_ruler(
    use_global_ruler: bool,
    primary_time_display: &str,
    secondary_ruler_enabled: bool,
    secondary_time_display: &str,
) -> PianoRollEdit {
    PianoRollEdit::SetRuler {
        use_global_ruler,
        primary_time_display: primary_time_display.into(),
        secondary_ruler_enabled,
        secondary_time_display: secondary_time_display.into(),
    }
}

#[test]
fn roll_timing_edits_replay_and_reload_without_changing_other_rolls_or_score_timing() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let original = doc.piano_roll(target).unwrap();
    let sibling_roll = doc.piano_roll(sibling).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_csd = csd(&doc);
    let saved = doc.history_state();
    let revision = doc.revision();

    assert_eq!(original.snap_value, "BEAT");
    assert_eq!(original.primary_time_display, "BEATS");
    assert_eq!(original.effective_primary_time_display, "BEATS");
    assert_eq!(original.effective_secondary_time_display, None);
    assert_eq!(original.secondary_time_display, "TIME");
    assert!(!original.use_global_ruler);
    assert!(!original.secondary_ruler_enabled);

    let snap = set_snap(false, &original.snap_value);
    assert_eq!(snap.label(), "Change Piano Roll Snap");
    let snap_change = doc.submit(operation(&doc, target, snap)).unwrap().unwrap();
    assert_eq!(snap_change.kind, ChangeKind::PianoRoll);
    let snap_state = doc.history_state();
    assert_ne!(snap_state, saved);

    let ruler = set_ruler(false, "BBST", true, "SMPTE");
    assert_eq!(ruler.label(), "Configure Piano Roll Ruler");
    let ruler_change = doc.submit(operation(&doc, target, ruler)).unwrap().unwrap();
    assert_eq!(ruler_change.kind, ChangeKind::PianoRoll);

    let global = doc
        .submit(operation(
            &doc,
            target,
            set_ruler(true, "BBST", true, "SMPTE"),
        ))
        .unwrap()
        .unwrap();
    assert_eq!(doc.revision(), revision + 3);
    let mut expected = original.clone();
    expected.snap_enabled = false;
    expected.snap_beats = None;
    expected.use_global_ruler = true;
    expected.primary_time_display = "BBST".into();
    expected.secondary_ruler_enabled = true;
    expected.secondary_time_display = "SMPTE".into();
    expected.effective_primary_time_display = "TIME".into();
    expected.effective_secondary_time_display = None;
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_roll);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);

    let edited_xml = xml(&doc);
    let scope = initial_xml
        .find(&format!("<name>{}</name>", targets[0].name))
        .unwrap();
    let expected_roll = initial_xml[scope..]
        .replacen(
            "<snapEnabled>true</snapEnabled>",
            "<snapEnabled>false</snapEnabled>",
            1,
        )
        .replacen(
            "<useGlobalRuler>false</useGlobalRuler>",
            "<useGlobalRuler>true</useGlobalRuler>",
            1,
        )
        .replacen(
            "<primaryTimeDisplay>BEATS</primaryTimeDisplay>",
            "<primaryTimeDisplay>BBST</primaryTimeDisplay>",
            1,
        )
        .replacen(
            "<secondaryTimeDisplay>TIME</secondaryTimeDisplay>",
            "<secondaryTimeDisplay>SMPTE</secondaryTimeDisplay>",
            1,
        )
        .replacen(
            "<secondaryRulerEnabled>false</secondaryRulerEnabled>",
            "<secondaryRulerEnabled>true</secondaryRulerEnabled>",
            1,
        );
    assert_eq!(
        edited_xml,
        format!("{}{expected_roll}", &initial_xml[..scope])
    );
    assert!(edited_xml[scope..].contains("<timeUnit>4</timeUnit>"));
    assert_eq!(csd(&doc), initial_csd);

    let reopened = load(&edited_xml);
    let reopened_id = reopened.piano_roll_targets().remove(0).id;
    let mut reopened_expected = expected.clone();
    reopened_expected.id = reopened_id.clone();
    assert_eq!(
        reopened.piano_roll(&reopened_id).unwrap(),
        reopened_expected
    );
    assert_eq!(xml(&reopened), edited_xml);
    assert_eq!(csd(&reopened), initial_csd);

    let edited_state = doc.history_state();
    let redo_global = doc.replay(&global.inverse).unwrap();
    let local = doc.piano_roll(target).unwrap();
    assert!(!local.use_global_ruler);
    assert_eq!(local.primary_time_display, "BBST");
    assert!(local.secondary_ruler_enabled);
    assert_eq!(local.secondary_time_display, "SMPTE");
    assert_eq!(local.effective_primary_time_display, "BBST");
    assert_eq!(
        local.effective_secondary_time_display.as_deref(),
        Some("SMPTE")
    );

    let redo_ruler = doc.replay(&ruler_change.inverse).unwrap();
    assert_eq!(doc.history_state(), snap_state);
    let redo_snap = doc.replay(&snap_change.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.piano_roll(target).unwrap(), original);
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(csd(&doc), initial_csd);

    for inverse in [
        &redo_snap.inverse,
        &redo_ruler.inverse,
        &redo_global.inverse,
    ] {
        assert_eq!(doc.replay(inverse).unwrap().kind, ChangeKind::PianoRoll);
    }
    assert_eq!(doc.history_state(), edited_state);
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), edited_xml);
    assert_eq!(csd(&doc), initial_csd);
}

#[test]
fn roll_timing_accepts_all_editable_steps_and_formats() {
    let mut doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (value, beats) in [
        ("BAR", 4.),
        ("HALF", 2.),
        ("BEAT", 1.),
        ("EIGHTH", 0.5),
        ("SIXTEENTH", 0.25),
        ("THIRTY_SECOND", 0.125),
        ("SIXTY_FOURTH", 0.0625),
        ("QUARTER_TRIPLET", 1. / 3.),
        ("EIGHTH_TRIPLET", 1. / 6.),
        ("SIXTEENTH_TRIPLET", 1. / 12.),
        ("ONE_SECOND", 1.),
        ("HUNDRED_MS", 0.1),
        ("TEN_MS", 0.01),
        ("ONE_MS", 0.001),
        ("FRAME", 1. / 24.),
        ("SAMPLE", 1. / 44_100.),
        ("AUTO", 0.5),
    ] {
        for enabled in [false, true] {
            doc.submit(operation(&doc, &target, set_snap(enabled, value)))
                .unwrap()
                .unwrap();
            let roll = doc.piano_roll(&target).unwrap();
            assert_eq!(roll.snap_value, value);
            assert_eq!(roll.snap_enabled, enabled);
            assert_eq!(roll.snap_beats, enabled.then_some(beats), "{value}");
        }
    }
    let formats = [
        "BBT", "BBST", "BBF", "TIME", "SMPTE", "SECONDS", "FRAME", "BEATS",
    ];
    for (primary, secondary) in formats.iter().zip(formats.iter().cycle().skip(1)) {
        doc.submit(operation(
            &doc,
            &target,
            set_ruler(false, primary, true, secondary),
        ))
        .unwrap()
        .unwrap();
        let roll = doc.piano_roll(&target).unwrap();
        assert_eq!(
            (
                roll.primary_time_display.as_str(),
                roll.secondary_time_display.as_str()
            ),
            (*primary, *secondary)
        );
    }
}

#[test]
fn invalid_stale_foreign_and_unchanged_roll_timing_keep_redo_available() {
    let mut doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let stale = operation(&doc, &target, set_ruler(true, "TIME", true, "FRAME"));
    let initial = doc.piano_roll(&target).unwrap();
    let change = doc
        .submit(operation(
            &doc,
            &target,
            set_snap(initial.snap_enabled, "EIGHTH"),
        ))
        .unwrap()
        .unwrap();
    let edited = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let snapshot = xml(&doc);
    let foreign = load(EXAMPLE);
    let foreign_target = foreign.piano_roll_targets().remove(0).id;
    for (command, error) in [
        (stale, EditError::StaleRevision),
        (
            operation(&foreign, &foreign_target, set_snap(true, "AUTO")),
            EditError::WrongDocument,
        ),
        (
            operation(&doc, &target, set_snap(false, "QUARTER")),
            EditError::UnknownPianoRollSnapValue,
        ),
        (
            operation(&doc, &target, set_snap(false, "unknown")),
            EditError::UnknownPianoRollSnapValue,
        ),
        (
            operation(&doc, &target, set_ruler(false, "time", true, "FRAME")),
            EditError::UnknownPianoRollTimeDisplay,
        ),
        (
            operation(&doc, &target, set_ruler(true, "TIME", false, "UNKNOWN")),
            EditError::UnknownPianoRollTimeDisplay,
        ),
    ] {
        assert_eq!(doc.submit(command).unwrap_err(), error);
    }

    for edit in [
        set_snap(initial.snap_enabled, &initial.snap_value),
        set_ruler(
            initial.use_global_ruler,
            &initial.primary_time_display,
            initial.secondary_ruler_enabled,
            &initial.secondary_time_display,
        ),
    ] {
        assert!(
            doc.submit(operation(&doc, &target, edit))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(doc.piano_roll(&target).unwrap(), initial);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), snapshot);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), edited);
}

#[test]
fn timing_wire_requires_camel_case_named_fields_and_booleans() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (edit, expected) in [
        (
            set_snap(false, "FRAME"),
            json!({"type":"setSnap", "enabled":false, "value":"FRAME"}),
        ),
        (
            set_ruler(true, "SMPTE", false, "BBST"),
            json!({
                "type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE",
                "secondaryRulerEnabled":false, "secondaryTimeDisplay":"BBST",
            }),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let wire = serde_json::to_value(&patch).unwrap();
        assert_eq!(wire["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(wire).unwrap(),
            patch
        );
    }

    let mut wire =
        serde_json::to_value(doc.piano_roll_patch(target.clone(), set_snap(true, "BEAT"))).unwrap();
    for op in [
        json!(["setSnap", true, "BEAT"]),
        json!({"type":"setSnap", "enabled":"true", "value":"BEAT"}),
        json!({"type":"setSnap", "enabled":true, "value":1}),
        json!({"type":"setSnap", "value":"BEAT"}),
        json!({"type":"setSnap", "enabled":true, "value":"BEAT", "snapBeats":1}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primary_time_display":"SMPTE", "secondaryRulerEnabled":false, "secondaryTimeDisplay":"BBST"}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE", "secondaryRulerEnabled":0, "secondaryTimeDisplay":"BBST"}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE", "secondaryRulerEnabled":false}),
    ] {
        wire["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    }

    let roll = serde_json::to_value(doc.piano_roll(&target).unwrap()).unwrap();
    assert_eq!(roll["useGlobalRuler"], false);
    assert_eq!(roll["primaryTimeDisplay"], "BEATS");
    assert_eq!(roll["secondaryRulerEnabled"], false);
    assert_eq!(roll["secondaryTimeDisplay"], "TIME");
}
