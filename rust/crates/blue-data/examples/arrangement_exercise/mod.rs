use super::project_opcode_exercise::opcode_list_snapshot;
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
    #[serde(default)]
    reject: bool,
    #[serde(rename = "opcodeOwner")]
    opcode_owner: Option<String>,
}

fn snapshot(doc: &ProjectDocument, include_ids: bool, include_opcodes: bool) -> Value {
    let targets = doc.instrument_targets();
    let mut serialized_targets = json!(targets);
    if !include_ids {
        for target in serialized_targets.as_array_mut().unwrap() {
            target.as_object_mut().unwrap().remove("id");
        }
    }
    let requires_host = targets.iter().any(|t| {
        t.enabled
            && matches!(
                t.kind,
                "blue.orchestra.PythonInstrument" | "blue.orchestra.JavaScriptInstrument"
            )
    });
    let mut state = json!({
        "targets": serialized_targets,
        "xml": doc.project().unwrap().save_xml(),
        "csd": super::compile_pair(doc, requires_host, false, false),
    });
    if include_opcodes {
        let project = doc.project_opcode_state().unwrap();
        let instruments: Vec<_> = targets
            .iter()
            .filter(|target| {
                matches!(
                    target.kind,
                    "blue.orchestra.GenericInstrument"
                        | "blue.orchestra.BlueSynthBuilder"
                        | "blue.orchestra.PythonInstrument"
                        | "blue.orchestra.JavaScriptInstrument"
                )
            })
            .map(|target| {
                let local = doc.instrument_opcode_state(&target.id).unwrap();
                let mut state = opcode_list_snapshot(&local.opcodes, include_ids);
                state["arrangementId"] = json!(target.arrangement_id);
                state
            })
            .collect();
        state["udoLists"] = json!({
            "project": opcode_list_snapshot(&project.opcodes, include_ids),
            "instruments": instruments,
        });
    }
    state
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
    let include_opcodes = edits
        .iter()
        .any(|step| step.op.as_ref().is_some_and(|op| op["type"] == "opcode"));
    let before = snapshot(doc, false, include_opcodes);
    let mut previous = before.clone();
    let mut last_operation = None;
    let mut steps = Vec::new();
    for ArrangementStep {
        op,
        edit,
        copy,
        remember,
        outcome,
        reject,
        opcode_owner,
    } in edits
    {
        let revision = doc.revision();
        let history = doc.history_state();
        let original = snapshot(doc, true, include_opcodes);
        let outcome = if let Some(mut edit) = edit {
            let identities = |doc: &ProjectDocument| {
                doc.instrument_targets()
                    .into_iter()
                    .map(|target| (target.arrangement_id, target.id))
                    .collect::<Vec<_>>()
            };
            let before_ids = identities(doc);
            edit.target = ids[&edit.target].clone();
            let operation = ProjectOperation::Text(doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(edit),
                    ..ProjectEdit::default()
                },
            ));
            let change = doc.submit(operation.clone()).unwrap().unwrap();
            assert_eq!(identities(doc), before_ids);
            last_operation = Some(operation);
            assert!(matches!(
                change.kind,
                ChangeKind::Text {
                    instrument: true,
                    ..
                }
            ));
            let edited = snapshot(doc, true, include_opcodes);
            let committed = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(identities(doc), before_ids);
            assert_eq!(doc.history_state(), history);
            assert_eq!(snapshot(doc, true, include_opcodes), original);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(identities(doc), before_ids);
            assert_eq!(doc.history_state(), committed);
            assert_eq!(snapshot(doc, true, include_opcodes), edited);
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
            if op["type"] == "opcode" {
                let owner = opcode_owner
                    .map(|alias| ids[&alias].as_str())
                    .unwrap_or_else(|| op["target"].as_str().unwrap());
                let state = doc.instrument_opcode_state(owner).unwrap();
                for field in ["id", "after"] {
                    if let Some(index) = op["edit"][field].as_u64() {
                        op["edit"][field] =
                            json!(state.opcodes[usize::try_from(index).unwrap()].id);
                    }
                }
            }
            let operation = ProjectOperation::Arrangement(
                doc.arrangement_patch(serde_json::from_value(op.clone()).unwrap()),
            );
            let submitted = doc.submit(operation.clone());
            let change = if reject {
                assert!(
                    submitted.is_err(),
                    "{name}: invalid arrangement edit succeeded: {op}"
                );
                None
            } else {
                submitted.unwrap()
            };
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
                let edited = snapshot(doc, true, include_opcodes);
                let committed = doc.history_state();
                let redo = doc.replay(&change.inverse).unwrap();
                assert_eq!(doc.history_state(), history);
                assert_eq!(snapshot(doc, true, include_opcodes), original);
                doc.replay(&redo.inverse).unwrap();
                assert_eq!(doc.history_state(), committed);
                assert_eq!(snapshot(doc, true, include_opcodes), edited);
            } else {
                assert_eq!(doc.history_state(), history);
                assert_eq!(snapshot(doc, true, include_opcodes), original);
            }
            outcome
        };

        let next = snapshot(doc, false, include_opcodes);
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
    let reopened = snapshot(doc, false, include_opcodes);
    assert_eq!(reopened, previous);
    json!({ "before": before, "steps": steps, "reopened": reopened, "diagnostics": diagnostics })
}
