use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, ObjectPropertyEdit, PatternCell, PatternGridEdit,
    PatternGridPatch, PatternRowChange, ProjectChange, ProjectDocument, ProjectOperation,
};
use serde_json::json;

const EXAMPLE: &str = include_str!("../../../../examples/soundObjects/patternObject.blue");
const NESTED: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "patterns.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn csd(document: &ProjectDocument) -> [String; 2] {
    [document.to_csd().unwrap(), document.to_disk_csd().unwrap()]
}

fn steps(cells: &[(usize, usize)], enabled: bool) -> PatternGridEdit {
    PatternGridEdit::SetSteps {
        cells: cells
            .iter()
            .map(|&(row, step)| PatternCell { row, step })
            .collect(),
        enabled,
    }
}

fn operation(document: &ProjectDocument, target: &str, edit: PatternGridEdit) -> ProjectOperation {
    ProjectOperation::PatternGrid(document.pattern_grid_patch(target.into(), edit))
}

#[test]
fn placed_pattern_cell_adds_one_snare_in_both_profiles() {
    let mut document = load(EXAMPLE);
    let initial = document.history_state();
    let targets = document.pattern_grid_targets();
    let [target] = targets.as_slice() else {
        panic!("only Pattern C is placed directly");
    };
    assert_eq!(target.name, "Pattern C");
    let id = &target.id;
    let timeline = document.keyed_score_timeline();
    assert_eq!(timeline[0].layers[3].objects[0].key.to_opaque_id(), *id);
    let properties = document.object_properties(id).unwrap();
    assert_eq!(properties.kind, ObjectPropertiesKind::PatternObject);
    assert_eq!(properties.start.beats, 28.);
    assert_eq!(properties.duration.beats, 4.);

    let before = document.pattern_grid(id).unwrap();
    assert_eq!((before.beats, before.subdivisions), (4, 4));
    assert_eq!(before.rows[0].name, "snare");
    assert_eq!(before.rows[0].score, "i1 0 .25 90");
    assert_eq!(before.rows[0].steps, "0000100000001111");
    let before_xml = xml(&document);
    let before_csd = csd(&document);

    let edit = operation(&document, id, steps(&[(0, 1)], true));
    let change = document.submit(edit).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::PatternGrid);
    let after = document.pattern_grid(id).unwrap();
    assert_eq!(after.rows[0].steps, "0100100000001111");
    assert_eq!(after.rows[1..], before.rows[1..]);
    assert_eq!(document.object_properties(id).unwrap(), properties);
    assert_eq!(document.keyed_score_timeline(), timeline);
    assert_eq!(document.pattern_grid_targets(), targets);
    let after_xml = xml(&document);
    assert_eq!(
        after_xml,
        before_xml.replacen("0000100000001111", "0100100000001111", 1)
    );
    assert!(!after_xml.contains(id));
    let after_csd = csd(&document);
    for (before, after) in before_csd.iter().zip(&after_csd) {
        let is_new_snare = |line: &str| {
            let fields: Vec<_> = line.split_whitespace().collect();
            matches!(fields.as_slice(), ["i1", "28.25", duration, "90"]
                if duration.parse::<f64>() == Ok(0.25))
        };
        assert_eq!(after.lines().filter(|line| is_new_snare(line)).count(), 1);
        assert!(
            after
                .lines()
                .filter(|line| !is_new_snare(line))
                .eq(before.lines())
        );
    }

    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(document.history_state(), initial);
    assert_eq!(document.pattern_grid(id).unwrap(), before);
    assert_eq!(xml(&document), before_xml);
    assert_eq!(csd(&document), before_csd);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.pattern_grid(id).unwrap(), after);
    assert_eq!(xml(&document), after_xml);
    assert_eq!(csd(&document), after_csd);

    let reloaded = load(&after_xml);
    let reloaded_id = &reloaded.pattern_grid_targets()[0].id;
    assert_ne!(reloaded_id, id);
    assert_eq!(reloaded.pattern_grid(reloaded_id).unwrap().rows, after.rows);
    assert_eq!(xml(&reloaded), after_xml);
    assert_eq!(csd(&reloaded), after_csd);
}

#[test]
fn batch_and_mute_are_atomic_and_rejected_or_empty_edits_keep_redo() {
    let mut document = load(EXAMPLE);
    let target = document.pattern_grid_targets().remove(0).id;
    let before = document.pattern_grid(&target).unwrap();
    let before_xml = xml(&document);

    // Includes one already enabled step, duplicate coordinates and two changed rows.
    let paint = operation(
        &document,
        &target,
        steps(&[(1, 1), (0, 4), (0, 1), (0, 1)], true),
    );
    let painted = document.submit(paint.clone()).unwrap().unwrap();
    let after = document.pattern_grid(&target).unwrap();
    assert_eq!(after.rows[0].steps, "0100100000001111");
    assert_eq!(after.rows[1].steps, "1110101010101010");
    let redo = document.replay(&painted.inverse).unwrap();
    assert_eq!(document.pattern_grid(&target).unwrap(), before);

    let revision = document.revision();
    let state = document.history_state();
    assert_eq!(
        document.submit(paint).unwrap_err(),
        EditError::StaleRevision
    );
    for (edit, error) in [
        (steps(&[(0, 1), (0, 16)], true), EditError::PatternGridStep),
        (steps(&[(0, 1), (3, 0)], true), EditError::PatternGridRow),
        (
            PatternGridEdit::SetRowMute {
                row: 3,
                muted: true,
            },
            EditError::PatternGridRow,
        ),
    ] {
        let command = operation(&document, &target, edit);
        assert_eq!(document.submit(command).unwrap_err(), error);
    }
    for edit in [
        steps(&[], true),
        steps(&[(0, 4), (0, 4)], true),
        PatternGridEdit::SetRowMute {
            row: 0,
            muted: false,
        },
    ] {
        let command = operation(&document, &target, edit);
        assert!(document.submit(command).unwrap().is_none());
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(xml(&document), before_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.pattern_grid(&target).unwrap(), after);

    let audible = csd(&document);
    let mute = operation(
        &document,
        &target,
        PatternGridEdit::SetRowMute {
            row: 0,
            muted: true,
        },
    );
    let muted = document.submit(mute).unwrap().unwrap();
    let mut expected = after.clone();
    expected.rows[0].muted = true;
    assert_eq!(document.pattern_grid(&target).unwrap(), expected);
    for (audible, muted) in audible.iter().zip(csd(&document)) {
        assert!(audible.lines().any(|line| line.starts_with("i1\t28.25\t")));
        assert!(!muted.lines().any(|line| line.starts_with("i1\t28.25\t")));
    }
    let redo_mute = document.replay(&muted.inverse).unwrap();
    assert_eq!(document.pattern_grid(&target).unwrap(), after);
    assert_eq!(csd(&document), audible);
    document.replay(&redo_mute.inverse).unwrap();
    assert_eq!(document.pattern_grid(&target).unwrap(), expected);
}

#[test]
fn discovers_nested_and_track_patterns_and_rejects_pattern_layer_group_sources() {
    let pattern = r#"<soundObject type="blue.soundObject.PatternObject">
      <name>Same name</name><startTime>0.0</startTime><subjectiveDuration>4</subjectiveDuration>
      <patterns><pattern><patternName>Pulse</patternName><patternScore>i1 0 0.1 440 0.2</patternScore>
        <solo>true</solo><values>1000000000000000</values>
      </pattern></patterns>
    </soundObject>"#;
    let group = format!(
        r#"<patternsLayerGroup><patternLayers><patternLayer>{pattern}
        <patternData>1</patternData></patternLayer></patternLayers></patternsLayerGroup>"#
    );
    let track = format!(
        r#"<trackLayerGroup uniqueId="grid-group"><tracks><track uniqueId="grid-track">{pattern}
        </track></tracks></trackLayerGroup>"#
    );
    let source = NESTED
        .replace(
            "</soundLayer>\n        </soundObject>",
            &format!("{pattern}</soundLayer>\n        </soundObject>"),
        )
        .replace("\n  </score>", &format!("{track}{group}\n  </score>"));
    let mut document = load(&source);
    let timeline = document.keyed_score_timeline();
    let nested = &timeline[0].layers[0].objects[1].layers[0].objects[1].key;
    let tracked = &timeline[1].layers[0].objects[0].key;
    let pattern_source = &timeline[2].layers[0].objects[0].key;
    let generic = &timeline[0].layers[0].objects[0].key;
    let targets = document.pattern_grid_targets();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].id, nested.to_opaque_id());
    assert_eq!(targets[1].id, tracked.to_opaque_id());
    assert_ne!(targets[0].id, targets[1].id);
    assert_eq!(targets[0].name, targets[1].name);
    for key in [pattern_source, generic] {
        assert_eq!(
            document.pattern_grid(&key.to_opaque_id()).unwrap_err(),
            EditError::UnsupportedPatternGridTarget
        );
    }

    let id = &targets[0].id;
    let before = xml(&document);
    let patch = document.object_properties_patch(
        id.clone(),
        ObjectPropertyEdit::Rename {
            name: "Inner Pattern".into(),
        },
    );
    let rename = document
        .submit(ProjectOperation::ObjectProperties(patch))
        .unwrap()
        .unwrap();
    let renamed = document.pattern_grid_targets();
    assert_eq!(renamed[0].id, *id);
    assert_eq!(renamed[0].name, "Inner Pattern");
    assert_eq!(renamed[1], targets[1]);
    let edit = operation(&document, id, steps(&[(0, 1)], true));
    let change = document.submit(edit).unwrap().unwrap();
    assert!(document.pattern_grid(id).unwrap().rows[0].solo);
    assert_eq!(
        document.pattern_grid(&targets[1].id).unwrap().rows[0].steps,
        "1000000000000000"
    );
    document.replay(&change.inverse).unwrap();
    document.replay(&rename.inverse).unwrap();
    assert_eq!(document.pattern_grid_targets(), targets);
    assert_eq!(xml(&document), before);
}

#[test]
fn row_text_round_trips_and_only_score_changes_generated_notes() {
    let mut document = load(EXAMPLE);
    let targets = document.pattern_grid_targets();
    let id = &targets[0].id;
    let timeline = document.keyed_score_timeline();
    let original = document.pattern_grid(id).unwrap();
    let original_state = document.history_state();
    let original_xml = xml(&document);
    let original_csd = csd(&document);

    let name = " \tCaisse <Claire> & café  ";
    let rename = operation(
        &document,
        id,
        PatternGridEdit::SetRowName {
            row: 0,
            name: name.into(),
        },
    );
    let renamed = document.submit(rename).unwrap().unwrap();
    assert_eq!(renamed.kind, ChangeKind::PatternGrid);
    let mut expected = original.clone();
    expected.rows[0].name = name.into();
    assert_eq!(document.pattern_grid(id).unwrap(), expected);
    assert_eq!(csd(&document), original_csd);
    let renamed_state = document.history_state();
    assert_ne!(renamed_state, original_state);
    let renamed_xml = xml(&document);

    let score = " \ti1 0 .25 90  \r\n\ti1 .125 .125 63 ; <pulse> & echo\n\n  ";
    let rescore = operation(
        &document,
        id,
        PatternGridEdit::SetRowScore {
            row: 0,
            score: score.into(),
        },
    );
    let rescored = document.submit(rescore).unwrap().unwrap();
    assert_eq!(rescored.kind, ChangeKind::PatternGrid);
    expected.rows[0].score = score.into();
    assert_eq!(document.pattern_grid(id).unwrap(), expected);
    assert_eq!(document.pattern_grid_targets(), targets);
    assert_eq!(document.keyed_score_timeline(), timeline);
    let rescored_state = document.history_state();
    assert_ne!(rescored_state, renamed_state);
    let rescored_xml = xml(&document);
    assert!(
        rescored_xml.contains("<patternName> \tCaisse &lt;Claire&gt; &amp; café  </patternName>")
    );
    assert!(rescored_xml.contains("<patternScore> \ti1 0 .25 90  &#13;\n\ti1 .125 .125 63 ; &lt;pulse&gt; &amp; echo\n\n  </patternScore>"));
    let rescored_csd = csd(&document);
    for (before, after) in original_csd.iter().zip(&rescored_csd) {
        let added_snare = |line: &str| {
            let fields: Vec<_> = line.split_whitespace().collect();
            matches!(fields.as_slice(), ["i1", _, duration, "63"]
                if duration.parse::<f64>() == Ok(0.125))
        };
        assert_eq!(after.lines().filter(|line| added_snare(line)).count(), 5);
        assert!(
            after
                .lines()
                .filter(|line| !added_snare(line))
                .eq(before.lines())
        );
    }

    let reloaded = load(&rescored_xml);
    let reloaded_id = &reloaded.pattern_grid_targets()[0].id;
    assert_ne!(reloaded_id, id);
    assert_eq!(
        reloaded.pattern_grid(reloaded_id).unwrap().rows,
        expected.rows
    );
    assert_eq!(xml(&reloaded), rescored_xml);
    assert_eq!(csd(&reloaded), rescored_csd);

    let redo_score = document.replay(&rescored.inverse).unwrap();
    assert_eq!(document.history_state(), renamed_state);
    assert_eq!(xml(&document), renamed_xml);
    assert_eq!(csd(&document), original_csd);
    let redo_name = document.replay(&renamed.inverse).unwrap();
    assert_eq!(document.history_state(), original_state);
    assert_eq!(document.pattern_grid(id).unwrap(), original);
    assert_eq!(xml(&document), original_xml);

    document.replay(&redo_name.inverse).unwrap();
    assert_eq!(document.history_state(), renamed_state);
    assert_eq!(xml(&document), renamed_xml);
    document.replay(&redo_score.inverse).unwrap();
    assert_eq!(document.history_state(), rescored_state);
    assert_eq!(document.pattern_grid(id).unwrap(), expected);
    assert_eq!(xml(&document), rescored_xml);
    assert_eq!(csd(&document), rescored_csd);
}

#[test]
fn malformed_score_is_editable_and_rejected_row_text_does_not_clear_redo() {
    let mut document = load(EXAMPLE);
    let id = document.pattern_grid_targets().remove(0).id;
    let original = document.pattern_grid(&id).unwrap();
    let original_xml = xml(&document);
    let original_csd = csd(&document);
    let bad_score = " \n\ti1 missing-start .25 90 ";
    let bad_edit = operation(
        &document,
        &id,
        PatternGridEdit::SetRowScore {
            row: 0,
            score: bad_score.into(),
        },
    );
    let change = document.submit(bad_edit.clone()).unwrap().unwrap();
    assert_eq!(document.pattern_grid(&id).unwrap().rows[0].score, bad_score);
    let bad_xml = xml(&document);
    let bad_reload = load(&bad_xml);
    assert_eq!(xml(&bad_reload), bad_xml);
    for compile in [ProjectDocument::to_csd, ProjectDocument::to_disk_csd] {
        let error = compile(&document).unwrap_err();
        assert!(error.message.contains("on line 2"), "{error}");
        assert_eq!(compile(&bad_reload).unwrap_err(), error);
    }
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(xml(&document), original_xml);
    assert_eq!(csd(&document), original_csd);

    let revision = document.revision();
    let state = document.history_state();
    assert_eq!(
        document.submit(bad_edit).unwrap_err(),
        EditError::StaleRevision
    );
    for (edit, error) in [
        (
            PatternGridEdit::SetRowName {
                row: 0,
                name: "bad\0name".into(),
            },
            EditError::InvalidProjectText,
        ),
        (
            PatternGridEdit::SetRowScore {
                row: 0,
                score: "bad\u{b}score".into(),
            },
            EditError::InvalidProjectText,
        ),
        (
            PatternGridEdit::SetRowName {
                row: 3,
                name: "new".into(),
            },
            EditError::PatternGridRow,
        ),
        (
            PatternGridEdit::SetRowScore {
                row: 3,
                score: "".into(),
            },
            EditError::PatternGridRow,
        ),
    ] {
        let command = operation(&document, &id, edit);
        assert_eq!(document.submit(command).unwrap_err(), error);
    }
    let row = &original.rows[0];
    for edit in [
        PatternGridEdit::SetRowName {
            row: 0,
            name: row.name.clone(),
        },
        PatternGridEdit::SetRowScore {
            row: 0,
            score: row.score.clone(),
        },
    ] {
        let command = operation(&document, &id, edit);
        assert!(document.submit(command).unwrap().is_none());
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(xml(&document), original_xml);
    assert_eq!(document.pattern_grid(&id).unwrap(), original);

    let undo = document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), bad_xml);
    assert!(document.to_csd().is_err());
    document.replay(&undo.inverse).unwrap();
    assert_eq!(csd(&document), original_csd);
}

#[test]
fn grid_patch_uses_strict_named_wire_fields() {
    let document = load(EXAMPLE);
    let id = document.pattern_grid_targets().remove(0).id;
    let patch = document.pattern_grid_patch(id, steps(&[(0, 1)], true));
    let value = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<PatternGridPatch>(value.clone()).unwrap(),
        patch
    );
    assert_eq!(
        value["op"],
        json!({ "type": "setSteps", "cells": [{ "row": 0, "step": 1 }], "enabled": true })
    );
    for invalid in [
        json!({ "type": "setSteps", "cells": [[0, 1]], "enabled": true }),
        json!({ "type": "setSteps", "cells": [{"row": 0, "step": 1, "value": true}], "enabled": true }),
        json!({ "type": "setSteps", "cells": [], "enabled": 1 }),
        json!({ "type": "setRowMute", "row": -1, "muted": true }),
        json!({ "type": "setRowName", "row": 0, "name": false }),
        json!({ "type": "setRowName", "row": 0, "name": "pulse", "score": "" }),
        json!({ "type": "setRowScore", "row": 0 }),
        json!({ "type": "setRowScore", "row": 0, "score": [] }),
        json!(["setRowScore", 0, "i1 0 .25 90"]),
        json!({ "type": "addRow", "row": 0 }),
        json!({ "type": "moveRow", "row": 0 }),
        json!({ "type": "setBeats", "beats": 3, "subdivisions": 4 }),
        json!({ "type": "setSubdivisions", "subdivisions": 2.5 }),
        json!({ "type": "restoreRow", "row": 0, "value": {} }),
        json!({ "type": "restoreDimensions", "beats": 4, "subdivisions": 4 }),
        json!({ "type": "restore", "row": 0, "muted": true }),
        json!(["setRowMute", 0, true]),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = invalid;
        assert!(serde_json::from_value::<PatternGridPatch>(rejected).is_err());
    }
}

fn edit_grid(document: &mut ProjectDocument, target: &str, edit: PatternGridEdit) -> ProjectChange {
    let command = operation(document, target, edit);
    document.submit(command).unwrap().unwrap()
}

#[test]
fn row_arrangement_replays_exact_payloads_and_reports_final_positions() {
    use PatternGridEdit::{AddRow, MoveRow, RemoveRow};
    use PatternRowChange::{Inserted, Moved, Removed};

    let (prefix, pattern_c) = EXAMPLE.split_once("<name>Pattern C</name>").unwrap();
    let source = format!(
        "{prefix}<name>Pattern C</name>{}",
        pattern_c
            .replacen("<solo>false</solo>", "<solo>true</solo>", 1)
            .replacen(
                "<patternName>hihat</patternName>",
                "<patternName>snare</patternName>",
                1
            )
    );
    let mut doc = load(&source);
    let id = doc.pattern_grid_targets().remove(0).id;
    let before = doc.pattern_grid(&id).unwrap();
    let before_xml = xml(&doc);
    let before_csd = csd(&doc);
    let before_state = doc.history_state();
    let row_change = |change| ChangeKind::PatternRows {
        target: id.clone(),
        change,
    };

    let added = edit_grid(&mut doc, &id, AddRow {});
    assert_eq!(added.kind, row_change(Inserted { row: 3 }));
    let added_rows = doc.pattern_grid(&id).unwrap().rows;
    assert_eq!(added_rows[..3], before.rows);
    let blank = &added_rows[3];
    assert_eq!(blank.name, "pattern");
    assert!(blank.score.is_empty());
    assert!(!blank.muted && !blank.solo);
    assert_eq!(blank.steps, "0000000000000000");
    assert_eq!(csd(&doc), before_csd);

    let moved = edit_grid(&mut doc, &id, MoveRow { row: 3, to: 1 });
    assert_eq!(moved.kind, row_change(Moved { row: 3, to: 1 }));
    let moved_rows = doc.pattern_grid(&id).unwrap().rows;
    assert_eq!(
        moved_rows,
        [
            added_rows[0].clone(),
            blank.clone(),
            added_rows[1].clone(),
            added_rows[2].clone()
        ]
    );
    assert_eq!(csd(&doc), before_csd);

    let removed = edit_grid(&mut doc, &id, RemoveRow { row: 0 });
    assert_eq!(removed.kind, row_change(Removed { row: 0 }));
    let final_grid = doc.pattern_grid(&id).unwrap();
    assert_eq!(final_grid.rows, moved_rows[1..]);
    let final_xml = doc.project().unwrap().checked_save_xml().unwrap();
    let final_csd = csd(&doc);
    let final_state = doc.history_state();
    assert_ne!(final_csd, before_csd);
    let copy = load(&final_xml);
    let copy_id = &copy.pattern_grid_targets()[0].id;
    assert_eq!(copy.pattern_grid(copy_id).unwrap().rows, final_grid.rows);
    assert_eq!(csd(&copy), final_csd);

    let redo_remove = doc.replay(&removed.inverse).unwrap();
    assert_eq!(redo_remove.kind, row_change(Inserted { row: 0 }));
    assert_eq!(doc.pattern_grid(&id).unwrap().rows, moved_rows);
    let redo_move = doc.replay(&moved.inverse).unwrap();
    assert_eq!(redo_move.kind, row_change(Moved { row: 1, to: 3 }));
    assert_eq!(doc.pattern_grid(&id).unwrap().rows, added_rows);
    let redo_add = doc.replay(&added.inverse).unwrap();
    assert_eq!(redo_add.kind, row_change(Removed { row: 3 }));
    assert_eq!(doc.pattern_grid(&id).unwrap(), before);
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(csd(&doc), before_csd);

    doc.replay(&redo_add.inverse).unwrap();
    doc.replay(&redo_move.inverse).unwrap();
    doc.replay(&redo_remove.inverse).unwrap();
    assert_eq!(doc.pattern_grid(&id).unwrap(), final_grid);
    assert_eq!(doc.history_state(), final_state);
    assert_eq!(xml(&doc), final_xml);
    assert_eq!(csd(&doc), final_csd);
}

#[test]
fn dimension_edits_resize_steps_and_replay_the_displaced_bits() {
    use PatternGridEdit::{MoveRow, RemoveRow, SetBeats, SetSubdivisions};

    let mut doc = load(EXAMPLE);
    let id = doc.pattern_grid_targets().remove(0).id;
    let original = doc.pattern_grid(&id).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);

    let smaller = operation(&doc, &id, SetBeats { beats: 2 });
    let shrunk = doc.submit(smaller.clone()).unwrap().unwrap();
    let mut expected = original.clone();
    expected.beats = 2;
    for row in &mut expected.rows {
        row.steps.truncate(8);
    }
    assert_eq!(doc.pattern_grid(&id).unwrap(), expected);

    let grown = edit_grid(&mut doc, &id, SetBeats { beats: 6 });
    expected.beats = 6;
    for row in &mut expected.rows {
        row.steps.push_str("0000000000000000");
    }
    assert_eq!(doc.pattern_grid(&id).unwrap(), expected);

    let reset = edit_grid(&mut doc, &id, SetSubdivisions { subdivisions: 2 });
    let mut cleared = expected.clone();
    cleared.subdivisions = 2;
    for row in &mut cleared.rows {
        row.steps = "000000000000".into();
    }
    assert_eq!(doc.pattern_grid(&id).unwrap(), cleared);
    let cleared_csd = csd(&doc);
    assert_ne!(cleared_csd, original_csd);
    let cleared_xml = doc.project().unwrap().checked_save_xml().unwrap();
    let copy = load(&cleared_xml);
    let copy_id = &copy.pattern_grid_targets()[0].id;
    assert_eq!(copy.pattern_grid(copy_id).unwrap().rows, cleared.rows);
    assert_eq!(csd(&copy), cleared_csd);

    let redo_resize = doc.replay(&reset.inverse).unwrap();
    assert_eq!(doc.pattern_grid(&id).unwrap(), expected);
    let revision = doc.revision();
    let state = doc.history_state();
    assert_eq!(doc.submit(smaller).unwrap_err(), EditError::StaleRevision);
    for (edit, error) in [
        (SetBeats { beats: 0 }, EditError::PatternGridDimension),
        (
            SetSubdivisions { subdivisions: 65 },
            EditError::PatternGridDimension,
        ),
        (MoveRow { row: 0, to: 3 }, EditError::PatternGridRow),
        (MoveRow { row: 3, to: 3 }, EditError::PatternGridRow),
        (RemoveRow { row: 3 }, EditError::PatternGridRow),
    ] {
        let command = operation(&doc, &id, edit);
        assert_eq!(doc.submit(command).unwrap_err(), error);
    }
    for edit in [
        MoveRow { row: 0, to: 0 },
        SetSubdivisions { subdivisions: 4 },
        SetBeats { beats: 6 },
    ] {
        let command = operation(&doc, &id, edit);
        assert!(doc.submit(command).unwrap().is_none());
    }
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.pattern_grid(&id).unwrap(), expected);
    let undo_resize = doc.replay(&redo_resize.inverse).unwrap();
    assert_eq!(xml(&doc), cleared_xml);

    doc.replay(&undo_resize.inverse).unwrap();
    doc.replay(&grown.inverse).unwrap();
    doc.replay(&shrunk.inverse).unwrap();
    assert_eq!(doc.pattern_grid(&id).unwrap(), original);
    assert_eq!(xml(&doc), original_xml);
    assert_eq!(csd(&doc), original_csd);
}

fn with_pattern_placement(beats: usize, subdivisions: usize, nesting: usize) -> String {
    let pattern = format!(
        r#"<soundObject type="blue.soundObject.PatternObject">
          <name>Empty pattern</name>
          <beats>{beats}</beats><subDivisions>{subdivisions}</subDivisions>
          <patterns/>
        </soundObject>"#
    );
    let opening = r#"<soundObject type="blue.soundObject.PolyObject"><soundLayer>"#.repeat(nesting);
    let closing = "</soundLayer></soundObject>".repeat(nesting);
    let start = NESTED.find(r#"<soundLayer name="Layer 1">"#).unwrap()
        + r#"<soundLayer name="Layer 1">"#.len();
    let end = NESTED.rfind("</soundLayer>").unwrap();
    format!(
        "{}{opening}{pattern}{closing}{}",
        &NESTED[..start],
        &NESTED[end..]
    )
}

#[test]
fn empty_legacy_grid_can_be_repaired_and_oversize_growth_is_atomic() {
    use PatternGridEdit::{AddRow, RemoveRow, SetBeats, SetSubdivisions};

    let mut doc = load(&with_pattern_placement(65_535, 65_535, 0));
    let id = doc.pattern_grid_targets().remove(0).id;
    let initial = doc.pattern_grid(&id).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let add = operation(&doc, &id, AddRow {});
    assert_eq!(doc.submit(add).unwrap_err(), EditError::PatternGridLimit);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.pattern_grid(&id).unwrap(), initial);

    let beat_edit = edit_grid(&mut doc, &id, SetBeats { beats: 1 });
    let reduced = doc.pattern_grid(&id).unwrap();
    assert_eq!((reduced.beats, reduced.subdivisions), (1, 65_535));
    assert!(reduced.rows.is_empty());

    let addition = edit_grid(&mut doc, &id, AddRow {});
    let added = doc.pattern_grid(&id).unwrap();
    assert_eq!(added.rows[0].steps.len(), 65_535);
    let removal = edit_grid(&mut doc, &id, RemoveRow { row: 0 });
    assert_eq!(doc.pattern_grid(&id).unwrap(), reduced);
    doc.replay(&removal.inverse).unwrap();
    assert_eq!(doc.pattern_grid(&id).unwrap(), added);
    doc.replay(&addition.inverse).unwrap();
    doc.replay(&beat_edit.inverse).unwrap();
    assert_eq!(doc.pattern_grid(&id).unwrap(), initial);

    edit_grid(&mut doc, &id, SetSubdivisions { subdivisions: 1 });
    let reduced = doc.pattern_grid(&id).unwrap();
    assert_eq!((reduced.beats, reduced.subdivisions), (65_535, 1));
    assert!(reduced.rows.is_empty());
}

#[test]
fn adding_first_row_obeys_placement_xml_depth() {
    let mut doc = load(&with_pattern_placement(4, 4, 29));
    let id = doc.pattern_grid_targets().remove(0).id;
    let before = doc.project().unwrap().checked_save_xml().unwrap();
    let add = operation(&doc, &id, PatternGridEdit::AddRow {});
    assert_eq!(doc.submit(add).unwrap_err(), EditError::PatternGridXmlLimit);
    assert_eq!(xml(&doc), before);

    let mut allowed = load(&with_pattern_placement(4, 4, 28));
    let id = allowed.pattern_grid_targets().remove(0).id;
    edit_grid(&mut allowed, &id, PatternGridEdit::AddRow {});
    let saved = allowed.project().unwrap().checked_save_xml().unwrap();
    assert_eq!(xml(&load(&saved)), saved);
}

fn row_sources() -> ProjectDocument {
    let row = r#"<patternLayer name="Same"><soundObject type="blue.soundObject.PatternObject">
        <name>Pulse</name><subjectiveDuration>4</subjectiveDuration>
        <patterns><pattern><patternScore>i1 0 0.1 880 0.2</patternScore>
        <values>1000000000000000</values></pattern></patterns>
        </soundObject><patternData>101</patternData></patternLayer>"#;
    load(&NESTED.replace(
        "\n  </score>",
        &format!(
            r#"<patternsLayerGroup>
        <patternBeatsLength>4</patternBeatsLength><patternLayers>{row}{row}
        <patternLayer><soundObject type="blue.soundObject.GenericScore"/></patternLayer>
        </patternLayers></patternsLayerGroup></score>"#
        ),
    ))
}

#[test]
fn inner_grid_edits_preserve_equal_name_siblings_outer_triggers_and_history() {
    let mut doc = row_sources();
    let timeline = doc.keyed_score_timeline();
    let rows = &timeline[1].layers;
    let row = rows[1].key.to_opaque_id();
    let source = rows[1].objects[0].key.to_opaque_id();
    let grid = |doc: &ProjectDocument| doc.pattern_source_grid(&row, &source).unwrap();
    let patch = |doc: &ProjectDocument, edit| {
        ProjectOperation::PatternSourceGrid(doc.pattern_source_grid_patch(
            row.clone(),
            source.clone(),
            edit,
        ))
    };
    assert!(doc.pattern_grid_targets().is_empty());
    assert_eq!(
        doc.pattern_grid(&source).unwrap_err(),
        EditError::UnsupportedPatternGridTarget
    );
    let before = (xml(&doc), csd(&doc), doc.history_state());
    let edit = doc
        .submit(patch(&doc, steps(&[(0, 1)], true)))
        .unwrap()
        .unwrap();
    assert_eq!(grid(&doc).rows[0].steps, "1100000000000000");
    assert_eq!(
        doc.pattern_source_grid(
            &rows[0].key.to_opaque_id(),
            &rows[0].objects[0].key.to_opaque_id()
        )
        .unwrap()
        .rows[0]
            .steps,
        "1000000000000000"
    );
    assert_eq!(doc.keyed_score_timeline(), timeline);
    let after = (xml(&doc), csd(&doc), doc.history_state());
    assert_eq!(
        after
            .0
            .replacen("<values>1100000000000000", "<values>1000000000000000", 1),
        before.0
    );
    for profile in &after.1 {
        let times: Vec<_> = profile
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let ("i1", start, "0.1", "880") = (
                    fields.next()?,
                    fields.next()?,
                    fields.next()?,
                    fields.next()?,
                ) else {
                    return None;
                };
                Some(start)
            })
            .collect();
        assert_eq!(times, ["0.0", "8.0", "0.0", "0.25", "8.0", "8.25"]);
    }
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), before);
    let revision = doc.revision();
    assert!(
        doc.submit(patch(&doc, steps(&[(0, 1)], false)))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        doc.submit(patch(&doc, steps(&[(0, 1), (0, 16)], true)))
            .unwrap_err(),
        EditError::PatternGridStep
    );
    assert_eq!(doc.revision(), revision);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), after);
    let text = doc
        .submit(patch(
            &doc,
            PatternGridEdit::SetRowScore {
                row: 0,
                score: "i1 0 0.1 990 0.2".into(),
            },
        ))
        .unwrap()
        .unwrap();
    let reopened = load(&xml(&doc));
    assert_eq!(csd(&doc), csd(&reopened));
    assert_ne!(csd(&doc), after.1);
    doc.replay(&text.inverse).unwrap();
    assert_eq!(xml(&doc), after.0);
    let added = doc
        .submit(patch(&doc, PatternGridEdit::AddRow {}))
        .unwrap()
        .unwrap();
    assert_eq!(
        added.kind,
        ChangeKind::PatternRows {
            target: source.clone(),
            change: PatternRowChange::Inserted { row: 1 }
        }
    );
    doc.replay(&added.inverse).unwrap();
    assert_eq!(xml(&doc), after.0);
}

#[test]
fn source_grid_requires_current_direct_row_and_source_pair() {
    use blue_data::project::{PatternSourceGridPatch, StructureEdit};
    let mut doc = row_sources();
    let timeline = doc.keyed_score_timeline();
    let rows = &timeline[1].layers;
    let row = rows[0].key.to_opaque_id();
    let source = rows[0].objects[0].key.to_opaque_id();
    let patch = |doc: &ProjectDocument, owner: &str, id: &str| {
        doc.pattern_source_grid_patch(owner.into(), id.into(), PatternGridEdit::AddRow {})
    };
    let stale = patch(&doc, &row, &source);
    let value = serde_json::to_value(&stale).unwrap();
    assert_eq!(
        serde_json::from_value::<PatternSourceGridPatch>(value.clone()).unwrap(),
        stale
    );
    for op in [
        json!({"type":"restore"}),
        json!(["addRow"]),
        json!({"type":"addRow","extra":true}),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = op;
        assert!(serde_json::from_value::<PatternSourceGridPatch>(rejected).is_err());
    }
    let before = (doc.revision(), xml(&doc));
    for (owner, id, expected) in [
        (
            rows[1].key.to_opaque_id(),
            source.clone(),
            EditError::UnsupportedPatternGridTarget,
        ),
        (
            rows[2].key.to_opaque_id(),
            rows[2].objects[0].key.to_opaque_id(),
            EditError::UnsupportedPatternGridTarget,
        ),
        (
            timeline[0].layers[0].key.to_opaque_id(),
            timeline[0].layers[0].objects[0].key.to_opaque_id(),
            EditError::UnsupportedPatternGridTarget,
        ),
        (
            source.clone(),
            row.clone(),
            EditError::InvalidPatternGridTarget,
        ),
    ] {
        assert_eq!(doc.pattern_source_grid(&owner, &id).unwrap_err(), expected);
        assert_eq!(
            doc.submit(ProjectOperation::PatternSourceGrid(patch(
                &doc, &owner, &id
            )))
            .unwrap_err(),
            expected
        );
    }
    assert_eq!((doc.revision(), xml(&doc)), before);
    let removed = doc
        .submit(ProjectOperation::Structure(doc.structure_patch(
            StructureEdit::RemoveLayers {
                layers: vec![row.clone()],
                remove_empty_groups: false,
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.submit(ProjectOperation::PatternSourceGrid(stale))
            .unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(
        doc.submit(ProjectOperation::PatternSourceGrid(patch(
            &doc, &row, &source
        )))
        .unwrap_err(),
        EditError::MissingPatternGridTarget
    );
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), timeline);
    assert_eq!(doc.pattern_source_grid(&row, &source).unwrap().id, source);
}

#[test]
fn live_pattern_paint_is_atomic_and_reversible_across_cell_moves() {
    use blue_data::project::{BlueLiveEdit, BlueLivePatternGridPatch, BlueLiveSlot, LiveEdit};
    let mut doc = load(include_str!("../../../fixtures/blue-live-pattern.blue"));
    let slot = BlueLiveSlot { column: 0, row: 1 };
    let edit = |d: &ProjectDocument, op| {
        ProjectOperation::BlueLivePatternGrid(d.blue_live_pattern_grid_patch(
            slot,
            "two".into(),
            op,
        ))
    };
    let before = (xml(&doc), doc.history_state());
    let change = doc
        .submit(edit(&doc, steps(&[(0, 0), (0, 0)], true)))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Preference));
    let after = (xml(&doc), doc.history_state());
    let grid = doc.blue_live_pattern_grid(&slot, "two").unwrap();
    assert_eq!(grid.rows[0].steps, "1000000000001010");
    assert_eq!(
        load(&after.0).blue_live_pattern_grid(&slot, "two").unwrap(),
        grid
    );
    let redo = doc.replay(&change.inverse).unwrap();
    let rev = doc.revision();
    assert!(
        doc.submit(edit(&doc, steps(&[(0, 0)], false)))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        doc.submit(edit(&doc, steps(&[(0, 0), (0, 16)], true)))
            .unwrap_err(),
        EditError::PatternGridStep
    );
    let patch = doc.blue_live_pattern_grid_patch(slot, "two".into(), PatternGridEdit::AddRow {});
    let mut wire = serde_json::to_value(&patch).unwrap();
    wire["op"] = json!(["addRow"]);
    assert!(serde_json::from_value::<BlueLivePatternGridPatch>(wire).is_err());
    assert_eq!(
        doc.blue_live_pattern_grid(&BlueLiveSlot { column: 1, row: 0 }, "text")
            .unwrap_err(),
        EditError::UnsupportedPatternGridTarget
    );
    assert_eq!((xml(&doc), doc.history_state()), before);
    assert_eq!(doc.revision(), rev);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!((xml(&doc), doc.history_state()), after);
    let stale = edit(&doc, PatternGridEdit::AddRow {});
    let insert = doc.blue_live_patch(BlueLiveEdit::InsertRow { index: 0 });
    let shift = doc
        .submit(ProjectOperation::BlueLive(insert))
        .unwrap()
        .unwrap();
    let shifted = xml(&doc);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert_eq!(
        doc.submit(edit(&doc, PatternGridEdit::AddRow {}))
            .unwrap_err(),
        EditError::MissingBlueLiveObject
    );
    assert_eq!(xml(&doc), shifted);
    let at = BlueLiveSlot { column: 0, row: 2 };
    assert_eq!(doc.blue_live_pattern_grid(&at, "two").unwrap(), grid);
    let add = doc.blue_live_pattern_grid_patch(at, "two".into(), PatternGridEdit::AddRow {});
    let rows = doc
        .submit(ProjectOperation::BlueLivePatternGrid(add))
        .unwrap()
        .unwrap();
    assert_eq!(
        rows.kind,
        ChangeKind::BlueLivePatternRows {
            target: "two".into(),
            change: PatternRowChange::Inserted { row: 1 }
        }
    );
    doc.replay(&rows.inverse).unwrap();
    doc.replay(&shift.inverse).unwrap();
    assert_eq!((xml(&doc), doc.history_state()), after);
}
