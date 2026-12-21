use blue_data::project::{
    ChangeKind, EditError, HostReply, HostRequest, ObjectPropertiesKind, ProjectDocument,
    ProjectOperation, ScoreScriptLanguage, SoundObjectContent, SoundObjectEdit, SoundObjectPatch,
    StructureChange, StructureEdit,
};
use serde_json::json;

const PROJECT: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "scripts.blue", "scripts");
    assert!(report.ok, "{report:?}");
    document
}

fn saved(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn create(doc: &mut ProjectDocument, language: ScoreScriptLanguage) -> String {
    let layer = doc.editable_score_layers()[0].id.clone();
    let op = match language {
        ScoreScriptLanguage::Python => StructureEdit::CreatePythonObject { layer, start: 1. },
        ScoreScriptLanguage::JavaScript => {
            StructureEdit::CreateJavaScriptObject { layer, start: 2. }
        }
        ScoreScriptLanguage::Clojure => panic!("Clojure is an existing-object editor"),
    };
    let change = doc
        .submit(ProjectOperation::Structure(doc.structure_patch(op)))
        .unwrap()
        .unwrap();
    let ChangeKind::Structure(StructureChange::Added { target }) = change.kind else {
        panic!("expected a placement");
    };
    assert_eq!(
        doc.structure_placement_key(&target).unwrap().to_opaque_id(),
        target
    );
    target
}

fn patch(
    doc: &ProjectDocument,
    target: &str,
    language: ScoreScriptLanguage,
    text: &str,
    on_load: bool,
) -> SoundObjectPatch {
    doc.sound_object_patch(
        target.into(),
        SoundObjectEdit::SetContent {
            content: SoundObjectContent::Script {
                language,
                text: text.into(),
                on_load_processable: on_load,
            },
        },
    )
}

#[test]
fn script_creation_and_text_flag_edit_resume_the_same_history_and_target() {
    let mut doc = load(PROJECT);
    let python = create(&mut doc, ScoreScriptLanguage::Python);
    let js = create(&mut doc, ScoreScriptLanguage::JavaScript);
    let python_default = doc.sound_object_content(&python).unwrap();
    let js_default = doc.sound_object_content(&js).unwrap();
    assert_eq!(
        python_default,
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::Python,
            text: "score = \"i1 0 2 3 4 5\"".into(),
            on_load_processable: false,
        }
    );
    assert_eq!(
        js_default,
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::JavaScript,
            text: "score = \"i1 0 2 3 4 5\";".into(),
            on_load_processable: false,
        }
    );
    let source = "\t# & <annotation>\r\nscore = \"i1 0 1\"\n";
    let before = saved(&doc);
    let clean = doc.history_state();
    let command = patch(&doc, &python, ScoreScriptLanguage::Python, source, true);
    let new_content = match &command.op {
        SoundObjectEdit::SetContent { content } => content.clone(),
        _ => unreachable!(),
    };
    let change = doc
        .submit(ProjectOperation::SoundObject(command.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::SoundObject);
    assert_eq!(doc.sound_object_content(&python).unwrap(), new_content);
    assert_eq!(doc.sound_object_content(&js).unwrap(), js_default);
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(command))
            .unwrap_err(),
        EditError::StaleRevision
    );
    let edited = saved(&doc);
    assert!(!edited.contains(&python));

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), clean);
    assert_eq!(saved(&doc), before);
    let wrong_kind = patch(
        &doc,
        &python,
        ScoreScriptLanguage::JavaScript,
        "score = '';",
        true,
    );
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(wrong_kind))
            .unwrap_err(),
        EditError::UnsupportedSoundObjectContent
    );
    let invalid_text = patch(&doc, &python, ScoreScriptLanguage::Python, "\0", true);
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(invalid_text))
            .unwrap_err(),
        EditError::InvalidProjectText
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(saved(&doc), edited);
    let loaded = load(&edited);
    let key = loaded
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == ObjectPropertiesKind::PythonObject)
        .unwrap()
        .id;
    assert_ne!(key, python);
    assert_eq!(loaded.sound_object_content(&key).unwrap(), new_content);
}

#[test]
fn clojure_remains_editable_and_only_explicit_compilation_reaches_the_existing_host() {
    let clojure = r#"<soundObject type="blue.clojure.soundObject.ClojureObject" onLoadProcessable="false"><name>Script</name><clojureCode>(def score "i1 0 1")</clojureCode></soundObject>"#;
    let mut doc = load(&PROJECT.replace(
        "      </soundLayer>\n    </soundObject>",
        &format!("{clojure}</soundLayer>\n    </soundObject>"),
    ));
    let target = doc
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == ObjectPropertiesKind::ClojureObject)
        .unwrap()
        .id;
    let code = "(def score \"i1 0 1 700\")";
    let command = patch(&doc, &target, ScoreScriptLanguage::Clojure, code, true);
    doc.submit(ProjectOperation::SoundObject(command))
        .unwrap()
        .unwrap();
    assert!(saved(&doc).contains("onLoadProcessable=\"true\""));
    assert!(
        doc.test_score_object(&target)
            .unwrap_err()
            .message
            .contains("requires an external score runtime")
    );
    assert!(
        doc.to_csd()
            .unwrap_err()
            .message
            .contains("requires an external score runtime")
    );

    let mut calls = vec![];
    let mut host = |request| {
        let HostRequest::Script {
            language,
            code,
            phase,
            command,
            ..
        } = request
        else {
            panic!("expected Script from the explicit compiler");
        };
        assert_eq!(language, "clojure");
        assert_eq!(code, "(def score \"i1 0 1 700\")");
        assert!(command.is_none());
        calls.push(phase.clone());
        Ok(HostReply::Text {
            text: if phase == "score" {
                "i1 0 1 700".into()
            } else {
                String::new()
            },
        })
    };
    let csd = doc.compile_with_host(false, &mut host).unwrap();
    assert!(csd.contains("\t700"));
    assert_eq!(calls, ["onLoad", "score"]);
}

#[test]
fn script_wire_only_accepts_known_language_and_named_fields() {
    let mut doc = load(PROJECT);
    let target = create(&mut doc, ScoreScriptLanguage::JavaScript);
    let original = patch(&doc, &target, ScoreScriptLanguage::JavaScript, "", true);
    let wire = serde_json::to_value(&original).unwrap();
    assert_eq!(wire["op"]["content"]["language"], "javaScript");
    assert_eq!(
        serde_json::from_value::<SoundObjectPatch>(wire.clone()).unwrap(),
        original
    );
    for (field, value) in [
        ("language", json!({"javaScript": null})),
        ("language", json!("external")),
        ("onLoadProcessable", json!("true")),
    ] {
        let mut candidate = wire.clone();
        candidate["op"]["content"][field] = value;
        assert!(serde_json::from_value::<SoundObjectPatch>(candidate).is_err());
    }
}
