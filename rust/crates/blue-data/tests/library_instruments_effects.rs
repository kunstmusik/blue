use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbKind, EditError, InstrumentClipboard, MixerEdit, MixerTap,
    ProjectDocument, ProjectOperation, ResourceKind, ResourceOrigin, ResourceSource,
    read_resource_xml,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const UDO: &str = r#"<opcodeList><udo><opcodeName>LocalGain</opcodeName>
    <inTypes>k</inTypes><outTypes>k</outTypes><codeBody>kIn xin
xout kIn</codeBody><comments>Keep this local</comments></udo></opcodeList>"#;
const WIDGETS: &str = r#"<graphicInterface editEnabled="false">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" version="2" uniqueId="source-label">
      <label>Gain Label</label><font><name>Roboto</name><size>14.5</size><style>2</style></font>
    </bsbObject>
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="source-knob">
      <objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum>
      <value>0.75</value><automationAllowed>true</automationAllowed>
    </bsbObject>
  </graphicInterface>
  <parameterList><parameter name="gain" uniqueId="source-gain" min="0" max="1" value="0.75"
    bdresolution="-1"/></parameterList>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "library transfer.blue", "library-transfer");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn standalone(kind: ResourceKind, xml: &str) {
    let loaded = read_resource_xml(
        xml,
        &ResourceSource {
            kind,
            origin: ResourceOrigin::Library,
            label: "exported resource".into(),
            id_prefix: "library-transfer".into(),
        },
    );
    assert!(loaded.report.ok, "{:?}", loaded.report);
}

#[test]
fn library_bsb_instrument_paste_copies_content_and_rekeys_each_instance() {
    let xml = format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
          <name>Imported Tone</name><comment>Original comment</comment>
          <globalOrc>giLibrarySetting init 1</globalOrc>
          <instrumentText>aTone poscil &lt;gain&gt;, 440
out aTone</instrumentText>{WIDGETS}{UDO}
        </instrument>"#,
    );
    let clipboard = InstrumentClipboard::from_library_xml(&xml).unwrap();
    let detached_before = clipboard.xml().to_owned();
    assert!(detached_before.contains("<size>14.5</size>"));
    let mut document = load(STUDY);
    let anchor = document.instrument_targets()[0].id.clone();
    let insertion = |after: &str| ArrangementEdit::Paste {
        insert_after: Some(after.into()),
        clipboard: clipboard.clone(),
    };
    let result = document
        .submit(ProjectOperation::Arrangement(
            document.arrangement_patch(insertion(&anchor)),
        ))
        .unwrap()
        .unwrap();
    let first = document.instrument_targets()[1].id.clone();
    let with_one = save(&document);
    let undone = document.replay(&result.inverse).unwrap();
    assert_eq!(document.instrument_targets().len(), 1);
    document.replay(&undone.inverse).unwrap();
    assert_eq!(document.instrument_targets()[1].id, first);
    assert_eq!(save(&document), with_one);

    document
        .submit(ProjectOperation::Arrangement(
            document.arrangement_patch(insertion(&first)),
        ))
        .unwrap()
        .unwrap();
    let second = document.instrument_targets()[2].id.clone();
    let left = document.copy_library_instrument(&first).unwrap();
    let right = document.copy_library_instrument(&second).unwrap();
    for exported in [&left, &right] {
        standalone(ResourceKind::Instrument, exported.xml());
        assert!(exported.xml().contains("<size>14.5</size>"));
        assert!(
            exported
                .xml()
                .contains("<comment>Original comment</comment>")
        );
        assert!(
            exported
                .xml()
                .contains("<opcodeName>LocalGain</opcodeName>")
        );
        for source in ["source-knob", "source-label", "source-gain"] {
            assert!(!exported.xml().contains(source));
        }
    }
    let left_widget = &document.bsb_interface(&first).unwrap().widgets[0].id;
    let right_widget = &document.bsb_interface(&second).unwrap().widgets[0].id;
    assert_ne!(left_widget, right_widget);
    let left_opcode = &document.instrument_opcode_state(&first).unwrap().opcodes[0].id;
    let right_opcode = &document.instrument_opcode_state(&second).unwrap().opcodes[0].id;
    assert_ne!(left_opcode, right_opcode);
    assert_eq!(clipboard.xml(), detached_before);

    let saved = save(&document);
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    let targets = reopened.instrument_targets();
    assert_eq!(targets[1].name, "Imported Tone");
    assert_eq!(targets[2].name, "Imported Tone");
}

#[test]
fn library_instrument_preset_recall_keeps_dropdown_item_links_after_reload() {
    let xml = format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
        <name>Palette</name><graphicInterface>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" version="2" uniqueId="original">
            <objectName>choice</objectName><selectedIndex>0</selectedIndex>
            <bsbDropdownItemList>
              <bsbDropdownItem uniqueId="a"><name>First</name><value>1</value></bsbDropdownItem>
              <bsbDropdownItem uniqueId="b"><name>Second</name><value>2</value></bsbDropdownItem>
            </bsbDropdownItemList>
          </bsbObject>
        </graphicInterface>
        <presetGroup name="Choices">
          <preset uniqueId="second" name="Second"><setting name="choice">id:b</setting></preset>
        </presetGroup>
    {UDO}</instrument>"#
    );
    let clipboard = InstrumentClipboard::from_library_xml(&xml).unwrap();
    let mut document = load(STUDY);
    for _ in 0..2 {
        document
            .submit(ProjectOperation::Arrangement(document.arrangement_patch(
                ArrangementEdit::Paste {
                    insert_after: None,
                    clipboard: clipboard.clone(),
                },
            )))
            .unwrap()
            .unwrap();
    }
    let mut reopened = load(&save(&document));
    let target = reopened.instrument_targets()[1].id.clone();
    let other = reopened.instrument_targets()[2].id.clone();
    let untouched = reopened.copy_library_instrument(&other).unwrap();
    let local = |id| {
        reopened.instrument_opcode_state(id).unwrap().opcodes[0]
            .id
            .clone()
    };
    let first_key = local(&target);
    let second_key = local(&other);
    assert_ne!(first_key, second_key);
    let original = save(&reopened);
    let before = reopened.bsb_interface(&target).unwrap();
    let widget = &before.widgets[0];
    assert_ne!(widget.id, "original");
    let BsbKind::Dropdown {
        selected_index,
        items,
        ..
    } = &widget.kind
    else {
        panic!("expected a dropdown");
    };
    assert_eq!(*selected_index, 0);
    assert_eq!(items[1].id, "b");

    let change = reopened
        .submit(ProjectOperation::Arrangement(reopened.arrangement_patch(
            ArrangementEdit::Bsb {
                target: target.clone(),
                edit: BsbEdit::Recall {
                    preset: "second".into(),
                },
            },
        )))
        .unwrap()
        .unwrap();
    let after = reopened.bsb_interface(&target).unwrap();
    assert!(matches!(
        &after.widgets[0].kind,
        BsbKind::Dropdown {
            selected_index: 1,
            ..
        }
    ));
    assert_eq!(after.selected_preset_id.as_deref(), Some("second"));
    let recalled = save(&reopened);
    assert_eq!(reopened.copy_library_instrument(&other).unwrap(), untouched);
    let redo = reopened.replay(&change.inverse).unwrap();
    assert_eq!(save(&reopened), original);
    reopened.replay(&redo.inverse).unwrap();
    assert_eq!(save(&reopened), recalled);
    assert_eq!(
        reopened.instrument_opcode_state(&target).unwrap().opcodes[0].id,
        first_key
    );
    assert_eq!(
        reopened.instrument_opcode_state(&other).unwrap().opcodes[0].id,
        second_key
    );
    assert_eq!(save(&load(&recalled)), recalled);
}

#[test]
fn library_instrument_rejects_unresolved_writers_without_consuming_redo() {
    let mut document = load(STUDY);
    let original = save(&document);
    let add = document
        .submit(ProjectOperation::Arrangement(
            document.arrangement_patch(ArrangementEdit::Add {}),
        ))
        .unwrap()
        .unwrap();
    let redo = document.replay(&add.inverse).unwrap();
    let bad = InstrumentClipboard::from_library_xml(
        r#"<instrument type="blue.orchestra.GenericInstrument">
            <name>Missing Return</name><instrumentText>blueMixerOut "Absent", aOut</instrumentText>
          </instrument>"#,
    )
    .unwrap();
    let revision = document.revision();
    let state = document.history_state();
    let rejected = document.submit(ProjectOperation::Arrangement(document.arrangement_patch(
        ArrangementEdit::Paste {
            insert_after: None,
            clipboard: bad,
        },
    )));
    assert_eq!(rejected.unwrap_err(), EditError::InvalidBsbChannel);
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(save(&document), original);
    assert!(document.replay(&redo.inverse).is_ok());
}

#[test]
fn library_effect_bindings_are_fresh_and_anchor_stays_in_its_exact_chain() {
    let xml = format!(
        r#"<effect><name>Imported Gain</name><enabled>false</enabled><numIns>2</numIns><numOuts>2</numOuts>
          <comments>Effect source</comments><code>aout1 = ain1 * &lt;gain&gt;
aout2 = ain2 * &lt;gain&gt;</code>{WIDGETS}{UDO}</effect>"#,
    );
    let mut document = load(STUDY);
    let before = save(&document);
    let master = document
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == "Master")
        .unwrap();
    let detached_project_effect = document.detached_effect_transfer(&xml).unwrap().xml();
    assert!(detached_project_effect.contains("<enabled>false</enabled>"));
    let effect = document.library_effect_transfer(&xml).unwrap();
    let original = effect.xml();
    assert!(xml.contains("<enabled>false</enabled>"));
    assert!(original.contains("<enabled>true</enabled>"));
    assert!(original.contains("<size>14.5</size>"));
    let paste = |after: &str| MixerEdit::PasteEffect {
        channel: master.id.clone(),
        tap: MixerTap::Pre,
        after: Some(after.to_owned()),
        effect: effect.clone(),
    };
    let bad = document.submit(ProjectOperation::Mixer(
        document.mixer_patch(paste(&master.post[0].id)),
    ));
    assert_eq!(bad.unwrap_err(), EditError::MixerEntryIndex);
    assert_eq!(save(&document), before);

    let result = document
        .submit(ProjectOperation::Mixer(
            document.mixer_patch(paste(&master.pre[0].id)),
        ))
        .unwrap()
        .unwrap();
    let snapshot = document.mixer_snapshot();
    let chain = &snapshot
        .channels
        .iter()
        .find(|channel| channel.name == "Master")
        .unwrap()
        .pre;
    assert_eq!(chain[0].id, master.pre[0].id);
    assert_eq!(chain[1].name, "Imported Gain");
    assert!(chain[1].enabled);
    let entry = chain[1].id.clone();
    assert_ne!(entry, master.pre[0].id);
    let exported = document.copy_effect(&entry).unwrap().xml();
    standalone(ResourceKind::Effect, &exported);
    assert!(exported.contains("<size>14.5</size>"));
    assert!(exported.contains("<comments>Effect source</comments>"));
    assert!(exported.contains("<opcodeName>LocalGain</opcodeName>"));
    for source in ["source-knob", "source-label", "source-gain"] {
        assert!(!exported.contains(source));
    }
    let saved = save(&document);
    let redo = document.replay(&result.inverse).unwrap();
    assert_eq!(save(&document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), saved);
    assert_eq!(document.copy_effect(&entry).unwrap().xml(), exported);
    assert_eq!(save(&load(&saved)), saved);
    assert_eq!(effect.xml(), original);
}

#[test]
fn library_effect_checks_missing_destinations_and_does_not_execute_code() {
    let document = load(STUDY);
    let xml = r#"<effect><code>blueMixerOut "Absent", aOut</code></effect>"#;
    assert_eq!(
        document.library_effect_transfer(xml).unwrap_err(),
        EditError::InvalidBsbChannel
    );
    assert_eq!(
        document
            .library_effect_transfer("<unexpected/>")
            .unwrap_err(),
        EditError::InvalidEffectTransfer
    );
    let retained_code = "<effect><code>this_is_only_authored_text</code></effect>";
    assert!(
        document
            .library_effect_transfer(retained_code)
            .unwrap()
            .xml()
            .contains("this_is_only_authored_text")
    );
}
