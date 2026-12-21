use blue_data::project::{
    Resource, ResourceFieldKey, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

fn read(kind: ResourceKind, xml: &str) -> Resource {
    let loaded = read_resource_xml(
        xml,
        &ResourceSource {
            kind,
            origin: ResourceOrigin::Library,
            label: "test library item".into(),
            id_prefix: "library-test".into(),
        },
    );
    assert!(loaded.report.ok, "{:?}", loaded.report);
    loaded.value.unwrap()
}

fn field(resource: &Resource, key: ResourceFieldKey) -> String {
    resource
        .editor_fields()
        .into_iter()
        .find(|field| field.key == key)
        .unwrap()
        .value
}

#[test]
fn edits_generic_instrument_code_globals_and_comments_on_a_detached_copy() {
    use ResourceFieldKey::*;

    let original = read(
        ResourceKind::Instrument,
        r#"<instrument type="blue.orchestra.GenericInstrument" enabled="false">
            <name>Same Name</name><instrumentText>aTone = 0</instrumentText>
            <comment>  untouched&#13;notes  </comment>
            <globalOrc>gkRate init 2</globalOrc><globalSco>i1 0 1</globalSco>
            <opcodeList><udo><opcodeName>Keep_Me</opcodeName><outTypes>k</outTypes>
              <inTypes>k</inTypes><codeBody>xout 1</codeBody><comments>Nested</comments>
            </udo></opcodeList>
        </instrument>"#,
    );
    let before = original.save_xml();
    let body = "  aTone = 3\t; <&>\r\n";
    let edited = original
        .edited_xml(&[
            (Code, body.into()),
            (GlobalOrc, "gkRate init 3".into()),
            (GlobalSco, "i1 0 2".into()),
        ])
        .unwrap();
    let reopened = read(ResourceKind::Instrument, &edited);
    assert_eq!(field(&reopened, Name), "Same Name");
    assert_eq!(field(&reopened, Code), body);
    assert_eq!(field(&reopened, GlobalOrc), "gkRate init 3");
    assert_eq!(field(&reopened, GlobalSco), "i1 0 2");
    assert_eq!(field(&reopened, Comments), "  untouched\rnotes  ");
    assert!(edited.contains("enabled=\"false\""));
    assert!(edited.contains("<opcodeName>Keep_Me</opcodeName>"));
    assert!(edited.contains("<comments>Nested</comments>"));
    assert_eq!(edited, reopened.save_xml());
    assert_eq!(original.save_xml(), before);
}

#[test]
fn detaches_effect_and_bsb_text_without_losing_fractional_font_or_nested_fields() {
    use ResourceFieldKey::*;

    let widget = r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" version="2">
        <label>Preserve me</label><font><name>Roboto</name><size>14.5</size><style>2</style></font>
      </bsbObject></graphicInterface>"#;
    let effect = read(
        ResourceKind::Effect,
        &format!(
            r#"<effect><name>Gain</name><enabled>false</enabled><numIns>2</numIns>
              <numOuts>3</numOuts><comments>Effect comments</comments>{widget}
              <opcodeList><udo><opcodeName>GainHelper</opcodeName>
                <codeBody>xout 123</codeBody><comments>Nested comments</comments>
              </udo></opcodeList></effect>"#,
        ),
    );
    let bsb = read(
        ResourceKind::Instrument,
        &format!(
            r#"<instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="true">
                  <name>Builder</name>{widget}<alwaysOnInstrumentText>original</alwaysOnInstrumentText>
                </instrument>"#,
        ),
    );
    let edited_effect = effect
        .edited_xml(&[
            (EffectInputs, " 1 ".into()),
            (EffectStyle, "MODERN".into()),
            (Code, "aout = ain * 0.5".into()),
            (Comments, "Independent comments".into()),
        ])
        .unwrap();
    let edited_bsb = bsb
        .edited_xml(&[
            (Code, "aTone poscil 0.1, 440".into()),
            (AlwaysOnCode, "out aTone".into()),
        ])
        .unwrap();
    let reopened_effect = read(ResourceKind::Effect, &edited_effect);
    let reopened_bsb = read(ResourceKind::Instrument, &edited_bsb);
    for xml in [&edited_effect, &edited_bsb] {
        assert!(xml.contains("<size>14.5</size>"), "{xml}");
        assert!(xml.contains("<label>Preserve me</label>"), "{xml}");
    }
    assert!(edited_effect.contains("<enabled>false</enabled>"));
    assert!(edited_effect.contains("<comments>Nested comments</comments>"));
    assert!(edited_effect.contains("<codeBody>xout 123</codeBody>"));
    assert_eq!(field(&reopened_effect, EffectInputs), "1");
    assert_eq!(field(&reopened_effect, EffectOutputs), "3");
    assert_eq!(field(&reopened_effect, EffectStyle), "MODERN");
    assert_eq!(field(&reopened_effect, Code), "aout = ain * 0.5");
    assert_eq!(field(&reopened_effect, Comments), "Independent comments");
    assert_eq!(field(&reopened_bsb, AlwaysOnCode), "out aTone");
    assert_eq!(field(&bsb, AlwaysOnCode), "original");
    assert_eq!(edited_effect, reopened_effect.edited_xml(&[]).unwrap());
    assert_eq!(edited_bsb, reopened_bsb.edited_xml(&[]).unwrap());
}

#[test]
fn validates_classic_and_modern_udo_edits_against_their_distinct_signatures() {
    use ResourceFieldKey::*;

    let classic = read(
        ResourceKind::Udo,
        r#"<udo><opcodeName>Level</opcodeName><outTypes>a</outTypes><inTypes>ak</inTypes>
            <codeBody>aIn, kGain xin
xout aIn * kGain</codeBody></udo>"#,
    );
    let modern = read(
        ResourceKind::Udo,
        r#"<udo><style>MODERN</style><opcodeName>Level</opcodeName><outTypes>a</outTypes>
            <inputArguments>signal:a, gain:k</inputArguments>
            <codeBody>xout signal * gain</codeBody></udo>"#,
    );

    for (resource, inputs, tag, invalid, body) in [
        (
            &classic,
            "akS",
            "inTypes",
            "signal:a, gain:k",
            "aIn, kGain, SLabel xin\nxout kGain\n",
        ),
        (
            &modern,
            "signal:a, power:k",
            "inputArguments",
            "signal:invalid",
            "xout power\n",
        ),
    ] {
        let original = resource.save_xml();
        let edits = [
            (Name, " New_Level ".into()),
            (UdoInputs, inputs.into()),
            (UdoOutputs, "k".into()),
            (Code, body.into()),
            (Comments, "  test <&>  ".into()),
        ];
        let edited = resource.edited_xml(&edits).unwrap();
        let reopened = read(ResourceKind::Udo, &edited);
        assert!(edited.contains(&format!("<{tag}>{inputs}</{tag}>")));
        assert_eq!(field(&reopened, Name), "New_Level");
        assert_eq!(field(&reopened, UdoOutputs), "k");
        assert_eq!(field(&reopened, Code), body);
        assert!(reopened.opcode_csd().unwrap().contains("xout"));
        assert_eq!(field(&reopened, Comments), "  test <&>  ");
        assert_eq!(resource.save_xml(), original);
        assert!(resource.edited_xml(&[(UdoInputs, invalid.into())]).is_err());
        assert!(resource.edited_xml(&[(Name, "endop".into())]).is_err());
        assert!(resource.edited_xml(&[(UdoOutputs, "?".into())]).is_err());
        assert_eq!(resource.save_xml(), original);
    }
}

#[test]
fn converted_udo_library_payload_round_trips_and_obeys_project_transfer_collisions() {
    use ResourceFieldKey::*;
    use blue_data::project::{
        EditError, OpcodeDefinition, ProjectDocument, ProjectOpcodeDefinitionPatch,
        ProjectOpcodeEdit, ProjectOpcodeStyle, ProjectOperation,
    };

    let library = read(
        ResourceKind::Udo,
        "<udo><opcodeName>Library_Gain</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>\
         <codeBody>aIn xin\nxout aIn</codeBody><comments>old</comments></udo>",
    );
    let original = library.save_xml();
    let draft = [
        (Name, "  AdjustLevel  ".into()),
        (UdoInputs, "ak".into()),
        (
            Code,
            "aSignal, kGain\txin\naScaled = aSignal * kGain\nxout aScaled".into(),
        ),
        (Comments, "independent & <special>\t\n".into()),
    ];
    let modern: Vec<_> = library
        .converted_udo_fields(&draft, ProjectOpcodeStyle::Modern)
        .unwrap()
        .into_iter()
        .map(|field| (field.key, field.value))
        .collect();
    for missing in [UdoInputs, UdoOutputs, Code] {
        let mut partial = modern.clone();
        partial.retain(|(key, _)| *key != missing);
        assert!(library.edited_xml(&partial).is_err());
    }
    assert!(library.edited_xml(&[(UdoStyle, "MODERN".into())]).is_err());
    assert_eq!(library.save_xml(), original);
    let saved = library.edited_xml(&modern).unwrap();
    let reopened = read(ResourceKind::Udo, &saved);
    assert_eq!(reopened.save_xml(), saved);
    assert!(saved.contains("<inputArguments>aSignal, kGain</inputArguments>"));
    assert!(!saved.contains("<inTypes>"));
    assert_eq!(field(&reopened, UdoStyle), "MODERN");
    assert_eq!(field(&reopened, Comments), draft[3].1);
    let classic: Vec<_> = reopened
        .converted_udo_fields(&[], ProjectOpcodeStyle::Classic)
        .unwrap()
        .into_iter()
        .map(|field| (field.key, field.value))
        .collect();
    let classic_xml = reopened.edited_xml(&classic).unwrap();
    assert_eq!(classic_xml, library.edited_xml(&draft).unwrap());
    assert!(
        library
            .converted_udo_fields(&[(Code, "xout 0".into())], ProjectOpcodeStyle::Modern)
            .is_err()
    );
    assert_eq!(library.save_xml(), original);

    // The converted signature conflicts with an existing Classic overload in
    // the project. Import rejects it, while paste can explicitly name a copy.
    let candidate = OpcodeDefinition::from_xml(&saved).unwrap();
    let mut project = ProjectDocument::default();
    let report = project.load_xml(
        include_str!("../../../fixtures/project-udos.blue"),
        "transfer.blue",
        "converted-library-transfer",
    );
    assert!(report.ok, "{report:?}");
    let state = project.project_opcode_state().unwrap();
    let insert = |definition| {
        ProjectOperation::ProjectOpcodeDefinition(ProjectOpcodeDefinitionPatch {
            document: state.document.clone(),
            revision: state.revision,
            edit: ProjectOpcodeEdit::Insert {
                after: None,
                definitions: vec![definition],
            },
        })
    };
    assert_eq!(
        project.submit(insert(candidate.clone())).unwrap_err(),
        EditError::DuplicateProjectOpcodeSignature
    );
    assert_eq!(project.project_opcode_state().unwrap(), state);
    let copy = project.opcode_paste_definition(None, &candidate).unwrap();
    assert_eq!(copy.name, "AdjustLevelCopy");
    let inverse = project
        .submit(insert(copy.clone()))
        .unwrap()
        .unwrap()
        .inverse;
    let rows = project.project_opcode_state().unwrap().opcodes;
    assert_eq!(OpcodeDefinition::from(rows.last().unwrap()), copy);
    project.replay(&inverse).unwrap();
    assert_eq!(
        project.project_opcode_state().unwrap().opcodes,
        state.opcodes
    );
    assert_eq!(reopened.save_xml(), saved);
}

#[test]
fn score_text_edit_preserves_authored_time_and_comment_edits_are_kind_specific() {
    use ResourceFieldKey::*;

    let score = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.GenericScore">
          <name>Source</name><score>i1 0 1</score>
          <startTime type="SECONDS"><totalSeconds>2.5</totalSeconds></startTime>
          <subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>
        </soundObject>"#,
    );
    let edited = score
        .edited_xml(&[(Name, "Copy".into()), (Code, "i2 1 5 & 4\n".into())])
        .unwrap();
    let expected = score
        .save_xml()
        .replace("<name>Source</name>", "<name>Copy</name>")
        .replace("<score>i1 0 1</score>", "<score>i2 1 5 &amp; 4\n</score>");
    assert_eq!(edited, expected);
    assert_eq!(read(ResourceKind::SoundObject, &edited).save_xml(), edited);

    let comment = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.Comment"><name>Notes</name>
            <commentText>Existing</commentText></soundObject>"#,
    );
    let updated = comment
        .edited_xml(&[(Comments, " Keep tabs\t\r\nand spaces ".into())])
        .unwrap();
    assert_eq!(
        field(&read(ResourceKind::SoundObject, &updated), Comments),
        " Keep tabs\t\r\nand spaces "
    );
    assert!(comment.edited_xml(&[(Code, "i2 1 5".into())]).is_err());
    assert!(
        score
            .edited_xml(&[(Comments, "Unavailable".into())])
            .is_err()
    );
}

#[test]
fn no_op_and_rejected_batches_leave_the_original_available() {
    use ResourceFieldKey::*;

    let effect = read(
        ResourceKind::Effect,
        "<effect><name>Unchanged</name></effect>",
    );
    let baseline = effect.save_xml();
    let original_fields = effect.editor_fields();
    assert_eq!(
        effect
            .edited_xml(&[(Name, "Unchanged".into()), (EffectInputs, " 02 ".into())])
            .unwrap(),
        baseline
    );
    for rejected in [
        vec![(Comments, "text".into()), (EffectInputs, "257".into())],
        vec![(Name, "Renamed".into()), (EffectInputs, "-1".into())],
        vec![(Name, "Renamed".into()), (EffectStyle, "unexpected".into())],
        vec![(Name, "Renamed".into()), (Comments, "Invalid\0".into())],
        vec![(Name, "Renamed".into()), (Name, "Renamed".into())],
        vec![(GlobalOrc, "gkVariable init 0".into())],
    ] {
        assert!(effect.edited_xml(&rejected).is_err());
        assert_eq!(effect.save_xml(), baseline);
        assert_eq!(effect.editor_fields(), original_fields);
    }
    // A previously accepted port count above the authoring bound survives
    // an unrelated edit unchanged.
    let historical = read(
        ResourceKind::Effect,
        "<effect><numIns>512</numIns></effect>",
    );
    let edited = historical
        .edited_xml(&[(Comments, "Retain historical count".into())])
        .unwrap();
    assert_eq!(
        field(&read(ResourceKind::Effect, &edited), EffectInputs),
        "512"
    );

    let preset = read(
        ResourceKind::Preset,
        r#"<preset name="Quiet" uniqueId="id"/>"#,
    );
    assert!(preset.editor_fields().is_empty());
    assert!(preset.edited_xml(&[(Name, "Override".into())]).is_err());
    assert_eq!(preset.edited_xml(&[]).unwrap(), preset.save_xml());
}

#[test]
fn library_alias_is_separate_from_the_editable_embedded_name() {
    use ResourceFieldKey::*;

    let source = ResourceSource {
        kind: ResourceKind::Instrument,
        origin: ResourceOrigin::Library,
        label: "Pad (Imported 1)".into(),
        id_prefix: "alias-test".into(),
    };
    let input = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Pad</name>
          <comment>Stored comments</comment></instrument>"#;
    let instrument = read_resource_xml(input, &source).value.unwrap();
    assert_eq!(field(&instrument, Name), "Pad");

    let comments_edited = instrument
        .edited_xml(&[(Comments, "Edited comments".into())])
        .unwrap();
    let reopened = read_resource_xml(&comments_edited, &source).value.unwrap();
    assert_eq!(field(&reopened, Name), "Pad");
    assert_eq!(field(&reopened, Comments), "Edited comments");

    let payload_renamed = reopened.edited_xml(&[(Name, "Organ".into())]).unwrap();
    let reopened = read_resource_xml(&payload_renamed, &source).value.unwrap();
    assert_eq!(field(&reopened, Name), "Organ");
    assert_eq!(field(&reopened, Comments), "Edited comments");
    assert!(!payload_renamed.contains("Pad (Imported 1)"));
}

#[test]
fn script_instrument_fields_edit_without_replacing_globals_or_private_opcodes() {
    use ResourceFieldKey::*;

    for kind in ["PythonInstrument", "JavaScriptInstrument"] {
        let xml = format!(
            r#"<instrument type="blue.orchestra.{kind}" enabled="false">
                <name>Voice</name><instrumentText>original</instrumentText>
                <comment>  unchanged&#13;comment  </comment><globalOrc>gkValue init 5</globalOrc>
                <globalSco>i 1 0 1</globalSco><opcodeList><udo>
                  <opcodeName>Private</opcodeName><inTypes>a</inTypes><outTypes>a</outTypes>
                  <codeBody>ain xin&#10;xout ain</codeBody><comments>Inner</comments>
                </udo></opcodeList>
              </instrument>"#,
        );
        let original = read(ResourceKind::Instrument, &xml);
        let baseline = original.save_xml();
        assert_eq!(field(&original, Code), "original");
        assert_eq!(field(&original, GlobalSco), "i 1 0 1");
        let edited = original
            .edited_xml(&[
                (Code, "\tnew & <source>\r\n".into()),
                (GlobalOrc, "gkValue init 9".into()),
            ])
            .unwrap();
        assert!(edited.contains("enabled=\"false\""));
        assert!(edited.contains("<opcodeName>Private</opcodeName>"));
        assert!(edited.contains("<comments>Inner</comments>"));
        let reopened = read(ResourceKind::Instrument, &edited);
        assert_eq!(field(&reopened, Code), "\tnew & <source>\r\n");
        assert_eq!(field(&reopened, GlobalOrc), "gkValue init 9");
        assert_eq!(field(&reopened, GlobalSco), "i 1 0 1");
        assert_eq!(field(&reopened, Comments), "  unchanged\rcomment  ");
        assert_eq!(edited, reopened.save_xml());
        assert_eq!(original.save_xml(), baseline);
    }
}

#[test]
fn script_sound_objects_round_trip_code_and_load_flag_without_touching_their_time() {
    use ResourceFieldKey::*;

    for (kind, field_tag) in [
        ("blue.soundObject.PythonObject", "pythonCode"),
        ("blue.soundObject.JavaScriptObject", "javaScriptCode"),
        ("blue.clojure.soundObject.ClojureObject", "clojureCode"),
    ] {
        let xml = format!(
            r#"<soundObject type="{kind}" onLoadProcessable="false">
            <name>Shared source</name>
            <startTime type="SECONDS"><totalSeconds>2.5</totalSeconds></startTime>
            <subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>
            <timeBehavior>3</timeBehavior><repeatPoint>1.5</repeatPoint>
            <{field_tag}>initial</{field_tag}>
            </soundObject>"#,
        );
        let original = read(ResourceKind::SoundObject, &xml);
        let baseline = original.save_xml();
        let edited = original
            .edited_xml(&[
                (Code, "New <&> source\r\n".into()),
                (ProcessOnLoad, "true".into()),
            ])
            .unwrap();
        let expected = baseline
            .replace("onLoadProcessable=\"false\"", "onLoadProcessable=\"true\"")
            .replace("initial", "New &lt;&amp;&gt; source&#13;\n");
        assert_eq!(edited, expected);
        let reopened = read(ResourceKind::SoundObject, &edited);
        assert_eq!(field(&reopened, Code), "New <&> source\r\n");
        assert_eq!(field(&reopened, ProcessOnLoad), "true");
        assert_eq!(reopened.preview().object_type, kind);
        assert!(
            original
                .edited_xml(&[(ProcessOnLoad, "unexpected".into())])
                .is_err()
        );
        assert_eq!(original.save_xml(), baseline);
    }
}

#[test]
fn standalone_audio_and_external_edit_authored_strings_without_resolving_them() {
    use ResourceFieldKey::*;
    let audio = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.AudioFile">
          <name>Stored Path</name><soundFileName>missing.wav</soundFileName>
          <csoundPostCode>outs aChannel1, aChannel1</csoundPostCode>
        </soundObject>"#,
    );
    let path = "empty folder/🎵 & test.wav";
    let edited = audio
        .edited_xml(&[
            (AudioFilePath, path.into()),
            (Code, "  out aChannel1\t".into()),
        ])
        .unwrap();
    let reopened = read(ResourceKind::SoundObject, &edited);
    assert_eq!(field(&reopened, AudioFilePath), path);
    assert_eq!(field(&reopened, Code), "  out aChannel1\t");
    assert_eq!(field(&audio, AudioFilePath), "missing.wav");
    assert!(
        audio
            .edited_xml(&[(SoundBehavior, "Repeat".into())])
            .is_err()
    );

    let external = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.External">
         <name>External</name><commandLine>original</commandLine><syntaxType>text/plain</syntaxType>
         <text>authored</text>
        </soundObject>"#,
    );
    let authored = r#"command "document with spaces" & value"#;
    let edited = external
        .edited_xml(&[
            (ExternalCommand, authored.into()),
            (ExternalSyntax, "text/x-score".into()),
            (Code, "  i2 0 1\n".into()),
        ])
        .unwrap();
    let reopened = read(ResourceKind::SoundObject, &edited);
    assert_eq!(field(&reopened, ExternalCommand), authored);
    assert_eq!(field(&reopened, ExternalSyntax), "text/x-score");
    assert_eq!(field(&reopened, Code), "  i2 0 1\n");
    assert_eq!(field(&external, ExternalCommand), "original");
    assert!(
        external
            .edited_xml(&[(AudioFilePath, "unsupported".into())])
            .is_err()
    );
}

#[test]
fn project_library_coordinates_follow_the_owning_clock() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml=include_str!("../../../fixtures/targets.blue").replacen("<score>",r#"<soundObjectLibrary><soundObject type="GenericScore" objRefId="shared"><name>Row</name><subjectiveDuration type="SECONDS"><totalSeconds>3</totalSeconds></subjectiveDuration><score>i1 0 1</score></soundObject></soundObjectLibrary><score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>"#,1);
    let result = doc.load_xml(&xml, "project.blue", "clock");
    assert!(result.ok, "{result:?}");
    let row = doc.project_sound_objects().into_iter().next().unwrap();
    let resource = doc.project_sound_object_resource(&row.id).unwrap();
    assert_eq!(field(&resource, ResourceFieldKey::SoundDuration), "6");
    let changed = resource
        .edited_xml(&[(ResourceFieldKey::SoundDuration, "2".into())])
        .unwrap();
    assert!(
        changed.contains("<totalSeconds>1</totalSeconds>"),
        "{changed}"
    );
}

#[test]
fn standalone_shared_properties_validate_and_preserve_nested_score_content() {
    use ResourceFieldKey::*;
    let poly = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.PolyObject">
          <name>Group</name><timeBehavior>0</timeBehavior>
          <startTime type="SECONDS"><totalSeconds>2.5</totalSeconds></startTime>
          <subjectiveDuration type="FRAME"><frameCount>88200</frameCount></subjectiveDuration>
          <soundLayer name="Nested"><soundObject type="blue.soundObject.GenericScore">
            <name>Child</name><score>i1 0 1 440 0.1</score>
          </soundObject></soundLayer>
        </soundObject>"#,
    );
    let baseline = poly.save_xml();
    let edited = poly
        .edited_xml(&[
            (SoundRepeat, "0.5".into()),
            (SoundColor, "#336699".into()),
            (SoundBehavior, "Repeat".into()),
            (SoundStart, "3.5".into()),
            (Name, "Independent Group".into()),
        ])
        .unwrap();
    let reopened = read(ResourceKind::SoundObject, &edited);
    assert_eq!(field(&reopened, SoundStart), "3.5");
    assert_eq!(field(&reopened, SoundColor), "#336699");
    assert_eq!(field(&reopened, SoundRepeat), "0.5");
    assert_eq!(field(&reopened, SoundBehavior), "Repeat");
    assert_eq!(field(&reopened, SoundDuration), field(&poly, SoundDuration));
    assert!(edited.contains("<startTime type=\"SECONDS\">"));
    assert!(edited.contains("<totalSeconds>3.5</totalSeconds>"));
    assert!(edited.contains("<subjectiveDuration type=\"FRAME\">"));
    assert!(edited.contains("<frameCount>88200</frameCount>"));
    assert!(edited.contains("<score>i1 0 1 440 0.1</score>"));

    for edits in [
        vec![(SoundStart, "-1".into()), (Name, "Rejected".into())],
        vec![(SoundColor, "invalid".into())],
        vec![(SoundRepeat, "1".into())],
        vec![(SoundDuration, "0".into())],
    ] {
        assert!(poly.edited_xml(&edits).is_err());
        assert_eq!(poly.save_xml(), baseline);
    }
    let disabled = reopened.edited_xml(&[(SoundRepeat, "".into())]).unwrap();
    assert_eq!(
        field(&read(ResourceKind::SoundObject, &disabled), SoundRepeat),
        ""
    );
}

#[test]
fn edited_standalone_object_transfers_to_a_project_with_an_independent_payload() {
    use ResourceFieldKey::*;
    use blue_data::project::{ProjectDocument, ProjectOperation, SelectionEdit};

    let original = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="blue.soundObject.External">
         <name>Draft transfer</name><commandLine>previous</commandLine><text>i1 0 1</text>
        </soundObject>"#,
    );
    let edited = original
        .edited_xml(&[
            (ExternalCommand, "next template".into()),
            (SoundDuration, "2".into()),
        ])
        .unwrap();
    let mut project = ProjectDocument::default();
    assert!(
        project
            .load_xml(
                include_str!("../../../fixtures/scheduled-piano-roll.blue"),
                "library-copy.blue",
                "test-library-copy",
            )
            .ok
    );
    let previous = project.project().unwrap().save_xml();
    let operation = ProjectOperation::Selection(
        project.selection_patch(SelectionEdit::AddShared { xml: edited }),
    );
    let changed = project.submit(operation).unwrap().unwrap();
    let objects = project.project_sound_objects();
    let attached = objects
        .iter()
        .find(|object| object.name == "Draft transfer")
        .unwrap();
    let transferred = project
        .detached_project_sound_object_xml(&attached.id)
        .unwrap();
    let copy = read(ResourceKind::SoundObject, &transferred);
    assert_eq!(field(&copy, ExternalCommand), "next template");
    assert_eq!(field(&copy, SoundDuration), "2");
    assert_eq!(field(&original, ExternalCommand), "previous");
    let redo = project.replay(&changed.inverse).unwrap();
    assert_eq!(project.project().unwrap().save_xml(), previous);
    project.replay(&redo.inverse).unwrap();
    assert_eq!(
        project
            .detached_project_sound_object_xml(&attached.id)
            .as_deref(),
        Ok(transferred.as_str())
    );
}

#[test]
fn blue_x7_library_metadata_edits_preserve_voice_and_independent_source() {
    use ResourceFieldKey::{Comments, Name};
    use blue_data::project::{ArrangementEdit, ProjectDocument, ProjectOperation};

    let mut project = ProjectDocument::default();
    let report = project.load_xml(
        include_str!("../../../fixtures/sine.blue"),
        "source",
        "source",
    );
    assert!(report.ok, "{report:?}");
    let operation =
        ProjectOperation::Arrangement(project.arrangement_patch(ArrangementEdit::AddBlueX7 {}));
    project.submit(operation).unwrap().unwrap();
    let target = project
        .instrument_targets()
        .into_iter()
        .find(|item| item.kind == "blue.orchestra.BlueX7")
        .unwrap();
    let transfer = project.copy_library_instrument(&target.id).unwrap();
    let original = read(ResourceKind::Instrument, transfer.xml());
    let before = original.save_xml();
    let edited = original
        .edited_xml(&[
            (Name, "Independent & voice".into()),
            (Comments, "line one\nline two".into()),
        ])
        .unwrap();
    let reopened = read(ResourceKind::Instrument, &edited);
    assert_eq!(field(&reopened, Name), "Independent & voice");
    assert_eq!(field(&reopened, Comments), "line one\nline two");
    assert_eq!(
        edited,
        before
            .replace(
                "<name>BlueX7</name>",
                "<name>Independent &amp; voice</name>"
            )
            .replace(
                "<comment></comment>",
                "<comment>line one\nline two</comment>"
            )
    );
    assert_eq!(original.save_xml(), before);
    assert_eq!(reopened.edited_xml(&[]).unwrap(), edited);
    assert!(original.edited_xml(&[(Name, "bad\0name".into())]).is_err());
    assert_eq!(original.save_xml(), before);
}
