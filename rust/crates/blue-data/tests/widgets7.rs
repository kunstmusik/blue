use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const CONTROLS: &str = r#"<graphicInterface>
<bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown"><objectName>choice</objectName>
<bsbDropdownItemList>
<bsbDropdownItem><name>&lt;font size="5"&gt;High&lt;/font&gt;</name><value>880</value></bsbDropdownItem>
<bsbDropdownItem uniqueId="dropdown-0"><name>Low</name><value>220</value></bsbDropdownItem>
</bsbDropdownItemList></bsbObject>
<bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown"><objectName>bus</objectName><channelOutput>Room</channelOutput></bsbObject>
<bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector"><objectName>source</objectName><fileName>C:\sound\a.wav</fileName></bsbObject>
<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject"><objectName>env</objectName><commaSeparated>true</commaSeparated><lines><line name="a" min="2" max="6"><points>0,0 0.5,1 1,0.5</points></line></lines></bsbObject>
</graphicInterface>"#;

fn project(graphic: &str) -> String {
    include_str!("../../../fixtures/targets.blue")
        .replace(
            "blue.orchestra.GenericInstrument",
            "blue.orchestra.BlueSynthBuilder",
        )
        .replace(
            "ifreq = p4",
            "ifreq = &lt;choice&gt;\n; &lt;bus&gt; &lt;source&gt; &lt;env_a&gt;",
        )
        .replace("</instrument>", &format!("{graphic}</instrument>"))
}

#[test]
fn historical_widgets_round_trip_without_host_access() {
    let mut doc = ProjectDocument::default();
    let xml = project(CONTROLS);
    let report = doc.load_xml(&xml, "synth", "first");
    assert!(report.ok, "{report:?}");
    let saved = doc.project().unwrap().save_xml();
    for needle in [
        "uniqueId=\"dropdown-1\"",
        "<fontSize>18</fontSize>",
        "<name>High</name>",
        "<separatorType>COMMA</separatorType>",
        "<stringChannelEnabled>false</stringChannelEnabled>",
    ] {
        assert!(saved.contains(needle), "{needle}");
    }
    assert_eq!(doc.clone().project().unwrap().save_xml(), saved);
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("ifreq = 880"));
    assert!(csd.contains("Room C:/sound/a.wav 0.0, 2, 0.5, 6, 0.5, 4"));
    assert!(doc.load_xml(&saved, "canonical", "second").ok);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(xml, project(CONTROLS));
}

#[test]
fn invalid_candidates_preserve_the_previous_synth() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&project(CONTROLS), "good", "first").ok);
    let saved = doc.project().unwrap().save_xml();
    for bad in [
        CONTROLS.replace(
            "<bsbDropdownItem>",
            r#"<bsbDropdownItem uniqueId="dropdown-0">"#,
        ),
        CONTROLS.replace(
            "<commaSeparated>",
            "<separatorType>NONE</separatorType><commaSeparated>",
        ),
        CONTROLS.replace("0.5,1", "0.5,2"),
        CONTROLS.replace("<fileName>", "<textFieldWidth>0</textFieldWidth><fileName>"),
        CONTROLS.replace(
            "<channelOutput>",
            "<selectedIndex>1</selectedIndex><channelOutput>",
        ),
    ] {
        let report = doc.load_xml(&project(&bad), "bad", "second");
        assert!(!report.ok);
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("/bsbObject[")
        );
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn string_channels_survive_standalone_copy_and_block_unsupported_render() {
    let graphic = CONTROLS.replace(
        "<fileName>",
        "<stringChannelEnabled>true</stringChannelEnabled><fileName>",
    );
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::Effect,
            origin,
            label: "fx".into(),
            id_prefix: "widget".into(),
        };
        let fx = read_resource_xml(&format!("<effect>{graphic}</effect>"), &source)
            .value
            .unwrap();
        let saved = fx.save_xml();
        assert_eq!(fx.clone().save_xml(), saved);
        assert_eq!(
            read_resource_xml(&saved, &source).value.unwrap().save_xml(),
            saved
        );
    }
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&project(&graphic), "synth", "first").ok);
    assert!(doc.to_csd().is_err());
    assert!(
        doc.project()
            .unwrap()
            .save_xml()
            .contains("<stringChannelEnabled>true</stringChannelEnabled>")
    );
}

#[test]
fn automated_dropdown_generates_a_discrete_parameter_once() {
    let controls=CONTROLS.replace("<bsbDropdownItemList>","<automationAllowed>true</automationAllowed><selectedIndex>1</selectedIndex><bsbDropdownItemList>");
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&project(&controls), "synth", "first");
    assert!(report.ok, "{report:?}");
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(saved.matches("name=\"choice\"").count(), 1);
    assert!(saved.contains("bdresolution=\"1\""));
    assert!(doc.load_xml(&saved, "copy", "second").ok);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn duplicate_line_names_keep_all_points_but_compile_the_last_value() {
    let controls = CONTROLS.replace(
        "</lines>",
        r#"<line name="a" version="2" min="0" max="9"><linePoint x="0" y="8"/></line></lines>"#,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&project(&controls), "lines", "first").ok);
    assert_eq!(
        doc.project()
            .unwrap()
            .save_xml()
            .matches("varName=\"a\"")
            .count(),
        2
    );
    assert!(
        doc.to_csd()
            .unwrap()
            .contains("Room C:/sound/a.wav 0.0, 8\n")
    );
}

#[test]
fn dropdown_sync_rejects_generated_identity_collisions() {
    let controls = CONTROLS.replace(
        "<bsbDropdownItemList>",
        "<automationAllowed>true</automationAllowed><bsbDropdownItemList>",
    );
    let source = ResourceSource {
        kind: ResourceKind::Instrument,
        origin: ResourceOrigin::Disk,
        label: "synth".into(),
        id_prefix: "fixed".into(),
    };
    let input = format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">{controls}<bsbParameterList><parameter name="other" uniqueId="fixed-parameter-1"/></bsbParameterList></instrument>"#
    );
    let result = read_resource_xml(&input, &source);
    assert!(
        !result.report.ok && result.value.is_none(),
        "{:?}",
        result.report
    );
    assert!(
        result.report.diagnostics[0]
            .issue
            .message
            .contains("generated parameter identity conflict")
    );
}
