use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};

fn load(input: &str) -> String {
    let source = ResourceSource {
        kind: ResourceKind::Effect,
        origin: ResourceOrigin::Disk,
        label: "labels".into(),
        id_prefix: "test".into(),
    };
    let loaded = read_resource_xml(input, &source);
    assert!(
        loaded.report.ok && loaded.report.diagnostics.is_empty(),
        "{:?}",
        loaded.report
    );
    let effect = loaded.value.unwrap();
    assert_eq!(effect.clone().save_xml(), effect.save_xml());
    effect.save_xml()
}

fn effect(version: &str, text: &str, font: &str) -> String {
    format!(
        r#"<effect><graphicInterface>
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" {version}>
        <label><![CDATA[{text}]]></label>{font}
      </bsbObject>
    </graphicInterface></effect>"#
    )
}

#[test]
fn swing_labels_convert_once_to_version_two_text_and_font() {
    for (version, markup, expected, size, style) in [
        (
            "",
            r#"<html><font size="+1">ReverbSC</font></html>"#,
            "ReverbSC",
            18,
            1,
        ),
        (
            "",
            r#"<html><font size="+3" face="Comic Sans MS" color=rgb(150,180,127)>Freeverbw</font></htmL>"#,
            "Freeverbw",
            36,
            1,
        ),
        ("version='1'", "<B>楽&nbsp;🎶&NBSP;A</B>", "楽 🎶 A", 12, 1),
        (
            "version='1'",
            "<font SIZE = '-1'>small</font>",
            "small",
            12,
            0,
        ),
        ("", "<font size='2'>tiny</font>", "tiny", 10, 0),
        ("", "<font size='999'>big</font>", "big", 36, 1),
        ("", "<font size='invalid'>fallback</font>", "fallback", 8, 0),
        ("", "5 < 8", "5 &lt; 8", 12, 0),
    ] {
        let saved = load(&effect(version, markup, ""));
        let label = saved
            .split_once("BSBLabel\"")
            .unwrap()
            .1
            .split_once("</bsbObject>")
            .unwrap()
            .0;
        assert!(label.contains("version=\"2\""));
        assert!(
            label.contains(&format!("<label>{expected}</label>")),
            "{label}"
        );
        assert!(label.contains("<name>Roboto</name>"));
        assert!(label.contains(&format!("<size>{size}.0</size>")));
        assert!(label.contains(&format!("<style>{style}</style>")));
        assert_eq!(saved, load(&saved));
    }
}

#[test]
fn modern_markup_remains_literal_and_competing_legacy_font_fails() {
    let font = "<font><name>Custom</name><size>15</size><style>2</style></font>";
    let saved = load(&effect("version='2'", "<b>literal</b>", font));
    assert!(saved.contains("<label>&lt;b&gt;literal&lt;/b&gt;</label>"));
    assert!(saved.contains("<name>Custom</name>"));
    assert!(saved.contains("<size>15.0</size>"));
    assert!(saved.contains("<style>2</style>"));
    assert_eq!(saved, load(&saved));
    let source = ResourceSource {
        kind: ResourceKind::Effect,
        origin: ResourceOrigin::Disk,
        label: "conflict".into(),
        id_prefix: "test".into(),
    };
    let result = read_resource_xml(&effect("version='1'", "<b>bold</b>", font), &source);
    assert!(!result.report.ok && result.value.is_none());
}
