use blue_data::project::{
    ChangeKind, EditError, InstrumentEdit, ProjectDocument, ProjectEdit, ProjectOperation,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Deserialize)]
pub(super) struct ArrangementStep {
    op: Option<Value>,
    edit: Option<InstrumentEdit>,
    copy: Option<String>,
    remember: Option<String>,
    outcome: Option<String>,
}

fn snapshot(doc: &ProjectDocument, include_ids: bool) -> Value {
    let mut targets = json!(doc.instrument_targets());
    if !include_ids {
        for target in targets.as_array_mut().unwrap() {
            target.as_object_mut().unwrap().remove("id");
        }
    }
    json!({
        "targets": targets,
        "xml": doc.project().unwrap().save_xml(),
        "csd": super::compile_pair(doc, false, false, false),
    })
}

pub(super) fn exercise_arrangement(
    doc: &mut ProjectDocument,
    edits: Vec<ArrangementStep>,
    name: &str,
) -> Value {
    let mut ids: HashMap<_, _> = doc
        .instrument_targets()
        .into_iter()
        .map(|target| (target.arrangement_id, target.id))
        .collect();
    let before = snapshot(doc, false);
    let mut previous = before.clone();
    let mut last_operation = None;
    let mut steps = Vec::new();
    for ArrangementStep {
        op,
        edit,
        copy,
        remember,
        outcome,
    } in edits
    {
        let revision = doc.revision();
        let history = doc.history_state();
        let original = snapshot(doc, true);
        let outcome = if let Some(mut edit) = edit {
            edit.target = ids[&edit.target].clone();
            let operation = ProjectOperation::Text(doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(edit),
                    ..ProjectEdit::default()
                },
            ));
            let change = doc.submit(operation).unwrap().unwrap();
            assert!(matches!(
                change.kind,
                ChangeKind::Text {
                    instrument: true,
                    ..
                }
            ));
            let edited = snapshot(doc, true);
            let committed = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(snapshot(doc, true), original);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(snapshot(doc, true), edited);
            Some(String::from("text"))
        } else {
            let mut op = op.unwrap();
            for field in ["target", "insertAfter"] {
                if let Some(alias) = op[field].as_str() {
                    op[field] = json!(ids[alias]);
                }
            }
            if let Some(copy) = copy {
                op["clipboard"] = json!(doc.copy_instrument(&ids[&copy]).unwrap());
            }
            let operation = ProjectOperation::Arrangement(
                doc.arrangement_patch(serde_json::from_value(op.clone()).unwrap()),
            );
            let change = doc.submit(operation.clone()).unwrap();
            assert_eq!(change.is_some(), outcome.is_some(), "{name}: {op}");
            assert_eq!(doc.revision(), revision + u32::from(change.is_some()));
            if let Some(change) = change {
                assert_eq!(
                    doc.submit(operation.clone()).unwrap_err(),
                    EditError::StaleRevision
                );
                last_operation = Some(operation);
                let ChangeKind::Arrangement(result) = change.kind else {
                    panic!("Expected arrangement change");
                };
                assert_eq!(json!(result.action), json!(outcome));
                if let Some(alias) = remember {
                    assert!(ids.values().all(|id| id != &result.target));
                    ids.insert(alias, result.target.clone());
                } else {
                    assert_eq!(json!(result.target), op["target"]);
                }
                assert_eq!(
                    doc.instrument_targets()
                        .iter()
                        .any(|target| target.id == result.target),
                    op["type"] != "remove",
                );
                let edited = snapshot(doc, true);
                let committed = doc.history_state();
                let redo = doc.replay(&change.inverse).unwrap();
                assert_eq!(doc.history_state(), history);
                assert_eq!(snapshot(doc, true), original);
                doc.replay(&redo.inverse).unwrap();
                assert_eq!(doc.history_state(), committed);
                assert_eq!(snapshot(doc, true), edited);
            } else {
                assert_eq!(doc.history_state(), history);
                assert_eq!(snapshot(doc, true), original);
            }
            outcome
        };

        let next = snapshot(doc, false);
        assert_eq!(next["xml"] != previous["xml"], outcome.is_some(), "{name}");
        previous = next.clone();
        let mut current = next;
        current["outcome"] = json!(outcome);
        steps.push(current);
    }

    let diagnostics = super::reload(doc, previous["xml"].as_str().unwrap(), name);
    assert_eq!(
        doc.submit(last_operation.unwrap()).unwrap_err(),
        EditError::WrongDocument
    );
    assert!(
        doc.instrument_targets()
            .iter()
            .all(|target| ids.values().all(|id| id != &target.id))
    );
    let reopened = snapshot(doc, false);
    assert_eq!(reopened, previous);
    json!({ "before": before, "steps": steps, "reopened": reopened, "diagnostics": diagnostics })
}
