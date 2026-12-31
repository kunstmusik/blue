use super::*;
use blue_data::project::{
    MAX_PATTERN_CELL_INDEX as LAST, MAX_PATTERN_CELL_WRITES as LIMIT, PatternCellUpdate,
    StructureEdit,
};
use serde_json::json;

fn project(count: usize) -> ProjectDocument {
    let row = PATTERN
        .split_once("<patternLayers>")
        .unwrap()
        .1
        .split_once("</patternLayers>")
        .unwrap()
        .0;
    load(&with_groups(&format!(
        "<patternsLayerGroup><patternLayers>{}</patternLayers></patternsLayerGroup>",
        row.repeat(count)
    )))
}

fn cell(layer: &str, index: u32, active: bool) -> PatternCellUpdate {
    PatternCellUpdate {
        layer: layer.into(),
        index,
        active,
    }
}

fn apply(
    doc: &mut ProjectDocument,
    group: &str,
    op: LayerEdit,
) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Layer(doc.layer_patch(group.into(), op)))
}

fn write(
    doc: &mut ProjectDocument,
    group: &str,
    updates: Vec<PatternCellUpdate>,
) -> Result<Option<ProjectChange>, EditError> {
    apply(doc, group, LayerEdit::SetPatternCells { updates })
}

fn length(
    doc: &mut ProjectDocument,
    group: &str,
    length: i64,
) -> Result<Option<ProjectChange>, EditError> {
    apply(doc, group, LayerEdit::SetPatternBeatsLength { length })
}

#[test]
fn cells_are_sparse_reversible_and_length_spaces_the_same_sources() {
    let mut doc = project(2);
    let before = doc.keyed_score_timeline();
    assert_eq!(before[1].pattern_beats_length, Some(4));
    let group = before[1].key.to_opaque_id();
    let a = before[1].layers[0].key.to_opaque_id();
    let b = before[1].layers[1].key.to_opaque_id();
    let clean = doc.history_state();
    let old = save(&doc);
    let change = write(
        &mut doc,
        &group,
        vec![
            cell(&a, 15, true),
            cell(&a, 16, false),
            cell(&b, 0, false),
            cell(&a, 16, true),
            cell(&b, LAST, false),
        ],
    )
    .unwrap()
    .unwrap();
    assert_eq!(doc.revision(), 1);
    assert_eq!(change.kind, ChangeKind::Layer);
    assert_ne!(change.inverse.live_edit(), Some(LiveEdit::Stored));
    let grid = doc.keyed_score_timeline();
    let rows = &grid[1].layers;
    assert_eq!(rows[0].active_steps, [0, 15, 16]);
    assert_eq!(rows[0].pattern_end_beat, 68);
    assert!(rows[1].active_steps.is_empty());
    assert_eq!(rows[1].pattern_end_beat, 0);
    assert_eq!(rows[0].objects, before[1].layers[0].objects);
    assert_eq!(rows[1].objects, before[1].layers[1].objects);
    assert!(save(&doc).contains("<patternData>10000000000000011000000000000000</patternData>"));
    assert!(save(&doc).contains("<patternData>0000000000000000</patternData>"));
    let shorter = length(&mut doc, &group, 2).unwrap().unwrap();
    let after = doc.keyed_score_timeline();
    assert_eq!(after[1].layers[0].pattern_end_beat, 34);
    let xml = save(&doc);
    let reopened = load(&xml);
    assert_eq!(save(&reopened), xml);
    assert_eq!(
        reopened.keyed_score_timeline()[1].layers[0].active_steps,
        [0, 15, 16]
    );
    for csd in [doc.to_csd().unwrap(), reopened.to_csd().unwrap()] {
        let events: Vec<_> = csd
            .lines()
            .filter(|line| line.contains("\t770\t"))
            .map(|line| {
                line.split_whitespace()
                    .nth(1)
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            })
            .collect();
        assert_eq!(events, [0., 30., 32.]);
    }
    let redo_length = doc.replay(&shorter.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), grid);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), clean);
    assert_eq!(doc.keyed_score_timeline(), before);
    assert_eq!(save(&doc), old);
    doc.replay(&redo.inverse).unwrap();
    doc.replay(&redo_length.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), after);
}

#[test]
fn rejects_invalid_final_targets_and_extents_without_losing_redo() {
    let mut doc = project(2);
    let before = doc.keyed_score_timeline();
    let group = before[1].key.to_opaque_id();
    let a = before[1].layers[0].key.to_opaque_id();
    let b = before[1].layers[1].key.to_opaque_id();
    let stale = ProjectOperation::Layer(doc.layer_patch(
        group.clone(),
        LayerEdit::SetPatternBeatsLength { length: 3 },
    ));
    let remove = ProjectOperation::Structure(
        doc.structure_patch(StructureEdit::RemoveLayer { layer: b.clone() }),
    );
    doc.submit(remove).unwrap().unwrap();
    let edit = length(&mut doc, &group, 3).unwrap().unwrap();
    let redo = doc.replay(&edit.inverse).unwrap();
    let previous = (save(&doc), doc.revision(), doc.history_state());
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    for (last, expected) in [
        (cell(&b, 1, true), EditError::MissingLayerTarget),
        (
            cell(&before[0].layers[0].key.to_opaque_id(), 1, true),
            EditError::InvalidLayerTarget,
        ),
        (cell(&a, LAST + 1, true), EditError::PatternCellLimit),
        (cell(&a, u32::MAX, false), EditError::PatternCellLimit),
    ] {
        assert_eq!(
            write(&mut doc, &group, vec![cell(&a, 15, true), last]).unwrap_err(),
            expected
        );
    }
    assert_eq!(
        write(&mut doc, &group, vec![cell(&a, 0, false); LIMIT + 1]).unwrap_err(),
        EditError::PatternCellLimit
    );
    for invalid in [0, -1, i64::from(i32::MAX) + 1, i64::MAX] {
        assert_eq!(
            length(&mut doc, &group, invalid).unwrap_err(),
            EditError::InvalidPatternBeatsLength
        );
    }
    assert!(length(&mut doc, &group, 4).unwrap().is_none());
    assert!(
        write(
            &mut doc,
            &group,
            vec![cell(&a, LAST, true), cell(&a, LAST, false)]
        )
        .unwrap()
        .is_none()
    );
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), previous);
    let back = doc.replay(&redo.inverse).unwrap();
    let abandoned = doc.replay(&back.inverse).unwrap();
    write(&mut doc, &group, vec![cell(&a, 1, true)])
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.replay(&abandoned.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn last_block_maximum_length_and_legacy_overhang_are_preserved() {
    let mut doc = project(1);
    let view = doc.keyed_score_timeline();
    let group = view[1].key.to_opaque_id();
    let a = view[1].layers[0].key.to_opaque_id();
    length(&mut doc, &group, i64::from(i32::MAX))
        .unwrap()
        .unwrap();
    let set = write(&mut doc, &group, vec![cell(&a, LAST, true)])
        .unwrap()
        .unwrap();
    let end = (u64::from(LAST) + 1) * i32::MAX as u64;
    assert_eq!(
        doc.keyed_score_timeline()[1].layers[0].pattern_end_beat,
        end
    );
    let xml = save(&doc);
    assert_eq!(
        xml.split_once("<patternData>")
            .unwrap()
            .1
            .split_once("</patternData>")
            .unwrap()
            .0
            .len(),
        LAST as usize + 1
    );
    let extended = xml.replace("</patternData>", "1</patternData>");
    let mut legacy = load(&extended);
    let view = legacy.keyed_score_timeline();
    let group = view[1].key.to_opaque_id();
    let a = view[1].layers[0].key.to_opaque_id();
    write(&mut legacy, &group, vec![cell(&a, LAST, false)])
        .unwrap()
        .unwrap();
    assert_eq!(
        load(&save(&legacy)).keyed_score_timeline()[1].layers[0].active_steps,
        [0, LAST + 1]
    );
    doc.replay(&set.inverse).unwrap();
    assert!(save(&doc).contains("<patternData>1000000000000000</patternData>"));
}

#[test]
fn storage_budget_is_combined_across_rows_before_growth() {
    let mut doc = project(17);
    let view = doc.keyed_score_timeline();
    let updates = view[1]
        .layers
        .iter()
        .map(|row| cell(&row.key.to_opaque_id(), LAST, true))
        .collect();
    assert_eq!(
        write(&mut doc, &view[1].key.to_opaque_id(), updates).unwrap_err(),
        EditError::PatternCellLimit
    );
    assert_eq!(doc.revision(), 0);
    assert_eq!(doc.keyed_score_timeline(), view);
}

#[test]
fn empty_group_accepts_length_and_malformed_lengths_or_private_edits_fail() {
    let mut doc = project(0);
    let group = doc.keyed_score_timeline()[1].key.to_opaque_id();
    length(&mut doc, &group, 1).unwrap().unwrap();
    assert_eq!(
        load(&save(&doc)).keyed_score_timeline()[1].pattern_beats_length,
        Some(1)
    );
    for invalid in ["0", "-1", "1.5", "two", "2147483648", ""] {
        let bad = save(&doc).replace(
            "<patternBeatsLength>1</patternBeatsLength>",
            &format!("<patternBeatsLength>{invalid}</patternBeatsLength>"),
        );
        assert!(
            !ProjectDocument::default()
                .load_xml(&bad, "test.blue", "test")
                .ok
        );
    }
    let mut patch = json!(doc.layer_patch(group, LayerEdit::SetPatternBeatsLength { length: 1 }));
    for op in [
        json!({"type":"setPatternCells","updates":[["row",0,true]]}),
        json!({"type":"setPatternCells","updates":[{"layer":"row","index":-1,"active":true}]}),
        json!({"type":"setPatternCells","updates":[{"layer":"row","index":0.5,"active":true}]}),
        json!({"type":"setPatternCells","updates":[{"layer":"row","index":0,"active":true,"unknown":1}]}),
        json!({"type":"setPatternBeatsLength","length":2.1}),
        json!({"type":"restore","patternCells":[]}),
    ] {
        patch["op"] = op;
        assert!(
            serde_json::from_value::<LayerPatch>(patch.clone()).is_err(),
            "{patch}"
        );
    }
}
