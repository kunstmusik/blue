use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, PianoNoteProjection, PianoRollEdit,
    PianoRollPatch, ProjectDocument, ProjectOperation,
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
