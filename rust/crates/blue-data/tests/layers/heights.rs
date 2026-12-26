use super::*;
use blue_data::project::{LayerHeightUpdate, StructureEdit};
use serde_json::json;

fn heights(updates: &[(&ScoreLayerTarget, i64)]) -> LayerEdit {
    LayerEdit::SetHeights {
        updates: updates
            .iter()
            .map(|(row, height)| LayerHeightUpdate {
                target: row.id.clone(),
                height: *height,
            })
            .collect(),
    }
}

fn reset(rows: &[&ScoreLayerTarget]) -> LayerEdit {
    LayerEdit::ResetHeights {
        layers: rows.iter().map(|row| row.id.clone()).collect(),
    }
}

fn default(
    doc: &mut ProjectDocument,
    target: &str,
    index: i64,
) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Layer(
        doc.layer_patch(target.into(), LayerEdit::SetDefaultHeight { index }),
    ))
}

#[test]
fn mixed_batch_resolves_presets_by_row_and_restores_historical_representation() {
    let mut doc = load(&with_groups(&format!("{TRACK}{END_TRACK}")).replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1" heightIndex="40" customHeight="55">"#,
    ));
    let rows = doc.score_layer_targets();
    let (sound, track) = (&rows[0], &rows[2]);
    let clean = doc.history_state();
    let before = save(&doc);
    let csd = doc.to_csd().unwrap();
    let edit = heights(&[(sound, 220), (track, 220)]);
    assert_eq!(edit.label(), "Set Layer Heights");
    let set = submit(&mut doc, track, edit.clone());
    assert_eq!(doc.revision(), 1);
    assert_eq!(set.inverse.live_edit(), Some(LiveEdit::Stored));
    let saved = save(&doc);
    assert!(saved.contains(r#"heightIndex="8" customHeight="220""#));
    assert!(saved.contains(r#"heightIndex="9" uniqueId="mixed""#));
    assert_eq!(save(&load(&saved)), saved);
    assert_eq!(doc.to_csd().unwrap(), csd);

    let changed = doc.score_layer_targets();
    let cleared = submit(&mut doc, sound, reset(&[sound, track]));
    let defaults = doc.score_layer_targets();
    assert_eq!((defaults[0].height, defaults[2].height), (22, 66));
    assert_eq!(defaults[1], rows[1]);
    let redo_reset = doc.replay(&cleared.inverse).unwrap();
    assert_eq!(doc.score_layer_targets(), changed);
    let revision = doc.revision();
    assert!(doc.submit(operation(&doc, sound, edit)).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    let undo_reset = doc.replay(&redo_reset.inverse).unwrap();
    doc.replay(&undo_reset.inverse).unwrap();
    doc.replay(&set.inverse).unwrap();
    assert_eq!(doc.history_state(), clean);
    assert_eq!(doc.score_layer_targets(), rows);
    assert_eq!(save(&doc), before);
}

#[test]
fn bad_final_height_target_or_scope_preserves_redo_and_revision() {
    let mut doc = load(&with_groups(&format!("{TRACK}{END_TRACK}{PATTERN}")));
    let rows = doc.score_layer_targets();
    let [sound, inner, track, pattern] = rows.as_slice() else {
        panic!()
    };
    let first = submit(&mut doc, sound, heights(&[(sound, 198), (track, 660)]));
    let after = doc.score_layer_targets();
    assert_eq!((after[0].height, after[2].height), (198, 660));
    let redo = doc.replay(&first.inverse).unwrap();
    let mut missing = track.clone();
    missing.id = format!("layer:{}", doc.score_targets()[0].id);
    let before = (save(&doc), doc.revision(), doc.history_state());
    for (edit, error) in [
        (
            heights(&[(sound, 44), (track, 21)]),
            EditError::InvalidLayerHeight,
        ),
        (
            heights(&[(sound, 44), (track, 661)]),
            EditError::InvalidLayerHeight,
        ),
        (
            heights(&[(sound, 44), (pattern, 22)]),
            EditError::FixedLayerHeight,
        ),
        (
            heights(&[(sound, 44), (&missing, 22)]),
            EditError::MissingLayerTarget,
        ),
        (
            heights(&[(sound, 44), (inner, 22)]),
            EditError::InvalidLayerTarget,
        ),
        (
            heights(&[(sound, 44), (sound, 22)]),
            EditError::InvalidLayerTarget,
        ),
        (reset(&[sound, pattern]), EditError::FixedLayerHeight),
        (reset(&[track]), EditError::InvalidLayerTarget),
        (heights(&[]), EditError::InvalidLayerTarget),
    ] {
        assert_eq!(doc.submit(operation(&doc, sound, edit)).unwrap_err(), error);
        assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
    }
    let replay = doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.score_layer_targets(), after);
    let abandoned = doc.replay(&replay.inverse).unwrap();
    submit(&mut doc, sound, heights(&[(sound, 22), (track, 55)]));
    assert_eq!(
        doc.replay(&abandoned.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn defaults_change_future_rows_only_and_allow_explicit_apply_in_nested_owner() {
    let mut doc = load(
        &with_groups(&format!("{TRACK}{END_TRACK}{PATTERN}")).replace(
            r#"<soundLayer name="Inner">"#,
            r#"<defaultHeightIndex>40</defaultHeightIndex><soundLayer name="Inner">"#,
        ),
    );
    let groups = doc.keyed_score_timeline();
    let root = groups[0].key.to_opaque_id();
    let track = groups[1].key.to_opaque_id();
    let pattern = groups[2].key.to_opaque_id();
    let nested = groups[0].layers[0].objects[1].key.to_opaque_id();
    let before = save(&doc);
    for (owner, index, error) in [
        (&root, 9, EditError::InvalidLayerHeightIndex),
        (&nested, -1, EditError::InvalidLayerHeightIndex),
        (&track, 10, EditError::InvalidTrackHeightIndex),
        (&pattern, 0, EditError::FixedLayerHeight),
        (
            &groups[0].layers[0].objects[0].key.to_opaque_id(),
            1,
            EditError::InvalidGroupTarget,
        ),
    ] {
        assert_eq!(default(&mut doc, owner, index).unwrap_err(), error);
    }
    assert_eq!(doc.revision(), 0);
    let changed = default(&mut doc, &nested, 8).unwrap().unwrap();
    assert_eq!(changed.inverse.live_edit(), Some(LiveEdit::Stored));
    assert!(default(&mut doc, &nested, 8).unwrap().is_none());
    let add = ProjectOperation::Structure(doc.structure_patch(StructureEdit::AddLayer {
        group: nested.clone(),
        index: 1,
    }));
    let added = doc.submit(add).unwrap().unwrap();
    let rows = doc.score_layer_targets();
    assert_eq!((rows[1].height, rows[2].height), (22, 198));
    assert_eq!(rows[1].default_height, Some(198));
    let applied = submit(&mut doc, &rows[1], reset(&[&rows[1], &rows[2]]));
    assert_eq!(doc.score_layer_targets()[1].height, 198);
    assert_eq!(save(&load(&save(&doc))), save(&doc));
    doc.replay(&applied.inverse).unwrap();
    doc.replay(&added.inverse).unwrap();
    let redo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.keyed_score_timeline(), groups);
    doc.replay(&redo.inverse).unwrap();
    default(&mut doc, &root, 6).unwrap().unwrap();
    default(&mut doc, &track, 9).unwrap().unwrap();
    let rows = doc.score_layer_targets();
    assert_eq!(
        (rows[0].default_height, rows[2].default_height),
        (Some(154), Some(220))
    );
}

#[test]
fn strict_batch_wire_requires_named_integer_updates_and_no_private_payloads() {
    let doc = load(XML);
    let row = &doc.score_layer_targets()[0];
    let patch = doc.layer_patch(row.id.clone(), heights(&[(row, 22)]));
    let mut payload = json!(patch);
    assert_eq!(
        serde_json::from_value::<LayerPatch>(payload.clone()).unwrap(),
        patch
    );
    for op in [
        json!({"type":"setHeights","updates":[[row.id,44]]}),
        json!({"type":"setHeights","updates":[{"target":row.id,"height":44.5}]}),
        json!({"type":"setHeights","updates":[{"target":row.id,"height":44,"index":1}]}),
        json!({"type":"resetHeights","layers":[row.id],"index":1}),
        json!({"type":"setDefaultHeight","index":2.5}),
        json!({"type":"restore","heights":[]}),
    ] {
        payload["op"] = op;
        assert!(
            serde_json::from_value::<LayerPatch>(payload.clone()).is_err(),
            "{payload}"
        );
    }
}
