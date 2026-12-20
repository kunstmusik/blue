use blue_data::project::{
    Resource, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

fn source(kind: ResourceKind) -> ResourceSource {
    ResourceSource {
        kind,
        origin: ResourceOrigin::Library,
        label: "library item".into(),
        id_prefix: "preview".into(),
    }
}

fn read(kind: ResourceKind, xml: &str) -> Resource {
    let load = read_resource_xml(xml, &source(kind));
    assert!(load.report.ok, "{:?}", load.report);
    load.value.unwrap()
}

#[test]
fn opcode_preview_keeps_the_authored_body_comments_and_style_selected_signature() {
    let xml = r#"<udo><style>MODERN</style><opcodeName>Scale</opcodeName>
      <outTypes>a</outTypes><inputArguments>signal:a, power:k</inputArguments>
      <codeBody>  xout signal * power
</codeBody><comments>  Level &amp; power  </comments></udo>"#;
    let resource = read(ResourceKind::Udo, xml);
    let saved = resource.save_xml();
    let preview = resource.preview();
    assert_eq!(preview.name, "Scale");
    assert_eq!(preview.object_type, "UDO");
    assert_eq!(preview.code.as_deref(), Some("  xout signal * power\n"));
    assert_eq!(preview.comments.as_deref(), Some("  Level & power  "));
    assert_eq!(
        preview.fields,
        [
            ("Style".into(), "MODERN".into()),
            ("Inputs".into(), "signal:a, power:k".into()),
            ("Outputs".into(), "a".into()),
        ]
    );
    assert_eq!(resource.save_xml(), saved);
    assert_eq!(read(ResourceKind::Udo, &saved).preview(), preview);
}

#[test]
fn instrument_and_effect_previews_expose_code_and_comments() {
    let instrument = read(
        ResourceKind::Instrument,
        r#"<instrument type="blue.orchestra.BlueSynthBuilder" enabled="false">
          <name>Voice</name><instrumentText>iValue = &lt;gain&gt;</instrumentText>
          <comment>Voice notes</comment></instrument>"#,
    )
    .preview();
    assert_eq!(instrument.name, "Voice");
    assert_eq!(instrument.object_type, "blue.orchestra.BlueSynthBuilder");
    assert_eq!(instrument.code.as_deref(), Some("iValue = <gain>"));
    assert_eq!(instrument.comments.as_deref(), Some("Voice notes"));
    assert_eq!(instrument.fields, [("Enabled".into(), "false".into())]);

    let effect = read(
        ResourceKind::Effect,
        "<effect><name>Mono to stereo</name><numIns>1</numIns><numOuts>2</numOuts>\
        <code>  aout1 = ain1\n  aout2 = ain1</code><comments>  copy  </comments></effect>",
    )
    .preview();
    assert_eq!(effect.name, "Mono to stereo");
    assert_eq!(effect.object_type, "Effect");
    assert_eq!(
        effect.code.as_deref(),
        Some("  aout1 = ain1\n  aout2 = ain1")
    );
    assert_eq!(effect.comments.as_deref(), Some("  copy  "));
    assert_eq!(
        effect.fields,
        [
            ("Style".into(), "CLASSIC".into()),
            ("Inputs".into(), "1".into()),
            ("Outputs".into(), "2".into()),
        ]
    );
}

#[test]
fn sound_object_preview_keeps_authored_time_units_and_uses_score_text() {
    let sound = read(
        ResourceKind::SoundObject,
        r#"<soundObject type="GenericScore">
          <name>Audible</name><score>i1 0 1 440 0.2</score>
          <startTime type="SECONDS"><totalSeconds>2.5</totalSeconds></startTime>
          <subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>
        </soundObject>"#,
    )
    .preview();
    assert_eq!(sound.name, "Audible");
    assert_eq!(sound.object_type, "blue.soundObject.GenericScore");
    assert_eq!(sound.code.as_deref(), Some("i1 0 1 440 0.2"));
    assert_eq!(sound.comments, None);
    assert_eq!(
        sound.fields,
        [
            ("Start".into(), "2.5 seconds".into()),
            ("Duration".into(), "44100 frames".into())
        ]
    );
}

#[test]
fn presets_have_metadata_and_unknown_sound_objects_have_no_typed_preview() {
    let preset = read(
        ResourceKind::Preset,
        r#"<presetGroup name="Bank"><preset name="Quiet" uniqueId="id">
          <setting name="gain">0.2</setting></preset></presetGroup>"#,
    )
    .preview();
    assert_eq!(preset.name, "Bank");
    assert_eq!(preset.object_type, "Preset Group");
    assert_eq!(preset.code, None);
    assert_eq!(preset.comments, None);
    assert_eq!(preset.fields, [("Entries".into(), "1".into())]);

    let unknown = read_resource_xml(
        r#"<soundObject type="UnsupportedObject"><body>preserved by library storage</body></soundObject>"#,
        &source(ResourceKind::SoundObject),
    );
    assert!(!unknown.report.ok);
    assert!(unknown.value.is_none());
}
