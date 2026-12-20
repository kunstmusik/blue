use blue_data::project::{
    ChangeKind, OpcodeDefinition, ProjectDocument, ProjectOpcodePatch, ProjectOpcodeSnapshot,
    ProjectOpcodeStyle, ProjectOperation,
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
        exchange: Option<OpcodeExchange>,
    },
    Text {
        index: usize,
        code: Option<String>,
        comments: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpcodeExchange {
    xml: String,
    csound: String,
    invalid_xml: Vec<String>,
    invalid_csound: Vec<String>,
}

fn exercise_exchange(exchange: OpcodeExchange) -> Value {
    for invalid in exchange.invalid_xml {
        assert!(OpcodeDefinition::from_xml(&invalid).is_err());
    }
    for invalid in exchange.invalid_csound {
        assert!(OpcodeDefinition::parse_csound(&invalid).is_err());
    }
    let mut definitions = OpcodeDefinition::parse_csound(&exchange.csound).unwrap();
    definitions.push(OpcodeDefinition::from_xml(&exchange.xml).unwrap());
    let xml: Vec<_> = definitions.iter().map(OpcodeDefinition::to_xml).collect();
    for (definition, encoded) in definitions.iter().zip(&xml) {
        let reopened = OpcodeDefinition::from_xml(encoded).unwrap();
        assert_eq!(json!(reopened), json!(definition));
    }
    let source: Vec<_> = definitions.iter().map(OpcodeDefinition::source).collect();
    json!({ "definitions": definitions, "xml": xml, "source": source })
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
        let history = doc.history_state();
        let unchanged_order = || (0..state.opcodes.len()).map(Some).collect();
        let (result, expected_order, exchange) = match edit {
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
                None,
            ),
            ProjectOpcodeStep::Definition {
                mut edit,
                order,
                reject,
                exchange,
            } => {
                let exchange = exchange.map(exercise_exchange);
                if let Some(exchange) = &exchange {
                    edit["definitions"] = exchange["definitions"].clone();
                }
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
                (change, order.unwrap_or_else(unchanged_order), exchange)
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
        let mut step = snapshot(doc);
        if let Some(exchange) = exchange {
            let change = result.as_ref().unwrap();
            let committed = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(doc.project_opcode_state().unwrap().opcodes, state.opcodes);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(doc.project_opcode_state().unwrap().opcodes, next.opcodes);
            assert_eq!(snapshot(doc), step);
            step["exchange"] = exchange;
        }
        state = doc.project_opcode_state().unwrap();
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
