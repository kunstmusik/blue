use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbKind, BsbLineSeparator, BsbProperty, EditError, ProjectDocument,
    ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let result = document.load_xml(xml, "controls.blue", "fixture");
    assert!(result.ok, "{result:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn op(document: &ProjectDocument, edit: BsbEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(ArrangementEdit::Bsb {
        target: document.instrument_targets()[0].id.clone(),
        edit,
    }))
}

fn property(widget: &str, property: BsbProperty) -> BsbEdit {
    BsbEdit::SetProperty {
        widget: widget.into(),
        property,
    }
}

fn resize(widget: &str, width: Option<i64>, height: Option<i64>) -> BsbEdit {
    BsbEdit::Resize {
        widget: widget.into(),
        width,
        height,
    }
}

#[test]
fn model_dimensions_round_trip_and_wrong_axes_preserve_redo() {
    let mut document = load(XML);
    let decorated = document.to_csd().unwrap();
    for (widget, width, height, field) in [
        ("section", Some(402), Some(200), "<width>402</width>"),
        ("gain-control", None, Some(92), "<knobWidth>92</knobWidth>"),
        ("amount", Some(126), None, "<sliderWidth>126</sliderWidth>"),
        ("mix", None, Some(120), "<sliderHeight>120</sliderHeight>"),
        ("H-bank", Some(130), None, "<sliderWidth>130</sliderWidth>"),
        (
            "V-bank",
            None,
            Some(135),
            "<sliderHeight>135</sliderHeight>",
        ),
        (
            "note",
            Some(113),
            None,
            "<textFieldWidth>113</textFieldWidth>",
        ),
        (
            "sample",
            Some(115),
            None,
            "<textFieldWidth>115</textFieldWidth>",
        ),
        ("pad", Some(200), Some(154), "<height>154</height>"),
        (
            "envelope",
            Some(192),
            Some(86),
            "<canvasHeight>86</canvasHeight>",
        ),
    ] {
        let before = (save(&document), document.history_state());
        let edit = op(&document, resize(widget, width, height));
        let committed = document.submit(edit).unwrap().unwrap();
        let authored = save(&document);
        assert!(authored.contains(field), "missing {field}");
        assert_ne!(document.history_state(), before.1);
        assert_eq!(save(&load(&authored)), authored);
        let redo = document.replay(&committed.inverse).unwrap();
        assert_eq!((save(&document), document.history_state()), before);
        let revision = document.revision();
        for invalid in [
            resize("gain-control", Some(30), Some(32)),
            resize("mix", Some(100), None),
            resize("head", Some(100), None),
            resize("pad", Some(0), Some(42)),
            resize("section", Some(i64::MAX), None),
        ] {
            assert_eq!(
                document.submit(op(&document, invalid)).unwrap_err(),
                EditError::InvalidBsbDesign
            );
        }
        assert_eq!(document.revision(), revision);
        assert!(
            document
                .submit(op(&document, resize("section", None, None)))
                .unwrap()
                .is_none()
        );
        document.replay(&redo.inverse).unwrap();
        assert_eq!(save(&document), authored);
    }
    assert_eq!(document.to_csd().unwrap(), decorated);
}

#[test]
fn properties_keep_stored_text_style_flags_and_siblings() {
    let mut document = load(XML);
    let target = document.instrument_targets()[0].id.clone();
    let original = document.bsb_interface(&target).unwrap();
    let authored_name = "  Spaces \t\r\n <>& 🎵  ";
    for edit in [
        property(
            "section",
            BsbProperty::GroupName {
                value: authored_name.into(),
            },
        ),
        property("section", BsbProperty::TitleEnabled { value: false }),
        property(
            "section",
            BsbProperty::BackgroundColor {
                value: "0xA97301C9".into(),
            },
        ),
        property(
            "section",
            BsbProperty::BorderColor {
                value: "0x33445500".into(),
            },
        ),
        property(
            "section",
            BsbProperty::LabelTextColor {
                value: "0xFBDD80FF".into(),
            },
        ),
        property(
            "head",
            BsbProperty::Label {
                value: authored_name.into(),
            },
        ),
        property(
            "head",
            BsbProperty::Font {
                family: "Uninstalled Serif".into(),
                size: 19,
                style: 2,
            },
        ),
        property("gain-control", BsbProperty::LabelEnabled { value: false }),
        property(
            "gain-control",
            BsbProperty::ValueDisplayEnabled { value: false },
        ),
        property("tone", BsbProperty::Randomizable { value: false }),
        property(
            "out",
            BsbProperty::Comment {
                value: authored_name.into(),
            },
        ),
        property("wave", BsbProperty::FontSize { value: 17 }),
        property("sample", BsbProperty::StringChannelEnabled { value: true }),
        property("H-bank", BsbProperty::Gap { value: 8 }),
        property("envelope", BsbProperty::Locked { value: true }),
        property("envelope", BsbProperty::RelativeXValues { value: false }),
        property("envelope", BsbProperty::LeadingZero { value: false }),
        property(
            "envelope",
            BsbProperty::Separator {
                value: BsbLineSeparator::Comma,
            },
        ),
        property("envelope", BsbProperty::XMax { value: 8.0 }),
    ] {
        let operation = op(&document, edit.clone());
        let changed = document.submit(operation.clone()).unwrap();
        assert!(changed.is_some(), "{edit:?}");
        assert!(document.submit(op(&document, edit)).unwrap().is_none());
    }
    let authored = save(&document);
    let reopened = load(&authored);
    let projection = document.bsb_interface(&target).unwrap();
    assert_eq!(save(&reopened), authored);
    assert_eq!(
        reopened
            .bsb_interface(&reopened.instrument_targets()[0].id)
            .unwrap(),
        projection
    );
    assert_eq!(projection.widgets[3], original.widgets[3]);
    assert_eq!(projection.widgets[2].comment, authored_name);
    let BsbKind::Group {
        title,
        title_enabled,
        background_color,
        border_color,
        label_text_color,
        children,
        ..
    } = &projection.widgets[0].kind
    else {
        panic!("expected group")
    };
    assert_eq!(title, authored_name);
    assert!(!title_enabled);
    assert_eq!(background_color, "0xa97301c9");
    assert_eq!(border_color, "0x33445500");
    assert_eq!(label_text_color, "0xfbdd80ff");
    let BsbKind::Label { label, font } = &children[1].kind else {
        panic!("expected label")
    };
    assert_eq!(label, authored_name);
    assert_eq!(
        (font.name.as_str(), font.size, font.style),
        ("Uninstalled Serif", 19.0, 2)
    );
    let state = (save(&document), document.revision());
    for edit in [
        property(
            "section",
            BsbProperty::BorderColor {
                value: "0x112233".into(),
            },
        ),
        property(
            "head",
            BsbProperty::Label {
                value: "bad\0".into(),
            },
        ),
        property(
            "head",
            BsbProperty::Font {
                family: "Sans".into(),
                size: 10,
                style: 4,
            },
        ),
        property("wave", BsbProperty::FontSize { value: 37 }),
        property("out", BsbProperty::TitleEnabled { value: true }),
        property(
            "envelope",
            BsbProperty::XMax {
                value: f64::INFINITY,
            },
        ),
    ] {
        assert_eq!(
            document.submit(op(&document, edit)).unwrap_err(),
            EditError::InvalidBsbDesign
        );
    }
    assert_eq!((save(&document), document.revision()), state);
}

#[test]
fn range_and_resolution_keep_parameter_identity_and_reject_unsafe_presets() {
    let mut document = load(XML);
    let target = document.instrument_targets()[0].id.clone();
    let before = document.to_csd().unwrap();
    let range = property(
        "gain-control",
        BsbProperty::Range {
            minimum: 0.,
            maximum: 2.,
        },
    );
    let changed = document.submit(op(&document, range)).unwrap().unwrap();
    let authored = document.bsb_interface(&target).unwrap();
    assert!(authored.preset_modified);
    assert!(before.contains("gk_blue_auto0 init 0.25"));
    assert!(
        document
            .to_csd()
            .unwrap()
            .contains("gk_blue_auto0 init 0.5")
    );
    let BsbKind::Group { children, .. } = &authored.widgets[0].kind else {
        panic!("expected group")
    };
    let BsbKind::Knob {
        binding,
        min,
        max,
        value,
        ..
    } = &children[0].kind
    else {
        panic!("expected knob")
    };
    assert_eq!((*min, *max, *value), (0., 2., 0.5));
    assert_eq!(binding.parameter_id.as_deref(), Some("gain-id"));
    assert_eq!(binding.fixed_value, Some(0.5));
    let xml = save(&document);
    assert_eq!(save(&load(&xml)), xml);
    let redo = document.replay(&changed.inverse).unwrap();
    assert_eq!(document.to_csd().unwrap(), before);
    let bound = property(
        "gain-control",
        BsbProperty::Range {
            minimum: 0.3,
            maximum: 1.,
        },
    );
    assert_eq!(
        document.submit(op(&document, bound)).unwrap_err(),
        EditError::BsbDesignConflict
    );
    document.replay(&redo.inverse).unwrap();

    for edit in [
        property("amount", BsbProperty::AutomationAllowed { value: true }),
        property(
            "amount",
            BsbProperty::Resolution {
                value: "0.250".into(),
            },
        ),
        property(
            "pad",
            BsbProperty::XRange {
                minimum: -1.,
                maximum: 1.,
            },
        ),
        property(
            "pad",
            BsbProperty::YRange {
                minimum: 0.,
                maximum: 2.,
            },
        ),
        property(
            "H-bank",
            BsbProperty::Resolution {
                value: "0.250".into(),
            },
        ),
        property(
            "V-bank",
            BsbProperty::Range {
                minimum: 0.,
                maximum: 2.,
            },
        ),
        property(
            "depth",
            BsbProperty::Range {
                minimum: 0.,
                maximum: 2.,
            },
        ),
    ] {
        assert!(document.submit(op(&document, edit)).unwrap().is_some());
    }
    let xml = save(&document);
    let current = document.bsb_interface(&target).unwrap();
    let BsbKind::Group { children, .. } = &current.widgets[0].kind else {
        panic!("expected group")
    };
    let BsbKind::Slider {
        binding,
        resolution,
        value,
        ..
    } = &children[2].kind
    else {
        panic!("expected slider")
    };
    assert!(binding.parameter_id.is_some());
    assert_eq!(binding.fixed_value, Some(0.));
    assert_eq!(binding.parameter_resolution, Some(0.25));
    assert_eq!(*value, 0.);
    assert_eq!(resolution.text, "0.250");
    assert_eq!(save(&load(&xml)), xml);
}

#[test]
fn automation_permission_does_not_replace_live_or_recorded_data() {
    let active = XML.replace(
        r#"name="gain" uniqueId="gain-id""#,
        r#"name="gain" uniqueId="gain-id" automationEnabled="true""#,
    );
    let mut document = load(&active);
    let before = (save(&document), document.revision());
    let disable = property(
        "gain-control",
        BsbProperty::AutomationAllowed { value: false },
    );
    assert_eq!(
        document.submit(op(&document, disable.clone())).unwrap_err(),
        EditError::BsbAutomation
    );
    let range = property(
        "gain-control",
        BsbProperty::Range {
            minimum: 0.0,
            maximum: 2.0,
        },
    );
    assert_eq!(
        document.submit(op(&document, range.clone())).unwrap_err(),
        EditError::BsbDesignConflict
    );
    assert_eq!((save(&document), document.revision()), before);

    let recorded = XML.replace(
        r#"value="0.25" bdresolution="-1"/>"#,
        r#"value="0.25" bdresolution="-1"><points><point time="0" value="0.25"/></points></parameter>"#,
    );
    let mut document = load(&recorded);
    let before = (save(&document), document.revision());
    assert_eq!(
        document.submit(op(&document, range)).unwrap_err(),
        EditError::BsbDesignConflict
    );
    assert_eq!((save(&document), document.revision()), before);
    document.submit(op(&document, disable)).unwrap().unwrap();
    let xml = save(&document);
    assert!(xml.contains(r#"uniqueId="gain-id""#));
    assert!(xml.contains(r#"<linePoint x="0.0" y="0.25""#));
    assert_eq!(save(&load(&xml)), xml);
}

#[test]
fn enabling_a_raw_whitespace_binding_cannot_create_a_second_binding_on_reload() {
    let source = XML
        .replace(
            "<objectName>gain</objectName>",
            "<objectName> gain </objectName>",
        )
        .replace(
            r#"name="gain" uniqueId="gain-id""#,
            r#"name=" gain " uniqueId="gain-id""#,
        )
        .replace(
            "<automationAllowed>true</automationAllowed>",
            "<automationAllowed>false</automationAllowed>",
        );
    let mut document = load(&source);
    let before = (save(&document), document.revision());
    let enable = property(
        "gain-control",
        BsbProperty::AutomationAllowed { value: true },
    );
    assert_eq!(
        document.submit(op(&document, enable)).unwrap_err(),
        EditError::AmbiguousBsbBinding
    );
    assert_eq!((save(&document), document.revision()), before);
}
