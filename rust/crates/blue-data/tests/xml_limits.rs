use blue_data::project::ProjectDocument;

#[test]
fn xml_growth_limits_are_independent_and_atomic() {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../skills/blue-projects/assets/example.blue"),
            "existing",
            "test"
        )
        .ok
    );
    let original = doc.project().unwrap().save_xml();
    let long = "x".repeat(3000);
    for (xml, expected) in [
        (
            format!("<blueData>{}</blueData>", "<x/>".repeat(350_000)),
            "nodes limit reached",
        ),
        (
            format!(
                "<blueData><{long}>{}</{long}></blueData>",
                "<x/>".repeat(9_000)
            ),
            "XML diagnostic path budget exceeded",
        ),
        (
            format!(
                "<blueData>{}{}</blueData>",
                "<x>".repeat(65),
                "</x>".repeat(65)
            ),
            "nesting",
        ),
    ] {
        let rejected = doc.load_xml(&xml, "oversize", "test");
        assert!(!rejected.ok);
        assert!(
            rejected.diagnostics[0].issue.message.contains(expected),
            "{rejected:?}"
        );
        assert_eq!(doc.project().unwrap().save_xml(), original);
    }
}
