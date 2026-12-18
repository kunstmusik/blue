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
        json!({ "type": "restore", "row": 0, "muted": true }),
        json!(["setRowMute", 0, true]),
    ] {
        let mut rejected = value.clone();
        rejected["op"] = invalid;
        assert!(serde_json::from_value::<PatternGridPatch>(rejected).is_err());
    }
}
