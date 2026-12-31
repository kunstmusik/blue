use blue_data::project::{
    CsdOptions, ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource,
    StringChannelBinding, read_resource_xml,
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
fn string_channels_survive_standalone_copy_and_compile_for_instruments() {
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
    assert!(
        doc.project()
            .unwrap()
            .save_xml()
            .contains("<stringChannelEnabled>true</stringChannelEnabled>")
    );

    let expected_binding = vec![StringChannelBinding {
        object_name: "source".into(),
        value: "C:/sound/a.wav".into(),
        channel_name: "gS_blue_str0".into(),
    }];

    for render in [
        doc.to_csd_with_options(CsdOptions::default()).unwrap(),
        doc.to_realtime_playback_csd().unwrap(),
        doc.to_blue_live_csd().unwrap(),
    ] {
        assert_eq!(render.string_channels, expected_binding);
        assert!(
            render
                .csd_text
                .contains("gS_blue_str0 = \"C:/sound/a.wav\"\n")
        );
        assert!(
            render
                .csd_text
                .contains("gS_blue_str0 chnexport \"gS_blue_str0\", 3\n")
        );
        assert!(
            render
                .csd_text
                .contains("Room gS_blue_str0 0.0, 2, 0.5, 6, 0.5, 4")
        );
    }

    let disk = doc.to_disk_csd_with_options(CsdOptions::default()).unwrap();
    assert_eq!(disk.string_channels, expected_binding);
    assert!(
        disk.csd_text
            .contains("gS_blue_str0 = \"C:/sound/a.wav\"\n")
    );
    assert!(!disk.csd_text.contains("gS_blue_str0 chnexport"));
    assert!(
        disk.csd_text
            .contains("Room gS_blue_str0 0.0, 2, 0.5, 6, 0.5, 4")
    );

    let fx_xml = include_str!("../../../fixtures/targets.blue").replace(
        "</arrangement>",
        &format!(
            r#"</arrangement><mixer><enabled>true</enabled><channel><name>Master</name><outChannel>Master</outChannel><effectsChain bin="pre"/><effectsChain bin="post"><effect><name>fx</name><code>aout1 = ain1
aout2 = ain2</code>{graphic}</effect></effectsChain></channel></mixer>"#
        ),
    );
    let mut fx_doc = ProjectDocument::default();
    let fx_report = fx_doc.load_xml(&fx_xml, "fx-project", "fx");
    assert!(fx_report.ok, "{fx_report:?}");
    let err = fx_doc.to_csd().unwrap_err();
    assert!(err.message.contains("string channel"), "{err}");
}

#[test]
fn multiple_instruments_number_string_channels_in_arrangement_order() {
    let file_selector = |name: &str, path: &str, enabled: bool| {
        format!(
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector"><objectName>{name}</objectName><fileName>{path}</fileName><stringChannelEnabled>{enabled}</stringChannelEnabled></bsbObject>"#
        )
    };
    let inst = |id: &str, enabled: bool, controls: String, text: &str| {
        format!(
            r#"<instrumentAssignment arrangementId="{id}" isEnabled="{enabled}"><instrument type="blue.orchestra.BlueSynthBuilder" enabled="true"><name>i{id}</name><comment/><globalOrc/><globalSco/><instrumentText>{text}</instrumentText><alwaysOnInstrumentText/><graphicInterface>{controls}</graphicInterface><parameterList/><opcodeList/></instrument></instrumentAssignment>"#
        )
    };

    let inst1 = inst(
        "10",
        true,
        format!(
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">{}{}{}<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">{}</bsbObject></bsbObject>"#,
            file_selector("static", r"C:\lit\one.wav", false),
            file_selector("empty", "", true),
            file_selector("", r"C:\anon.wav", true),
            file_selector("nested", r#"C:\a\b&quot;c.wav"#, true),
        ),
        "SStatic = \"&lt;static&gt;\"\nSEmpty = &lt;empty&gt;\nSNested = &lt;nested&gt;",
    );
    let inst2 = inst(
        "11",
        false,
        file_selector("skipped", r"C:\skip.wav", true),
        "SSkip = &lt;skipped&gt;",
    );
    let sampler_controls: String = ["file", "file1", "file2", "file3", "file4", "file5"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| file_selector(name, &format!(r"C:\s\{i}.wav"), true))
        .collect();
    let inst3 = inst(
        "12",
        true,
        sampler_controls,
        "SFiles[] fillarray &lt;file&gt;, &lt;file1&gt;, &lt;file2&gt;,&lt;file3&gt;,&lt;file4&gt;,&lt;file5&gt;",
    );
    let xml = include_str!("../../../fixtures/targets.blue").replace(
        "</arrangement>",
        &format!("{inst1}{inst2}{inst3}</arrangement>"),
    );

    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "multi", "multi");
    assert!(report.ok, "{report:?}");
    let render = doc.to_csd_with_options(CsdOptions::default()).unwrap();

    assert_eq!(
        render.string_channels,
        vec![
            StringChannelBinding {
                object_name: "empty".into(),
                value: "".into(),
                channel_name: "gS_blue_str0".into(),
            },
            StringChannelBinding {
                object_name: "".into(),
                value: "C:/anon.wav".into(),
                channel_name: "gS_blue_str1".into(),
            },
            StringChannelBinding {
                object_name: "nested".into(),
                value: r#"C:/a/b"c.wav"#.into(),
                channel_name: "gS_blue_str2".into(),
            },
            StringChannelBinding {
                object_name: "file".into(),
                value: "C:/s/0.wav".into(),
                channel_name: "gS_blue_str3".into(),
            },
            StringChannelBinding {
                object_name: "file1".into(),
                value: "C:/s/1.wav".into(),
                channel_name: "gS_blue_str4".into(),
            },
            StringChannelBinding {
                object_name: "file2".into(),
                value: "C:/s/2.wav".into(),
                channel_name: "gS_blue_str5".into(),
            },
            StringChannelBinding {
                object_name: "file3".into(),
                value: "C:/s/3.wav".into(),
                channel_name: "gS_blue_str6".into(),
            },
            StringChannelBinding {
                object_name: "file4".into(),
                value: "C:/s/4.wav".into(),
                channel_name: "gS_blue_str7".into(),
            },
            StringChannelBinding {
                object_name: "file5".into(),
                value: "C:/s/5.wav".into(),
                channel_name: "gS_blue_str8".into(),
            },
        ]
    );
    for needle in [
        "gS_blue_str0 = \"\"\n",
        "gS_blue_str1 = \"C:/anon.wav\"\n",
        "gS_blue_str2 = \"C:/a/b\\\"c.wav\"\n",
        "SStatic = \"C:/lit/one.wav\"\n",
        "SEmpty = gS_blue_str0\n",
        "SNested = gS_blue_str2\n",
        "SFiles[] fillarray gS_blue_str3, gS_blue_str4, gS_blue_str5,gS_blue_str6,gS_blue_str7,gS_blue_str8",
    ] {
        assert!(
            render.csd_text.contains(needle),
            "missing {needle:?} in:\n{}",
            render.csd_text
        );
    }

    let bad_xml = include_str!("../../../fixtures/targets.blue").replace(
        "</arrangement>",
        &format!(
            "{}</arrangement>",
            inst(
                "20",
                true,
                file_selector("nl", "line1&#10;line2", true),
                "SNl = &lt;nl&gt;"
            )
        ),
    );
    let mut bad_doc = ProjectDocument::default();
    assert!(bad_doc.load_xml(&bad_xml, "newline", "nl").ok);
    assert!(bad_doc.to_csd().is_err());
}

#[test]
fn runtime_score_and_live_input_track_string_channels_and_separate_global_orc() {
    let make_xml = |file_path: &str| {
        let graphic = format!(
            r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector"><objectName>sample</objectName><fileName>{file_path}</fileName><stringChannelEnabled>true</stringChannelEnabled></bsbObject></graphicInterface>"#
        );
        include_str!("../../../fixtures/targets.blue")
            .replace(
                "blue.orchestra.GenericInstrument",
                "blue.orchestra.BlueSynthBuilder",
            )
            .replace("ifreq = p4", "SPath = &lt;sample&gt;")
            .replace("</instrument>", &format!("{graphic}</instrument>"))
            .replace(
                "</arrangement>",
                "</arrangement><globalOrcSco><globalOrc>giSeed init 1</globalOrc><globalSco/></globalOrcSco>",
            )
    };

    let mut doc_a = ProjectDocument::default();
    let report_a = doc_a.load_xml(&make_xml("C:\\a\\one.wav"), "rt-a", "rta");
    assert!(report_a.ok, "{report_a:?}");
    let mut doc_b = ProjectDocument::default();
    let report_b = doc_b.load_xml(&make_xml("C:\\a\\two.wav"), "rt-b", "rtb");
    assert!(report_b.ok, "{report_b:?}");

    let expected_a = vec![StringChannelBinding {
        object_name: "sample".into(),
        value: "C:/a/one.wav".into(),
        channel_name: "gS_blue_str0".into(),
    }];

    for (label, a, b) in [
        (
            "runtime_score_csd(false)",
            {
                let r = doc_a.to_runtime_score_csd(false).unwrap();
                (r.startup, r.startup_dependency_signature)
            },
            {
                let r = doc_b.to_runtime_score_csd(false).unwrap();
                (r.startup, r.startup_dependency_signature)
            },
        ),
        (
            "runtime_score_csd(true)",
            {
                let r = doc_a.to_runtime_score_csd(true).unwrap();
                (r.startup, r.startup_dependency_signature)
            },
            {
                let r = doc_b.to_runtime_score_csd(true).unwrap();
                (r.startup, r.startup_dependency_signature)
            },
        ),
        (
            "prepare_live_input()",
            {
                let r = doc_a.prepare_live_input().unwrap();
                (r.startup, r.startup_dependency_signature)
            },
            {
                let r = doc_b.prepare_live_input().unwrap();
                (r.startup, r.startup_dependency_signature)
            },
        ),
    ] {
        assert_eq!(a.0.string_channels, expected_a, "{label}");
        assert!(
            a.0.csd_text
                .contains("giSeed init 1\ngS_blue_str0 = \"C:/a/one.wav\"\n"),
            "{label}: missing separated global_orc/string init in:\n{}",
            a.0.csd_text
        );
        assert!(
            a.1.contains("giSeed init 1\ngS_blue_str0 = \"C:/a/one.wav\"\n"),
            "{label}: missing separated global_orc/string init in dependency signature:\n{}",
            a.1
        );
        assert_ne!(
            a.1, b.1,
            "{label}: changing fileName must change startup_dependency_signature"
        );
    }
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

#[test]
fn java_envelope_preserves_the_signed_segment_in_shared_widgets() {
    let graphic = CONTROLS.replace(
        r#"<line name="a" min="2" max="6"><points>0,0 0.5,1 1,0.5</points>"#,
        r#"<line name="a" version="2" min="2" max="6"><linePoint x="0" y="2"/><linePoint x="0.75" y="6"/><linePoint x="0.5" y="2"/><linePoint x="1" y="4"/>"#,
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&project(&graphic), "synth", "first");
    assert!(report.ok, "{report:?}");
    let warning = report
        .diagnostics
        .iter()
        .find(|d| d.issue.code == "BSB-LINE-ORDER")
        .unwrap();
    assert!(warning.issue.path.ends_with("/lines[1]/line[1]"));
    let saved = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("0.0, 2, 0.75, 6, -0.25, 2, 0.5, 4"));
    let reload = doc.load_xml(&saved, "canonical", "second");
    assert!(
        reload.ok
            && reload
                .diagnostics
                .iter()
                .any(|d| d.issue.code == "BSB-LINE-ORDER")
    );
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.to_csd().unwrap(), csd);
    for bad in [
        graphic.replace("</line>", "<points>0,0</points></line>"),
        graphic.replace("0.75", "NaN"),
        CONTROLS.replace("0.5,1", "0.5,1 0.4,0"),
        CONTROLS
            .replace("<line name=", "<line version=\"2\" name=")
            .replace("0.5,1", "0.5,1 0.4,0"),
    ] {
        assert!(!doc.load_xml(&project(&bad), "bad", "later").ok);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::Effect,
            origin,
            label: "fx".into(),
            id_prefix: "env".into(),
        };
        let loaded = read_resource_xml(&format!("<effect>{graphic}</effect>"), &source);
        assert!(
            loaded
                .report
                .diagnostics
                .iter()
                .any(|d| d.issue.code == "BSB-LINE-ORDER")
        );
        let canonical = loaded.value.unwrap().save_xml();
        assert_eq!(
            read_resource_xml(&canonical, &source)
                .value
                .unwrap()
                .save_xml(),
            canonical
        );
    }
}

#[test]
fn duplicate_widget_ids_keep_authored_controls_and_reserve_later_ids() {
    let source = include_str!("../../../fixtures/bsb-controls.blue")
        .replace("uniqueId=\"wave\"", "uniqueId=\"bsb-0\"");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&source, "original", "study").ok);
    let expected = doc
        .project()
        .unwrap()
        .save_xml()
        .replace("uniqueId=\"tone\"", "uniqueId=\"bsb-1\"")
        .replace("uniqueId=\"H-a\"", "uniqueId=\"bsb-2\"")
        .replace("uniqueId=\"V-b\"", "uniqueId=\"bsb-3\"");
    let csd = doc.to_csd().unwrap();
    let duplicate = source
        .replace("uniqueId=\"tone\"", "uniqueId=\"amount\"")
        .replace("uniqueId=\"H-a\"", "id=\"amount\"")
        .replace(
            "uniqueId=\"V-b\" version=\"2\">",
            "version=\"2\"><id>amount</id>",
        );
    for _ in 0..2 {
        let report = doc.load_xml(&duplicate, "duplicate", "study");
        assert!(report.ok, "{report:?}");
        assert_eq!(report.diagnostics.len(), 3);
        for (diagnostic, member) in report.diagnostics.iter().zip(["@uniqueId", "@id", "#text"]) {
            let issue = &diagnostic.issue;
            assert_eq!(issue.code, "R-BSB-IDENTITY");
            assert_eq!(issue.severity, "warning");
            assert_eq!(issue.member.as_deref(), Some(member));
            assert_eq!(issue.value.as_deref(), Some("amount"));
        }
        assert_eq!(doc.clone().project().unwrap().save_xml(), expected);
        assert_eq!(doc.to_csd().unwrap(), csd);
    }
    let conflict = duplicate.replace(
        "version=\"2\"><id>amount",
        "id=\"other\" version=\"2\"><id>amount",
    );
    let failed = doc.load_xml(&conflict, "conflict", "study");
    assert!(!failed.ok);
    assert!(
        failed
            .diagnostics
            .last()
            .unwrap()
            .issue
            .path
            .ends_with("/@id")
    );
    assert_eq!(doc.project().unwrap().save_xml(), expected);
    let reload = doc.load_xml(&expected, "saved", "study");
    assert!(reload.ok && reload.diagnostics.is_empty(), "{reload:?}");
    assert_eq!(doc.project().unwrap().save_xml(), expected);
    assert_eq!(doc.to_csd().unwrap(), csd);
}

#[test]
fn repeated_group_id_on_an_automated_child_keeps_its_parameter_and_preset() {
    let source = include_str!("../../../fixtures/bsb-controls.blue")
        .replace(
            r#"name="gain" uniqueId="gain-id""#,
            r#"name="gain" uniqueId="gain-id" automationEnabled="true""#,
        )
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1"><parameterId>gain-id</parameterId>"#,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&source, "original", "study").ok);
    let canonical = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();
    let duplicate = source.replace(r#"uniqueId="gain-control""#, r#"uniqueId="section""#);
    let report = doc.load_xml(&duplicate, "duplicate", "study");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].issue.value.as_deref(),
        Some("section")
    );
    assert!(canonical.contains("<parameterId>gain-id</parameterId>"));
    assert!(canonical.contains(r#"<setting name="gain">"#));
    assert_eq!(
        doc.project().unwrap().save_xml(),
        canonical.replace(r#"uniqueId="gain-control""#, r#"uniqueId="bsb-0""#)
    );
    assert_eq!(doc.to_csd().unwrap(), csd);
}
