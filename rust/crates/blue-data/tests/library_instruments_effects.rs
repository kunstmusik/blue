use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbKind, BsbWidget, EditError, InstrumentClipboard,
    MixerEdit, MixerTap, ProjectChange, ProjectDocument, ProjectOpcodeEdit, ProjectOperation,
    Resource, ResourceFieldKey, ResourceKind, ResourceOpcodeEdit, ResourceOrigin, ResourceSource,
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

fn standalone(kind: ResourceKind, xml: &str) -> Resource {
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
    loaded.value.unwrap()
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

const NESTED_BSB_VOICE_ORIGINAL: &str =
    "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult\nxout aSig";
const NESTED_BSB_VOICE_EDITED: &str =
    "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 2\nxout aSig";
const NESTED_BSB_SOURCE_IDS: [&str; 7] = [
    "lib-outer-group",
    "lib-inner-group",
    "lib-freq-knob",
    "lib-mult-dd",
    "lib-amp-knob",
    "lib-param-freq",
    "lib-param-amp",
];

fn nested_bsb_library_xml() -> String {
    format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false">
  <name>Nested Synth</name>
  <comment>Structured library fixture</comment>
  <instrumentText>aTone VoiceTone &lt;freq&gt;, &lt;mult&gt;, &lt;amp&gt;
outs aTone, aTone</instrumentText>
  <graphicInterface editEnabled="false">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-outer-group">
        <x>12</x><y>12</y><groupName>Voice</groupName><height>120</height><width>260</width>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-inner-group">
          <x>10</x><y>10</y><groupName>Controls</groupName><height>96</height><width>236</width>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="lib-freq-knob">
            <objectName>freq</objectName><x>10</x><y>10</y><minimum>200</minimum><maximum>1000</maximum><value>440</value>
            <label>Freq</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>
            <valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>
          </bsbObject>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" version="2" uniqueId="lib-mult-dd">
            <objectName>mult</objectName><x>82</x><y>18</y><selectedIndex>0</selectedIndex><automationAllowed>false</automationAllowed>
            <bsbDropdownItemList>
              <bsbDropdownItem uniqueId="opt-unison"><name>Unison</name><value>1</value></bsbDropdownItem>
              <bsbDropdownItem uniqueId="opt-fifth"><name>Fifth</name><value>1.5</value></bsbDropdownItem>
            </bsbDropdownItemList>
          </bsbObject>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="lib-amp-knob">
            <objectName>amp</objectName><x>162</x><y>10</y><minimum>0</minimum><maximum>0.5</maximum><value>0.12</value>
            <label>Amp</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>
            <valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>
          </bsbObject>
        </bsbObject>
      </bsbObject>
    </bsbObject>
  </graphicInterface>
  <parameterList>
    <parameter name="freq" uniqueId="lib-param-freq" min="200" max="1000" value="440" bdresolution="-1" automationEnabled="false"/>
    <parameter name="amp" uniqueId="lib-param-amp" min="0" max="0.5" value="0.12" bdresolution="-1" automationEnabled="false"/>
  </parameterList>
  <presetGroup name="Presets">
    <presetGroup name="Tones">
      <preset name="Base" uniqueId="preset-base">
        <setting name="freq">ver2:440</setting>
        <setting name="mult">id:opt-unison</setting>
        <setting name="amp">ver2:0.12</setting>
      </preset>
      <preset name="High" uniqueId="preset-high">
        <setting name="freq">ver2:300</setting>
        <setting name="mult">id:opt-fifth</setting>
        <setting name="amp">ver2:0.16</setting>
      </preset>
    </presetGroup>
  </presetGroup>
  <opcodeList>
    <udo><style>CLASSIC</style><opcodeName>VoiceTone</opcodeName><outTypes>a</outTypes><inTypes>kik</inTypes>
      <codeBody>{NESTED_BSB_VOICE_ORIGINAL}</codeBody>
      <comments>Local voice oscillator</comments></udo>
  </opcodeList>
</instrument>"#
    )
}

fn nested_bsb_state(interface: &BsbInterface) -> (Vec<String>, f64, usize, f64) {
    let [outer] = interface.widgets.as_slice() else {
        panic!("expected outer group");
    };
    let BsbKind::Group {
        title,
        children: outer_children,
        ..
    } = &outer.kind
    else {
        panic!("expected outer BSBGroup");
    };
    assert_eq!(title, "Voice");
    let [inner] = outer_children.as_slice() else {
        panic!("expected inner group");
    };
    let BsbKind::Group {
        title, children, ..
    } = &inner.kind
    else {
        panic!("expected inner BSBGroup");
    };
    assert_eq!(title, "Controls");
    let find = |name: &str| -> &BsbWidget {
        children
            .iter()
            .find(|w| w.name == name)
            .unwrap_or_else(|| panic!("missing widget {name}"))
    };
    let freq_w = find("freq");
    let BsbKind::Knob {
        value: freq,
        binding: freq_binding,
        ..
    } = &freq_w.kind
    else {
        panic!("expected freq knob");
    };
    let mult_w = find("mult");
    let BsbKind::Dropdown {
        selected_index,
        items,
        ..
    } = &mult_w.kind
    else {
        panic!("expected mult dropdown");
    };
    let option_ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(option_ids, ["opt-unison", "opt-fifth"]);
    let amp_w = find("amp");
    let BsbKind::Knob {
        value: amp,
        binding: amp_binding,
        ..
    } = &amp_w.kind
    else {
        panic!("expected amp knob");
    };
    let ids = vec![
        outer.id.clone(),
        inner.id.clone(),
        freq_w.id.clone(),
        freq_binding.parameter_id.clone().expect("freq param id"),
        mult_w.id.clone(),
        amp_w.id.clone(),
        amp_binding.parameter_id.clone().expect("amp param id"),
    ];
    (ids, *freq, *selected_index, *amp)
}

#[test]
fn structured_bsb_library_instrument_two_copies_isolate_presets_udos_csd_and_undo_redo() {
    let xml = nested_bsb_library_xml();
    let clipboard = InstrumentClipboard::from_library_xml(&xml).unwrap();
    let detached_before = clipboard.xml().to_owned();
    let source = STUDY.replace(
        "<score>i1 0 0.5</score>",
        "<score>i2 0.25 0.5\ni3 1 0.5</score>",
    );
    assert_ne!(source, STUDY);
    let mut document = load(&source);
    let anchor = document.instrument_targets()[0].id.clone();

    let paste = |after: &str| ArrangementEdit::Paste {
        insert_after: Some(after.into()),
        clipboard: clipboard.clone(),
    };
    let paste1 = document
        .submit(ProjectOperation::Arrangement(
            document.arrangement_patch(paste(&anchor)),
        ))
        .unwrap()
        .unwrap();
    let first = document.instrument_targets()[1].id.clone();
    let after_paste1 = save(&document);
    let paste2 = document
        .submit(ProjectOperation::Arrangement(
            document.arrangement_patch(paste(&first)),
        ))
        .unwrap()
        .unwrap();
    let second = document.instrument_targets()[2].id.clone();
    let after_paste2 = save(&document);

    assert_ne!(first, second);
    let (ids1, freq1, mult1, amp1) = nested_bsb_state(&document.bsb_interface(&first).unwrap());
    let (ids2, freq2, mult2, amp2) = nested_bsb_state(&document.bsb_interface(&second).unwrap());
    assert_eq!((freq1, mult1, amp1), (440.0, 0, 0.12));
    assert_eq!((freq2, mult2, amp2), (440.0, 0, 0.12));
    let mut persistent = std::collections::HashSet::new();
    for id in ids1.iter().chain(ids2.iter()) {
        assert!(
            !NESTED_BSB_SOURCE_IDS.contains(&id.as_str()),
            "source ID leaked into copy: {id}"
        );
        assert!(
            persistent.insert(id.as_str()),
            "duplicate persistent ID: {id}"
        );
    }
    assert_eq!(persistent.len(), 14);
    let udo1 = document.instrument_opcode_state(&first).unwrap().opcodes[0]
        .id
        .clone();
    let udo2 = document.instrument_opcode_state(&second).unwrap().opcodes[0]
        .id
        .clone();
    assert_ne!(udo1, udo2);

    let recall = document
        .submit(ProjectOperation::Arrangement(document.arrangement_patch(
            ArrangementEdit::Bsb {
                target: first.clone(),
                edit: BsbEdit::Recall {
                    preset: "preset-high".into(),
                },
            },
        )))
        .unwrap()
        .unwrap();
    let after_recall = save(&document);
    let udo_edit = document
        .submit(ProjectOperation::Arrangement(document.arrangement_patch(
            ArrangementEdit::Opcode {
                target: first.clone(),
                edit: ProjectOpcodeEdit::Edit {
                    id: udo1.clone(),
                    name: None,
                    inputs: None,
                    out_types: None,
                    code: Some(NESTED_BSB_VOICE_EDITED.into()),
                    comments: None,
                },
            },
        )))
        .unwrap()
        .unwrap();
    let after_edit = save(&document);

    // Copy 1 reflects preset + edited UDO; Copy 2 and detached clipboard are untouched.
    let i1 = document.bsb_interface(&first).unwrap();
    assert_eq!(i1.selected_preset_id.as_deref(), Some("preset-high"));
    assert_eq!(nested_bsb_state(&i1), (ids1.clone(), 300.0, 1, 0.16));
    assert_eq!(
        document.instrument_opcode_state(&first).unwrap().opcodes[0].code,
        NESTED_BSB_VOICE_EDITED
    );
    let i2 = document.bsb_interface(&second).unwrap();
    assert_eq!(i2.selected_preset_id, None);
    assert_eq!(nested_bsb_state(&i2), (ids2.clone(), 440.0, 0, 0.12));
    assert_eq!(
        document.instrument_opcode_state(&second).unwrap().opcodes[0].code,
        NESTED_BSB_VOICE_ORIGINAL
    );
    assert_eq!(clipboard.xml(), detached_before);

    // Both disk and realtime CSD isolate UDOs, automation init values, and dropdown expansions.
    let disk_csd = document.to_disk_csd().unwrap();
    let rt_csd = document.to_realtime_playback_csd().unwrap().csd_text;
    for csd in [&disk_csd, &rt_csd] {
        assert_two_copy_bsb_csd(csd);
    }

    // Re-exported standalone copies load cleanly without source IDs and keep per-copy edits.
    let exported1 = document.copy_library_instrument(&first).unwrap();
    let exported2 = document.copy_library_instrument(&second).unwrap();
    for exported in [&exported1, &exported2] {
        standalone(ResourceKind::Instrument, exported.xml());
        for source in NESTED_BSB_SOURCE_IDS {
            assert!(!exported.xml().contains(source), "leaked {source}");
        }
    }
    assert!(exported1.xml().contains("kFreq * iMult * 2"));
    assert!(
        exported1
            .xml()
            .contains(r#"currentPresetUniqueId="preset-high""#)
    );
    assert!(exported2.xml().contains("poscil kAmp, kFreq * iMult\n"));
    assert!(!exported2.xml().contains("kFreq * iMult * 2"));
    assert!(
        !exported2
            .xml()
            .contains(r#"currentPresetUniqueId="preset-high""#)
    );

    // Reopen preserves canonical XML and CSD byte-for-byte.
    let reopened = load(&after_edit);
    assert_eq!(save(&reopened), after_edit);
    assert_eq!(reopened.to_disk_csd().unwrap(), disk_csd);
    assert_eq!(
        after_edit,
        include_str!("../../../fixtures/structured-bsb-two-copy-rust.blue")
    );

    // Full undo/redo chain across edit -> recall -> paste2 -> paste1.
    let r_udo = document.replay(&udo_edit.inverse).unwrap();
    assert_eq!(save(&document), after_recall);
    let r_recall = document.replay(&recall.inverse).unwrap();
    assert_eq!(save(&document), after_paste2);
    let r_paste2 = document.replay(&paste2.inverse).unwrap();
    assert_eq!(save(&document), after_paste1);
    let r_paste1 = document.replay(&paste1.inverse).unwrap();
    assert_eq!(document.instrument_targets().len(), 1);
    document.replay(&r_paste1.inverse).unwrap();
    assert_eq!(save(&document), after_paste1);
    document.replay(&r_paste2.inverse).unwrap();
    assert_eq!(save(&document), after_paste2);
    document.replay(&r_recall.inverse).unwrap();
    assert_eq!(save(&document), after_recall);
    document.replay(&r_udo.inverse).unwrap();
    assert_eq!(save(&document), after_edit);
}

fn extract_block<'a>(csd: &'a str, start_prefix: &str, end_marker: &str) -> &'a str {
    let start = csd
        .find(start_prefix)
        .unwrap_or_else(|| panic!("missing block starting with {start_prefix:?} in:\n{csd}"));
    let rest = &csd[start..];
    let end = rest
        .find(end_marker)
        .unwrap_or_else(|| panic!("missing end marker {end_marker:?} after {start_prefix:?}"));
    &rest[..end + end_marker.len()]
}

fn assert_two_copy_bsb_csd(csd: &str) {
    let udo1 = extract_block(csd, "opcode VoiceTone,a,kik", "endop");
    let udo2 = extract_block(csd, "opcode uniqueUDO0,a,kik", "endop");
    assert!(udo1.contains("kFreq * iMult * 2"), "{udo1}");
    assert!(udo2.contains("poscil kAmp, kFreq * iMult\n"), "{udo2}");
    assert!(!udo2.contains("kFreq * iMult * 2"), "{udo2}");

    assert_voice_calls(
        csd,
        ["VoiceTone", "1.5", "300", "0.16"],
        ["uniqueUDO0", "1", "440", "0.12"],
    );
}

fn assert_voice_calls(csd: &str, first: [&str; 4], second: [&str; 4]) {
    let mut inits = std::collections::HashMap::new();
    for line in csd.lines().map(str::trim) {
        if let Some((var, val)) = line.split_once(" init ")
            && var.starts_with("gk_blue_auto")
        {
            assert!(
                inits.insert(var.trim(), val.trim()).is_none(),
                "duplicate init {var}"
            );
        }
    }

    let instr2 = extract_block(csd, "instr 2\t;Nested Synth", "endin");
    let instr3 = extract_block(csd, "instr 3\t;Nested Synth", "endin");
    let mut variables = std::collections::HashSet::new();
    let mut check_call = |block: &str, [opcode, mult, freq, amp]: [&str; 4]| {
        let line = block
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(&format!("aTone {opcode} ")))
            .unwrap_or_else(|| panic!("missing call to {opcode} in:\n{block}"));
        let args: Vec<&str> = line
            .strip_prefix(&format!("aTone {opcode} "))
            .unwrap()
            .split(',')
            .map(str::trim)
            .collect();
        assert_eq!(args.len(), 3, "unexpected args in {line}");
        assert_eq!(inits.get(args[0]).copied(), Some(freq), "freq arg {line}");
        assert_eq!(args[1], mult, "mult arg {line}");
        assert_eq!(inits.get(args[2]).copied(), Some(amp), "amp arg {line}");
        for var in [args[0], args[2]] {
            assert!(variables.insert(var.to_owned()), "shared variable {var}");
        }
    };
    check_call(instr2, first);
    check_call(instr3, second);
}

#[test]
fn structured_bsb_library_instrument_rejects_malformed_xml() {
    let malformed = nested_bsb_library_xml().replace(
        "<comments>Local voice oscillator</comments>",
        "<unexpectedTag>nope</unexpectedTag>",
    );
    assert!(InstrumentClipboard::from_library_xml(&malformed).is_err());
    assert!(InstrumentClipboard::from_library_xml("<instrument><broken").is_err());
}

// Phase 254a extends the Blue-authored Phase 161 Nested Synth study above.
// The overload, exact duplicate and enabled curve are synthetic test data.
// No new files, imported projects, external code or executable scripts.
#[test]
fn detached_bsb_selects_duplicate_occurrences_and_keeps_unedited_data() {
    let xml = nested_bsb_library_xml();
    let classic = extract_block(&xml, "<udo>", "</udo>");
    let modern = r#"<udo><style>MODERN</style><opcodeName>VoiceTone</opcodeName>
        <inputArguments>kFreq</inputArguments><outTypes>k</outTypes>
        <codeBody>xout kFreq</codeBody><comments>Local voice oscillator</comments></udo>"#;
    let xml = xml
        .replace("</opcodeList>", &format!("{classic}{modern}</opcodeList>"))
        .replace(
            "<groupName>Controls</groupName>",
            r#"<groupName>Controls</groupName>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" version="2" uniqueId="small">
            <label>Quiet</label><font><name>Roboto</name><size>0.25</size><style>2</style></font>
          </bsbObject>"#,
        )
        .replacen(
            r#"automationEnabled="false"/>"#,
            r#"automationEnabled="true">
          <line version="2" min="200" max="1000" bdresolution="-1">
            <linePoint x="0" y="440"/><linePoint x="2" y="660"/>
          </line></parameter>"#,
            1,
        );
    let original = standalone(ResourceKind::Instrument, &xml);
    let before = original.edited_xml(&[]).unwrap();
    for token in [
        "<size>0.25</size>",
        "lib-param-freq",
        "id:opt-fifth",
        r#"automationEnabled="true""#,
        r#"y="660"#,
    ] {
        assert!(before.contains(token), "{token} missing in {before}");
    }
    let targets = original.bsb_opcodes().unwrap();
    assert_eq!(targets.len(), 3);
    assert_eq!(targets[0].definition(), targets[1].definition());
    let mut expected = Vec::new();
    for (index, target) in targets.iter().enumerate() {
        assert_eq!(target.index(), index);
        expected.push(target.definition().clone());
    }
    let mut second = ResourceOpcodeEdit {
        target: targets[1].clone(),
        code: expected[1].code.clone(),
        comments: expected[1].comments.clone(),
    };
    assert_eq!(
        original
            .edited_xml_with_opcodes(&[], std::slice::from_ref(&second))
            .unwrap(),
        before
    );
    second.code = format!(" \t; <&>\r\n{NESTED_BSB_VOICE_EDITED}\n ");
    second.comments = "  Second <&>\r\n\t".into();
    let third = ResourceOpcodeEdit {
        target: targets[2].clone(),
        code: "xout kFreq * 3".into(),
        comments: String::new(),
    };
    expected[1].code.clone_from(&second.code);
    expected[1].comments.clone_from(&second.comments);
    expected[2].code.clone_from(&third.code);
    expected[2].comments.clear();
    let edited = original
        .clone()
        .edited_xml_with_opcodes(
            &[(ResourceFieldKey::Comments, "Instrument comment".into())],
            &[third, second],
        )
        .unwrap();
    let reopened = standalone(ResourceKind::Instrument, &edited);
    let actual: Vec<_> = reopened
        .bsb_opcodes()
        .unwrap()
        .iter()
        .map(|target| target.definition().clone())
        .collect();
    assert_eq!(actual, expected);
    assert!(edited.contains("<comment>Instrument comment</comment>"));
    assert_eq!(
        edited.split_once("<opcodeList>").unwrap().0,
        before
            .replace("Structured library fixture", "Instrument comment")
            .split_once("<opcodeList>")
            .unwrap()
            .0
    );
    assert_eq!(reopened.edited_xml(&[]).unwrap(), edited);
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}

#[test]
fn detached_bsb_rejects_stale_repeated_and_invalid_edits_atomically() {
    let xml = nested_bsb_library_xml().replace(
        "</opcodeList>",
        "<udo><opcodeName>Legacy</opcodeName><inTypes>?</inTypes></udo></opcodeList>",
    );
    let original = standalone(ResourceKind::Instrument, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let targets = original.bsb_opcodes().unwrap();
    let edit = ResourceOpcodeEdit {
        target: targets[0].clone(),
        code: NESTED_BSB_VOICE_EDITED.into(),
        comments: "Revised".into(),
    };
    let root = [(ResourceFieldKey::Name, "New name".into())];
    let one = std::slice::from_ref(&edit);
    let valid = original.edited_xml_with_opcodes(&root, one).unwrap();
    assert!(valid.contains("<inTypes>?</inTypes>"));
    let empty = standalone(
        ResourceKind::Instrument,
        r#"<instrument type="blue.orchestra.BlueSynthBuilder"/>"#,
    );
    assert!(empty.bsb_opcodes().unwrap().is_empty());
    let generic = standalone(
        ResourceKind::Instrument,
        &format!(r#"<instrument type="blue.orchestra.GenericInstrument">{UDO}</instrument>"#),
    );
    assert!(generic.bsb_opcodes().is_none());
    for wrong in [
        empty,
        generic,
        standalone(ResourceKind::Instrument, &xml),
        standalone(ResourceKind::Instrument, &valid),
    ] {
        assert!(wrong.edited_xml_with_opcodes(&root, one).is_err());
    }
    let legacy = ResourceOpcodeEdit {
        target: targets[1].clone(),
        ..edit.clone()
    };
    for bad in [legacy, edit.clone()] {
        assert!(
            original
                .edited_xml_with_opcodes(&root, &[edit.clone(), bad])
                .is_err()
        );
    }
    for bad in [
        ResourceOpcodeEdit {
            code: "bad\0".into(),
            ..edit.clone()
        },
        ResourceOpcodeEdit {
            comments: "\u{1}".into(),
            ..edit.clone()
        },
    ] {
        assert!(original.edited_xml_with_opcodes(&root, &[bad]).is_err());
    }
    for bad in [
        (ResourceFieldKey::Name, "\0".into()),
        (ResourceFieldKey::UdoInputs, "k".into()),
    ] {
        assert!(original.edited_xml_with_opcodes(&[bad], one).is_err());
    }
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}

fn transfer_study() -> ProjectDocument {
    load(&STUDY.replace(
        "<score>i1 0 0.5</score>",
        "<score>i2 0.25 0.5\ni3 1 0.5</score>",
    ))
}

fn paste_instrument(document: &mut ProjectDocument, xml: &str) -> ProjectChange {
    let insert_after = Some(document.instrument_targets().last().unwrap().id.clone());
    let clipboard = InstrumentClipboard::from_library_xml(xml).unwrap();
    document
        .submit(ProjectOperation::Arrangement(document.arrangement_patch(
            ArrangementEdit::Paste {
                insert_after,
                clipboard,
            },
        )))
        .unwrap()
        .unwrap()
}

#[test]
fn detached_bsb_transfer_keeps_the_previous_voice_through_replay_and_reload() {
    let library = standalone(ResourceKind::Instrument, &nested_bsb_library_xml());
    let original = library.edited_xml(&[]).unwrap();
    let mut document = transfer_study();
    paste_instrument(&mut document, &original);
    let one = save(&document);
    let edited = library
        .edited_xml_with_opcodes(
            &[],
            &[ResourceOpcodeEdit {
                target: library.bsb_opcodes().unwrap().remove(0),
                code: NESTED_BSB_VOICE_EDITED.into(),
                comments: "New voice".into(),
            }],
        )
        .unwrap();
    let saved = standalone(ResourceKind::Instrument, &edited);
    assert_eq!(saved.edited_xml(&[]).unwrap(), edited);
    assert_eq!(save(&document), one);
    let transfer = paste_instrument(&mut document, &edited);
    let two = save(&document);
    let redo = document.replay(&transfer.inverse).unwrap();
    assert_eq!(save(&document), one);
    assert_eq!(saved.edited_xml(&[]).unwrap(), edited);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), two);

    let mut reopened = load(&two);
    let first = reopened.instrument_targets()[1].id.clone();
    let second = reopened.instrument_targets()[2].id.clone();
    let (old_ids, ..) = nested_bsb_state(&reopened.bsb_interface(&first).unwrap());
    let (new_ids, ..) = nested_bsb_state(&reopened.bsb_interface(&second).unwrap());
    assert!(new_ids.iter().all(|id| !old_ids.contains(id)));
    reopened
        .submit(ProjectOperation::Arrangement(reopened.arrangement_patch(
            ArrangementEdit::Bsb {
                target: second.clone(),
                edit: BsbEdit::Recall {
                    preset: "preset-high".into(),
                },
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(
        nested_bsb_state(&reopened.bsb_interface(&first).unwrap()),
        (old_ids, 440.0, 0, 0.12)
    );
    assert_eq!(
        nested_bsb_state(&reopened.bsb_interface(&second).unwrap()),
        (new_ids, 300.0, 1, 0.16)
    );
    for csd in [
        reopened.to_disk_csd().unwrap(),
        reopened.to_realtime_playback_csd().unwrap().csd_text,
    ] {
        let old = extract_block(&csd, "opcode VoiceTone,a,kik", "endop");
        let new = extract_block(&csd, "opcode uniqueUDO0,a,kik", "endop");
        assert!(old.contains("poscil kAmp, kFreq * iMult\n"));
        assert!(new.contains("poscil kAmp, kFreq * iMult * 2"));
        assert!(
            extract_block(&csd, "instr 2\t;Nested Synth", "endin").contains("aTone VoiceTone ")
        );
        assert!(
            extract_block(&csd, "instr 3\t;Nested Synth", "endin").contains("aTone uniqueUDO0 ")
        );
    }
}

#[test]
fn transferred_knob_revision_keeps_independent_bindings_and_recall_in_both_profiles() {
    let library = standalone(ResourceKind::Instrument, &nested_bsb_library_xml());
    let mut document = transfer_study();
    paste_instrument(&mut document, &library.edited_xml(&[]).unwrap());
    let one = save(&document);
    let savepoint = document.history_state();
    let knob = library.bsb_knob_edit("lib-freq-knob", 660.0).unwrap();
    let revised = library.edited_xml_with_bsb(&[], &[], &[knob]).unwrap();
    let transfer = paste_instrument(&mut document, &revised);
    let two = save(&document);
    let (first, second) = {
        let targets = document.instrument_targets();
        (targets[1].id.clone(), targets[2].id.clone())
    };
    assert_ne!(first, second);
    let (old_ids, ..) = nested_bsb_state(&document.bsb_interface(&first).unwrap());
    let (new_ids, ..) = nested_bsb_state(&document.bsb_interface(&second).unwrap());
    let mut ids = std::collections::HashSet::new();
    for id in old_ids.iter().chain(&new_ids) {
        assert!(!NESTED_BSB_SOURCE_IDS.contains(&id.as_str()));
        assert!(ids.insert(id), "duplicate ID {id}");
    }

    let check =
        |project: &ProjectDocument, preset: Option<&str>, freq: f64, mult: usize, amp: f64| {
            let targets = project.instrument_targets();
            let old = project.bsb_interface(&targets[1].id).unwrap();
            let new = project.bsb_interface(&targets[2].id).unwrap();
            assert_eq!(old.selected_preset_id, None);
            assert_eq!(new.selected_preset_id.as_deref(), preset);
            assert_eq!(nested_bsb_state(&old), (old_ids.clone(), 440.0, 0, 0.12));
            assert_eq!(nested_bsb_state(&new), (new_ids.clone(), freq, mult, amp));
            for csd in [
                project.to_disk_csd().unwrap(),
                project.to_realtime_playback_csd().unwrap().csd_text,
            ] {
                let voice = extract_block(&csd, "opcode VoiceTone,a,kik", "endop");
                assert!(voice.contains("poscil kAmp, kFreq * iMult\n"), "{voice}");
                assert_voice_calls(
                    &csd,
                    ["VoiceTone", "1", "440", "0.12"],
                    [
                        "VoiceTone",
                        ["1", "1.5"][mult],
                        &freq.to_string(),
                        &amp.to_string(),
                    ],
                );
            }
        };
    check(&document, None, 660.0, 0, 0.12);
    assert_ne!(document.history_state(), savepoint);
    let redo = document.replay(&transfer.inverse).unwrap();
    assert_eq!(document.history_state(), savepoint);
    assert_eq!(save(&document), one);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.instrument_targets()[2].id, second);
    assert_eq!(save(&document), two);
    check(&load(&two), None, 660.0, 0, 0.12);

    for (preset, freq, mult, amp) in [
        ("preset-high", 300.0, 1, 0.16),
        ("preset-base", 440.0, 0, 0.12),
    ] {
        let before = save(&document);
        let recall = document
            .submit(ProjectOperation::Arrangement(document.arrangement_patch(
                ArrangementEdit::Bsb {
                    target: second.clone(),
                    edit: BsbEdit::Recall {
                        preset: preset.into(),
                    },
                },
            )))
            .unwrap()
            .unwrap();
        check(&document, Some(preset), freq, mult, amp);
        let after = save(&document);
        let redo = document.replay(&recall.inverse).unwrap();
        assert_eq!(save(&document), before);
        document.replay(&redo.inverse).unwrap();
        assert_eq!(save(&document), after);
        let reopened = load(&after);
        assert_eq!(save(&reopened), after);
        check(&reopened, Some(preset), freq, mult, amp);
    }
}

#[test]
fn effect_automation_snap_must_survive_canonical_reload() {
    let source = ResourceSource {
        kind: ResourceKind::Effect,
        origin: ResourceOrigin::Library,
        label: "automation".into(),
        id_prefix: "effect".into(),
    };
    let effect = |version: &str, points: &str| {
        format!(
            r#"<effect><bsbParameterList><parameter uniqueId="p" name="level" min="0" max="1.08" bdresolution="0.1" automationEnabled="true"><line min="0" max="1.08"{version}>{points}</line></parameter></bsbParameterList></effect>"#
        )
    };
    let project = |fx: &str| STUDY.replacen("<effect>", &format!("{fx}<effect>"), 1);
    let stable = effect(r#" version="2""#, r#"<linePoint x="0" y="1.04"/>"#);
    let saved = read_resource_xml(&stable, &source)
        .value
        .unwrap()
        .save_xml();
    assert!(saved.contains(r#"y="1.0""#), "{saved}");
    assert_eq!(
        read_resource_xml(&saved, &source).value.unwrap().save_xml(),
        saved
    );
    let mut document = load(&project(&stable));
    let before = save(&document);
    assert_eq!(save(&load(&before)), before);
    let revision = document.revision();
    for (version, points, path) in [
        (
            r#" version="2""#,
            r#"<linePoint x="0" y="1.06"/>"#,
            "linePoint",
        ),
        (
            r#" version="1""#,
            r#"<linePoint x="0" y="0.98"/>"#,
            "linePoint",
        ),
        ("", "<points>0,0.98</points>", "points"),
    ] {
        let xml = effect(version, points);
        let detached = read_resource_xml(&xml, &source);
        assert!(detached.value.is_none(), "{xml}");
        let report = document.load_xml(&project(&xml), "bad", "replacement");
        for (result, root) in [
            (detached.report, "/effect"),
            (
                report,
                "/blueData/mixer[1]/channel[1]/effectsChain[1]/effect[1]",
            ),
        ] {
            assert!(!result.ok, "{result:?}");
            let issue = &result.diagnostics.last().unwrap().issue;
            assert_eq!(issue.code, "unsupported");
            assert_eq!(
                issue.path,
                format!("{root}/bsbParameterList[1]/parameter[1]/line[1]/{path}[1]")
            );
        }
        assert_eq!(document.revision(), revision);
        assert_eq!(save(&document), before);
    }
}

#[test]
fn detached_bsb_knobs_keep_nested_bindings_and_combine_with_text_and_opcodes() {
    let xml = nested_bsb_library_xml();
    let original = standalone(ResourceKind::Instrument, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let interface = original.bsb_interface().unwrap().unwrap();
    assert!(interface.channels.is_empty());
    let (ids, ..) = nested_bsb_state(&interface);
    let unchanged = original.bsb_knob_edit("lib-freq-knob", 440.0).unwrap();
    assert_eq!(
        original
            .edited_xml_with_bsb(&[], &[], &[unchanged])
            .unwrap(),
        before
    );
    let freq = original.bsb_knob_edit("lib-freq-knob", 550.0).unwrap();
    assert_eq!(freq.widget(), "lib-freq-knob");
    assert_eq!(freq.value(), 550.0);
    let amp = original.bsb_knob_edit("lib-amp-knob", 0.18).unwrap();
    let voice = ResourceOpcodeEdit {
        target: original.bsb_opcodes().unwrap().remove(0),
        code: NESTED_BSB_VOICE_EDITED.into(),
        comments: "Voice revision".into(),
    };
    let saved = original
        .clone()
        .edited_xml_with_bsb(
            &[(ResourceFieldKey::Name, "Revised synth".into())],
            &[voice],
            &[amp, freq],
        )
        .unwrap();

    // Compare the entire canonical resource, including untouched preset values,
    // dropdown links and both fixed parameter values, with independently authored XML.
    let expected = xml
        .replace("Nested Synth", "Revised synth")
        .replace(NESTED_BSB_VOICE_ORIGINAL, NESTED_BSB_VOICE_EDITED)
        .replace("Local voice oscillator", "Voice revision")
        .replace("<value>440</value>", "<value>550</value>")
        .replace(r#"value="440""#, r#"value="550""#)
        .replace("<value>0.12</value>", "<value>0.18</value>")
        .replace(r#"value="0.12""#, r#"value="0.18""#);
    assert_eq!(
        saved,
        standalone(ResourceKind::Instrument, &expected)
            .edited_xml(&[])
            .unwrap()
    );
    let reopened = standalone(ResourceKind::Instrument, &saved);
    assert_eq!(reopened.edited_xml(&[]).unwrap(), saved);
    assert_eq!(
        nested_bsb_state(&reopened.bsb_interface().unwrap().unwrap()),
        (ids, 550.0, 0, 0.18)
    );
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
    assert_eq!(original.bsb_interface().unwrap().unwrap(), interface);
}

#[test]
fn detached_bsb_knobs_reject_invalid_locked_and_foreign_targets_without_publication() {
    let xml = nested_bsb_library_xml();
    let original = standalone(ResourceKind::Instrument, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let id = "lib-freq-knob";
    for bad in [f64::NAN, f64::INFINITY, 199.0, 1001.0] {
        assert!(original.bsb_knob_edit(id, bad).is_err());
    }
    for bad in ["lib-inner-group", "lib-mult-dd", "missing"] {
        assert!(original.bsb_knob_edit(bad, 0.0).is_err());
    }
    let generic = standalone(
        ResourceKind::Instrument,
        r#"<instrument type="blue.orchestra.GenericInstrument"/>"#,
    );
    assert!(generic.bsb_interface().unwrap().is_none());
    assert!(generic.bsb_knob_edit(id, 550.0).is_err());
    let ambiguous = xml.replace(
        "<objectName>mult</objectName>",
        "<objectName>freq</objectName>",
    );
    let automated = xml.replacen(
        r#"automationEnabled="false""#,
        r#"automationEnabled="true""#,
        1,
    );
    let disabled = xml.replacen("<automationAllowed>true", "<automationAllowed>false", 1);
    let unbound = xml.replacen("<objectName>freq</objectName>", "<objectName/>", 1);
    for locked in [ambiguous, automated, disabled, unbound] {
        let item = standalone(ResourceKind::Instrument, &locked);
        let canonical = item.edited_xml(&[]).unwrap();
        assert!(item.bsb_knob_edit(id, 550.0).is_err());
        assert_eq!(item.edited_xml(&[]).unwrap(), canonical);
        let amp = item.bsb_knob_edit("lib-amp-knob", 0.2).unwrap();
        let saved = item.edited_xml_with_bsb(&[], &[], &[amp]).unwrap();
        let expected = locked
            .replace("<value>0.12</value>", "<value>0.2</value>")
            .replace(r#"value="0.12""#, r#"value="0.2""#);
        assert_eq!(
            saved,
            standalone(ResourceKind::Instrument, &expected)
                .edited_xml(&[])
                .unwrap()
        );
    }
    let foreign = standalone(ResourceKind::Instrument, &xml);
    let knobs = [
        original.bsb_knob_edit(id, 660.0).unwrap(),
        foreign.bsb_knob_edit("lib-amp-knob", 0.16).unwrap(),
    ];
    let root = [(ResourceFieldKey::Name, "New name".into())];
    let opcodes = [ResourceOpcodeEdit {
        target: original.bsb_opcodes().unwrap().remove(0),
        code: NESTED_BSB_VOICE_EDITED.into(),
        comments: "Pending".into(),
    }];
    assert!(
        original
            .edited_xml_with_bsb(&root, &opcodes, &knobs)
            .is_err()
    );
    assert!(
        original
            .edited_xml_with_bsb(&root, &opcodes, &[knobs[0].clone(), knobs[0].clone()])
            .is_err()
    );
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}

#[test]
fn detached_bsb_return_to_original_preserves_independent_fixed_value() {
    let xml = nested_bsb_library_xml().replace(r#"value="440""#, r#"value="480""#);
    let original = standalone(ResourceKind::Instrument, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let baseline = standalone(ResourceKind::Instrument, &nested_bsb_library_xml());
    assert_ne!(baseline.edited_xml(&[]).unwrap(), before);
    assert_eq!(
        nested_bsb_state(&original.bsb_interface().unwrap().unwrap()).1,
        440.
    );
    let unchanged = original.bsb_knob_edit("lib-freq-knob", 440.).unwrap();
    assert_eq!(
        original
            .edited_xml_with_bsb(&[], &[], &[unchanged])
            .unwrap(),
        before
    );
}

#[test]
fn detached_effect_edits_keep_duplicate_occurrences_and_automation_separate_from_root_fields() {
    use ResourceFieldKey::*;
    let first = extract_block(UDO, "<udo>", "</udo>");
    let widgets = WIDGETS.replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true">
          <line version="2" min="0" max="1" bdresolution="-1">
            <linePoint x="0" y="0.75"/><linePoint x="2" y="0.5"/>
          </line></parameter>"#,
    );
    let xml = format!(
        "<effect><enabled>false</enabled>{widgets}<opcodeList>{first}{first}</opcodeList></effect>"
    );
    let original = standalone(ResourceKind::Effect, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let rows = original.bsb_opcodes().unwrap();
    assert_eq!(rows[0].definition(), rows[1].definition());
    let mut second = ResourceOpcodeEdit {
        target: rows[1].clone(),
        code: "kIn xin\nxout kIn * 0.5".into(),
        comments: "  Private <&>\r\n\t".into(),
    };
    let root = [
        (Name, "Pair".into()),
        (EffectInputs, " 1 ".into()),
        (EffectOutputs, "3".into()),
        (EffectStyle, "MODERN".into()),
        (Code, "aout1 = ain1".into()),
        (Comments, "Parent".into()),
    ];
    let edited = original
        .clone()
        .edited_xml_with_bsb(&root, std::slice::from_ref(&second), &[])
        .unwrap();
    let reopened = standalone(ResourceKind::Effect, &edited);
    assert_eq!(reopened.edited_xml(&[]).unwrap(), edited);
    for (key, expected) in root {
        assert!(
            reopened
                .editor_fields()
                .iter()
                .any(|f| f.key == key && f.value == expected.trim())
        );
    }
    let saved = reopened.bsb_opcodes().unwrap();
    assert_eq!(saved[0].definition(), rows[0].definition());
    let mut expected = rows[1].definition().clone();
    expected.code.clone_from(&second.code);
    expected.comments.clone_from(&second.comments);
    assert_eq!(saved[1].definition(), &expected);
    for token in [
        "<enabled>false</enabled>",
        "source-gain",
        "source-knob",
        "<size>14.5</size>",
        r#"automationEnabled="true""#,
        r#"y="0.5""#,
    ] {
        assert!(edited.contains(token), "missing {token} in {edited}");
    }
    assert_eq!(
        before.split_once("</opcodeList>").unwrap().1,
        edited.split_once("</opcodeList>").unwrap().1
    );
    second.target = saved[1].clone();
    let cleared = reopened
        .edited_xml_with_opcodes(&[(Code, String::new())], &[second])
        .unwrap();
    assert!(!cleared.contains("<code>"));
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}

#[test]
fn detached_effect_rejects_foreign_invalid_and_duplicate_private_edits_atomically() {
    let xml = format!("<effect>{UDO}</effect>");
    let original = standalone(ResourceKind::Effect, &xml);
    let before = original.edited_xml(&[]).unwrap();
    let instrument = standalone(ResourceKind::Instrument, &nested_bsb_library_xml());
    let edit = ResourceOpcodeEdit {
        target: original.bsb_opcodes().unwrap().remove(0),
        code: "kIn xin\nxout kIn * 0.5".into(),
        comments: "Revision".into(),
    };
    let one = std::slice::from_ref(&edit);
    let root = [(ResourceFieldKey::Name, "Changed".into())];
    assert!(
        standalone(ResourceKind::Effect, "<effect/>")
            .bsb_opcodes()
            .unwrap()
            .is_empty()
    );
    assert!(
        standalone(ResourceKind::Effect, &xml)
            .edited_xml_with_opcodes(&root, one)
            .is_err()
    );
    assert!(instrument.edited_xml_with_opcodes(&root, one).is_err());
    let knob = instrument.bsb_knob_edit("lib-freq-knob", 660.0).unwrap();
    assert!(original.edited_xml_with_bsb(&root, one, &[knob]).is_err());
    assert!(
        original
            .edited_xml_with_opcodes(&root, &[edit.clone(), edit.clone()])
            .is_err()
    );
    assert!(
        original
            .edited_xml_with_opcodes(&[(ResourceFieldKey::EffectInputs, "257".into())], one)
            .is_err()
    );
    for bad in [
        ResourceOpcodeEdit {
            target: instrument.bsb_opcodes().unwrap().remove(0),
            ..edit.clone()
        },
        ResourceOpcodeEdit {
            comments: "\0".into(),
            ..edit.clone()
        },
        ResourceOpcodeEdit {
            code: "\u{1}".into(),
            ..edit
        },
    ] {
        assert!(original.edited_xml_with_opcodes(&root, &[bad]).is_err());
    }
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}

#[test]
fn detached_effect_transfers_keep_pre_and_post_bodies_independent_across_undo_and_reload() {
    let xml = format!(
        r#"<effect><name>Pair</name><code>kLevel LocalGain &lt;gain&gt;
aout1 = ain1 * kLevel
aout2 = ain2 * kLevel</code>{WIDGETS}{UDO}</effect>"#
    );
    let original = standalone(ResourceKind::Effect, &xml);
    let mut document = load(STUDY);
    let master = document.mixer_snapshot().channels.pop().unwrap();
    let paste = |document: &mut ProjectDocument, tap, after: &str, xml: &str| {
        let patch = document.mixer_patch(MixerEdit::PasteEffect {
            channel: master.id.clone(),
            tap,
            after: Some(after.into()),
            effect: document.library_effect_transfer(xml).unwrap(),
        });
        document
            .submit(ProjectOperation::Mixer(patch))
            .unwrap()
            .unwrap()
    };
    paste(
        &mut document,
        MixerTap::Pre,
        &master.pre[0].id,
        &original.edited_xml(&[]).unwrap(),
    );
    let one = save(&document);
    let edited = original
        .edited_xml_with_bsb(
            &[],
            &[ResourceOpcodeEdit {
                target: original.bsb_opcodes().unwrap().remove(0),
                code: "kIn xin\nxout kIn * 0.5".into(),
                comments: "New gain".into(),
            }],
            &[original.bsb_knob_edit("source-knob", 0.25).unwrap()],
        )
        .unwrap();
    assert_eq!(save(&document), one);
    let transfer = paste(&mut document, MixerTap::Post, &master.post[0].id, &edited);
    let two = save(&document);
    let pair = document.mixer_snapshot().channels.pop().unwrap();
    let pre = &pair.pre[1].id;
    let post = &pair.post[1].id;
    let first = document.effect_opcode_state(pre).unwrap().opcodes.remove(0);
    let second = document
        .effect_opcode_state(post)
        .unwrap()
        .opcodes
        .remove(0);
    assert_ne!(first.id, second.id);
    assert_eq!(first.comments, "Keep this local");
    assert_eq!(second.comments, "New gain");
    let redo = document.replay(&transfer.inverse).unwrap();
    assert_eq!(save(&document), one);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), two);
    assert_eq!(
        document.effect_opcode_state(post).unwrap().opcodes[0].id,
        second.id
    );
    let reopened = load(&two);
    assert_eq!(save(&reopened), two);
    for csd in [
        reopened.to_disk_csd().unwrap(),
        reopened.to_realtime_playback_csd().unwrap().csd_text,
    ] {
        assert!(!extract_block(&csd, "opcode LocalGain,k,k", "endop").contains("* 0.5"));
        assert!(extract_block(&csd, "opcode uniqueUDO0,k,k", "endop").contains("xout kIn * 0.5"));
        // The fixture starts with one existing effect in each Master chain.
        // Assert the alias in each new wrapper, then the actual mixer calls.
        for (index, alias) in [(1, "LocalGain"), (3, "uniqueUDO0")] {
            let wrapper = extract_block(
                &csd,
                &format!("opcode blueEffect{index},aa,aa ; Pair"),
                "endop",
            );
            let calls: Vec<_> = wrapper
                .lines()
                .filter_map(|line| {
                    line.trim()
                        .strip_prefix("kLevel ")?
                        .split_whitespace()
                        .next()
                })
                .collect();
            assert_eq!(calls, [alias]);
        }
        let calls: Vec<_> = csd
            .lines()
            .filter_map(|line| {
                let (_, call) = line.split_once("\tblueEffect")?;
                call.split_once('\t').map(|(n, _)| n)
            })
            .collect();
        assert_eq!(calls, ["0", "1", "2", "3"]);
        for (opcode, value) in [("LocalGain", "0.75"), ("uniqueUDO0", "0.25")] {
            let prefix = format!("kLevel {opcode} ");
            let symbol = csd
                .lines()
                .find_map(|line| line.trim().strip_prefix(&prefix))
                .unwrap();
            assert!(symbol.starts_with("gk_blue_auto"));
            assert!(
                csd.lines()
                    .any(|line| line.trim() == format!("{symbol} init {value}"))
            );
        }
    }
}

#[test]
fn detached_effect_knob_combines_with_udo_and_metadata_without_rewriting_dormant_points() {
    use ResourceFieldKey::*;
    let widgets = WIDGETS
        .replace(
            r#"bdresolution="-1"/>"#,
            r#"bdresolution="-1" automationEnabled="false">
          <line version="2" min="0" max="1" bdresolution="-1">
            <linePoint x="0" y="0.75"/><linePoint x="2" y="0.5"/>
          </line></parameter>"#,
        )
        .replace(r#"value="0.75""#, r#"value="0.6""#);
    let xml = format!(
        "<effect><enabled>false</enabled><numIns>1</numIns><numOuts>3</numOuts>{widgets}{UDO}</effect>"
    );
    let item = standalone(ResourceKind::Effect, &xml);
    let before = item.edited_xml(&[]).unwrap();
    let returned = item.bsb_knob_edit("source-knob", 0.75).unwrap();
    assert_eq!(
        item.edited_xml_with_bsb(&[], &[], &[returned]).unwrap(),
        before
    );
    let fields = [
        (Name, "Return".into()),
        (Code, "kGain LocalGain <gain>".into()),
    ];
    let opcodes = [ResourceOpcodeEdit {
        target: item.bsb_opcodes().unwrap().remove(0),
        code: "kIn xin\nxout kIn * 2".into(),
        comments: "Twice".into(),
    }];
    let knob = item.bsb_knob_edit("source-knob", 0.25).unwrap();
    let saved = item
        .clone()
        .edited_xml_with_bsb(&fields, &opcodes, &[knob])
        .unwrap();
    let expected = xml
        .replace(
            "<effect>",
            "<effect><name>Return</name><code>kGain LocalGain &lt;gain&gt;</code>",
        )
        .replace("xout kIn</codeBody>", "xout kIn * 2</codeBody>")
        .replace("Keep this local", "Twice")
        .replace("<value>0.75</value>", "<value>0.25</value>")
        .replace(r#"value="0.6""#, r#"value="0.25""#);
    assert_eq!(
        saved,
        standalone(ResourceKind::Effect, &expected)
            .edited_xml(&[])
            .unwrap()
    );
    let reopened = standalone(ResourceKind::Effect, &saved);
    assert_eq!(reopened.edited_xml(&[]).unwrap(), saved);
    assert!(saved.contains(r#"y="0.5""#));
    let controls = reopened.bsb_interface().unwrap().unwrap();
    let gain = controls
        .widgets
        .iter()
        .find(|widget| widget.id == "source-knob")
        .unwrap();
    let BsbKind::Knob { value, binding, .. } = &gain.kind else {
        panic!()
    };
    assert_eq!(*value, 0.25);
    assert_eq!(binding.manual_id(), Some("source-gain"));
    assert_eq!(item.edited_xml(&[]).unwrap(), before);
}

#[test]
fn detached_effect_knobs_reject_locked_foreign_and_duplicate_edits_atomically() {
    let effect = |widgets: &str| {
        standalone(
            ResourceKind::Effect,
            &format!("<effect>{widgets}{UDO}</effect>"),
        )
    };
    let id = "source-knob";
    let duplicate = extract_block(
        WIDGETS,
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob""#,
        "</bsbObject>",
    )
    .replace(id, "second-knob");
    for locked in [
        WIDGETS.replace(
            "</graphicInterface>",
            &format!("{duplicate}</graphicInterface>"),
        ),
        WIDGETS.replace("<automationAllowed>true", "<automationAllowed>false"),
        WIDGETS.replace("<objectName>gain</objectName>", "<objectName/>"),
        WIDGETS.replace(
            r#"bdresolution="-1"/>"#,
            r#"bdresolution="-1" automationEnabled="true">
                <line version="2" min="0" max="1"><linePoint x="0" y="0.2"/></line>
            </parameter>"#,
        ),
    ] {
        let item = effect(&locked);
        assert!(item.bsb_knob_edit(id, 0.25).is_err());
    }
    let item = effect(WIDGETS);
    let before = item.edited_xml(&[]).unwrap();
    for bad in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        assert!(item.bsb_knob_edit(id, bad).is_err());
    }
    assert!(item.bsb_knob_edit("source-label", 0.25).is_err());
    let knob = item.bsb_knob_edit(id, 0.25).unwrap();
    let fields = [(ResourceFieldKey::Name, "Other".into())];
    let opcodes = [ResourceOpcodeEdit {
        target: item.bsb_opcodes().unwrap().remove(0),
        code: "kIn xin\nxout kIn * 2".into(),
        comments: "Twice".into(),
    }];
    assert!(
        item.edited_xml_with_bsb(
            &fields,
            &opcodes,
            &[effect(WIDGETS).bsb_knob_edit(id, 0.25).unwrap()]
        )
        .is_err()
    );
    assert!(
        item.edited_xml_with_bsb(&fields, &opcodes, &[knob.clone(), knob.clone()])
            .is_err()
    );
    assert!(
        item.edited_xml_with_bsb(
            &[(ResourceFieldKey::EffectInputs, "257".into())],
            &opcodes,
            std::slice::from_ref(&knob)
        )
        .is_err()
    );
    let mut invalid = opcodes;
    invalid[0].comments.push('\0');
    assert!(
        item.edited_xml_with_bsb(&fields, &invalid, &[knob])
            .is_err()
    );
    assert_eq!(item.edited_xml(&[]).unwrap(), before);
}

fn library_blue_x7() -> Resource {
    let mut document = load(STUDY);
    let patch = document.arrangement_patch(ArrangementEdit::AddBlueX7 {});
    document
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    let target = &document.instrument_targets()[1].id;
    let xml = document.copy_library_instrument(target).unwrap();
    standalone(ResourceKind::Instrument, xml.xml())
}

#[test]
fn detached_blue_x7_rejects_invalid_batches_and_respects_automation() {
    use ResourceFieldKey::*;
    let library = library_blue_x7();
    let original = library.save_xml();
    assert_eq!(
        library
            .edited_xml(&[
                (BlueX7Algorithm, "019".into()),
                (BlueX7Feedback, "6".into()),
                (BlueX7Transpose, "-0".into()),
            ])
            .unwrap(),
        original
    );
    for (key, value) in [
        (BlueX7Algorithm, "0"),
        (BlueX7Algorithm, "33"),
        (BlueX7Feedback, "-1"),
        (BlueX7Feedback, "8"),
        (BlueX7Feedback, "1.5"),
        (BlueX7Transpose, "-25"),
        (BlueX7Transpose, "25"),
        (BlueX7Transpose, ""),
        (BlueX7Transpose, "9223372036854775807"),
        (Code, "out aout"),
    ] {
        assert!(
            library
                .edited_xml(&[(Name, "Reject".into()), (key, value.into())])
                .is_err(),
            "{key:?} {value}"
        );
    }
    assert!(
        library
            .edited_xml(&[(BlueX7Transpose, "1".into()), (BlueX7Transpose, "2".into())])
            .is_err()
    );
    assert_eq!(library.save_xml(), original);
    let generic = load(STUDY);
    let generic = generic
        .copy_library_instrument(&generic.instrument_targets()[0].id)
        .unwrap();
    assert!(
        standalone(ResourceKind::Instrument, generic.xml())
            .edited_xml(&[(BlueX7Feedback, "1".into())])
            .is_err()
    );

    let automated = original.replacen(
        "automationEnabled=\"false\"",
        "automationEnabled=\"true\"",
        1,
    );
    let locked = standalone(ResourceKind::Instrument, &automated);
    let view = locked.blue_x7().unwrap();
    assert!(view.controls[0].automated);
    assert_eq!(view.controls[0].key, "common.algorithm");
    assert_eq!(
        locked
            .edited_xml(&[(BlueX7Algorithm, "19".into())])
            .unwrap(),
        automated
    );
    assert_eq!(
        locked
            .edited_xml(&[
                (Name, "Reject".into()),
                (BlueX7Feedback, "0".into()),
                (BlueX7Algorithm, "1".into())
            ])
            .unwrap_err(),
        EditError::AutomatedBlueX7Control.to_string()
    );
    assert_eq!(locked.save_xml(), automated);
    let changed = locked
        .edited_xml(&[
            (BlueX7Algorithm, "19".into()),
            (BlueX7Feedback, "0".into()),
            (BlueX7Transpose, "-24".into()),
        ])
        .unwrap();
    let mut expected = view;
    expected.controls[1].value = 0;
    expected.controls[2].value = 0;
    let changed = standalone(ResourceKind::Instrument, &changed);
    assert_eq!(changed.blue_x7().unwrap(), expected);
    // Restoring fixed values must reproduce every line point and parameter ID.
    assert_eq!(
        changed
            .edited_xml(&[(BlueX7Feedback, "6".into()), (BlueX7Transpose, "0".into())])
            .unwrap(),
        automated
    );
}

#[test]
fn detached_blue_x7_transfer_keeps_independent_voices_in_both_profiles() {
    use ResourceFieldKey::*;
    let library = library_blue_x7();
    let original = library.save_xml();
    let mut document = load(&STUDY.replace(
        "<score>i1 0 0.5</score>",
        "<score>i2 0.25 0.5 440 90\ni3 1 0.5 440 90</score>",
    ));
    paste_instrument(&mut document, &original);
    let one = save(&document);
    let savepoint = document.history_state();
    let edited = library
        .edited_xml(&[
            (BlueX7Algorithm, "32".into()),
            (BlueX7Feedback, "7".into()),
            (BlueX7Transpose, "+24".into()),
            (Comments, "New & bright".into()),
        ])
        .unwrap();
    assert_eq!(library.save_xml(), original);
    assert_eq!(save(&document), one);
    assert_eq!(document.history_state(), savepoint);
    let reopened = standalone(ResourceKind::Instrument, &edited);
    assert_eq!(reopened.save_xml(), edited);
    assert!(edited.contains("<keyTranspose>48</keyTranspose>"));
    assert!(edited.contains("<comment>New &amp; bright</comment>"));
    let mut expected = library.blue_x7().unwrap();
    expected.controls[0].value = 32;
    expected.controls[1].value = 7;
    expected.controls[2].value = 48;
    assert_eq!(reopened.blue_x7().unwrap(), expected);
    assert!(
        reopened
            .editor_fields()
            .iter()
            .any(|f| f.key == BlueX7Transpose && f.value == "24")
    );

    let insertion = paste_instrument(&mut document, &edited);
    let both = save(&document);
    let targets = document.instrument_targets();
    let old = document.blue_x7(&targets[1].id).unwrap();
    let new = document.blue_x7(&targets[2].id).unwrap();
    let mut ids = std::collections::HashSet::new();
    for view in [&expected, &old, &new] {
        for control in &view.controls {
            assert!(ids.insert(&control.parameter_id));
        }
    }
    let redo = document.replay(&insertion.inverse).unwrap();
    assert_eq!(document.history_state(), savepoint);
    assert_eq!(save(&document), one);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.instrument_targets()[2].id, targets[2].id);
    let reloaded = load(&both);
    for project in [&document, &reloaded] {
        assert_eq!(save(project), both);
        let targets = project.instrument_targets();
        assert_eq!(project.blue_x7(&targets[1].id).unwrap(), old);
        assert_eq!(project.blue_x7(&targets[2].id).unwrap(), new);
        for csd in [
            project.to_disk_csd().unwrap(),
            project.to_realtime_playback_csd().unwrap().csd_text,
        ] {
            for (number, values) in [(2, [19, 6, 24]), (3, [32, 7, 48])] {
                let voice = extract_block(&csd, &format!("instr {number}\t;BlueX7"), "endin");
                let algorithm = values[0];
                assert!(voice.contains(&format!("if iAlgo == {} then", algorithm - 1)));
                assert!(voice.contains(&format!("aOut = dx7_algo_{algorithm:02}(")));
                for (slot, fixed) in [134, 135, 144].into_iter().zip(values) {
                    let assignment = format!("iBlueX7Voice[{slot}] = i(");
                    let suffix = if slot == 134 { ") - 1" } else { ")" };
                    let symbol = voice
                        .lines()
                        .find_map(|line| {
                            line.trim().strip_prefix(&assignment)?.strip_suffix(suffix)
                        })
                        .unwrap();
                    assert!(symbol.starts_with("gk_blue_auto"));
                    assert!(
                        csd.lines()
                            .any(|line| line.trim() == format!("{symbol} init {fixed}")),
                        "{symbol} init {fixed}"
                    );
                }
            }
        }
    }
}
