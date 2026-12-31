use blue_data::project::{
    ArrangementActionKind, ArrangementChange, ArrangementEdit, ChangeKind, EditError,
    InstrumentClipboard, InstrumentTarget, ProjectChange, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/instrument-udos.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "instrument exchange.blue", "instrument-exchange");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn target(doc: &ProjectDocument, id: &str) -> InstrumentTarget {
    doc.instrument_targets()
        .into_iter()
        .find(|row| row.arrangement_id == id)
        .unwrap()
}

fn command(doc: &ProjectDocument, edit: ArrangementEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(doc.arrangement_patch(edit))
}

fn apply(doc: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    doc.submit(command(doc, edit)).unwrap().unwrap()
}

fn rejects(doc: &mut ProjectDocument, op: ProjectOperation, problem: EditError) {
    let xml = save(doc);
    let state = doc.history_state();
    let revision = doc.revision();
    assert_eq!(doc.submit(op).unwrap_err(), problem);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(save(doc), xml);
}

fn change(target: &str, action: ArrangementActionKind) -> ChangeKind {
    ChangeKind::Arrangement(ArrangementChange {
        target: target.into(),
        action,
    })
}

fn replace(target: &str) -> ArrangementEdit {
    ArrangementEdit::ReplaceWithGeneric {
        target: target.into(),
    }
}

fn import(anchor: &str, xml: &str) -> ArrangementEdit {
    ArrangementEdit::ImportInstrument {
        insert_after: anchor.into(),
        xml: xml.into(),
    }
}

#[test]
fn replacement_preserves_linked_assignment_and_restores_builder_and_opcode_keys() {
    use ArrangementActionKind as Kind;
    let routed = XML
        .replace(
            "</arrangement>",
            r#"</arrangement><mixer><enabled>true</enabled>
            <channelList list="channels">
            <channel association="2"><name>2</name><level>-9</level></channel>
            </channelList></mixer>"#,
        )
        .replace("outs aOut, aOut", "blueMixerOut aOut, aOut");
    for enabled in [true, false] {
        let xml = routed.replace(
            r#"arrangementId="2" isEnabled="true""#,
            &format!(r#"arrangementId="2" isEnabled="{enabled}""#),
        );
        let mut doc = load(&xml);
        let original = target(&doc, "2");
        let key = doc.assignment_key(&original.id).unwrap();
        let before = save(&doc);
        let state = doc.history_state();
        let opcodes = doc.instrument_opcode_state(&original.id).unwrap().opcodes;
        let interface = doc.bsb_interface(&original.id).unwrap();
        assert_eq!(opcodes.len(), 1);
        assert_eq!(interface.widgets.len(), 1);
        if enabled {
            let csd = doc.to_disk_csd().unwrap();
            assert!(csd.contains("aWet uniqueUDO1 aDry"));
            assert!(csd.contains("+=  aOut"));
        }

        let applied = apply(&mut doc, replace(&original.id));
        assert_eq!(applied.kind, change(&original.id, Kind::Replace));
        assert_eq!(applied.inverse.live_edit(), None);
        assert_eq!(doc.assignment_key(&original.id).unwrap(), key);
        let blank = target(&doc, "2");
        assert_eq!(blank.id, original.id);
        assert_eq!(blank.enabled, enabled);
        assert_eq!(blank.kind, "blue.orchestra.GenericInstrument");
        assert_eq!(blank.name, "untitled");
        assert_eq!(blank.text.as_deref(), Some(""));
        assert!(
            doc.instrument_opcode_state(&blank.id)
                .unwrap()
                .opcodes
                .is_empty()
        );
        assert_eq!(
            doc.bsb_interface(&blank.id),
            Err(EditError::MissingBsbInstrument)
        );
        let saved = save(&doc);
        assert!(saved.contains("<channel association=\"2\">\n        <name>2</name>"));
        assert_eq!(save(&load(&saved)), saved);

        let redo = doc.replay(&applied.inverse).unwrap();
        assert_eq!(save(&doc), before);
        assert_eq!(doc.history_state(), state);
        assert_eq!(target(&doc, "2"), original);
        assert_eq!(
            doc.instrument_opcode_state(&original.id).unwrap().opcodes,
            opcodes
        );
        assert_eq!(doc.bsb_interface(&original.id).unwrap(), interface);
        assert_eq!(doc.replay(&redo.inverse).unwrap().kind, applied.kind);
        assert_eq!(save(&doc), saved);
    }
}

#[test]
fn replacement_and_removal_protect_live_references() {
    let xml = XML
        .replacen("ToneGain</opcodeName>", "GlobalTone</opcodeName>", 1)
        .replace(
            "<style>MODERN</style><opcodeName>ToneGain",
            "<style>MODERN</style><opcodeName>OwnTone",
        );
    let mut doc = load(&xml);
    let source = target(&doc, "1").id;
    for edit in [replace(&source), ArrangementEdit::Remove { target: source }] {
        let op = command(&doc, edit);
        let error = doc.submit(op).unwrap_err();
        assert!(
            matches!(error, EditError::RemovedOpcodeStillCalled { opcode, .. } if opcode == "ToneGain".into()),
            "{error}"
        );
    }
    let xml = XML.replace(
        r#"<soundLayer name="Tone Events">"#,
        r#"<soundLayer name="Tone Events"><parameterId>tone-gain-binding</parameterId>"#,
    );
    let mut doc = load(&xml);
    let op = command(&doc, replace(&target(&doc, "2").id));
    rejects(&mut doc, op, EditError::ArrangementAutomationReference);
}

#[test]
fn default_and_unsupported_replacements_preserve_redo() {
    let xml = XML.replace(
        "</arrangement>",
        r#"<instrumentAssignment arrangementId="3">
            <instrument type="blue.orchestra.PythonInstrument"><name>Script</name></instrument>
            </instrumentAssignment></arrangement>"#,
    );
    let mut doc = load(&xml);
    apply(&mut doc, ArrangementEdit::Add {});
    let blank = target(&doc, "4").id;
    let renamed = apply(
        &mut doc,
        ArrangementEdit::Rename {
            target: blank.clone(),
            name: "Blank".into(),
        },
    );
    let redo = doc.replay(&renamed.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let op = command(&doc, replace(&blank));
    assert!(doc.submit(op).unwrap().is_none());
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    let op = command(&doc, replace(&target(&doc, "3").id));
    rejects(&mut doc, op, EditError::UnsupportedInstrumentReplacement);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(target(&doc, "4").name, "Blank");
}

#[test]
fn standalone_import_keeps_insertion_order_and_rekeys_the_imported_copy() {
    use ArrangementActionKind as Kind;
    let xml = XML.replacen(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">"#,
        r#"<instrument type="blue.orchestra.BlueSynthBuilder" enabled="false">"#,
        1,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let anchor = target(&doc, "1").id;
    let original = target(&doc, "2").id;
    let file = doc.copy_library_instrument(&original).unwrap();
    let applied = apply(&mut doc, import(&anchor, file.xml()));
    let imported = target(&doc, "3");
    assert_eq!(applied.kind, change(&imported.id, Kind::Import));
    assert_eq!(doc.instrument_targets()[1], imported);
    assert!(imported.enabled);
    let exported_copy = doc.copy_library_instrument(&imported.id).unwrap();
    assert!(exported_copy.xml().contains(r#"enabled="false""#));
    assert!(!exported_copy.xml().contains("tone-gain-binding"));
    let widget = |key| doc.bsb_interface(key).unwrap().widgets[0].id.clone();
    let udo = |key| {
        doc.instrument_opcode_state(key).unwrap().opcodes[0]
            .id
            .clone()
    };
    assert_ne!(widget(&imported.id), widget(&original));
    assert_ne!(udo(&imported.id), udo(&original));
    assert_eq!(doc.copy_library_instrument(&original).unwrap(), file);

    let saved = save(&doc);
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    let ids: Vec<_> = reopened
        .instrument_targets()
        .into_iter()
        .map(|row| row.arrangement_id)
        .collect();
    assert_eq!(ids, ["1", "3", "2"]);

    let redo = doc.replay(&applied.inverse).unwrap();
    assert_eq!(redo.kind, change(&imported.id, Kind::Remove));
    assert_eq!(save(&doc), before);
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, applied.kind);
    assert_eq!(save(&doc), saved);
    assert_eq!(target(&doc, "3").id, imported.id);
}

#[test]
fn historical_rhino_instrument_import_normalizes_before_binding_and_undo() {
    let file = r#"<instrument type="blue.orchestra.RhinoInstrument"><name>Legacy</name><instrumentText>  // legacy text  </instrumentText></instrument>"#;
    let canonical = InstrumentClipboard::from_library_xml(file).unwrap();
    assert!(
        canonical
            .xml()
            .contains("blue.orchestra.JavaScriptInstrument")
    );
    assert!(canonical.xml().contains(">  // legacy text  <"));
    let mut doc = load(XML);
    let before = save(&doc);
    let anchor = target(&doc, "1").id;
    let applied = apply(&mut doc, import(&anchor, file));
    let imported = target(&doc, "3");
    assert_eq!(
        doc.copy_library_instrument(&imported.id).unwrap().xml(),
        canonical.xml()
    );
    let saved = save(&doc);
    assert!(!saved.contains("Rhino"));
    assert_eq!(save(&load(&saved)), saved);
    let redo = doc.replay(&applied.inverse).unwrap();
    assert_eq!(save(&doc), before);
    let bad = command(
        &doc,
        import(&anchor, &file.replace("blue.orchestra.", "other.")),
    );
    rejects(&mut doc, bad, EditError::UnsupportedInstrumentImport);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(target(&doc, "3").id, imported.id);
    assert_eq!(save(&doc), saved);
}

#[test]
fn malformed_unsupported_and_stale_imports_preserve_history() {
    let mut doc = load(XML);
    let anchor = target(&doc, "1").id;
    let generic = doc.copy_library_instrument(&anchor).unwrap();
    let stale = command(&doc, import(&anchor, generic.xml()));
    let imported = apply(&mut doc, import(&anchor, generic.xml()));
    assert_eq!(target(&doc, "3").kind, "blue.orchestra.GenericInstrument");
    let redo = doc.replay(&imported.inverse).unwrap();
    rejects(&mut doc, stale, EditError::StaleRevision);
    for (xml, problem) in [
        ("<blueData/>", EditError::InvalidInstrumentImport),
        ("<instrument", EditError::InvalidInstrumentImport),
        (
            r#"<instrument type="blue.orchestra.UnknownInstrument"/>"#,
            EditError::UnsupportedInstrumentImport,
        ),
    ] {
        let op = command(&doc, import(&anchor, xml));
        rejects(&mut doc, op, problem);
    }
    let op = command(&doc, import("instrument:foreign", generic.xml()));
    rejects(&mut doc, op, EditError::InvalidInstrumentTarget);
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, imported.kind);
}

#[test]
fn transfers_cannot_take_an_existing_opcode_binding() {
    let xml = XML
        .replacen("ToneGain</opcodeName>", "GlobalTone</opcodeName>", 1)
        .replace(
            "<style>CLASSIC</style><opcodeName>ToneGain",
            "<style>CLASSIC</style><opcodeName>PrivateTone",
        )
        .replace(r#"arrangementId="2""#, r#"arrangementId="5""#)
        .replace("i2 0.4 0.2", "i5 0.4 0.2");
    let mut doc = load(&xml);
    let caller = target(&doc, "1").id;
    let exporter = target(&doc, "5").id;
    let csd = doc.to_disk_csd().unwrap();
    assert!(csd.contains("aWet ToneGain aDry"));
    assert!(csd.contains("opcode ToneGain(aSignal):a\n    aOut = aSignal * 3"));

    let xml = doc
        .copy_library_instrument(&caller)
        .unwrap()
        .xml()
        .replace("PrivateTone</opcodeName>", "ToneGain</opcodeName>")
        .replace("aOut = aSignal * 0.5", "aOut = aSignal * 0.25");
    let clipboard = InstrumentClipboard::from_library_xml(&xml).unwrap();
    let added = apply(&mut doc, ArrangementEdit::Add {});
    let redo = doc.replay(&added.inverse).unwrap();
    for edit in [
        import(&caller, &xml),
        ArrangementEdit::Paste {
            insert_after: Some(caller.clone()),
            clipboard,
        },
    ] {
        let op = command(&doc, edit);
        rejects(&mut doc, op, EditError::ProjectOpcodeReferenced);
        assert_eq!(doc.to_disk_csd().unwrap(), csd);
    }
    // The caller also uses a builtin with no authored opcode declaration.
    let builtin = xml.replace("ToneGain</opcodeName>", "poscil</opcodeName>");
    let op = command(&doc, import(&exporter, &builtin));
    rejects(&mut doc, op, EditError::ProjectOpcodeReferenced);
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, added.kind);

    // The same file can introduce a private alias when inserted after the
    // exporting assignment. The earlier caller still uses the same opcode.
    apply(&mut doc, import(&exporter, &xml));
    let csd = doc.to_disk_csd().unwrap();
    assert!(csd.contains("aWet ToneGain aDry"));
    assert!(csd.contains("opcode ToneGain(aSignal):a\n    aOut = aSignal * 3"));
    assert!(csd.contains("opcode uniqueUDO0,a,a\n\naSignal xin\naOut = aSignal * 0.25"));
}

#[test]
fn default_instruments_add_and_import_with_stable_independent_assignments() {
    use ArrangementActionKind as Kind;
    let xml = XML.replace(
        "</arrangement>",
        r#"</arrangement><mixer><channelList list="channels">
        <channel association="3"><name>Reserved</name></channel>
        </channelList></mixer>"#,
    );
    for (edit, kind, name) in [
        (
            ArrangementEdit::Add {},
            "blue.orchestra.GenericInstrument",
            "untitled",
        ),
        (
            ArrangementEdit::AddBsb {},
            "blue.orchestra.BlueSynthBuilder",
            "untitled",
        ),
        (
            ArrangementEdit::AddPython {},
            "blue.orchestra.PythonInstrument",
            "PythonInstrument",
        ),
        (
            ArrangementEdit::AddJavaScript {},
            "blue.orchestra.JavaScriptInstrument",
            "JavaScriptInstrument",
        ),
        (
            ArrangementEdit::AddBlueX7 {},
            "blue.orchestra.BlueX7",
            "BlueX7",
        ),
    ] {
        let mut doc = load(&xml);
        let original = doc.instrument_targets();
        let before = save(&doc);
        let original_state = doc.history_state();
        let added = apply(&mut doc, edit);
        // The channel that already uses ID 3 goes to the new instrument.
        let added_row = target(&doc, "3");
        assert_eq!((added_row.kind, added_row.name.as_str()), (kind, name));
        assert!(added_row.enabled);
        assert_eq!(added.kind, change(&added_row.id, Kind::Add));
        assert_eq!(&doc.instrument_targets()[..2], original);
        let exported = doc.copy_library_instrument(&added_row.id).unwrap();
        let after_add = save(&doc);

        let imported = apply(&mut doc, import(&original[0].id, exported.xml()));
        let imported_row = target(&doc, "4");
        assert_eq!(imported.kind, change(&imported_row.id, Kind::Import));
        assert_eq!(
            (imported_row.kind, imported_row.name.as_str()),
            (kind, name)
        );
        assert!(imported_row.enabled);
        assert_ne!(imported_row.id, added_row.id);
        let rows = [
            original[0].clone(),
            imported_row.clone(),
            original[1].clone(),
            added_row.clone(),
        ];
        assert_eq!(doc.instrument_targets(), rows);
        assert_eq!(
            doc.copy_library_instrument(&added_row.id).unwrap(),
            exported
        );
        let saved = save(&doc);
        let reopened = load(&saved);
        assert_eq!(save(&reopened), saved);
        assert_eq!(
            reopened
                .instrument_targets()
                .iter()
                .map(|row| row.arrangement_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "4", "2", "3"]
        );
        assert_eq!(target(&reopened, "4").kind, kind);

        let redo_import = doc.replay(&imported.inverse).unwrap();
        assert_eq!(redo_import.kind, change(&imported_row.id, Kind::Remove));
        assert_eq!(save(&doc), after_add);
        let redo_add = doc.replay(&added.inverse).unwrap();
        assert_eq!(redo_add.kind, change(&added_row.id, Kind::Remove));
        assert_eq!(save(&doc), before);
        assert_eq!(doc.history_state(), original_state);
        assert!(doc.assignment_key(&imported_row.id).is_none());
        assert_eq!(doc.replay(&redo_add.inverse).unwrap().kind, added.kind);
        assert_eq!(
            doc.replay(&redo_import.inverse).unwrap().kind,
            imported.kind
        );
        assert_eq!(doc.instrument_targets(), rows);
        assert_eq!(save(&doc), saved);
    }
}

#[test]
fn reserved_ids_block_clipboard_paste_at_the_anchor_but_allow_file_import() {
    let xml = XML
        .replace(r#"arrangementId="2""#, r#"arrangementId="3""#)
        .replace("i2 0.4 0.2", "i3 0.4 0.2")
        .replace(
            "  </score>",
            r#"<trackLayerGroup uniqueId="g"><tracks>
            <track name="2" uniqueId="t"/></tracks></trackLayerGroup></score>"#,
        );
    let mut doc = load(&xml);
    let anchor = target(&doc, "1").id;
    let clipboard = doc.copy_library_instrument(&anchor).unwrap();
    let added = apply(&mut doc, ArrangementEdit::Add {});
    let redo = doc.replay(&added.inverse).unwrap();
    assert!(!doc.can_insert_instrument_after(Some(&anchor)));
    let paste = command(
        &doc,
        ArrangementEdit::Paste {
            insert_after: Some(anchor.clone()),
            clipboard: clipboard.clone(),
        },
    );
    rejects(&mut doc, paste, EditError::NoAvailableArrangementId);
    let reapplied = doc.replay(&redo.inverse).unwrap();
    assert_eq!(reapplied.kind, added.kind);
    doc.replay(&reapplied.inverse).unwrap();

    let imported = apply(&mut doc, import(&anchor, clipboard.xml()));
    let new_row = target(&doc, "4");
    assert_eq!(doc.instrument_targets()[1], new_row);
    assert_eq!(
        imported.kind,
        change(&new_row.id, ArrangementActionKind::Import)
    );
}
