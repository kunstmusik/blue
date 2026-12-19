use blue_data::project::{ChangeKind, EditError, ProjectDocument, ProjectOperation};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct MixerStep {
    op: Value,
    changed: bool,
    #[serde(default)]
    rejected: bool,
}

fn snapshot(doc: &ProjectDocument) -> Value {
    json!({
        "state": doc.mixer_snapshot(),
        "xml": doc.project().unwrap().save_xml(),
        "csd": super::compile_pair(doc, false, false, false),
    })
}

fn channels(snapshot: &Value) -> &[Value] {
    snapshot["state"]["channels"].as_array().unwrap()
}

fn ids(snapshot: &Value) -> Vec<String> {
    channels(snapshot)
        .iter()
        .flat_map(|channel| {
            ["pre", "post"]
                .into_iter()
                .flat_map(|tap| channel[tap].as_array().unwrap())
        })
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

fn comparable_snapshot(mut snapshot: Value) -> Value {
    let state = snapshot["state"].as_object_mut().unwrap();
    state.retain(|field, _| matches!(field.as_str(), "enabled" | "channels"));
    for channel in state.get_mut("channels").unwrap().as_array_mut().unwrap() {
        channel
            .as_object_mut()
            .unwrap()
            .retain(|field, _| matches!(field.as_str(), "kind" | "name" | "pre" | "post"));
        for tap in ["pre", "post"] {
            for entry in channel[tap].as_array_mut().unwrap() {
                entry
                    .as_object_mut()
                    .unwrap()
                    .retain(|field, _| matches!(field.as_str(), "kind" | "name" | "enabled"));
            }
        }
    }
    snapshot
}

pub(super) fn exercise_mixer(
    doc: &mut ProjectDocument,
    edits: Vec<MixerStep>,
    name: &str,
) -> Value {
    let before = snapshot(doc);
    let initial_ids = ids(&before);
    let master = channels(&before)
        .iter()
        .find(|channel| channel["kind"] == "master")
        .unwrap();
    let source = channels(&before)
        .iter()
        .find(|channel| channel["name"] == "1")
        .unwrap();
    let targets = json!({
        "first": master["pre"][0]["id"],
        "second": master["post"][0]["id"],
        "send": source["pre"][1]["id"],
    });
    let mut previous = before.clone();
    let mut last_operation = None;
    let mut steps = Vec::new();
    for MixerStep {
        mut op,
        changed,
        rejected,
    } in edits
    {
        if let Some(alias) = op["target"].as_str() {
            op["target"] = targets[alias].clone();
        }
        let history = doc.history_state();
        let revision = doc.revision();
        let operation =
            ProjectOperation::Mixer(doc.mixer_patch(serde_json::from_value(op.clone()).unwrap()));
        let result = doc.submit(operation.clone());
        let current = snapshot(doc);
        assert_eq!(doc.revision(), revision + u32::from(changed), "{op}");
        assert_eq!(current["xml"] != previous["xml"], changed, "{op}");
        if rejected {
            let error = match op["type"].as_str().unwrap() {
                "moveEntry" => EditError::MixerEntryIndex,
                "removeEntry" => EditError::MissingMixerEntryTarget,
                _ => panic!("Unexpected rejected mixer operation: {op}"),
            };
            assert_eq!(result.unwrap_err(), error, "{name}: {op}");
        } else if let Some(change) = result.unwrap() {
            assert!(changed && matches!(change.kind, ChangeKind::Mixer));
            let committed = doc.history_state();
            assert_ne!(history, committed);
            assert_eq!(
                doc.submit(operation.clone()).unwrap_err(),
                EditError::StaleRevision,
            );
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(snapshot(doc), previous);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(snapshot(doc), current);
            last_operation = Some(operation);
        } else {
            assert!(!changed, "{name}: {op}");
        }
        if !changed {
            assert_eq!(doc.history_state(), history);
            assert_eq!(current, previous);
        }

        previous = current.clone();
        let mut current = comparable_snapshot(current);
        current["changed"] = json!(changed);
        steps.push(current);
    }

    let diagnostics = super::reload(doc, previous["xml"].as_str().unwrap(), name);
    assert_eq!(
        doc.submit(last_operation.unwrap()).unwrap_err(),
        EditError::WrongDocument,
    );
    let reopened = snapshot(doc);
    assert!(ids(&reopened).iter().all(|id| !initial_ids.contains(id)));
    let reopened = comparable_snapshot(reopened);
    assert_eq!(reopened, comparable_snapshot(previous));
    json!({
        "before": comparable_snapshot(before),
        "steps": steps,
        "reopened": reopened,
        "diagnostics": diagnostics,
    })
}
