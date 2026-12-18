use blue_data::project::ProjectDocument;

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

fn project(kind: &str, fields: &str) -> String {
    SINE.replace("</soundLayer>", &format!(r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.{kind}Processor">{fields}</noteProcessor></noteProcessorChain></soundLayer>"#))
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "processors.blue", "test");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn retained_inputs_require_a_host_only_for_generation() {
    for (kind, body, expected) in [
        (
            "Python",
            "<code>  # &amp; &lt;&#13;\n  </code>",
            "  # &amp; &lt;&#13;\n  ",
        ),
        (
            "Tuning",
            "<scale> dir/other.scl </scale><baseFrequency>440</baseFrequency>",
            " dir/other.scl ",
        ),
    ] {
        let doc = load(&project(kind, body));
        let xml = doc.project().unwrap().save_xml();
        assert!(xml.contains(expected));
        let copy = doc.clone();
        for err in [copy.to_csd().unwrap_err(), copy.to_disk_csd().unwrap_err()] {
            assert!(err.message.contains(kind));
        }
        assert_eq!(copy.project().unwrap().save_xml(), xml);
        assert_eq!(load(&xml).project().unwrap().save_xml(), xml);
    }
}

#[test]
fn malformed_processors_do_not_replace_the_document() {
    let mut doc = load(SINE);
    let original = doc.project().unwrap().save_xml();
    for (kind, fields) in [
        ("Tuning", "<scale> </scale>"),
        ("Tuning", "<pfield>3</pfield>"),
        ("Tuning", "<scale><ratios>1 -1</ratios></scale>"),
        ("Tuning", "<scale><ratios>1 2</ratios><ratios/></scale>"),
        ("Python", "<code><unknown/></code>"),
        ("Switch", "<pfield1>0</pfield1>"),
    ] {
        let report = doc.load_xml(&project(kind, fields), "invalid.blue", "test");
        assert!(!report.ok);
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("noteProcessor[1]")
        );
        assert_eq!(doc.project().unwrap().save_xml(), original);
        assert!(doc.to_csd().is_err());
    }
}

#[test]
fn switch_and_tune_validate_score_fields() {
    let switch = project("Switch", "");
    assert!(
        load(&switch)
            .to_csd()
            .unwrap_err()
            .message
            .contains("SwitchProcessor")
    );
    let tuned = project(
        "Tuning",
        "<baseFrequency>220</baseFrequency><scale><ratios>1 1.5</ratios></scale>",
    )
    .replace("440 0.2", "8.03 0.2");
    assert!(load(&tuned).to_csd().unwrap().contains("\t660\t"));
}
