use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbPresetEdit, EditError, ProjectChange,
    ProjectDocument, ProjectOperation,
};
use serde_json::json;

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "controls.blue", "preset-authoring");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn controls(doc: &ProjectDocument) -> BsbInterface {
    doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap()
}

fn export(doc: &ProjectDocument, path: &[usize]) -> String {
    doc.export_bsb_preset(&doc.instrument_targets()[0].id, path)
        .unwrap()
}

fn operation(doc: &ProjectDocument, edit: BsbEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
        target: doc.instrument_targets()[0].id.clone(),
        edit,
    }))
}

fn submit_control(doc: &mut ProjectDocument, edit: BsbEdit) -> ProjectChange {
    doc.submit(operation(doc, edit)).unwrap().unwrap()
}

fn author(edit: BsbPresetEdit) -> BsbEdit {
    BsbEdit::Presets { edit }
}

fn submit(doc: &mut ProjectDocument, edit: BsbPresetEdit) -> ProjectChange {
    submit_control(doc, author(edit))
}

fn rejected(doc: &mut ProjectDocument, edit: BsbPresetEdit, error: EditError) {
    let before = (save(doc), doc.revision(), doc.history_state());
    assert_eq!(doc.submit(operation(doc, author(edit))).unwrap_err(), error);
    assert_eq!((save(doc), doc.revision(), doc.history_state()), before);
}

fn add_preset(parent: &[usize], name: &str, id: &str) -> BsbPresetEdit {
    BsbPresetEdit::AddPreset {
        parent: parent.to_vec(),
        name: name.into(),
        id: id.into(),
    }
}

fn add_folder(parent: &[usize], name: &str) -> BsbPresetEdit {
    BsbPresetEdit::AddFolder {
        parent: parent.to_vec(),
        name: name.into(),
    }
}

fn rename(path: &[usize], name: &str) -> BsbPresetEdit {
    BsbPresetEdit::Rename {
        path: path.to_vec(),
        name: name.into(),
    }
}

fn move_entry(path: &[usize], parent: &[usize], index: usize) -> BsbPresetEdit {
    BsbPresetEdit::Move {
        path: path.to_vec(),
        parent: parent.to_vec(),
        index,
    }
}

fn import(parent: &[usize], xml: &str, seed: &str) -> BsbPresetEdit {
    BsbPresetEdit::Import {
        parent: parent.to_vec(),
        xml: xml.into(),
        seed: seed.into(),
    }
}

fn update(id: &str) -> BsbPresetEdit {
    BsbPresetEdit::Update { id: id.into() }
}

fn change_gain(doc: &mut ProjectDocument, value: f64) -> ProjectChange {
    submit_control(
        doc,
        BsbEdit::SetValue {
            widget: "gain-control".into(),
            value,
        },
    )
}

#[test]
fn captures_every_supported_value_and_recalls_after_reload() {
    let xml = XML.replace(
        "<value>Example</value>",
        "<value>A&#13;&#9;&lt;B&gt;&amp;</value>",
    );
    let mut doc = load(&xml);
    let original = (save(&doc), doc.history_state(), doc.to_csd().unwrap());
    let added = submit(&mut doc, add_preset(&[], "Captured", "portable-new"));
    let captured_xml = save(&doc);
    assert_eq!(doc.to_csd().unwrap(), original.2);
    assert_eq!(
        controls(&doc).selected_preset_id.as_deref(),
        Some("portable-new")
    );
    assert!(!controls(&doc).preset_modified);
    let transfer = export(&doc, &[1]);
    let parsed = roxmltree::Document::parse(&transfer).unwrap();
    let settings: Vec<_> = parsed
        .root_element()
        .children()
        .filter(|node| node.is_element())
        .map(|node| {
            (
                node.attribute("name").unwrap(),
                node.text().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        settings,
        [
            ("amount", "0.1"),
            ("depth", "0.33"),
            ("desc", "A\r\t<B>&"),
            ("envelope", "version=2@_@curve:0:0:0.25:1:1:0"),
            ("gain", "ver2:0.25"),
            ("mix", "0.4"),
            ("pad", "ver2:0.3:0.7"),
            ("partials", "0.25:0.75"),
            ("sample", "tone.wav"),
            ("tone", "true"),
            ("wave", "id:sine"),
            ("weights", "0.25:0.75"),
        ]
    );

    let redo = doc.replay(&added.inverse).unwrap();
    assert_eq!((save(&doc), doc.history_state()), (original.0, original.1));
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), captured_xml);

    let mut reopened = load(&captured_xml);
    change_gain(&mut reopened, 0.875);
    assert!(controls(&reopened).preset_modified);
    assert_ne!(reopened.to_csd().unwrap(), original.2);
    let recall = submit_control(
        &mut reopened,
        BsbEdit::Recall {
            preset: "portable-new".into(),
        },
    );
    assert_eq!(save(&reopened), captured_xml);
    assert_eq!(reopened.to_csd().unwrap(), original.2);
    reopened.replay(&recall.inverse).unwrap();
    assert!(controls(&reopened).preset_modified);
}

#[test]
fn update_clears_modified_only_for_the_selected_preset_and_sync_preserves_values() {
    let xml = XML.replace(
        "<setting name=\"wave\">id:sine</setting>",
        "<setting name=\"removed\">legacy</setting>\n<setting name=\"wave\">id:sine</setting>",
    );
    let mut doc = load(&xml);
    change_gain(&mut doc, 0.75);
    let updated = submit(&mut doc, update("loud"));
    assert!(controls(&doc).preset_modified);
    assert_eq!(controls(&doc).selected_preset_id.as_deref(), Some("soft"));
    assert!(export(&doc, &[0, 1]).contains("<setting name=\"gain\">ver2:0.75</setting>"));

    let before_sync = save(&doc);
    let synced = submit(&mut doc, BsbPresetEdit::Synchronize {});
    let soft = export(&doc, &[0, 0]);
    assert!(!soft.contains("removed"));
    assert!(soft.contains("<setting name=\"gain\">ver2:0.25</setting>"));
    assert!(soft.contains("<setting name=\"sample\">tone.wav</setting>"));
    assert!(controls(&doc).preset_modified);
    let synced_xml = save(&doc);
    let redo_sync = doc.replay(&synced.inverse).unwrap();
    assert_eq!(save(&doc), before_sync);
    let redo_update = doc.replay(&updated.inverse).unwrap();
    doc.replay(&redo_update.inverse).unwrap();
    doc.replay(&redo_sync.inverse).unwrap();
    assert_eq!(save(&doc), synced_xml);
    let same = operation(&doc, author(BsbPresetEdit::Synchronize {}));
    assert!(doc.submit(same).unwrap().is_none());

    let before_update = save(&doc);
    let updated = submit(&mut doc, update("soft"));
    assert!(!controls(&doc).preset_modified);
    assert_eq!(controls(&doc).selected_preset_id.as_deref(), Some("soft"));
    assert!(export(&doc, &[0, 0]).contains("<setting name=\"gain\">ver2:0.75</setting>"));
    let same = operation(&doc, author(update("soft")));
    assert!(doc.submit(same).unwrap().is_none());
    doc.replay(&updated.inverse).unwrap();
    assert_eq!(save(&doc), before_update);
}

#[test]
fn move_uses_mixed_order_and_rebases_destination_after_removal() {
    let mut doc = load(XML);
    submit(&mut doc, add_folder(&[], "Dynamics"));
    submit(&mut doc, add_preset(&[1], "Zulu", "zulu"));
    submit(&mut doc, add_preset(&[1], "alpha", "alpha"));
    let before_move = (save(&doc), doc.history_state());
    assert!(export(&doc, &[1, 0]).contains("uniqueId=\"alpha\""));
    assert!(export(&doc, &[1, 1]).contains("uniqueId=\"zulu\""));
    let moved = submit(&mut doc, move_entry(&[0], &[1], 1));
    assert!(export(&doc, &[0, 1, 0]).contains("uniqueId=\"soft\""));
    assert!(export(&doc, &[0, 2]).contains("uniqueId=\"zulu\""));
    let moved_xml = save(&doc);
    let redo = doc.replay(&moved.inverse).unwrap();
    assert_eq!((save(&doc), doc.history_state()), before_move);
    let noop = operation(&doc, author(move_entry(&[1, 0], &[1], 1)));
    assert!(doc.submit(noop).unwrap().is_none());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), moved_xml);

    submit(&mut doc, move_entry(&[0, 0], &[0], 3));
    assert!(export(&doc, &[0, 0, 0]).contains("uniqueId=\"soft\""));
    assert!(export(&doc, &[0, 2]).contains("uniqueId=\"alpha\""));
    submit(&mut doc, rename(&[0, 0], "Soft & loud"));
    assert!(export(&doc, &[0, 0]).contains("name=\"Soft &amp; loud\""));
    assert_eq!(controls(&doc).selected_preset_id.as_deref(), Some("alpha"));
    let xml = save(&doc);
    assert_eq!(save(&load(&xml)), xml);
}

#[test]
fn transfer_rekeys_subtree_selections_and_clears_only_dangling_references() {
    let xml = XML.replace("<presetGroup name=\"Dynamics\">", "<presetGroup name=\"Dynamics\" currentPresetUniqueId=\"soft\" currentPresetModified=\"true\">");
    let mut doc = load(&xml);
    let detached = export(&doc, &[0]);
    let imported = submit(&mut doc, import(&[], &detached, "copy"));
    let copy = export(&doc, &[1]);
    assert!(
        copy.contains("currentPresetUniqueId=\"preset:copy:0\" currentPresetModified=\"true\"")
    );
    assert!(copy.contains("uniqueId=\"preset:copy:1\""));
    assert!(controls(&doc).presets.iter().any(|p| p.id == "soft"));
    assert_eq!(controls(&doc).selected_preset_id.as_deref(), Some("soft"));
    let before_remove = save(&doc);
    let redo = doc.replay(&imported.inverse).unwrap();
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), before_remove);

    submit(&mut doc, move_entry(&[0, 0], &[], 2));
    assert!(!export(&doc, &[0]).contains("currentPresetUniqueId"));
    assert!(save(&doc).contains("name=\"Dynamics\" currentPresetUniqueId=\"soft\""));
    let before_delete = save(&doc);
    let removed = submit(&mut doc, BsbPresetEdit::Remove { path: vec![2] });
    assert_eq!(controls(&doc).selected_preset_id, None);
    assert!(!controls(&doc).preset_modified);
    assert!(!save(&doc).contains("currentPresetUniqueId=\"soft\""));
    assert!(export(&doc, &[1]).contains("currentPresetUniqueId=\"preset:copy:0\""));
    let after_delete = save(&doc);
    let redo = doc.replay(&removed.inverse).unwrap();
    assert_eq!(save(&doc), before_delete);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&load(&after_delete)), save(&doc));
}

#[test]
fn stale_paths_collisions_invalid_transfers_and_ambiguous_capture_are_atomic() {
    let mut doc = load(XML);
    let stale = operation(&doc, author(rename(&[0], "Obsolete")));
    submit(&mut doc, add_folder(&[], "Other"));
    let before = (save(&doc), doc.revision(), doc.history_state());
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);

    rejected(
        &mut doc,
        add_preset(&[0], "Collision", "soft"),
        EditError::InvalidBsbPreset,
    );
    rejected(
        &mut doc,
        add_folder(&[0, 0], "Invalid parent"),
        EditError::InvalidBsbPreset,
    );
    rejected(
        &mut doc,
        move_entry(&[0], &[0], 0),
        EditError::InvalidBsbPreset,
    );
    rejected(
        &mut doc,
        move_entry(&[0], &[1], usize::MAX),
        EditError::InvalidBsbPreset,
    );
    rejected(
        &mut doc,
        BsbPresetEdit::Remove { path: Vec::new() },
        EditError::InvalidBsbPreset,
    );
    rejected(
        &mut doc,
        rename(&[99], "Missing"),
        EditError::MissingBsbPreset,
    );
    rejected(
        &mut doc,
        rename(&[0], "bad\u{0}name"),
        EditError::InvalidBsbPreset,
    );
    rejected(&mut doc, update("missing"), EditError::MissingBsbPreset);

    for invalid in [
        "<unsupported/>",
        "<!DOCTYPE preset><preset/>",
        "<preset unexpected=\"true\"/>",
        "<presetGroup currentPresetUniqueId=\"missing\"/>",
        "<presetGroup><preset uniqueId=\"same\"/><preset uniqueId=\"same\"/></presetGroup>",
        "<preset><setting name=\"gain\">1</setting><setting name=\"gain\">2</setting></preset>",
        "<preset><setting name=\"gain\">&#0;</setting></preset>",
        "<preset/><preset/>",
    ] {
        rejected(
            &mut doc,
            import(&[], invalid, "copy"),
            EditError::InvalidBsbPreset,
        );
    }
    let detached = export(&doc, &[0, 0]);
    let copy = submit(&mut doc, import(&[], &detached, "copy"));
    rejected(
        &mut doc,
        import(&[], &detached, "copy"),
        EditError::InvalidBsbPreset,
    );
    let redo = doc.replay(&copy.inverse).unwrap();
    rejected(
        &mut doc,
        import(&[], "<preset/>", ""),
        EditError::InvalidBsbPreset,
    );
    doc.replay(&redo.inverse).unwrap();

    let mut ambiguous = load(&XML.replace(
        "<objectName>mix</objectName>",
        "<objectName>padX</objectName>",
    ));
    rejected(
        &mut ambiguous,
        add_preset(&[], "Ambiguous", "new"),
        EditError::AmbiguousBsbBinding,
    );
    assert!(
        serde_json::from_value::<BsbPresetEdit>(json!({
            "kind": "remove", "path": [0], "unknown": 0
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<BsbPresetEdit>(json!({
            "kind": "move", "path": [-1], "parent": [], "index": 0
        }))
        .is_err()
    );
}

#[test]
fn synchronization_rejects_unknown_fields_and_keeps_its_wire_shape() {
    let edit = json!({"kind": "synchronize"});
    assert_eq!(
        serde_json::to_value(BsbPresetEdit::Synchronize {}).unwrap(),
        edit,
    );
    assert!(matches!(
        serde_json::from_value::<BsbPresetEdit>(edit).unwrap(),
        BsbPresetEdit::Synchronize {}
    ));
    assert!(
        serde_json::from_value::<BsbPresetEdit>(json!({
            "kind": "synchronize", "unknown": 0
        }))
        .is_err()
    );
}

#[test]
fn preset_path_expansion_is_rejected_atomically_and_preserves_redo() {
    let mut doc = load(XML);
    let long_name = "x".repeat(32 * 1024);
    let entries = "<preset/>".repeat(769);
    submit(
        &mut doc,
        import(
            &[],
            &format!(r#"<presetGroup name="Short">{entries}</presetGroup>"#),
            "short",
        ),
    );
    submit(
        &mut doc,
        import(
            &[],
            &format!(r#"<presetGroup name="{long_name}"/>"#),
            "empty",
        ),
    );
    let changed = change_gain(&mut doc, 0.75);
    let changed_xml = save(&doc);
    let redo = doc.replay(&changed.inverse).unwrap();
    let before = controls(&doc);

    // The name fits in XML, but it would be copied into every preset path.
    let oversized = format!(r#"<presetGroup name="{long_name}">{entries}</presetGroup>"#);
    for edit in [
        import(&[], &oversized, "oversized"),
        rename(&[1], &long_name),
        move_entry(&[1], &[2], 0),
    ] {
        rejected(&mut doc, edit, EditError::BsbPresetPathsTooLarge);
    }

    assert_eq!(controls(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), changed_xml);
}

#[test]
fn capture_checks_for_ambiguous_parameter_bindings() {
    let xml = XML.replace(
        "</parameterList>",
        r#"<parameter name="gain" uniqueId="another-gain" min="0" max="1" value="0.25" bdresolution="-1"/></parameterList>"#,
    );
    let mut doc = load(&xml);
    for edit in [
        add_preset(&[], "Collision", "new"),
        update("soft"),
        BsbPresetEdit::Synchronize {},
    ] {
        rejected(&mut doc, edit, EditError::AmbiguousBsbBinding);
    }
}

#[test]
fn capture_rejects_legacy_values_that_recall_cannot_restore() {
    let (head, remainder) = XML.split_once("<bsbDropdownItemList>").unwrap();
    let (_, tail) = remainder.split_once("</bsbDropdownItemList>").unwrap();
    let empty_dropdown = format!("{head}{tail}");
    let invalid_inputs = [
        XML.replace("0.25,1", "0.25,1.5"),
        XML.replace("<xValue>0.3</xValue>", "<xValue>1.5</xValue>"),
        empty_dropdown.replace(
            "<selectedIndex>0</selectedIndex>",
            "<selectedIndex>2</selectedIndex>",
        ),
    ];
    for xml in invalid_inputs {
        let mut doc = load(&xml);
        rejected(
            &mut doc,
            add_preset(&[], "Invalid", "new"),
            EditError::InvalidBsbPreset,
        );
    }

    let mut doc = load(&empty_dropdown);
    submit(&mut doc, add_preset(&[], "Empty dropdown", "new"));
    let same = operation(
        &doc,
        BsbEdit::Recall {
            preset: "new".into(),
        },
    );
    assert!(doc.submit(same).unwrap().is_none());
}

#[test]
fn first_preset_in_a_legacy_instrument_preserves_full_control_precision() {
    let (head, remainder) = XML.split_once("<presetGroup name=\"Presets\"").unwrap();
    let (_, tail) = remainder.split_once("</instrument>").unwrap();
    let xml = format!("{head}</instrument>{tail}").replace(
        "<minimum>0</minimum><maximum>1</maximum><value>0.25</value>",
        "<minimum>0</minimum><maximum>1</maximum><value>0.23456789012345</value>",
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    assert!(controls(&doc).presets.is_empty());
    let add = submit(&mut doc, add_preset(&[], "First", "first"));
    assert!(export(&doc, &[0]).contains("<setting name=\"gain\">ver2:0.23456789012345</setting>"));
    let first = save(&doc);
    let redo = doc.replay(&add.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), first);
    assert_eq!(
        controls(&load(&first)).selected_preset_id.as_deref(),
        Some("first")
    );
    submit(&mut doc, BsbPresetEdit::Remove { path: vec![0] });
    submit(&mut doc, add_preset(&[], "First", "second"));
    assert_eq!(controls(&doc).selected_preset_id.as_deref(), Some("second"));
}
