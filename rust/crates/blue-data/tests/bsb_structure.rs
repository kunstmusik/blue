use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbKind, BsbWidgetType, EditError, ProjectChange,
    ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "controls.blue", "designer");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn state(doc: &ProjectDocument) -> BsbInterface {
    doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap()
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

fn add(parent: Option<&str>, widget: &str, kind: BsbWidgetType) -> BsbEdit {
    BsbEdit::AddWidget {
        parent: parent.map(str::to_owned),
        widget: widget.to_owned(),
        kind,
        x: 30,
        y: 40,
    }
}

fn remove(widgets: &[&str]) -> BsbEdit {
    BsbEdit::RemoveWidgets {
        widgets: widgets.iter().map(|id| (*id).to_owned()).collect(),
    }
}

fn rename(widget: &str, name: &str) -> BsbEdit {
    BsbEdit::RenameWidget {
        widget: widget.to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn reject_unreadable_ids_and_preserve_indirect_and_assignment_tokens() {
    let mut doc = load(&XML.replace("<value>Example</value>", "<value>&lt;mix&gt;</value>"));
    rejects(
        &mut doc,
        add(None, "\u{85}", BsbWidgetType::Knob),
        EditError::InvalidBsbDesign,
    );
    for name in ["INSTR_ID", "INSTR_NAME"] {
        rejects(&mut doc, rename("tone", name), EditError::BsbDesignConflict);
    }
    rejects(
        &mut doc,
        rename("mix", "level"),
        EditError::BsbDesignConflict,
    );
    rejects(&mut doc, remove(&["mix"]), EditError::BsbDesignConflict);
}

#[test]
fn assigning_a_binding_name_avoids_orphaned_automation_ids() {
    let xml = XML.replace("<objectName>gain</objectName>","<objectName/>")
        .replace(r#"<parameter name="gain" uniqueId="gain-id" min="0" max="1" value="0.25" bdresolution="-1"/>"#,"")
        .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Layer 1"><parameterId>bsb-design-gain-control-parameter-0</parameterId>"#);
    let mut doc = load(&xml);
    submit(&mut doc, rename("gain-control", "level"));
    let after = save(&doc);
    assert!(after.contains("<parameterId>bsb-design-gain-control-parameter-0</parameterId>"));
    assert!(after.contains(r#"name="level""#));
    assert!(!after.contains(r#"uniqueId="bsb-design-gain-control-parameter-0""#));
    assert_eq!(save(&load(&after)), after);
}

#[test]
fn new_checkboxes_have_discrete_parameters() {
    let mut doc = load(XML);
    submit(&mut doc, add(None, "check", BsbWidgetType::CheckBox));
    submit(
        &mut doc,
        BsbEdit::SetProperty {
            widget: "tone".into(),
            property: blue_data::project::BsbProperty::AutomationAllowed { value: true },
        },
    );
    let xml = save(&doc);
    for name in ["tone", "bsbObj1"] {
        assert!(xml.lines().any(|line| line.contains("<parameter ")
            && line.contains(&format!(r#"name="{name}""#))
            && line.contains(r#"bdresolution="1""#)));
    }
}

#[test]
fn construct_each_family_inside_a_nested_group_and_reopen() {
    use BsbWidgetType::*;

    let mut doc = load(XML);
    let group_change = submit(&mut doc, add(Some("section"), "new-group", Group));
    let group_only = save(&doc);
    let kinds = [
        Label,
        Knob,
        HSlider,
        VSlider,
        HSliderBank,
        VSliderBank,
        CheckBox,
        Dropdown,
        SubChannelDropdown,
        TextField,
        FileSelector,
        LineObject,
        Value,
        XyController,
    ];

    let first = submit(&mut doc, add(Some("new-group"), "widget-0", Label));
    let with_label = save(&doc);
    let redo = doc.replay(&first.inverse).unwrap();
    assert_eq!(save(&doc), group_only);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), with_label);

    for (index, kind) in kinds.into_iter().enumerate().skip(1) {
        submit(
            &mut doc,
            add(Some("new-group"), &format!("widget-{index}"), kind),
        );
    }
    let designed = state(&doc);
    let BsbKind::Group { children, .. } = &designed.widgets[0].kind else {
        panic!("section disappeared")
    };
    let BsbKind::Group { children, .. } = &children.last().unwrap().kind else {
        panic!("nested group disappeared")
    };
    assert_eq!(children.len(), kinds.len());
    for (index, widget) in children.iter().enumerate() {
        assert_eq!(widget.id, format!("widget-{index}"));
        assert_eq!(widget.name, format!("bsbObj{}", index + 2));
        assert_eq!((widget.x, widget.y), (30, 40));
    }
    assert!(matches!(
        &children[1].kind,
        BsbKind::Knob { label_enabled: true, binding, .. }
            if binding.parameter_id.is_some() && binding.automation_allowed
    ));
    assert!(matches!(
        &children[4].kind,
        BsbKind::SliderBank { sliders, resolution, .. }
            if sliders.len() == 1 && sliders[0].id == "widget-4-slider" && resolution.text == "0.1"
    ));
    assert!(matches!(
        &children[10].kind,
        BsbKind::FileSelector {
            string_channel_enabled: true,
            ..
        }
    ));
    assert_eq!(state(&load(&save(&doc))), designed);
    assert_eq!(
        doc.replay(&group_change.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn rename_remaps_unambiguous_preset_and_parameter_names_without_changing_identity() {
    let mut doc = load(&XML.replace("&lt;gain&gt;", "0.25"));
    let before = (save(&doc), doc.history_state());
    let change = submit(&mut doc, rename("gain-control", "level"));
    let renamed = save(&doc);
    assert!(renamed.contains(r#"<parameter uniqueId="gain-id" name="level""#));
    assert!(renamed.contains(r#"<setting name="level">ver2:0.5</setting>"#));
    assert!(!renamed.contains(r#"<setting name="gain">"#));
    assert!(
        doc.submit(operation(&doc, rename("gain-control", "level")))
            .unwrap()
            .is_none()
    );

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!((save(&doc), doc.history_state()), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), renamed);
    let mut reopened = load(&renamed);
    submit(
        &mut reopened,
        BsbEdit::Recall {
            preset: "loud".into(),
        },
    );
    let authored = state(&reopened);
    let BsbKind::Group { children, .. } = &authored.widgets[0].kind else {
        panic!("section disappeared")
    };
    assert!(matches!(
        &children[0].kind,
        BsbKind::Knob { value, binding, .. }
          if *value == 0.5 && binding.parameter_id.as_deref() == Some("gain-id")
    ));
}

#[test]
fn remove_nested_controls_and_restore_their_order_bindings_and_presets() {
    let mut doc = load(&XML.replace("&lt;gain&gt;", "0.25"));
    let before = (save(&doc), doc.history_state(), state(&doc));
    let change = submit(&mut doc, remove(&["head", "gain-control"]));
    let removed = save(&doc);
    assert!(!removed.contains("gain-id"));
    assert!(!removed.contains("gain-control"));
    assert!(!removed.contains(r#"uniqueId="head""#));
    assert!(!removed.contains(r#"<setting name="gain">"#));
    assert!(removed.contains(r#"<setting name="wave">id:sine</setting>"#));
    assert_eq!(state(&load(&removed)), state(&doc));
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!((save(&doc), doc.history_state(), state(&doc)), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), removed);
}

#[test]
fn reject_conflicts_and_stale_or_repeated_targets_atomically() {
    use BsbWidgetType::Knob;

    let xml = XML.replace(
        r#"<setting name="wave">id:sine</setting>"#,
        r#"<setting name="wave">id:sine</setting><setting name="retired">ver2:0.8</setting>"#,
    );
    let mut doc = load(&xml);
    for name in ["padX", "partials_0", "envelope_curve", "retired", "gain"] {
        rejects(&mut doc, rename("tone", name), EditError::BsbDesignConflict);
    }
    rejects(
        &mut doc,
        rename("tone", " bad"),
        EditError::InvalidBsbDesign,
    );
    rejects(
        &mut doc,
        rename("tone", "bad<name"),
        EditError::InvalidBsbDesign,
    );
    rejects(
        &mut doc,
        add(None, "H-a", Knob),
        EditError::BsbDesignConflict,
    );
    rejects(
        &mut doc,
        add(Some("head"), "fresh", Knob),
        EditError::InvalidBsbDesign,
    );
    rejects(
        &mut doc,
        add(Some("missing"), "fresh", Knob),
        EditError::MissingBsbWidget,
    );
    rejects(
        &mut doc,
        remove(&["tone", "tone"]),
        EditError::InvalidBsbDesign,
    );
    rejects(
        &mut doc,
        remove(&["tone", "missing"]),
        EditError::MissingBsbWidget,
    );
    rejects(
        &mut doc,
        remove(&["section", "tone"]),
        EditError::MissingBsbWidget,
    );
    rejects(
        &mut doc,
        remove(&["head", "gain-control"]),
        EditError::BsbDesignConflict,
    );
    rejects(
        &mut doc,
        rename("gain-control", "level"),
        EditError::BsbDesignConflict,
    );
}

#[test]
fn reject_removal_of_automated_or_score_referenced_parameters() {
    let xml = XML.replace("&lt;gain&gt;", "0.25");
    let mut automated = load(&xml.replace(
        r#"name="gain" uniqueId="gain-id""#,
        r#"name="gain" uniqueId="gain-id" automationEnabled="true""#,
    ));
    rejects(
        &mut automated,
        remove(&["gain-control"]),
        EditError::BsbDesignConflict,
    );

    let mut recorded = load(&xml.replace(
        r#"value="0.25" bdresolution="-1"/>"#,
        r#"value="0.25" bdresolution="-1"><points><point time="0" value="0.25"/></points></parameter>"#,
    ));
    rejects(
        &mut recorded,
        remove(&["gain-control"]),
        EditError::BsbDesignConflict,
    );

    let mut referenced = load(&xml.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>gain-id</parameterId>"#,
    ));
    rejects(
        &mut referenced,
        remove(&["gain-control"]),
        EditError::ArrangementAutomationReference,
    );
    let change = submit(&mut referenced, rename("gain-control", "level"));
    let current = save(&referenced);
    assert!(current.contains("<parameterId>gain-id</parameterId>"));
    assert!(current.contains(r#"<parameter uniqueId="gain-id" name="level""#));
    referenced.replay(&change.inverse).unwrap();
    assert!(save(&referenced).contains("<parameterId>gain-id</parameterId>"));
}

#[test]
fn slider_bank_count_is_reversible_and_rejects_invalid_counts() {
    use blue_data::project::BsbProperty;
    let mut doc = load(XML);
    for kind in [BsbWidgetType::HSliderBank, BsbWidgetType::VSliderBank] {
        let id = if matches!(kind, BsbWidgetType::HSliderBank) {
            "h-new"
        } else {
            "v-new"
        };
        submit(&mut doc, add(None, id, kind));
        let before = save(&doc);
        let edit = |value| BsbEdit::SetProperty {
            widget: id.into(),
            property: BsbProperty::SliderCount { value },
        };
        let change = submit(&mut doc, edit(3));
        let grown = save(&doc);
        assert_eq!(save(&load(&grown)), grown);
        assert!(grown.contains(&format!("{id}-slider-1")));
        assert!(grown.contains(&format!("{id}-slider-2")));
        doc.to_csd().unwrap();
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(save(&doc), before);
        assert!(doc.submit(operation(&doc, edit(1))).unwrap().is_none());
        rejects(&mut doc, edit(0), EditError::InvalidBsbDesign);
        rejects(&mut doc, edit(1025), EditError::InvalidBsbDesign);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), grown);
        let trim = submit(&mut doc, edit(1));
        assert!(!save(&doc).contains(&format!("{id}-slider-2")));
        doc.replay(&trim.inverse).unwrap();
        assert_eq!(save(&doc), grown);
    }
}

#[test]
fn slider_bank_count_preserves_presets_and_automated_members() {
    use blue_data::project::BsbProperty;
    let edit = |widget: &str, value| BsbEdit::SetProperty {
        widget: widget.into(),
        property: BsbProperty::SliderCount { value },
    };
    let mut preset = load(XML);
    rejects(&mut preset, edit("H-bank", 3), EditError::BsbDesignConflict);
    let xml = XML.replace("</parameterList>", r#"<parameter name="weights_1" uniqueId="weights-1" min="0" max="1" value="0.25" bdresolution="0.125" automationEnabled="true"/></parameterList>"#);
    let mut automated = load(&xml);
    rejects(
        &mut automated,
        edit("V-bank", 1),
        EditError::BsbDesignConflict,
    );
}

#[test]
fn slider_bank_count_rejects_referenced_tail_and_oversized_identity_atomically() {
    use blue_data::project::BsbProperty;
    let edit = |widget: &str, value| BsbEdit::SetProperty {
        widget: widget.into(),
        property: BsbProperty::SliderCount { value },
    };
    let mut doc = load(XML);
    rejects(&mut doc, edit("V-bank", 1), EditError::BsbDesignConflict);
    let long_id = "x".repeat(1000);
    submit(&mut doc, add(None, &long_id, BsbWidgetType::HSliderBank));
    rejects(&mut doc, edit(&long_id, 100), EditError::InvalidBsbDesign);
}

#[test]
fn grown_bank_member_value_is_substituted_in_csd_and_survives_reload() {
    use blue_data::project::BsbProperty;
    let xml = XML
        .replace(
            "; other controls &lt;partials_0&gt;",
            "; grown-value &lt;weights_2&gt;\n; other controls &lt;partials_0&gt;",
        )
        .replace(
            "<objectName>weights</objectName>",
            "<objectName>weights</objectName><automationAllowed>false</automationAllowed>",
        );
    let mut doc = load(&xml);
    submit(
        &mut doc,
        BsbEdit::SetProperty {
            widget: "V-bank".into(),
            property: BsbProperty::SliderCount { value: 3 },
        },
    );
    submit(
        &mut doc,
        BsbEdit::SetSlider {
            widget: "V-bank".into(),
            index: 2,
            value: 0.625,
        },
    );
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("; grown-value 0.625"), "{csd}");
    assert_eq!(load(&save(&doc)).to_csd().unwrap(), csd);
}
