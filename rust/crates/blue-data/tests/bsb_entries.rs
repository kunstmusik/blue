use blue_data::project::{
    ArrangementEdit, BsbDropdownItemEdit, BsbEdit, BsbKind, BsbLine, BsbLineEdit, BsbWidget,
    EditError, ProjectDocument, ProjectOperation,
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

fn operation(document: &ProjectDocument, edit: BsbEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(ArrangementEdit::Bsb {
        target: document.instrument_targets()[0].id.clone(),
        edit,
    }))
}

/// Commit one edit and prove that undo, redo and reopen restore exact states.
fn submit(document: &mut ProjectDocument, edit: BsbEdit) {
    let before = save(document);
    let edit = operation(document, edit);
    let committed = document.submit(edit).unwrap().expect("a change");
    let authored = save(document);
    assert_ne!(authored, before);
    assert_eq!(save(&load(&authored)), authored);
    let redo = document.replay(&committed.inverse).unwrap();
    assert_eq!(save(document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(document), authored);
}

fn rejects(document: &mut ProjectDocument, edit: BsbEdit, error: EditError) {
    let before = (
        save(document),
        document.history_state(),
        document.revision(),
    );
    let edit = operation(document, edit);
    assert_eq!(document.submit(edit).unwrap_err(), error);
    assert_eq!(
        (
            save(document),
            document.history_state(),
            document.revision()
        ),
        before
    );
}

fn unchanged(document: &mut ProjectDocument, edit: BsbEdit) {
    let edit = operation(document, edit);
    assert!(document.submit(edit).unwrap().is_none());
}

fn find(widgets: &[BsbWidget], id: &str) -> Option<BsbWidget> {
    widgets.iter().find_map(|widget| match &widget.kind {
        _ if widget.id == id => Some(widget.clone()),
        BsbKind::Group { children, .. } => find(children, id),
        _ => None,
    })
}

fn widget(document: &ProjectDocument, id: &str) -> BsbWidget {
    let target = document.instrument_targets()[0].id.clone();
    find(&document.bsb_interface(&target).unwrap().widgets, id).unwrap()
}

/// Item IDs in list order and the selected ID.
fn choices(document: &ProjectDocument) -> (Vec<String>, Option<String>) {
    let BsbKind::Dropdown {
        items,
        selected_index,
        ..
    } = widget(document, "wave").kind
    else {
        panic!("dropdown");
    };
    let ids: Vec<_> = items.iter().map(|item| item.id.clone()).collect();
    let selected = ids.get(selected_index).cloned();
    (ids, selected)
}

fn lines(document: &ProjectDocument) -> Vec<BsbLine> {
    let BsbKind::LineObject { lines, .. } = widget(document, "envelope").kind else {
        panic!("line object");
    };
    lines
}

fn item(edit: BsbDropdownItemEdit) -> BsbEdit {
    BsbEdit::DropdownItem {
        widget: "wave".into(),
        edit,
    }
}

fn line(edit: BsbLineEdit) -> BsbEdit {
    BsbEdit::LineDefinition {
        widget: "envelope".into(),
        edit,
    }
}

fn add(id: &str) -> BsbEdit {
    item(BsbDropdownItemEdit::Add { item: id.into() })
}
fn remove(id: &str) -> BsbEdit {
    item(BsbDropdownItemEdit::Remove { item: id.into() })
}
fn move_item(id: &str, to: usize) -> BsbEdit {
    item(BsbDropdownItemEdit::Move {
        item: id.into(),
        to,
    })
}
fn rename_line(index: usize, expected: &str, name: &str) -> BsbEdit {
    line(BsbLineEdit::SetName {
        index,
        expected: expected.into(),
        name: name.into(),
    })
}
fn remove_line(index: usize, expected: &str) -> BsbEdit {
    line(BsbLineEdit::Remove {
        index,
        expected: expected.into(),
    })
}
fn range(minimum: f64, maximum: f64) -> BsbEdit {
    line(BsbLineEdit::SetRange {
        index: 0,
        expected: "curve".into(),
        minimum,
        maximum,
    })
}

/// The fixture without its presets, so that only the tested reference exists.
fn without_presets() -> String {
    let start = XML.find("<presetGroup name=\"Presets\"").unwrap();
    let end = XML.rfind("</presetGroup>").unwrap() + "</presetGroup>".len();
    format!("{}{}", &XML[..start], &XML[end..])
}

/// An automatable dropdown with three items and one bound parameter.
fn automated(enabled: bool, points: &str) -> String {
    without_presets()
        .replace(
            "<objectName>wave</objectName>",
            "<objectName>wave</objectName><automationAllowed>true</automationAllowed>",
        )
        .replace(
            "<value>2</value></bsbDropdownItem></bsbDropdownItemList>",
            "<value>2</value></bsbDropdownItem><bsbDropdownItem uniqueId=\"saw\"><name>Saw</name><value>3</value></bsbDropdownItem></bsbDropdownItemList>",
        )
        .replace(
            "</parameterList>",
            &format!("<parameter name=\"wave\" uniqueId=\"wave-id\" min=\"0\" max=\"2\" value=\"0\" bdresolution=\"1\" automationEnabled=\"{enabled}\"><line version=\"2\" min=\"0\" max=\"2\" bdresolution=\"1\">{points}</line></parameter></parameterList>"),
        )
}

#[test]
fn dropdown_items_are_added_edited_moved_and_removed_as_single_steps() {
    let mut document = load(&without_presets());
    submit(&mut document, add("new"));
    assert!(save(&document).contains("<bsbDropdownItem uniqueId=\"new\">\n"));
    let BsbKind::Dropdown { items, .. } = widget(&document, "wave").kind else {
        panic!()
    };
    assert_eq!(
        (items[2].name.as_str(), items[2].value.as_str()),
        ("New Item", "2")
    );
    submit(
        &mut document,
        item(BsbDropdownItemEdit::SetName {
            item: "new".into(),
            name: "Noise & <hum>".into(),
        }),
    );
    submit(
        &mut document,
        item(BsbDropdownItemEdit::SetValue {
            item: "new".into(),
            value: String::new(),
        }),
    );
    unchanged(
        &mut document,
        item(BsbDropdownItemEdit::SetValue {
            item: "new".into(),
            value: String::new(),
        }),
    );

    // The selected item keeps its identity while others move around it.
    assert_eq!(choices(&document).1.as_deref(), Some("sine"));
    submit(&mut document, move_item("sine", 1));
    assert_eq!(choices(&document).0, ["square", "sine", "new"]);
    assert_eq!(choices(&document).1.as_deref(), Some("sine"));
    submit(&mut document, move_item("new", 0));
    assert_eq!(choices(&document).1.as_deref(), Some("sine"));
    unchanged(&mut document, move_item("new", 0));
    // new, square, sine: removing an earlier item keeps the selection.
    submit(&mut document, remove("new"));
    assert_eq!(choices(&document).1.as_deref(), Some("sine"));
    submit(&mut document, add("tail"));
    // Removing the selected item selects the one that takes its place.
    submit(&mut document, remove("sine"));
    assert_eq!(choices(&document).1.as_deref(), Some("tail"));
    // ... or the last one.
    submit(&mut document, remove("tail"));
    assert_eq!(choices(&document).1.as_deref(), Some("square"));
    submit(&mut document, remove("square"));
    assert_eq!(choices(&document), (vec![], None));
    submit(&mut document, add("again"));
    assert_eq!(choices(&document).1.as_deref(), Some("again"));
}

#[test]
fn dropdown_refusals_leave_the_document_unchanged() {
    let mut document = load(XML);
    let missing = EditError::StaleBsbEntry;
    rejects(&mut document, remove("gone"), missing);
    rejects(&mut document, move_item("gone", 0), missing);
    rejects(
        &mut document,
        move_item("sine", 2),
        EditError::InvalidBsbDesign,
    );
    rejects(&mut document, add("sine"), EditError::BsbDesignConflict);
    rejects(&mut document, add(" "), EditError::InvalidBsbDesign);
    rejects(
        &mut document,
        item(BsbDropdownItemEdit::SetName {
            item: "sine".into(),
            name: "\u{0}".into(),
        }),
        EditError::InvalidBsbDesign,
    );
    // Both items are stored in presets.
    rejects(&mut document, remove("square"), EditError::BsbEntryInUse);
    rejects(&mut document, remove("sine"), EditError::BsbEntryInUse);
    // Identity based presets allow reordering.
    submit(&mut document, move_item("square", 0));

    // A historical index preset would silently select another item.
    let mut indexed = load(&XML.replace("id:square", "ver2:1"));
    rejects(
        &mut indexed,
        move_item("square", 0),
        EditError::BsbEntryInUse,
    );
    // A historical value preset would no longer load.
    let mut valued = load(
        &XML.replace("id:square", "two")
            .replace("<value>2</value>", "<value>two</value>"),
    );
    rejects(
        &mut valued,
        item(BsbDropdownItemEdit::SetValue {
            item: "square".into(),
            value: "7".into(),
        }),
        EditError::BsbEntryInUse,
    );
}

#[test]
fn automated_dropdown_range_follows_the_items_and_protects_curves() {
    let points = "<linePoint x=\"0\" y=\"0\"/><linePoint x=\"1\" y=\"1\"/>";
    let mut document = load(&automated(true, points));
    submit(&mut document, add("noise"));
    assert!(
        save(&document)
            .contains("uniqueId=\"wave-id\" name=\"wave\" label=\"\" min=\"0.0\" max=\"3.0\"")
    );
    submit(&mut document, remove("noise"));
    submit(&mut document, remove("saw"));
    assert!(
        save(&document)
            .contains("uniqueId=\"wave-id\" name=\"wave\" label=\"\" min=\"0.0\" max=\"1.0\"")
    );
    rejects(&mut document, remove("square"), EditError::BsbEntryInUse);
    rejects(&mut document, remove("sine"), EditError::BsbEntryInUse);
}

/// The stored points of the bound dropdown parameter.
fn curve(document: &ProjectDocument) -> Vec<(f64, f64)> {
    document
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|parameter| parameter.id == "wave-id")
        .unwrap()
        .points
}

#[test]
fn disabled_automation_never_blocks_a_removal() {
    // Flat at the last index, as a Machine pasted from a library stores it.
    let flat = "<linePoint x=\"0\" y=\"2\"/><linePoint x=\"1\" y=\"2\"/>";
    let mut document = load(&automated(false, flat));
    let original = save(&document);
    submit(&mut document, remove("saw"));
    assert_eq!(curve(&document), [(0., 1.), (1., 1.)]);
    assert_eq!(save(&load(&save(&document))), save(&document));
    let change = {
        let edit = operation(&document, remove("sine"));
        document.submit(edit).unwrap().unwrap()
    };
    assert_eq!(curve(&document), [(0., 0.), (1., 0.)]);
    document.replay(&change.inverse).unwrap();
    assert_eq!(curve(&document), [(0., 1.), (1., 1.)]);
    assert_ne!(save(&document), original);

    // Points that stay inside the range are left alone.
    let points = "<linePoint x=\"0\" y=\"0\"/><linePoint x=\"1\" y=\"1\"/>";
    let mut inside = load(&automated(false, points));
    submit(&mut inside, remove("saw"));
    submit(&mut inside, remove("sine"));
    assert_eq!(curve(&inside), [(0., 0.), (1., 0.)]);
}

#[test]
fn lines_are_added_edited_moved_and_removed_as_single_steps() {
    let mut document = load(&XML.replace("&lt;envelope_curve&gt;", ""));
    submit(&mut document, line(BsbLineEdit::Add {}));
    submit(&mut document, line(BsbLineEdit::Add {}));
    let added = lines(&document);
    assert_eq!(
        added
            .iter()
            .map(|line| line.name.as_str())
            .collect::<Vec<_>>(),
        ["curve", "line0", "line1"]
    );
    let new = &added[1];
    assert_eq!((new.min, new.max), (0., 1.));
    assert_eq!(new.color as u32, 0xff0000ff);
    assert_eq!(added[2].color as u32, 0xffffa500);
    assert!(new.right_bound && !new.end_points_linked);
    assert_eq!(new.resolution.text, "-1");
    assert_eq!(new.points, [(0., 0.5), (1., 0.5)]);

    submit(&mut document, rename_line(1, "line0", "Cut off"));
    assert!(save(&document).contains("name=\"Cut off\" varName=\"Cut off\""));
    unchanged(&mut document, rename_line(1, "Cut off", "Cut off"));
    submit(&mut document, range(-2., 2.));
    // Points inside the new range are not rescaled.
    assert_eq!(lines(&document)[0].points, [(0., 0.), (0.25, 1.), (1., 0.)]);
    submit(
        &mut document,
        line(BsbLineEdit::SetColor {
            index: 0,
            expected: "curve".into(),
            color: 0xff123456_u32 as i32,
        }),
    );
    submit(
        &mut document,
        line(BsbLineEdit::SetLinked {
            index: 0,
            expected: "curve".into(),
            linked: true,
        }),
    );
    assert!(lines(&document)[0].end_points_linked);
    submit(
        &mut document,
        line(BsbLineEdit::Move {
            index: 0,
            expected: "curve".into(),
            to: 2,
        }),
    );
    assert_eq!(lines(&document)[2].name, "curve");
    submit(&mut document, remove_line(0, "Cut off"));
    submit(&mut document, remove_line(1, "curve"));
    submit(&mut document, remove_line(0, "line1"));
    assert!(lines(&document).is_empty());
}

#[test]
fn linking_copies_the_first_value_to_the_last_point() {
    let mut document = load(&XML.replace("0,0 0.25,1 1,0", "0,0.25 0.5,1 1,0.75"));
    submit(
        &mut document,
        line(BsbLineEdit::SetLinked {
            index: 0,
            expected: "curve".into(),
            linked: true,
        }),
    );
    assert_eq!(lines(&document)[0].points[2], (1., 0.25));
}

#[test]
fn a_narrowed_range_clamps_points_and_keeps_the_line_editable() {
    let source = XML
        .replace("0,0 0.25,1 1,0", "0,0.9 0.25,0 1,0.9")
        .replace(
            "rightBound=\"true\"",
            "rightBound=\"true\" endPointsLinked=\"true\"",
        )
        .replace("&lt;envelope_curve&gt;", "");
    let mut document = load(&source);
    let original = lines(&document)[0].points.clone();
    let narrow = operation(&document, range(0.25, 0.5));
    let change = document.submit(narrow).unwrap().unwrap();
    let clamped = [(0., 0.5), (0.25, 0.25), (1., 0.5)];
    assert_eq!(lines(&document)[0].points, clamped);
    let authored = save(&document);
    assert_eq!(lines(&load(&authored))[0].points, clamped);
    assert_eq!(save(&load(&authored)), authored);

    let drawn = BsbEdit::SetLine {
        widget: "envelope".into(),
        index: 0,
        points: vec![(0., 0.3), (0.5, 0.4), (1., 0.3)],
    };
    let edit = operation(&document, drawn);
    let moved = document.submit(edit).unwrap().unwrap();
    document.replay(&moved.inverse).unwrap();
    assert_eq!(save(&document), authored);
    document.replay(&change.inverse).unwrap();
    assert_eq!(lines(&document)[0].points, original);
}

#[test]
fn line_refusals_leave_the_document_unchanged() {
    let mut document = load(&without_presets().replace("&lt;envelope_curve&gt;", ""));
    submit(&mut document, line(BsbLineEdit::Add {}));
    rejects(
        &mut document,
        rename_line(0, "stale", "x"),
        EditError::StaleBsbEntry,
    );
    rejects(
        &mut document,
        remove_line(2, "curve"),
        EditError::StaleBsbEntry,
    );
    rejects(
        &mut document,
        rename_line(1, "line0", "curve"),
        EditError::DuplicateBsbLineName,
    );
    for name in ["", "  ", "a:b", "a@_@b", "a<b", "a>b", "a\nb"] {
        rejects(
            &mut document,
            rename_line(1, "line0", name),
            EditError::InvalidBsbLineName,
        );
    }
    for (minimum, maximum) in [
        (1., 1.),
        (2., 1.),
        (f64::NAN, 1.),
        (0., f64::INFINITY),
        (-1e308, 1e308),
    ] {
        rejects(
            &mut document,
            range(minimum, maximum),
            EditError::InvalidBsbLineRange,
        );
    }
    rejects(
        &mut document,
        line(BsbLineEdit::Move {
            index: 0,
            expected: "curve".into(),
            to: 2,
        }),
        EditError::InvalidBsbDesign,
    );

    // Code still refers to the line.
    let mut used = load(&without_presets());
    rejects(
        &mut used,
        rename_line(0, "curve", "other"),
        EditError::BsbDesignConflict,
    );
    rejects(
        &mut used,
        remove_line(0, "curve"),
        EditError::BsbDesignConflict,
    );

    // A preset stores the line and its values.
    let preset = "<preset name=\"Soft\" uniqueId=\"soft\">\n              <setting name=\"envelope\">version=2@_@curve:0:0.1:1:0.9</setting>";
    let xml = XML
        .replace("&lt;envelope_curve&gt;", "")
        .replace("<preset name=\"Soft\" uniqueId=\"soft\">", preset);
    let mut stored = load(&xml);
    rejects(
        &mut stored,
        rename_line(0, "curve", "other"),
        EditError::BsbEntryInUse,
    );
    rejects(
        &mut stored,
        remove_line(0, "curve"),
        EditError::BsbEntryInUse,
    );
    rejects(&mut stored, range(0., 0.5), EditError::BsbEntryInUse);
    submit(&mut stored, range(0., 0.9));
}

#[test]
fn new_names_never_adopt_stale_preset_records() {
    // Recall skips records for deleted lines, in both stored forms.
    for stored in [
        "version=2@_@curve:0:0.1:1:0.9@_@line0:0:0.1:1:0.9@_@old:0:0:1:1",
        "curve:0:0.1:1:0.9@_@line0:0:0.1:1:0.9@_@old:0:0:1:1",
    ] {
        let preset = format!(
            "<preset name=\"Soft\" uniqueId=\"soft\">\n<setting name=\"envelope\">{stored}</setting>"
        );
        let xml = XML.replace("<preset name=\"Soft\" uniqueId=\"soft\">", &preset);
        let mut document = load(&xml);
        submit(&mut document, line(BsbLineEdit::Add {}));
        assert_eq!(lines(&document)[1].name, "line1");
        for name in ["line0", "old"] {
            rejects(
                &mut document,
                rename_line(1, "line1", name),
                EditError::BsbEntryInUse,
            );
        }
        submit(&mut document, rename_line(1, "line1", "fresh"));
    }
}

#[test]
fn a_playing_curve_keeps_its_items_when_they_move() {
    let line = |end: u8| format!("<linePoint x=\"0\" y=\"0\"/><linePoint x=\"1\" y=\"{end}\"/>");
    // Sweeping sine and square: neither may change its index.
    let mut document = load(&automated(true, &line(1)));
    rejects(&mut document, move_item("saw", 0), EditError::BsbEntryInUse);
    rejects(
        &mut document,
        move_item("sine", 2),
        EditError::BsbEntryInUse,
    );
    rejects(
        &mut document,
        move_item("square", 2),
        EditError::BsbEntryInUse,
    );
    // Only sine is swept: the other two may trade places.
    let mut flat = load(&automated(true, &line(0)));
    submit(&mut flat, move_item("saw", 1));
    rejects(&mut flat, move_item("sine", 1), EditError::BsbEntryInUse);
    // A disabled curve never blocks.
    let mut disabled = load(&automated(false, &line(1)));
    submit(&mut disabled, move_item("saw", 0));
}

#[test]
fn effect_definitions_edit_entries_and_keep_line_references() {
    use blue_data::project::{BsbWidgetType, EffectEdit, MixerEdit};
    let mut document = load(include_str!("../../../fixtures/mixer-insert-study.blue"));
    let target = document.mixer_snapshot().channels.last().unwrap().pre[0]
        .id
        .clone();
    let edit = |document: &mut ProjectDocument, edits: Vec<BsbEdit>| {
        let edits = edits
            .into_iter()
            .map(|edit| EffectEdit::Widget { edit })
            .collect();
        let patch = document.mixer_patch(MixerEdit::EditEffect {
            target: target.clone(),
            edits,
        });
        document.submit(ProjectOperation::Mixer(patch))
    };
    let add = |widget: &str, kind| BsbEdit::AddWidget {
        parent: None,
        widget: widget.into(),
        kind,
        x: 10,
        y: 10,
    };
    let before = save(&document);
    let change = edit(
        &mut document,
        vec![
            add("menu", BsbWidgetType::Dropdown),
            add("shape", BsbWidgetType::LineObject),
            BsbEdit::DropdownItem {
                widget: "menu".into(),
                edit: BsbDropdownItemEdit::Add { item: "a".into() },
            },
            BsbEdit::LineDefinition {
                widget: "shape".into(),
                edit: BsbLineEdit::Add {},
            },
        ],
    )
    .unwrap()
    .unwrap();
    let edited = save(&document);
    assert!(edited.contains("<bsbDropdownItem uniqueId=\"a\">"));
    assert!(edited.contains("varName=\"line0\""));
    assert_eq!(save(&load(&edited)), edited);
    document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);

    // Effect code that refers to a line keeps it from being renamed or removed.
    edit(
        &mut document,
        vec![
            add("shape", BsbWidgetType::LineObject),
            BsbEdit::LineDefinition {
                widget: "shape".into(),
                edit: BsbLineEdit::Add {},
            },
        ],
    )
    .unwrap();
    let effect = document.effect_snapshot(&target).unwrap();
    let patch = document.mixer_patch(MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Definition {
            name: effect.name,
            inputs: effect.inputs,
            outputs: effect.outputs,
            modern: effect.modern,
            code: format!("{}\n; <bsbObj1_line0>", effect.code),
            comments: effect.comments,
        }],
    });
    document.submit(ProjectOperation::Mixer(patch)).unwrap();
    let authored = save(&document);
    for line_edit in [
        BsbLineEdit::SetName {
            index: 0,
            expected: "line0".into(),
            name: "other".into(),
        },
        BsbLineEdit::Remove {
            index: 0,
            expected: "line0".into(),
        },
    ] {
        let refused = edit(
            &mut document,
            vec![BsbEdit::LineDefinition {
                widget: "shape".into(),
                edit: line_edit,
            }],
        );
        assert_eq!(refused.unwrap_err(), EditError::BsbDesignConflict);
        assert_eq!(save(&document), authored);
    }

    // A line added and removed within one draft must not leave a reference behind.
    let effect = document.effect_snapshot(&target).unwrap();
    let step = |edit| EffectEdit::Widget {
        edit: BsbEdit::LineDefinition {
            widget: "shape".into(),
            edit,
        },
    };
    let patch = document.mixer_patch(MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![
            step(BsbLineEdit::Add {}),
            step(BsbLineEdit::Remove {
                index: 1,
                expected: "line1".into(),
            }),
            EffectEdit::Definition {
                name: effect.name,
                inputs: effect.inputs,
                outputs: effect.outputs,
                modern: effect.modern,
                code: format!("{}\n; <bsbObj1_line1>", effect.code),
                comments: effect.comments,
            },
        ],
    });
    let refused = document.submit(ProjectOperation::Mixer(patch));
    assert_eq!(refused.unwrap_err(), EditError::BsbDesignConflict);
    assert_eq!(save(&document), authored);
}

#[test]
fn machine_interfaces_share_the_entry_edits() {
    use blue_data::project::{MachineEdit, ObjectPropertiesKind, SoundObjectEdit};
    let machine = r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode>
        <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>kMode = &lt;mode&gt;
; &lt;shape_line0&gt;</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="menu" version="2">
              <objectName>mode</objectName></bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject" uniqueId="shape">
              <objectName>shape</objectName><lines><line name="line0" version="2" max="1.0" min="0.0" color="-1">
                <linePoint x="0" y="0"/><linePoint x="1" y="1"/></line></lines></bsbObject></bsbObject></graphicInterface>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject>"#;
    let sine = include_str!("../../../fixtures/sine.blue");
    let mut document = load(&sine.replace("</soundLayer>", &format!("{machine}</soundLayer>")));
    let target = document
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == ObjectPropertiesKind::Machine)
        .unwrap()
        .id;
    let before = save(&document);
    let submit = |document: &mut ProjectDocument, edit: BsbEdit| {
        let patch = document.sound_object_patch(
            target.clone(),
            SoundObjectEdit::Machine {
                edit: MachineEdit::Bsb {
                    edit: Box::new(edit),
                    phase: None,
                },
            },
        );
        document.submit(ProjectOperation::SoundObject(patch))
    };
    for line_edit in [
        BsbLineEdit::SetName {
            index: 0,
            expected: "line0".into(),
            name: "other".into(),
        },
        BsbLineEdit::Remove {
            index: 0,
            expected: "line0".into(),
        },
    ] {
        let refused = submit(
            &mut document,
            BsbEdit::LineDefinition {
                widget: "shape".into(),
                edit: line_edit,
            },
        );
        assert_eq!(refused.unwrap_err(), EditError::BsbDesignConflict);
        assert_eq!(save(&document), before);
    }
    let add = BsbEdit::DropdownItem {
        widget: "menu".into(),
        edit: BsbDropdownItemEdit::Add { item: "a".into() },
    };
    let change = submit(&mut document, add).unwrap().unwrap();
    assert!(save(&document).contains("<bsbDropdownItem uniqueId=\"a\">"));
    document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);
}
