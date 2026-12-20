use blue_data::project::{
    ChangeKind, ProjectDocument, ProjectOpcodePatch, ProjectOpcodeSnapshot, ProjectOpcodeStyle,
    ProjectOperation,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ProjectOpcodeStep {
    Definition {
        edit: Value,
        order: Option<Vec<Option<usize>>>,
        #[serde(default)]
        reject: bool,
    },
    Text {
        index: usize,
        code: Option<String>,
        comments: Option<String>,
    },
}

pub(super) fn opcode_list_snapshot(opcodes: &[ProjectOpcodeSnapshot], include_ids: bool) -> Value {
    let source: Vec<_> = opcodes
        .iter()
        .map(|opcode| {
            let style = match opcode.style {
                "CLASSIC" => ProjectOpcodeStyle::Classic,
                "MODERN" => ProjectOpcodeStyle::Modern,
                style => panic!("Unknown project UDO style {style}"),
            };
            ProjectOpcodeSnapshot::format_source(
                &opcode.name,
                style,
                &opcode.out_types,
                &opcode.inputs,
                &opcode.code,
            )
        })
        .collect();
    let mut opcodes = json!(opcodes);
    if !include_ids {
        for opcode in opcodes.as_array_mut().unwrap() {
            opcode.as_object_mut().unwrap().remove("id");
        }
    }
    json!({ "opcodes": opcodes, "source": source })
}

fn snapshot(doc: &ProjectDocument) -> Value {
    let state = doc.project_opcode_state().unwrap();
    let mut snapshot = opcode_list_snapshot(&state.opcodes, false);
    snapshot["xml"] = json!(doc.project().unwrap().save_xml());
    snapshot["csd"] = super::compile_pair(doc, false, false, false);
    snapshot
}

pub(super) fn exercise_project_opcodes(
    doc: &mut ProjectDocument,
    edits: Vec<ProjectOpcodeStep>,
    name: &str,
) -> Value {
    let initial = doc.project_opcode_state().unwrap();
    let mut known_ids: HashSet<_> = initial
        .opcodes
        .iter()
        .map(|opcode| opcode.id.clone())
        .collect();
    assert!(!known_ids.contains("") && known_ids.len() == initial.opcodes.len());
    let before = snapshot(doc);
    let mut steps = Vec::new();
    let mut state = initial.clone();
    for edit in edits {
        let revision = state.revision;
        let unchanged_order = || (0..state.opcodes.len()).map(Some).collect();
        let (result, expected_order) = match edit {
            ProjectOpcodeStep::Text {
                index,
                code,
                comments,
            } => (
                doc.submit(ProjectOperation::ProjectOpcode(ProjectOpcodePatch {
                    document: state.document.clone(),
                    revision,
                    id: state.opcodes[index].id.clone(),
                    code,
                    comments,
                }))
                .unwrap(),
                unchanged_order(),
            ),
            ProjectOpcodeStep::Definition {
                mut edit,
                order,
                reject,
            } => {
                for key in ["id", "after"] {
                    if let Some(index) = edit.get(key).and_then(Value::as_u64) {
                        edit[key] = json!(state.opcodes[usize::try_from(index).unwrap()].id);
                    }
                }
                let patch = serde_json::from_value(json!({
                    "document": state.document,
                    "revision": revision,
                    "edit": edit,
                }))
                .unwrap();
                let result = doc.submit(ProjectOperation::ProjectOpcodeDefinition(patch));
                let change = if reject {
                    assert!(
                        result.is_err(),
                        "{name}: invalid project UDO edit succeeded"
                    );
                    None
                } else {
                    result.unwrap()
                };
                (change, order.unwrap_or_else(unchanged_order))
            }
        };
        if let Some(change) = &result {
            assert_eq!(change.kind, ChangeKind::ProjectOpcode);
        }
        let next = doc.project_opcode_state().unwrap();
        assert_eq!(next.document, initial.document);
        assert_eq!(next.revision, revision + u32::from(result.is_some()));
        assert_eq!(next.opcodes.len(), expected_order.len());
        for (opcode, prior) in next.opcodes.iter().zip(expected_order) {
            if let Some(prior) = prior {
                assert_eq!(opcode.id, state.opcodes[prior].id);
            } else {
                assert!(!opcode.id.is_empty() && known_ids.insert(opcode.id.clone()));
            }
        }
        state = next;
        let mut step = snapshot(doc);
        step["changed"] = json!(result.is_some());
        steps.push(step);
    }
    let xml = steps.last().unwrap()["xml"].as_str().unwrap();
    assert_eq!(super::reload(doc, xml, name), json!([]));
    let state = doc.project_opcode_state().unwrap();
    assert_ne!(state.document, initial.document);
    assert!(
        state
            .opcodes
            .iter()
            .all(|opcode| !known_ids.contains(&opcode.id))
    );
    json!({ "before": before, "steps": steps, "reopened": snapshot(doc) })
}
