use blue_data::project::ProjectDocument;
const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");
fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "orchestra.blue", "native");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn historical_assignments_copy_into_independent_voices() {
    let section = r#"<instrumentLibrary>
        <instrumentCategory>
        <instrument type="blue.orchestra.GenericInstrument">
        <instrumentText>; voice &lt;INSTR_ID&gt;</instrumentText>
        </instrument>
        </instrumentCategory>
        </instrumentLibrary>
        <arrangement>
        <instrumentAssignment arrangementId="4" instrumentId="0"/>
        <instrumentAssignment arrangementId="5" instrumentId="0"/>"#;
    let xml = SINE.replace("<arrangement>", section);
    let mut doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    assert!(!saved.contains("instrumentLibrary"));
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("; voice 4") && csd.contains("; voice 5"));
    assert_eq!(load(&saved).to_csd().unwrap(), csd);
    assert!(
        !doc.load_xml(
            &xml.replace("instrumentId=\"0\"", "instrumentId=\"2\""),
            "bad.blue",
            "new"
        )
        .ok
    );
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn mixer_uses_render_local_channels_and_live_gates() {
    let section = r#"<mixer>
        <enabled>true</enabled>
        <channels>
        <channel association="1">
        <name>Voice</name>
        <level>-6</level>
        </channel>
        </channels>
        <extraRenderTime>2</extraRenderTime>
        </mixer>
        <score>"#;
    let xml = SINE
        .replacen("<score>", section, 1)
        .replace("outs aout, aout", "blueMixerOut aout, aout");
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let realtime = doc.to_csd().unwrap();
    assert!(realtime.contains("ga_bluemix_0_0 +=  aout"));
    assert!(realtime.contains("kMixGateState_0 init 1"));
    assert!(realtime.contains("gk_blue_auto0 init -6"));
    assert!(realtime.contains("i\"BlueMixer\"\t0.0\t4\n"));
    assert!(!doc.to_disk_csd().unwrap().contains("kMixGate"));
    assert_eq!(realtime, load(&saved).to_csd().unwrap());
    assert_eq!(saved, doc.project().unwrap().save_xml());
}

#[test]
fn unavailable_script_never_produces_partial_csd() {
    let doc = load(&SINE.replace("GenericInstrument", "PythonInstrument"));
    assert!(doc.to_csd().is_err() && doc.to_disk_csd().is_err());
    assert!(
        doc.project()
            .unwrap()
            .save_xml()
            .contains("PythonInstrument")
    );
}

#[test]
fn invalid_mixer_routes_fail_without_mutating_the_document() {
    for route in [
        r#"<channels><channel><name>1</name><outChannel>Missing</outChannel></channel></channels>"#,
        r#"<subChannels><channel><name>A</name><outChannel>B</outChannel></channel><channel><name>B</name><outChannel>A</outChannel></channel></subChannels>"#,
        r#"<subChannels><channel><name>Room 1</name></channel><channel><name>Room_1</name></channel></subChannels>"#,
        r#"<subChannels><channel><name>Bus</name><send><sendChannel>Bus</sendChannel></send></channel></subChannels>"#,
    ] {
        let mixer = format!("<mixer><enabled>true</enabled>{route}</mixer>");
        let doc = load(&SINE.replace("</arrangement>", &format!("</arrangement>{mixer}")));
        let xml = doc.project().unwrap().save_xml();
        for result in [doc.to_csd(), doc.to_disk_csd()] {
            assert_eq!(result.unwrap_err().path, "/blueData/mixer");
        }
        assert_eq!(xml, doc.project().unwrap().save_xml());
    }
}

#[test]
fn mixer_rejects_competing_parameters_and_unsorted_points() {
    let doc = load(SINE);
    let canonical = doc.project().unwrap().save_xml();
    let first = canonical
        .split_once("<line ")
        .unwrap()
        .1
        .split_once("/>")
        .unwrap()
        .0;
    let bad = canonical.replacen(
        &format!("<line {first}/>"),
        &format!(r#"<line {first}><linePoint x="1" y="0"/><linePoint x="0" y="1"/></line>"#),
        1,
    );
    let mut doc = doc;
    for xml in [bad, canonical.replace("native-4", "native-0")] {
        assert!(!doc.load_xml(&xml, "bad", "fresh").ok);
        assert_eq!(doc.project().unwrap().save_xml(), canonical);
    }
}

#[test]
fn sparse_standalone_effect_parameters_are_persistent_across_entry_points() {
    use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
    let effect = r#"<effect><parameterList><parameter name="depth"/><parameter name="rate" uniqueId="fixed"/></parameterList></effect>"#;
    let mut xml = effect.to_string();
    for (index, origin) in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ]
    .into_iter()
    .enumerate()
    {
        let source = ResourceSource {
            kind: ResourceKind::Effect,
            origin,
            label: "FX".into(),
            id_prefix: format!("resource-{index}"),
        };
        let loaded = read_resource_xml(&xml, &source);
        assert!(loaded.report.ok, "{:?}", loaded.report);
        let saved = loaded.value.unwrap().save_xml();
        assert!(saved.contains("uniqueId=\"resource-0-0\""));
        assert!(saved.contains("uniqueId=\"fixed\""));
        if index > 0 {
            assert_eq!(saved, xml);
        }
        xml = saved;
    }
}
