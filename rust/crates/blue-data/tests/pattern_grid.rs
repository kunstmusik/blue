use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, ObjectPropertyEdit, PatternCell, PatternGridEdit,
    PatternGridPatch, ProjectDocument, ProjectOperation,
};
use serde_json::json;

const EXAMPLE: &str = include_str!("../../../../examples/soundObjects/patternObject.blue");
const NESTED: &str = include_str!("targets.blue");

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
        json!({ "type": "restore", "row": 0, "muted": true }),
        json!(["setRowMute", 0, true]),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = invalid;
        assert!(serde_json::from_value::<PatternGridPatch>(rejected).is_err());
    }
}
