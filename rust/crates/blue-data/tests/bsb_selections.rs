use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbKind, BsbWidget, EditError, ProjectChange,
    ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "controls.blue", "selection");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn state(doc: &ProjectDocument) -> BsbInterface {
    doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap()
}

fn ids(widgets: &[&str]) -> Vec<String> {
    widgets.iter().map(|id| (*id).to_owned()).collect()
}

fn group(widgets: &[&str], id: &str) -> BsbEdit {
    BsbEdit::MakeGroup {
        widgets: ids(widgets),
        group: id.into(),
    }
}

fn ungroup(id: &str) -> BsbEdit {
    BsbEdit::BreakGroup { group: id.into() }
}

fn copy(doc: &ProjectDocument, widgets: &[&str]) -> Result<String, EditError> {
    doc.copy_bsb_widgets(&doc.instrument_targets()[0].id, &ids(widgets))
}

fn paste(parent: Option<&str>, xml: &str, x: i64, y: i64) -> BsbEdit {
    BsbEdit::PasteWidgets {
        parent: parent.map(str::to_owned),
        xml: xml.to_owned(),
        seed: "clipboard".into(),
        x,
        y,
    }
}

fn operation(doc: &ProjectDocument, edit: BsbEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
        target: doc.instrument_targets()[0].id.clone(),
        edit,
    }))
}

fn submit(doc: &mut ProjectDocument, edit: BsbEdit) -> ProjectChange {
    doc.submit(operation(doc, edit)).unwrap().unwrap()
}

fn rejects(doc: &mut ProjectDocument, edit: BsbEdit, error: EditError) {
    let before = (save(doc), doc.revision(), doc.history_state());
    assert_eq!(doc.submit(operation(doc, edit)).unwrap_err(), error);
    assert_eq!((save(doc), doc.revision(), doc.history_state()), before);
}

fn children(widget: &BsbWidget) -> &[BsbWidget] {
    let BsbKind::Group { children, .. } = &widget.kind else {
        panic!("expected group: {}", widget.id)
    };
    children
}

fn geometry(widgets: &[BsbWidget]) -> Vec<(&str, i64, i64)> {
    widgets
        .iter()
        .map(|widget| (widget.id.as_str(), widget.x, widget.y))
        .collect()
}

#[test]
fn paste_cannot_rebind_unresolved_tokens_or_missing_routes() {
    let source = load(XML);
    let gain = copy(&source, &["gain-control"]).unwrap();
    let mut existing = load(&XML.replace("<value>Example</value>", "<value>&lt;gain1&gt;</value>"));
    rejects(
        &mut existing,
        paste(None, &gain, 20, 30),
        EditError::BsbDesignConflict,
    );
    let external = load(&XML.replace(
        "<channelOutput>Master</channelOutput>",
        "<channelOutput>Bus A</channelOutput>",
    ));
    let channel = copy(&external, &["out"]).unwrap();
    rejects(
        &mut existing,
        paste(None, &channel, 10, 10),
        EditError::InvalidBsbChannel,
    );
}

#[test]
fn grouping_cannot_change_cascading_substitutions_or_duplicate_winners() {
    let mut cascading = load(&XML.replace("<value>Example</value>", "<value>&lt;mix&gt;</value>"));
    rejects(
        &mut cascading,
        group(&["note", "sample"], "folder"),
        EditError::BsbDesignConflict,
    );

    let mut duplicate = load(&XML.replace(
        "<objectName>sample</objectName>",
        "<objectName>desc</objectName>",
    ));
    rejects(
        &mut duplicate,
        group(&["note", "pad"], "folder"),
        EditError::BsbDesignConflict,
    );

    let mut nested = load(&XML.replace(
        "<objectName>desc</objectName>",
        "<objectName>gain</objectName>",
    ));
    rejects(
        &mut nested,
        ungroup("section"),
        EditError::BsbDesignConflict,
    );
}

#[test]
fn grouping_and_breaking_nested_siblings_preserve_identity_and_replay_order() {
    let mut doc = load(XML);
    let original_xml = save(&doc);
    let original_history = doc.history_state();
    let original_csd = doc.to_csd().unwrap();
    let original = state(&doc);

    let grouped = submit(&mut doc, group(&["tone", "gain-control"], "controls"));
    assert_ne!(doc.history_state(), original_history);
    let grouped_state = state(&doc);
    let section = children(&grouped_state.widgets[0]);
    assert_eq!(
        geometry(section),
        [("head", 90, 14), ("amount", 90, 39), ("controls", 10, 10)]
    );
    let controls = children(&section[2]);
    assert_eq!(
        geometry(controls),
        [("gain-control", 10, 10), ("tone", 90, 76)]
    );
    let original_children = children(&original.widgets[0]);
    assert_eq!(controls[0].kind, original_children[0].kind);
    assert_eq!(controls[1].kind, original_children[3].kind);
    assert_eq!(doc.to_csd().unwrap(), original_csd);
    let grouped_xml = save(&doc);
    assert_eq!(state(&load(&grouped_xml)), grouped_state);

    let broken = submit(&mut doc, ungroup("controls"));
    let broken_state = state(&doc);
    assert_eq!(
        geometry(children(&broken_state.widgets[0])),
        [
            ("head", 90, 14),
            ("amount", 90, 39),
            ("gain-control", 20, 20),
            ("tone", 100, 86)
        ],
    );
    assert_eq!(doc.to_csd().unwrap(), original_csd);
    let broken_xml = save(&doc);

    let redo_break = doc.replay(&broken.inverse).unwrap();
    assert_eq!(save(&doc), grouped_xml);
    let redo_group = doc.replay(&grouped.inverse).unwrap();
    assert_eq!(save(&doc), original_xml);
    assert_eq!(doc.history_state(), original_history);
    doc.replay(&redo_group.inverse).unwrap();
    assert_eq!(save(&doc), grouped_xml);
    doc.replay(&redo_break.inverse).unwrap();
    assert_eq!(save(&doc), broken_xml);
}

#[test]
fn detached_paste_rekeys_controls_slots_and_items_and_preserves_literal_references() {
    let xml = XML
        .replace(
            "<value>Example</value>",
            "<value>&lt;gain&gt; &lt;partials_0&gt; &lt;out&gt;</value>",
        )
        .replace(
            "<objectName>mix</objectName>",
            "<objectName>partials1_0</objectName>",
        );
    let mut doc = load(&xml);
    submit(
        &mut doc,
        group(&["note", "H-bank", "section", "wave"], "source"),
    );
    let before = (save(&doc), doc.revision(), doc.history_state(), state(&doc));
    let source = before.3.widgets.last().unwrap();
    let clip = copy(&doc, &["source"]).unwrap();
    assert_eq!(copy(&doc, &["source"]).unwrap(), clip);
    assert_eq!(
        (save(&doc), doc.revision(), doc.history_state()),
        (before.0.clone(), before.1, before.2.clone())
    );

    let change = submit(&mut doc, paste(Some("section"), &clip, 35, 60));
    let after = state(&doc);
    let active = after.widgets.last().unwrap();
    let section = &children(active)[0];
    let pasted = children(section).last().unwrap();
    assert_ne!(pasted.id, source.id);
    assert_eq!((pasted.x, pasted.y), (35, 60));
    let original = children(source);
    let copied = children(pasted);
    assert_eq!(copied.len(), original.len());
    for (source, pasted) in original.iter().zip(copied) {
        assert_ne!(source.id, pasted.id);
        assert_eq!((source.x, source.y), (pasted.x, pasted.y));
    }
    let new_gain = &children(&copied[0])[0];
    assert_eq!(new_gain.name, "gain1");
    assert!(matches!(
        &new_gain.kind,
        BsbKind::Knob { binding, value, .. }
            if binding.parameter_id.as_deref().is_some_and(|id| id != "gain-id")
            && !binding.automation_enabled && *value == 0.25
    ));
    if let (
        BsbKind::Dropdown {
            items: original, ..
        },
        BsbKind::Dropdown { items: pasted, .. },
    ) = (&original[1].kind, &copied[1].kind)
    {
        assert_eq!(pasted.len(), original.len());
        for (original, pasted) in original.iter().zip(pasted) {
            assert_ne!(pasted.id, original.id);
            assert_eq!(pasted.value, original.value);
        }
    } else {
        panic!("expected dropdowns");
    }
    assert!(matches!(
        &copied[2].kind,
        BsbKind::TextField { value, .. } if value == "<gain1> <partials2_0> <out>"
    ));
    assert_eq!(copied[3].name, "partials2");
    if let (
        BsbKind::SliderBank {
            sliders: original, ..
        },
        BsbKind::SliderBank {
            sliders: pasted, ..
        },
    ) = (&original[3].kind, &copied[3].kind)
    {
        assert_eq!(pasted.len(), original.len());
        for (original, pasted) in original.iter().zip(pasted) {
            assert_ne!(pasted.id, original.id);
            assert_eq!(pasted.value, original.value);
        }
    } else {
        panic!("expected slider banks");
    }
    let after_xml = save(&doc);
    assert_eq!(state(&load(&after_xml)), after);
    assert_eq!(save(&load(&after_xml)), after_xml);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before.0);
    assert_eq!(doc.history_state(), before.2);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), after_xml);
    submit(&mut doc, paste(Some("section"), &clip, 70, 85));
    let again = state(&doc);
    let section = &children(again.widgets.last().unwrap())[0];
    let appended = children(section);
    assert_ne!(
        appended[appended.len() - 1].id,
        appended[appended.len() - 2].id
    );
}

#[test]
fn copied_siblings_keep_origin_and_order_across_projects() {
    let source = load(XML);
    let original = save(&source);
    let clip = copy(&source, &["note", "wave"]).unwrap();
    let mut target = load(XML);
    submit(&mut target, paste(None, &clip, 5, 10));
    let target_state = state(&target);
    let pasted = &target_state.widgets[target_state.widgets.len() - 2..];
    assert_eq!(
        (&pasted[0].name[..], pasted[0].x, pasted[0].y),
        ("wave1", 5, 10)
    );
    assert_eq!(
        (&pasted[1].name[..], pasted[1].x, pasted[1].y),
        ("desc1", 5, 53)
    );
    assert_eq!(save(&source), original);
}

#[test]
fn malformed_and_overflowing_selections_fail_without_a_partial_edit() {
    let xml = XML
        // A minimum of nine plus ten units of group padding overflows by one.
        .replace("<x>10</x><y>10</y>", "<x>9</x><y>10</y>")
        .replace("<x>90</x><y>14</y>", "<x>2147483647</x><y>14</y>")
        .replace("<x>12</x><y>12</y>", "<x>2147483647</x><y>12</y>");
    let mut doc = load(&xml);
    let clip = copy(&doc, &["gain-control", "head"]).unwrap();
    for widgets in [&["section", "head"][..], &["gain-control", "absent"][..]] {
        assert_eq!(
            copy(&doc, widgets).unwrap_err(),
            EditError::MissingBsbWidget
        );
        rejects(
            &mut doc,
            group(widgets, "new-group"),
            EditError::MissingBsbWidget,
        );
    }
    assert_eq!(
        copy(&doc, &["head", "head"]).unwrap_err(),
        EditError::InvalidBsbDesign
    );
    rejects(
        &mut doc,
        group(&["head"], "H-a"),
        EditError::BsbDesignConflict,
    );
    rejects(
        &mut doc,
        group(&["gain-control", "head"], "head-group"),
        EditError::InvalidBsbDesign,
    );
    rejects(&mut doc, ungroup("head"), EditError::InvalidBsbDesign);
    rejects(&mut doc, ungroup("section"), EditError::InvalidBsbDesign);
    rejects(&mut doc, ungroup("missing"), EditError::MissingBsbWidget);
    rejects(
        &mut doc,
        paste(Some("head"), &clip, 0, 0),
        EditError::InvalidBsbDesign,
    );
    rejects(
        &mut doc,
        paste(Some("missing"), &clip, 0, 0),
        EditError::MissingBsbWidget,
    );
    rejects(
        &mut doc,
        paste(None, &clip, 11, 0),
        EditError::InvalidBsbDesign,
    );

    for invalid in [
        clip.replace("BSBLabel", "BSBUnknown"),
        clip.replace("</bsbClipboard>", "<parameterList/>\n</bsbClipboard>"),
        clip.replace(r#"bsbClipboard version="1""#, r#"bsbClipboard version="2""#),
        clip.replace("<label>Signal</label>", "<label><bad/></label>"),
        clip.replace("uniqueId=\"head\"", "uniqueId=\"gain-control\""),
        format!(
            "<bsbClipboard version=\"1\">{}{}</bsbClipboard>",
            "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBGroup\">".repeat(70),
            "</bsbObject>".repeat(70),
        ),
    ] {
        rejects(
            &mut doc,
            paste(None, &invalid, 0, 0),
            EditError::InvalidBsbDesign,
        );
    }
}

#[test]
fn paste_rejects_a_reference_with_multiple_owners_in_the_copy() {
    let xml = XML
        .replace(
            "<objectName>amount</objectName>",
            "<objectName>gain</objectName>",
        )
        .replace("<value>Example</value>", "<value>&lt;gain&gt;</value>");
    let mut doc = load(&xml);
    let clip = copy(&doc, &["section", "note"]).unwrap();
    rejects(
        &mut doc,
        paste(None, &clip, 20, 30),
        EditError::BsbDesignConflict,
    );
}

#[test]
fn clipboard_cannot_introduce_a_descending_envelope_without_a_load_warning() {
    let mut doc = load(&XML.replace("0,0 0.25,1 1,0", "0,0 0.25,1 0.5,0 1,0"));
    let copy = copy(&doc, &["envelope"]).unwrap();
    let bad = copy.replace(r#"<linePoint x="0.25""#, r#"<linePoint x="0.75""#);
    assert_ne!(copy, bad);
    rejects(
        &mut doc,
        paste(None, &bad, 40, 40),
        EditError::InvalidBsbDesign,
    );
}
