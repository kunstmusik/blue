use blue_data::project::ProjectDocument;

const GRID: &str = r#"<timeBehavior>0</timeBehavior><stepsPerBeat>2</stepsPerBeat>
<tracks><steps>4</steps><track>
<columns>
<column><name>pch</name><type>1</type>
<scale><baseFrequency>220</baseFrequency><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale></column>
<column><name>db</name><type>4</type><restrictedToInteger>true</restrictedToInteger><rangeMax>7.9</rangeMax></column>
</columns><trackerNotes>
<trackerNote><tied>true</tied><pitch>8.3</pitch><amp/></trackerNote>
<trackerNote><pitch/><amp/></trackerNote>
<trackerNote><off>true</off><pitch/><amp>77</amp></trackerNote>
<trackerNote><pitch/><amp>5</amp></trackerNote>
</trackerNotes></track></tracks>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "tracker.blue", "tracker");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn project(grid: &str) -> ProjectDocument {
    load(
        &include_str!("../../../../skills/blue-projects/assets/example.blue")
            .replace("GenericScore", "TrackerObject")
            .replace("<score>i1 0 2 440 0.2</score>", grid),
    )
}

#[test]
fn scale_uses_full_grid_after_off_and_tie_expansion() {
    let doc = project(GRID);
    let before = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("i1\t0.0\t-0.5\t660\t7"), "{csd}");
    assert!(csd.contains("i1\t0.75\t0.25\t220\t5"), "{csd}");
    assert!(!csd.contains("\t77\n"));
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert_eq!(load(&before).to_csd().unwrap(), csd);
}

#[test]
fn invalid_frequency_fails_without_mutation() {
    let doc = project(&GRID.replace("8.3", "99999.3"));
    let before = doc.project().unwrap().save_xml();
    assert!(doc.to_csd().unwrap_err().message.contains("frequency"));
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn rejects_amplified_templates_before_materializing_them() {
    let grid = GRID
        .replace(
            "<track>",
            &format!(
                "<track><noteTemplate>i1 0 1 {}</noteTemplate>",
                "&lt;pch&gt;".repeat(9000)
            ),
        )
        .replace("<type>1</type>", "<type>3</type>")
        .replace("8.3", &"1".repeat(9000));
    assert!(
        project(&grid)
            .to_csd()
            .unwrap_err()
            .message
            .contains("work limit")
    );
}

#[test]
fn malformed_template_cannot_hide_fields() {
    for tail in ["; 1", "// 1", "\n i1 0 1", "bad", "8.1-20"] {
        let grid = GRID.replace(
            "<track>",
            &format!("<track><noteTemplate>i1 0 1 {tail}</noteTemplate>"),
        );
        assert!(project(&grid).to_csd().is_err(), "{tail}");
    }
}

#[test]
fn negative_degree_wraps_or_reports_the_source_row() {
    let csd = project(&GRID.replace("8.3", "8.-1")).to_csd().unwrap();
    assert!(csd.contains("i1\t0.0\t-0.5\t165\t7"), "{csd}");

    let track = GRID
        .split_once("<track>")
        .unwrap()
        .1
        .split_once("</track>")
        .unwrap()
        .0;
    let bad = track.replace("<pitch/><amp>5", "<pitch>8.-2</pitch><amp>5");
    let grid = GRID.replace("</tracks>", &format!("<track>{bad}</track></tracks>"));
    let error = project(&grid).to_csd().unwrap_err();
    assert!(
        error.message.contains("track 2, step 4"),
        "{}",
        error.message
    );
    assert!(error.message.contains("frequency"));
}
