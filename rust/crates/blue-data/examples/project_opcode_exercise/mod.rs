use blue_data::project::{ChangeKind, ProjectDocument, ProjectOpcodePatch, ProjectOperation};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct ProjectOpcodeStep {
    index: usize,
    code: Option<String>,
    comments: Option<String>,
}

fn snapshot(doc: &ProjectDocument) -> Value {
    let mut opcodes = json!(doc.project_opcode_state().unwrap().opcodes);
    for opcode in opcodes.as_array_mut().unwrap() {
        opcode.as_object_mut().unwrap().remove("id");
    }
    json!({
        "opcodes": opcodes,
        "xml": doc.project().unwrap().save_xml(),
        "csd": super::compile_pair(doc, false, false, false),
    })
}

pub(super) fn exercise_project_opcodes(
    doc: &mut ProjectDocument,
    edits: Vec<ProjectOpcodeStep>,
    name: &str,
) -> Value {
    let initial = doc.project_opcode_state().unwrap();
    let ids: Vec<_> = initial
        .opcodes
        .into_iter()
        .map(|opcode| opcode.id)
        .collect();
    for (index, id) in ids.iter().enumerate() {
        assert!(!id.is_empty() && !ids[..index].contains(id));
    }
    let before = snapshot(doc);
    let mut steps = Vec::new();
    for ProjectOpcodeStep {
        index,
        code,
        comments,
    } in edits
    {
        let revision = doc.revision();
        let result = doc
            .submit(ProjectOperation::ProjectOpcode(ProjectOpcodePatch {
                document: initial.document.clone(),
                revision,
                id: ids[index].clone(),
                code,
                comments,
            }))
            .unwrap();
        if let Some(change) = &result {
            assert_eq!(change.kind, ChangeKind::ProjectOpcode);
        }
        let state = doc.project_opcode_state().unwrap();
        assert_eq!(state.document, initial.document);
        assert_eq!(state.revision, revision + u32::from(result.is_some()));
        assert!(state.opcodes.iter().map(|opcode| &opcode.id).eq(&ids));
        let mut step = snapshot(doc);
        step["changed"] = json!(result.is_some());
        steps.push(step);
    }
    let xml = steps.last().unwrap()["xml"].as_str().unwrap();
    assert_eq!(super::reload(doc, xml, name), json!([]));
    let state = doc.project_opcode_state().unwrap();
    assert_ne!(state.document, initial.document);
    assert!(state.opcodes.iter().all(|opcode| !ids.contains(&opcode.id)));
    json!({ "before": before, "steps": steps, "reopened": snapshot(doc) })
}
