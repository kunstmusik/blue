use blue_data::project::{
    ArrangementActionKind, ArrangementChange, ArrangementEdit, ChangeKind, EditError,
    ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "arrangement.blue", "arrangement");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn assignment(id: &str, instrument: &str) -> String {
    format!(r#"<instrumentAssignment arrangementId="{id}">{instrument}</instrumentAssignment>"#)
}

fn extra_assignment(id: &str) -> String {
    assignment(
        id,
        r#"<instrument type="blue.orchestra.GenericInstrument"><name>Sine</name></instrument>"#,
    )
}

fn submit(doc: &mut ProjectDocument, edit: ArrangementEdit) -> blue_data::project::ProjectChange {
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    doc.submit(op).unwrap().unwrap()
}

fn inspect(doc: &ProjectDocument) -> Vec<(String, String)> {
    doc.instrument_targets()
        .into_iter()
        .map(|row| (row.arrangement_id, row.id))
        .collect()
}

fn change(target: &str, action: ArrangementActionKind) -> ChangeKind {
    ChangeKind::Arrangement(ArrangementChange {
        target: target.into(),
        action,
    })
}

fn rejects(doc: &mut ProjectDocument, edit: ArrangementEdit, error: EditError) {
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    let state = doc.history_state();
    let revision = doc.revision();
    let xml = save(doc);
    assert_eq!(doc.submit(op).unwrap_err(), error);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(doc), xml);
}

#[test]
fn sorting_and_history_travel_keep_keys_and_restore_authored_order() {
    use ArrangementActionKind as Kind;
    let xml = XML.replace(
        "<arrangement>",
        &format!("<arrangement>{}", extra_assignment("9")),
    );
    let mut doc = load(&xml);
    let original = save(&doc);
    let original_state = doc.history_state();
    let before = inspect(&doc);
    let target = &before[0].1;
    let changed = submit(
        &mut doc,
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: " 6 ".into(),
        },
    );
    assert_eq!(changed.kind, change(target, Kind::Renumber));
    let after = inspect(&doc);
    assert_eq!(after[0], before[1]);
    assert_eq!(after[1], ("6".into(), target.clone()));
    let renumbered = save(&doc);
    let redo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(redo.kind, change(target, Kind::Renumber));
    assert_eq!(save(&doc), original);
    assert_eq!(doc.history_state(), original_state);

    let added = submit(&mut doc, ArrangementEdit::Add {});
    let rows = inspect(&doc);
    assert_eq!(rows[0], before[1]);
    assert_eq!(rows[1], before[0]);
    assert_eq!(rows[2].0, "10");
    let new_target = &rows[2].1;
    assert_eq!(added.kind, change(new_target, Kind::Add));
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    let redo_add = doc.replay(&added.inverse).unwrap();
    assert_eq!(redo_add.kind, change(new_target, Kind::Remove));
    assert_eq!(save(&doc), original);
    assert_eq!(doc.history_state(), original_state);
    assert!(doc.assignment_key(new_target).is_none());
    assert_eq!(doc.replay(&redo_add.inverse).unwrap().kind, added.kind);
    assert_eq!(inspect(&doc), rows);

    let removed = submit(
        &mut doc,
        ArrangementEdit::Remove {
            target: target.clone(),
        },
    );
    assert_eq!(removed.kind, change(target, Kind::Remove));
    assert!(doc.assignment_key(target).is_none());
    rejects(
        &mut doc,
        ArrangementEdit::Remove {
            target: target.clone(),
        },
        EditError::MissingAssignmentTarget,
    );
    let redo_remove = doc.replay(&removed.inverse).unwrap();
    assert_eq!(redo_remove.kind, change(target, Kind::Add));
    assert_eq!(inspect(&doc), rows);
    assert_eq!(doc.replay(&redo_remove.inverse).unwrap().kind, removed.kind);
    assert_ne!(save(&doc), renumbered);
}

#[test]
fn new_assignments_do_not_reuse_keys_from_an_abandoned_redo() {
    let mut doc = load(XML);
    let added = submit(&mut doc, ArrangementEdit::Add {});
    let original = &inspect(&doc)[1];
    let redo = doc.replay(&added.inverse).unwrap();
    submit(&mut doc, ArrangementEdit::Add {});
    let replacement = &inspect(&doc)[1];
    assert_eq!(original.0, replacement.0);
    assert_ne!(original.1, replacement.1);
    assert!(doc.assignment_key(&original.1).is_none());
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn detached_paste_preserves_instrument_payload_and_allocates_an_interior_id() {
    use ArrangementActionKind as Kind;
    let xml = XML
        .replace(
            "</arrangement>",
            &format!("{}</arrangement>", extra_assignment("5")),
        )
        .replace(
            "</instrument>",
            r#"<comment> A &lt;&amp;&gt;&#13; </comment>
            <globalOrc>giExample = 19</globalOrc>
            <globalSco>; local score</globalSco>
            <opcodeList><udo><opcodeName>ExampleOpcode</opcodeName><inTypes>0</inTypes>
            <outTypes>0</outTypes><codeBody>; body</codeBody><comments>Preserve me</comments>
            </udo></opcodeList></instrument>"#,
        );
    let mut doc = load(&xml);
    let target = doc.instrument_targets()[0].id.clone();
    let clipboard = doc.copy_instrument(&target).unwrap();
    assert!(doc.can_insert_instrument_after(Some(&target)));
    let disabled = submit(
        &mut doc,
        ArrangementEdit::SetEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    assert_eq!(disabled.kind, change(&target, Kind::Disable));
    assert_eq!(
        doc.replay(&disabled.inverse).unwrap().kind,
        change(&target, Kind::Enable)
    );
    submit(
        &mut doc,
        ArrangementEdit::Rename {
            target: target.clone(),
            name: "  ".into(),
        },
    );
    assert!(doc.instrument_targets()[0].name.is_empty());

    let pasted = submit(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: Some(target.clone()),
            clipboard: clipboard.clone(),
        },
    );
    let rows = doc.instrument_targets();
    assert_eq!(rows[1].arrangement_id, "2");
    assert_eq!(rows[1].name, "Sine");
    assert_ne!(rows[1].id, target);
    assert!(rows[1].enabled);
    assert_eq!(doc.copy_instrument(&rows[1].id).unwrap(), clipboard);
    assert_eq!(pasted.kind, change(&rows[1].id, Kind::Paste));
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("instr 2\t;Sine"));
    assert!(csd.contains("giExample = 19"));
    let saved = save(&doc);
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    assert_eq!(reopened.to_csd().unwrap(), csd);
    assert_eq!(
        reopened
            .copy_instrument(&reopened.instrument_targets()[1].id)
            .unwrap(),
        clipboard
    );
    let redo = doc.replay(&pasted.inverse).unwrap();
    assert_eq!(redo.kind, change(&rows[1].id, Kind::Remove));
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, pasted.kind);
    assert_eq!(save(&doc), saved);
}

#[test]
fn invalid_operations_keep_the_document_and_redo_unchanged() {
    let mut doc = load(&XML.replace(
        "</arrangement>",
        &format!("{}</arrangement>", extra_assignment("2")),
    ));
    let target = doc.instrument_targets()[0].id.clone();
    let clipboard = doc.copy_instrument(&target).unwrap();
    assert!(doc.can_insert_instrument_after(None));
    assert!(!doc.can_insert_instrument_after(Some(&target)));
    assert!(!doc.can_insert_instrument_after(Some("foreign")));
    let stale = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Add {}));
    let other = load(XML);
    let foreign = ProjectOperation::Arrangement(other.arrangement_patch(ArrangementEdit::Add {}));
    assert_eq!(doc.submit(foreign).unwrap_err(), EditError::WrongDocument);
    let added = submit(&mut doc, ArrangementEdit::Add {});
    let redo = doc.replay(&added.inverse).unwrap();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);

    for (id, error) in [
        ("02", EditError::DuplicateArrangementId),
        ("", EditError::InvalidArrangementId),
        ("+4", EditError::InvalidArrangementId),
        ("4294967295", EditError::InvalidArrangementId),
        ("a b", EditError::InvalidArrangementId),
        ("a\nB", EditError::InvalidArrangementId),
    ] {
        rejects(
            &mut doc,
            ArrangementEdit::Renumber {
                target: target.clone(),
                id: id.into(),
            },
            error,
        );
    }
    rejects(
        &mut doc,
        ArrangementEdit::Rename {
            target: target.clone(),
            name: "invalid\0text".into(),
        },
        EditError::InvalidInstrumentName,
    );
    rejects(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: Some(target.clone()),
            clipboard,
        },
        EditError::NoAvailableArrangementId,
    );
    let bad = serde_json::from_value(serde_json::json!({
        "instrumentXml": "<instrument type=\"blue.orchestra.GenericInstrument\"><extra/></instrument>"
    })).unwrap();
    rejects(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: None,
            clipboard: bad,
        },
        EditError::InvalidInstrumentClipboard,
    );
    assert!(
        doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(
            ArrangementEdit::SetEnabled {
                target,
                enabled: true
            },
        )))
        .unwrap()
        .is_none()
    );
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, added.kind);
}

#[test]
fn linked_mixer_renumber_preserves_the_exact_channel_and_unlinks_a_leftover() {
    let xml = XML.replace("</arrangement>", r#"</arrangement><mixer><enabled>true</enabled>
        <channelList list="channels"><channel association="1"><name>1</name><level>-9</level></channel>
        <channel association=" 7 "><name>Existing</name></channel></channelList></mixer>"#)
        .replace("outs aout, aout", "blueMixerOut aout, aout");
    let mut doc = load(&xml);
    let original = save(&doc);
    let original_csd = doc.to_csd().unwrap();
    let original_disk = doc.to_disk_csd().unwrap();
    let original_state = doc.history_state();
    assert!(original_csd.contains("ga_bluemix_0_0 +=  aout"));
    let target = doc.instrument_targets()[0].id.clone();
    // Taking the ID of a leftover channel unlinks it and keeps its settings.
    let taken = submit(
        &mut doc,
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: "7".into(),
        },
    );
    let channels = doc.mixer_snapshot().channels;
    let links: Vec<_> = channels
        .iter()
        .map(|c| (c.name.as_str(), c.association.as_str()))
        .collect();
    assert_eq!(links[..2], [("7", "7"), ("Existing", "")]);
    doc.replay(&taken.inverse).unwrap();
    assert_eq!(save(&doc), original);
    let renumber = submit(
        &mut doc,
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: "8".into(),
        },
    );
    assert_eq!(
        renumber.kind,
        change(&target, ArrangementActionKind::Renumber)
    );
    assert_eq!(doc.instrument_targets()[0].id, target);
    let edited = save(&doc);
    // A named Mixer would now take free slot 1, before the producer at
    // 8. Only the generated declaration and event move to 9. The authored
    // score text, channel routing and all other generated code stay intact.
    let sparse = |csd: &str| {
        let source = "\tinstr 1\t;Sine\n";
        let mixer = "\tinstr BlueMixer\t;Blue Mixer Instrument\n";
        let event = "\ni\"BlueMixer\"\t0.0\t";
        for part in [source, mixer, event] {
            assert_eq!(csd.matches(part).count(), 1, "{part:?}");
        }
        csd.replacen(source, "\tinstr 8\t;Sine\n", 1)
            .replacen(mixer, "\tinstr 9\t;Blue Mixer Instrument\n", 1)
            .replacen(event, "\ni9\t0.0\t", 1)
    };
    let edited_csd = sparse(&original_csd);
    let edited_disk = sparse(&original_disk);
    let edited_state = doc.history_state();
    assert_ne!(original_state, edited_state);
    assert_eq!(doc.to_csd().unwrap(), edited_csd);
    assert_eq!(doc.to_disk_csd().unwrap(), edited_disk);
    assert_eq!(
        edited,
        original
            .replace(r#"arrangementId="1""#, r#"arrangementId="8""#)
            .replace(
                "<channel association=\"1\">\n        <name>1</name>",
                "<channel association=\"8\">\n        <name>8</name>",
            )
    );
    let redo = doc.replay(&renumber.inverse).unwrap();
    assert_eq!(doc.history_state(), original_state);
    assert_eq!(doc.instrument_targets()[0].id, target);
    assert_eq!(save(&doc), original);
    assert_eq!(doc.to_csd().unwrap(), original_csd);
    assert_eq!(doc.to_disk_csd().unwrap(), original_disk);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), edited_state);
    assert_eq!(doc.instrument_targets()[0].id, target);
    let reopened = load(&save(&doc));
    for project in [&doc, &reopened] {
        assert_eq!(save(project), edited);
        assert_eq!(project.to_csd().unwrap(), edited_csd);
        assert_eq!(project.to_disk_csd().unwrap(), edited_disk);
    }

    // The channel without an instrument stays when the instrument leaves.
    submit(&mut doc, ArrangementEdit::Remove { target });
    let mixer = doc.mixer_snapshot();
    assert_eq!(mixer.channels.len(), 2);
    assert_eq!(mixer.channels[0].name, "Existing");
}

#[test]
fn removing_an_automation_owner_takes_its_lines_and_retargeting_a_track_is_rejected() {
    let bsb = assignment(
        "12",
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
        <parameterList><parameter name="Gain" uniqueId="gain-id"/></parameterList></instrument>"#,
    );
    let xml = XML
        .replace("</arrangement>", &format!("{bsb}</arrangement>"))
        .replace(
            r#"<soundLayer name="Inner">"#,
            r#"<soundLayer name="Inner"><parameterId>gain-id</parameterId>"#,
        )
        .replace(
            "  </score>",
            r#"<trackLayerGroup uniqueId="g"><tracks>
            <track name="9" uniqueId="7"/></tracks></trackLayerGroup></score>"#,
        );
    let mut doc = load(&xml);
    let rows = doc.instrument_targets();
    let before = save(&doc);
    let removed = submit(
        &mut doc,
        ArrangementEdit::Remove {
            target: rows[1].id.clone(),
        },
    );
    assert!(!save(&doc).contains("gain-id"));
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(save(&doc), before);
    for id in ["7", "9"] {
        rejects(
            &mut doc,
            ArrangementEdit::Renumber {
                target: rows[0].id.clone(),
                id: id.into(),
            },
            EditError::ArrangementTrackReference,
        );
    }
    assert_eq!(
        doc.copy_instrument(&rows[1].id).unwrap_err(),
        EditError::UnsupportedInstrumentClipboard
    );
}

#[test]
fn legacy_mixer_aliases_cannot_change_a_linked_route_on_reload() {
    for (requested, channel_name) in [("null", "Lead"), ("master", "1")] {
        let xml = XML.replace(
            "</arrangement>",
            &format!(
                r#"</arrangement><mixer><enabled>true</enabled><channelList list="channels">
                <channel association="1"><name>{channel_name}</name></channel></channelList></mixer>"#,
            ),
        ).replace("outs aout, aout", "blueMixerOut aout, aout");
        let mut doc = load(&xml);
        let csd = doc.to_csd().unwrap();
        assert!(csd.contains("ga_bluemix_0_0 +=  aout"));
        let target = doc.instrument_targets()[0].id.clone();
        rejects(
            &mut doc,
            ArrangementEdit::Renumber {
                target,
                id: requested.into(),
            },
            EditError::ArrangementMixerReference,
        );
        assert_eq!(doc.to_csd().unwrap(), csd);
    }
}

#[test]
fn renumber_and_enable_reject_explicit_and_generated_instrument_collisions() {
    let bsb = assignment(
        "Lead",
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
        <alwaysOnInstrumentText>; helper</alwaysOnInstrumentText>
        <instrumentText>; bsb</instrumentText></instrument>"#,
    );
    let another = extra_assignment("Another_alwaysOn");
    let xml = XML.replace("</arrangement>", &format!("{bsb}{another}</arrangement>"));
    let mut doc = load(&xml);
    let rows = doc.instrument_targets();
    for (target, id) in [(&rows[0].id, "Lead_alwaysOn"), (&rows[1].id, "Another")] {
        rejects(
            &mut doc,
            ArrangementEdit::Renumber {
                target: target.clone(),
                id: id.into(),
            },
            EditError::ArrangementGeneratedId,
        );
    }

    let explicit = extra_assignment("Lead_alwaysOn");
    for (enabled, disabled) in [(&bsb, &explicit), (&explicit, &bsb)] {
        let disabled = disabled.replacen('>', " isEnabled=\"false\">", 1);
        let mut doc = load(&XML.replace(
            "</arrangement>",
            &format!("{enabled}{disabled}</arrangement>"),
        ));
        let rows = doc.instrument_targets();
        let enable = ArrangementEdit::SetEnabled {
            target: rows[2].id.clone(),
            enabled: true,
        };
        rejects(&mut doc, enable.clone(), EditError::ArrangementGeneratedId);
        submit(
            &mut doc,
            ArrangementEdit::SetEnabled {
                target: rows[1].id.clone(),
                enabled: false,
            },
        );
        submit(&mut doc, enable);
    }

    for (id, error) in [
        ("01", EditError::DuplicateArrangementId),
        ("1", EditError::DuplicateArrangementId),
        ("0", EditError::InvalidArrangementId),
        ("BlueMixer", EditError::InvalidArrangementId),
        ("blueAllNotesOff", EditError::InvalidArrangementId),
    ] {
        let extra = extra_assignment(id);
        let xml = XML.replace(
            "</arrangement>",
            &format!("{extra}</arrangement><mixer><enabled>true</enabled></mixer>"),
        );
        let mut doc = load(&xml);
        let target = doc.instrument_targets()[1].id.clone();
        submit(
            &mut doc,
            ArrangementEdit::SetEnabled {
                target: target.clone(),
                enabled: false,
            },
        );
        rejects(
            &mut doc,
            ArrangementEdit::SetEnabled {
                target,
                enabled: true,
            },
            error,
        );
    }
}

#[test]
fn mixer_relink_rejects_gate_identity_conflicts_with_submix_and_master() {
    for destination in [
        r#"<channelList list="subChannels"><channel association=" 8 "><name>Reverb</name></channel></channelList>"#,
        r#"<channel association=" 8 "><name>Master</name></channel>"#,
    ] {
        let xml = XML.replace(
            "</arrangement>",
            &format!(
                r#"</arrangement><mixer><enabled>true</enabled><channelList list="channels">
                <channel association="1"><name>Lead</name></channel></channelList>{destination}</mixer>"#,
            ),
        );
        let mut doc = load(&xml);
        let target = doc.instrument_targets()[0].id.clone();
        rejects(
            &mut doc,
            ArrangementEdit::Renumber {
                target,
                id: "8".into(),
            },
            EditError::ArrangementMixerReference,
        );
    }
}

#[test]
fn repairing_a_blank_legacy_id_keeps_unmatched_channels_and_adds_one() {
    let xml = XML
        .replacen(
            r#"arrangementId="1" isEnabled="true""#,
            r#"arrangementId="" isEnabled="false""#,
            1,
        )
        .replace(
            "</arrangement>",
            r#"</arrangement><mixer><channelList list="channels">
            <channel><name>Lead</name></channel></channelList></mixer>"#,
        );
    let mut doc = load(&xml);
    let original = save(&doc);
    let target = doc.instrument_targets()[0].id.clone();
    let change = submit(
        &mut doc,
        ArrangementEdit::Renumber {
            target,
            id: "8".into(),
        },
    );
    let channels = doc.mixer_snapshot().channels;
    assert_eq!(channels[0].name, "Lead");
    assert_eq!(channels[0].association, "");
    assert_eq!(channels[1].association, "8");
    doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
}

#[test]
fn add_builder_uses_the_arrangement_allocator_and_round_trips_its_defaults() {
    use blue_data::project::{BsbGrid, BsbGridStyle};

    let xml = XML.replace(
        "</arrangement>",
        r#"</arrangement><mixer><channelList list="channels">
        <channel association="2"><name>Reserved</name></channel>
        </channelList></mixer>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let state = doc.history_state();
    let edit = ArrangementEdit::AddBsb {};
    assert_eq!(edit.label(), "Add BlueSynthBuilder Instrument");
    let added = submit(&mut doc, edit);
    let rows = doc.instrument_targets();
    let row = &rows[1];
    // A leftover channel does not block its ID and is not adopted.
    assert_eq!(row.arrangement_id, "2");
    let channels = doc.mixer_snapshot().channels;
    assert_eq!(channels.len(), 4);
    let links: Vec<_> = channels
        .iter()
        .map(|c| (c.name.as_str(), c.association.as_str()))
        .collect();
    assert!(links.contains(&("Reserved", "")));
    assert!(links.contains(&("untitled", "2")));
    assert_eq!(row.kind, "blue.orchestra.BlueSynthBuilder");
    assert_eq!(row.name, "untitled");
    assert!(row.enabled);
    assert_eq!(row.text.as_deref(), Some(""));
    assert_eq!(row.always_on.as_deref(), Some(""));
    assert_eq!(added.kind, change(&row.id, ArrangementActionKind::Add));
    let interface = doc.bsb_interface(&row.id).unwrap();
    assert_eq!(
        interface.grid,
        BsbGrid {
            style: BsbGridStyle::Dot,
            width: 10,
            height: 10,
            snap: true,
        }
    );
    assert!(interface.widgets.is_empty());
    assert!(interface.presets.is_empty());
    assert!(interface.preset_tree.is_none());
    let saved = save(&doc);
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    assert_eq!(
        reopened
            .bsb_interface(&reopened.instrument_targets()[1].id)
            .unwrap(),
        interface
    );

    let redo = doc.replay(&added.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.history_state(), state);
    assert!(doc.assignment_key(&row.id).is_none());
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, added.kind);
    assert_eq!(doc.instrument_targets(), rows);
    assert_eq!(save(&doc), saved);
}

#[test]
fn conversion_preserves_routing_and_local_opcode_history() {
    let xml = include_str!("../../../fixtures/instrument-udos.blue")
        .replacen(
            "<instrumentText>",
            "<comment>  Preserved &lt;text&gt;&#13; </comment>\n<globalOrc>giTest init 3</globalOrc>\n<globalSco>; local score</globalSco>\n<instrumentText>",
            1,
        )
        .replacen("outs aWet, aWet", "blueMixerOut aWet, aWet", 1)
        .replace(
            "</arrangement>",
            r#"</arrangement><mixer><enabled>true</enabled><channelList list="channels">
            <channel association="1"><name>1</name><level>-9</level></channel>
            <channel association="2"><name>BSB Tone</name></channel>
            </channelList></mixer>"#,
        );
    let mut doc = load(&xml);
    let before = save(&doc);
    let state = doc.history_state();
    let rows = doc.instrument_targets();
    let target = &rows[0].id;
    let local_udos = doc.instrument_opcode_state(target).unwrap().opcodes;
    assert_eq!(local_udos.len(), 1);
    let realtime = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    assert!(disk.contains("ga_bluemix_0_0 +=  aWet"));
    assert!(disk.contains("aWet uniqueUDO0 aDry"));

    let edit = ArrangementEdit::ConvertGenericToBsb {
        target: target.clone(),
    };
    assert_eq!(edit.label(), "Convert Instrument to Blue Synth Builder");
    let converted = submit(&mut doc, edit.clone());
    assert_eq!(
        converted.kind,
        change(target, ArrangementActionKind::Convert)
    );
    assert_eq!(converted.inverse.live_edit(), None);
    let converted_state = doc.history_state();
    assert_ne!(converted_state, state);
    let mut expected = rows.clone();
    expected[0].kind = "blue.orchestra.BlueSynthBuilder";
    expected[0].always_on = Some(String::new());
    assert_eq!(doc.instrument_targets(), expected);
    assert_eq!(
        doc.instrument_opcode_state(target).unwrap().opcodes,
        local_udos
    );
    assert_eq!(doc.to_csd().unwrap(), realtime);
    assert_eq!(doc.to_disk_csd().unwrap(), disk);

    let saved = save(&doc);
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    assert_eq!(reopened.to_csd().unwrap(), realtime);
    assert_eq!(reopened.to_disk_csd().unwrap(), disk);
    rejects(&mut doc, edit, EditError::UnsupportedInstrumentConversion);

    let redo = doc.replay(&converted.inverse).unwrap();
    assert_eq!(redo.kind, converted.kind);
    assert_eq!(save(&doc), before);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.instrument_targets(), rows);
    rejects(
        &mut doc,
        ArrangementEdit::ConvertGenericToBsb {
            target: rows[1].id.clone(),
        },
        EditError::UnsupportedInstrumentConversion,
    );
    assert_eq!(doc.replay(&redo.inverse).unwrap().kind, converted.kind);
    assert_eq!(doc.history_state(), converted_state);
    assert_eq!(save(&doc), saved);
    assert_eq!(
        doc.instrument_opcode_state(target).unwrap().opcodes,
        local_udos
    );
}

#[test]
fn conversion_keeps_both_enabled_flags() {
    for (assignment, instrument) in [(true, false), (false, true), (false, false)] {
        let xml = XML
            .replace(
                r#"isEnabled="true""#,
                &format!(r#"isEnabled="{assignment}""#),
            )
            .replace(
                r#"type="blue.orchestra.GenericInstrument" enabled="true""#,
                &format!(r#"type="blue.orchestra.GenericInstrument" enabled="{instrument}""#),
            );
        let mut doc = load(&xml);
        let before = save(&doc);
        let target = doc.instrument_targets()[0].id.clone();
        let converted = submit(&mut doc, ArrangementEdit::ConvertGenericToBsb { target });
        let saved = save(&doc);
        assert!(saved.contains(&format!(r#"arrangementId="1" isEnabled="{assignment}""#)));
        assert!(saved.contains(&format!(
            r#"type="blue.orchestra.BlueSynthBuilder" enabled="{instrument}""#
        )));
        assert_eq!(save(&load(&saved)), saved);
        doc.replay(&converted.inverse).unwrap();
        assert_eq!(save(&doc), before);
    }
}
