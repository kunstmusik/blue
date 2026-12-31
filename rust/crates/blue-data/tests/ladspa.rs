use blue_data::project::ProjectDocument;

const PROJECT: &str = include_str!("../../../fixtures/targets.blue");
const RETIRED: &str = "<csladspaSettings><name/><maker/><uniqueId>0</uniqueId><copyright/><portDefinitionList/><enabled>false</enabled></csladspaSettings>";

fn project(settings: &str) -> String {
    PROJECT.replace(
        "</projectProperties>",
        &format!("{settings}</projectProperties>"),
    )
}

#[test]
fn inactive_default_warns_once_and_is_omitted_on_save() {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&project(RETIRED), "inactive.blue", "old");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics.len(), 1);
    let warning = &report.diagnostics[0].issue;
    assert_eq!(warning.code, "PP-LADSPA-RETIRED-DEFAULT");
    assert_eq!(warning.severity, "warning");
    assert_eq!(warning.member.as_deref(), Some("csladspaSettings"));
    assert_eq!(
        warning.path,
        "/blueData/projectProperties[1]/csladspaSettings[1]"
    );
    let saved = doc.project().unwrap().save_xml();
    assert!(!saved.contains("csladspaSettings"));
    assert_eq!(saved, doc.clone().project().unwrap().save_xml());
    let csd = doc.to_csd().unwrap();
    let reload = doc.load_xml(&saved, "canonical.blue", "new");
    assert!(reload.ok && reload.diagnostics.is_empty(), "{reload:?}");
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.to_csd().unwrap(), csd);
}

#[test]
fn meaningful_or_malformed_settings_never_replace_the_project() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(PROJECT, "original.blue", "original").ok);
    let saved = doc.project().unwrap().save_xml();
    for settings in [
        RETIRED.replace("<maker/>", ""),
        RETIRED.replace("<maker/>", "<maker/><maker/>"),
        RETIRED.replace("<maker/>", "<maker/><unknown/>"),
        RETIRED.replace("<maker/>", "<maker value='x'/>"),
        RETIRED.replace("<maker/>", "<maker> </maker>"),
        RETIRED.replace("<name/>", "<name>plugin</name>"),
        RETIRED.replace("<copyright/>", "<copyright>owner</copyright>"),
        RETIRED.replace(">0<", ">1<"),
        RETIRED.replace(">0<", ">invalid<"),
        RETIRED.replace("false", "true"),
        RETIRED.replace("false", "invalid"),
        RETIRED.replace(
            "<portDefinitionList/>",
            "<portDefinitionList><port/></portDefinitionList>",
        ),
        RETIRED.repeat(2),
    ] {
        let report = doc.load_xml(&project(&settings), "rejected.blue", "bad");
        assert!(!report.ok, "{settings}");
        assert_eq!(report.diagnostics[0].issue.severity, "error");
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}
