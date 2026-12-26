//! Historical processor spellings normalize in the shared chain reader.
use blue_data::project::ProjectDocument;
const SINE: &str = include_str!("../../../fixtures/sine.blue");
const ADD: &str = r#"<noteProcessor type="AddProcessor"><pFieldIndex>+005</pFieldIndex><value>1.0</value></noteProcessor>"#;
const FULL: &str = r#"<noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>5</pfield><value>1</value></noteProcessor>"#;

fn project(processors: &str, entries: &str) -> String {
    SINE.replace(
        "</soundLayer>",
        &format!("<noteProcessorChain>{processors}</noteProcessorChain></soundLayer>"),
    )
    .replace(
        "</blueData>",
        &format!("<noteProcessorChainMap>{entries}</noteProcessorChainMap></blueData>"),
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "aliases.blue", "aliases");
    assert!(report.ok && report.diagnostics.is_empty(), "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn one_based_aliases_apply_to_the_requested_field_and_save_canonically() {
    let multiply = r#"<noteProcessor type="MultiplyProcessor"><pfield>05</pfield><value>2</value><pFieldIndex>5</pFieldIndex></noteProcessor>"#;
    let doc = load(&project(&format!("{ADD}{multiply}"), ""));
    let saved = save(&doc);
    assert!(!saved.contains("pFieldIndex"));
    assert_eq!(saved.matches("<pfield>5</pfield>").count(), 2);
    for kind in ["Add", "Multiply"] {
        assert!(saved.contains(&format!("blue.noteProcessor.{kind}Processor")));
    }
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        let note = csd.lines().find(|line| line.starts_with("i1\t")).unwrap();
        let values: Vec<_> = note
            .split_whitespace()
            .skip(3)
            .map(|v| v.parse::<f64>().unwrap())
            .collect();
        assert_eq!(values, [440.0, 2.4]);
    }
}

#[test]
fn coalesce_only_equal_cross_form_presets_and_preserve_name_order() {
    let direct = format!(r#"<noteProcessorChain name=" x ">{ADD}</noteProcessorChain>"#);
    let wrapped =
        format!(r#"<npc name=" x "><noteProcessorChain>{FULL}</noteProcessorChain></npc>"#);
    for (first, last) in [(&direct, &wrapped), (&wrapped, &direct)] {
        let entries = format!(r#"{first}<noteProcessorChain name="x"/>{last}"#);
        let saved = save(&load(&project("", &entries)));
        assert_eq!(saved.matches("<npc ").count(), 2);
        assert!(
            saved.find(r#"<npc name=" x ">"#).unwrap() < saved.find(r#"<npc name="x">"#).unwrap()
        );
        assert_eq!(saved.matches("blue.noteProcessor.AddProcessor").count(), 1);
        assert_eq!(save(&load(&saved)), saved);
    }
}

#[test]
fn malformed_aliases_reject_the_entire_candidate() {
    let mut doc = load(&project(ADD, ""));
    let saved = save(&doc);
    let state = doc.history_state();
    for invalid in [
        ADD.replace("+005", "0"),
        ADD.replace("+005", "2147483648"),
        ADD.replace("pFieldIndex", "pfieldIndex"),
        ADD.replace("AddProcessor", "PchAddProcessor"),
        ADD.replace("AddProcessor", "foreign.AddProcessor"),
        ADD.replace("<value>", "<pfield>4</pfield><value>"),
        ADD.replace("<value>", "<pFieldIndex>5</pFieldIndex><value>"),
    ] {
        let report = doc.load_xml(&project(&invalid, ""), "bad.blue", "bad");
        assert!(!report.ok, "{invalid}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("/noteProcessor[1]")
        );
        assert_eq!(doc.history_state(), state);
        assert_eq!(save(&doc), saved);
    }
    let direct = format!(r#"<noteProcessorChain name="x">{ADD}</noteProcessorChain>"#);
    let wrapped = format!(r#"<npc name="x"><noteProcessorChain>{FULL}</noteProcessorChain></npc>"#);
    for invalid in [
        format!("{direct}{direct}"),
        format!("{wrapped}{wrapped}"),
        format!("{direct}{wrapped}{direct}"),
        format!("{direct}{}", wrapped.replace("<value>1", "<value>2")),
        r#"<noteProcessorChain name=" "/>"#.into(),
        r#"<noteProcessorChain name="x"><future/></noteProcessorChain>"#.into(),
        r#"<npc name="x"/>"#.into(),
    ] {
        let report = doc.load_xml(&project("", &invalid), "bad.blue", "bad");
        assert!(!report.ok, "{invalid}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("/noteProcessorChainMap[1]/")
        );
        assert_eq!(doc.history_state(), state);
        assert_eq!(save(&doc), saved);
    }
}
