use blue_data::project::{
    BlueLiveEdit, BlueLiveNote, BlueLiveSlot, BlueLiveTrigger, ChangeKind, EditError,
    ProjectDocument, ProjectOperation, UndoRecord,
};

const FIXTURE: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "live.blue", "live");
    assert!(report.ok, "{report:?}");
    doc
}

fn slot(column: usize, row: usize) -> BlueLiveSlot {
    BlueLiveSlot { column, row }
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn edit(doc: &mut ProjectDocument, value: BlueLiveEdit) -> UndoRecord {
    let command = ProjectOperation::BlueLive(doc.blue_live_patch(value));
    let changed = doc.submit(command.clone()).unwrap().unwrap();
    assert_eq!(changed.kind, ChangeKind::BlueLive);
    assert_eq!(doc.submit(command).unwrap_err(), EditError::StaleRevision);
    changed.inverse
}

#[test]
fn blue_live_edits_round_trip_and_restore_exact_cells_sets_and_order() {
    use BlueLiveEdit::*;
    let mut doc = load(FIXTURE);
    let baseline = save(&doc);
    let score = doc.to_csd().unwrap();
    let saved_state = doc.history_state();
    let mut history = vec![];

    history.push((save(&doc), edit(&mut doc, Create { slot: slot(0, 0) })));
    let id = doc.blue_live().unwrap().cells[0].id.clone();
    let changes = [
        SetScoreText {
            id: id.clone(),
            text: "i1 0 1 330 0.2\n".into(),
        },
        Copy {
            id: id.clone(),
            slot: slot(0, 1),
        },
        InsertColumn { index: 0 },
        InsertRow { index: 0 },
        Move {
            id: id.clone(),
            slot: slot(0, 0),
        },
        SetEnabled {
            id: id.clone(),
            enabled: true,
        },
        SaveSet {
            name: "First & best".into(),
        },
        SetEnabled {
            id: id.clone(),
            enabled: false,
        },
        SaveSet {
            name: "Silent".into(),
        },
        MoveSet { from: 1, to: 0 },
        ApplySet { index: 1 },
        RemoveSet { index: 0 },
        RemoveColumn { index: 1 },
        RemoveRow { index: 1 },
        SetTempo { tempo: 120 },
        SetRepeat { repeat: 8 },
        SetRepeatEnabled { enabled: true },
        SetLiveCode {
            text: "  ; keep this code verbatim\n".into(),
        },
    ];
    for operation in changes {
        history.push((save(&doc), edit(&mut doc, operation)));
    }
    let authored = save(&doc);
    let state = doc.blue_live().unwrap();
    assert_eq!(state.cells.len(), 1);
    assert_eq!(state.cells[0].id, id);
    assert_eq!(state.cells[0].slot, slot(0, 0));
    assert!(state.cells[0].enabled);
    assert_eq!(state.sets[0].ids, vec![id]);
    assert_eq!(save(&load(&authored)), authored);
    assert_eq!(doc.to_csd().unwrap(), score);
    assert_ne!(doc.history_state(), saved_state);

    let mut redo = vec![];
    for (expected, action) in history.into_iter().rev() {
        redo.push(doc.replay(&action).unwrap().inverse);
        assert_eq!(save(&doc), expected);
    }
    assert_eq!(save(&doc), baseline);
    assert_eq!(doc.history_state(), saved_state);
    for action in redo.into_iter().rev() {
        assert_eq!(doc.replay(&action).unwrap().kind, ChangeKind::BlueLive);
    }
    assert_eq!(save(&doc), authored);
}

#[test]
fn abandoned_ids_are_not_reused_and_rejected_edits_leave_redo_available() {
    use BlueLiveEdit::*;
    let mut doc = load(FIXTURE);
    let undo = edit(&mut doc, Create { slot: slot(0, 0) });
    let abandoned = doc.blue_live().unwrap().cells[0].id.clone();
    let redo = doc.replay(&undo).unwrap().inverse;
    let before = doc.revision();
    for invalid in [
        SetRepeat { repeat: 0 },
        InsertColumn { index: usize::MAX },
        SetScoreText {
            id: abandoned.clone(),
            text: "i1 0 2".into(),
        },
    ] {
        assert!(
            doc.submit(ProjectOperation::BlueLive(doc.blue_live_patch(invalid)))
                .is_err()
        );
        assert_eq!(doc.revision(), before);
    }
    let noop = SetTempo {
        tempo: doc.blue_live().unwrap().tempo,
    };
    assert!(
        doc.submit(ProjectOperation::BlueLive(doc.blue_live_patch(noop)))
            .unwrap()
            .is_none()
    );
    let undo = doc.replay(&redo).unwrap().inverse;
    assert_eq!(doc.blue_live().unwrap().cells[0].id, abandoned);
    doc.replay(&undo).unwrap();
    edit(&mut doc, Create { slot: slot(0, 0) });
    assert_ne!(doc.blue_live().unwrap().cells[0].id, abandoned);
}

#[test]
fn removing_a_loaded_cell_cannot_recycle_its_persistent_id() {
    use BlueLiveEdit::*;
    let mut seed = load(FIXTURE);
    edit(&mut seed, Create { slot: slot(0, 0) });
    let original = seed.blue_live().unwrap().cells[0].id.clone();
    let xml = save(&seed);

    let mut doc = load(&xml);
    edit(
        &mut doc,
        Clear {
            id: original.clone(),
        },
    );
    edit(&mut doc, Create { slot: slot(0, 0) });
    assert_ne!(doc.blue_live().unwrap().cells[0].id, original);
}

fn authored_xml() -> String {
    FIXTURE.replace("</blueData>", r#"
    <liveData><tempo>120</tempo><liveObjectBins columns="1" rows="3"><bin>
      <liveObject uniqueId="selected">
        <enabled>false</enabled>
        <soundObject type="blue.soundObject.GenericScore">
          <name>Selected fixed score</name><startTime type="BEATS"><csoundBeats>2</csoundBeats></startTime>
          <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
          <timeBehavior>0</timeBehavior><score>i1.06 1 2 330 0.2
i1.06 + . . .</score>
        </soundObject>
      </liveObject>
      <liveObject uniqueId="enabled">
        <enabled>true</enabled>
        <soundObject type="blue.soundObject.GenericScore">
          <name>Enabled fixed score</name><score>i1 0.25 -1.19 440 0.125</score>
        </soundObject>
      </liveObject>
      <liveObject uniqueId="unsupported">
        <enabled>true</enabled>
        <soundObject type="blue.soundObject.Comment"><name>Retained Comment</name><commentText>Kept</commentText></soundObject>
      </liveObject>
    </bin></liveObjectBins></liveData></blueData>"#)
}

#[test]
fn trigger_scales_and_keeps_order_and_rejects_a_whole_batch_on_bad_content() {
    let mut doc = load(&authored_xml());
    let revision = doc.revision();
    let xml = save(&doc);
    let batch = doc
        .prepare_blue_live_trigger(BlueLiveTrigger::Selected("selected".into()))
        .unwrap();
    assert_eq!(batch.document, doc.document_id());
    assert_eq!(batch.revision, revision);
    assert_eq!(
        batch.notes,
        [1.5, 2.5].map(|onset_seconds| BlueLiveNote {
            instrument: 1.06,
            onset_seconds,
            duration_seconds: 1.,
            pfields: vec![330., 0.2],
        })
    );
    let error = doc
        .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
        .unwrap_err();
    assert!(error.message.contains("unsupported"));
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), xml);

    edit(
        &mut doc,
        BlueLiveEdit::SetEnabled {
            id: "unsupported".into(),
            enabled: false,
        },
    );
    let batch = doc
        .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
        .unwrap();
    assert_eq!(
        batch.notes,
        vec![BlueLiveNote {
            instrument: 1.,
            onset_seconds: 0.125,
            duration_seconds: -0.595,
            pfields: vec![440., 0.125],
        }]
    );
    assert!(
        doc.blue_live()
            .unwrap()
            .cells
            .iter()
            .any(|cell| cell.kind == "blue.soundObject.Comment")
    );
    edit(
        &mut doc,
        BlueLiveEdit::SetScoreText {
            id: "enabled".into(),
            text: "i1 0 1 440 0.2\ni9 0 1 440 0.2".into(),
        },
    );
    assert!(
        doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap_err()
            .message
            .contains("fixed instrument")
    );
    edit(
        &mut doc,
        BlueLiveEdit::SetScoreText {
            id: "enabled".into(),
            text: "i1 0 1 440 0.2\n".repeat(65),
        },
    );
    assert!(
        doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap_err()
            .message
            .contains("64 notes")
    );
}

#[test]
fn paste_preserves_a_detached_score_and_resets_performance_flags() {
    let mut doc = load(&authored_xml());
    let xml = doc.copy_blue_live_score("enabled").unwrap();
    edit(
        &mut doc,
        BlueLiveEdit::Clear {
            id: "enabled".into(),
        },
    );
    edit(
        &mut doc,
        BlueLiveEdit::Paste {
            xml,
            slot: slot(0, 1),
        },
    );
    let copy = &doc.blue_live().unwrap().cells[1];
    assert_ne!(copy.id, "enabled");
    assert!(!copy.enabled);
    assert_eq!(copy.score_text.as_deref(), Some("i1 0.25 -1.19 440 0.125"));
}

#[test]
fn empty_enabled_legacy_cell_does_not_submit_notes() {
    let xml = FIXTURE.replace("</blueData>", r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="empty"><enabled>true</enabled></liveObject></bin></liveObjectBins></liveData></blueData>"#);
    assert!(
        load(&xml)
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap()
            .notes
            .is_empty()
    );
}

#[test]
fn typed_live_families_persist_without_changing_trigger_admission() {
    use blue_data::project::BlueLiveSoundType;
    let mut doc = load(FIXTURE);
    let mut earlier = None;
    for kind in BlueLiveSoundType::ALL {
        let inverse = edit(
            &mut doc,
            BlueLiveEdit::CreateSoundObject {
                slot: slot(0, 0),
                object_type: kind,
                expected_id: earlier.clone(),
            },
        );
        let state = doc.blue_live().unwrap();
        let cell = &state.cells[0];
        assert_eq!(BlueLiveSoundType::from_kind(&cell.kind), Some(kind));
        assert_ne!(Some(&cell.id), earlier.as_ref());
        assert!(!cell.enabled);
        let xml = save(&doc);
        assert_eq!(save(&load(&xml)), xml);
        let detached = doc.blue_live_object_xml(&cell.id).unwrap();
        assert!(detached.starts_with("<soundObject"), "{detached}");
        assert!(doc.validate_blue_live_clipboard(&detached).is_ok());
        if kind != BlueLiveSoundType::GenericScore {
            assert!(
                doc.prepare_blue_live_trigger(BlueLiveTrigger::Selected(cell.id.clone()))
                    .is_err()
            );
        }
        let redo = doc.replay(&inverse).unwrap();
        assert_eq!(
            doc.blue_live()
                .unwrap()
                .cells
                .first()
                .map(|cell| cell.id.clone()),
            earlier
        );
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), xml);
        earlier = Some(cell.id.clone());
    }
}

#[test]
fn score_live_score_exchange_uses_new_keys_and_rejects_stale_replacement() {
    use blue_data::project::SelectionEdit;
    let mut doc = load(FIXTURE);
    let group = &doc.keyed_score_timeline()[0];
    let layer = group.layers[0].key.to_opaque_id();
    let original = group.layers[0].objects[0].key.to_opaque_id();
    let clipboard = doc.copy_score_selection(&[original]).unwrap();
    let xml = clipboard.entries[0].xml.clone();
    edit(
        &mut doc,
        BlueLiveEdit::ReplaceFromXml {
            xml: xml.clone(),
            slot: slot(0, 0),
            expected_id: None,
        },
    );
    let first = doc.blue_live().unwrap().cells[0].id.clone();
    edit(
        &mut doc,
        BlueLiveEdit::SetEnabled {
            id: first.clone(),
            enabled: true,
        },
    );
    edit(
        &mut doc,
        BlueLiveEdit::ReplaceFromXml {
            xml: xml.clone(),
            slot: slot(0, 0),
            expected_id: Some(first.clone()),
        },
    );
    let second = doc.blue_live().unwrap().cells[0].clone();
    assert_ne!(second.id, first);
    assert!(!second.enabled);
    let before = save(&doc);
    let revision = doc.revision();
    assert_eq!(
        doc.submit(ProjectOperation::BlueLive(doc.blue_live_patch(
            BlueLiveEdit::ReplaceFromXml {
                xml,
                slot: slot(0, 0),
                expected_id: Some(first),
            }
        )))
        .unwrap_err(),
        EditError::MissingBlueLiveObject
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), before);

    let copied = doc.copy_blue_live_selection(&second.id).unwrap();
    let cut = edit(
        &mut doc,
        BlueLiveEdit::Cut {
            id: second.id.clone(),
        },
    );
    assert!(doc.blue_live().unwrap().cells.is_empty());
    doc.replay(&cut).unwrap();
    assert_eq!(doc.blue_live().unwrap().cells[0], second);
    edit(
        &mut doc,
        BlueLiveEdit::Rename {
            id: second.id.clone(),
            name: "New name".into(),
        },
    );
    assert_eq!(doc.blue_live().unwrap().cells[0].name, "New name");
    let transfer = ProjectOperation::Selection(doc.selection_patch(SelectionEdit::Paste {
        layer,
        start: 8.,
        clipboard: copied,
    }));
    let result = doc.submit(transfer).unwrap().unwrap();
    let objects = &doc.keyed_score_timeline()[0].layers[0].objects;
    assert_eq!(objects.len(), 2);
    assert_ne!(objects[0].key, objects[1].key);
    assert_eq!(objects[1].start_beat, 8.);
    assert_ne!(objects[1].name, "New name");
    doc.replay(&result.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline()[0].layers[0].objects.len(), 1);
}

#[test]
fn live_copy_keeps_seconds_and_normalizes_score_clipboard_in_project_tempo() {
    let xml=authored_xml().replacen("<score>",r#"<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>"#,1)
        .replace(r#"<subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>"#,r#"<subjectiveDuration type="SECONDS"><totalSeconds>1.25</totalSeconds></subjectiveDuration>"#);
    let mut doc = load(&xml);
    let source = doc.blue_live_object_xml("selected").unwrap();
    assert!(source.contains(r#"<subjectiveDuration type="SECONDS">"#));
    assert_eq!(
        doc.copy_blue_live_selection("selected").unwrap().entries[0].duration_beats,
        2.5
    );
    edit(
        &mut doc,
        BlueLiveEdit::ReplaceFromXml {
            slot: slot(0, 1),
            xml: source,
            expected_id: Some("enabled".into()),
        },
    );
    let reopened = load(&save(&doc));
    let id = &reopened.blue_live().unwrap().cells[1].id;
    assert!(
        reopened
            .blue_live_object_xml(id)
            .unwrap()
            .contains(r#"<subjectiveDuration type="SECONDS">"#)
    );
}

#[test]
fn live_script_sources_are_reversible_and_preserve_other_fields() {
    use blue_data::project::BlueLiveSoundType;
    for kind in [
        BlueLiveSoundType::PythonObject,
        BlueLiveSoundType::JavaScriptObject,
    ] {
        let mut doc = load(FIXTURE);
        edit(
            &mut doc,
            BlueLiveEdit::CreateSoundObject {
                slot: slot(0, 0),
                object_type: kind,
                expected_id: None,
            },
        );
        let seeded =
            save(&doc).replace("onLoadProcessable=\"false\"", "onLoadProcessable=\"true\"");
        assert!(seeded.contains("onLoadProcessable=\"true\""));
        let mut doc = load(&seeded);
        let cell = doc.blue_live().unwrap().cells[0].clone();
        let before = save(&doc);
        let inverse = edit(
            &mut doc,
            BlueLiveEdit::SetScriptText {
                id: cell.id.clone(),
                text: "first\n\tsecond & third".into(),
            },
        );
        let changed = save(&doc);
        assert!(changed.contains("onLoadProcessable=\"true\""));
        assert_eq!(
            doc.blue_live().unwrap().cells[0].script_text.as_deref(),
            Some("first\n\tsecond & third")
        );
        let redo = doc.replay(&inverse).unwrap().inverse;
        assert_eq!(save(&doc), before);
        doc.replay(&redo).unwrap();
        assert_eq!(save(&doc), changed);
        let reopened = load(&changed);
        assert_eq!(
            reopened.blue_live().unwrap().cells[0]
                .script_text
                .as_deref(),
            Some("first\n\tsecond & third")
        );
    }
}

#[test]
fn retained_clojure_live_source_is_editable_and_reversible() {
    let xml = FIXTURE.replace("</blueData>", r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="clj"><enabled>false</enabled><soundObject type="blue.clojure.soundObject.ClojureObject" onLoadProcessable="true"><name>Clojure</name><clojureCode>(def score "i1 0 1")</clojureCode></soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#);
    let mut doc = load(&xml);
    let cell = doc.blue_live().unwrap().cells[0].clone();
    let before = save(&doc);
    let inverse = edit(
        &mut doc,
        BlueLiveEdit::SetScriptText {
            id: cell.id,
            text: "(def score \"i2 0 1\")".into(),
        },
    );
    let after = save(&doc);
    assert!(after.contains("onLoadProcessable=\"true\""));
    assert_eq!(
        load(&after).blue_live().unwrap().cells[0]
            .script_text
            .as_deref(),
        Some("(def score \"i2 0 1\")")
    );
    let redo = doc.replay(&inverse).unwrap().inverse;
    assert_eq!(save(&doc), before);
    doc.replay(&redo).unwrap();
    assert_eq!(save(&doc), after);
}
