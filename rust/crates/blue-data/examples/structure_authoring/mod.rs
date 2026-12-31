use blue_data::project::{
    KeyedTimelineGroup, KeyedTimelineLayer, ProjectDocument, ProjectEdit, ProjectOperation,
    StructurePatch,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
pub(super) struct AuthoringStep {
    name: String,
    op: Map<String, Value>,
    reject: bool,
}

fn layer<'a>(groups: &'a [KeyedTimelineGroup], path: &[Value]) -> &'a KeyedTimelineLayer {
    let slot = |index: &Value| index.as_u64().unwrap() as usize;
    let mut row = &groups[slot(&path[0])].layers[slot(&path[1])];
    for pair in path[2..].chunks_exact(2) {
        row = &row.objects[slot(&pair[0])].layers[slot(&pair[1])];
    }
    row
}

pub(super) fn exercise_authoring(
    doc: &mut ProjectDocument,
    steps: Vec<AuthoringStep>,
    name: &str,
) -> Value {
    let mut snapshots = Map::new();
    snapshots.insert("before".into(), super::structure_snapshot(doc));
    for AuthoringStep {
        name: stage,
        mut op,
        reject,
    } in steps
    {
        let before = super::structure_snapshot(doc);
        let timeline = doc.keyed_score_timeline();
        if let Some(index) = op.get("group") {
            let key = if let Some(path) = index.as_array() {
                let (slot, parent) = path.split_last().unwrap();
                layer(&timeline, parent).objects[slot.as_u64().unwrap() as usize]
                    .key
                    .to_opaque_id()
            } else {
                timeline[index.as_u64().unwrap() as usize]
                    .key
                    .to_opaque_id()
            };
            op.insert("group".into(), json!(key));
        }
        if let Some(paths) = op.get_mut("layers") {
            for path in paths.as_array_mut().unwrap() {
                let row = layer(&timeline, path.as_array().unwrap());
                *path = json!(row.key.to_opaque_id());
            }
        }
        if let Some(path) = op.get("layer") {
            let row = layer(&timeline, path.as_array().unwrap());
            op.insert("layer".into(), json!(row.key.to_opaque_id()));
        }
        if let Some(path) = op.get("target") {
            let (index, parent) = path.as_array().unwrap().split_last().unwrap();
            let row = layer(&timeline, parent);
            let object = &row.objects[index.as_u64().unwrap() as usize];
            let target = object
                .target
                .clone()
                .unwrap_or_else(|| object.key.to_opaque_id());
            op.insert("target".into(), json!(target));
        }
        let authority = doc.patch(None, ProjectEdit::default());
        let patch = serde_json::from_value::<StructurePatch>(json!({
            "document": authority.document,
            "revision": authority.revision,
            "op": op,
        }))
        .unwrap();
        let operation = ProjectOperation::Structure(patch);
        let before_state = doc.history_state();
        let changed = doc.submit(operation.clone());
        if reject {
            assert!(changed.is_err(), "{name} {stage}: expected rejection");
            assert_eq!(doc.revision(), authority.revision, "{name} {stage}");
            assert_eq!(doc.history_state(), before_state, "{name} {stage}");
            assert_eq!(super::structure_snapshot(doc), before, "{name} {stage}");
        } else {
            let change = changed.unwrap().unwrap();
            let after = super::structure_snapshot(doc);
            let after_timeline = doc.keyed_score_timeline();
            let after_state = doc.history_state();
            assert_eq!(doc.revision(), authority.revision + 1, "{name} {stage}");
            assert!(doc.submit(operation).is_err(), "{name} {stage}: stale op");
            assert_eq!(doc.revision(), authority.revision + 1, "{name} {stage}");
            assert_eq!(super::structure_snapshot(doc), after, "{name} {stage}");
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), before_state, "{name} {stage}");
            assert_eq!(doc.keyed_score_timeline(), timeline, "{name} {stage}");
            assert_eq!(super::structure_snapshot(doc), before, "{name} {stage}");
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), after_state, "{name} {stage}");
            assert_eq!(doc.keyed_score_timeline(), after_timeline, "{name} {stage}");
            assert_eq!(super::structure_snapshot(doc), after, "{name} {stage}");
        }
        snapshots.insert(stage, super::structure_snapshot(doc));
    }
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(super::reload(doc, &saved, name), json!([]));
    snapshots.insert("reopened".into(), super::structure_snapshot(doc));
    json!(snapshots)
}
