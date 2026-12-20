use blue_data::project::ProjectDocument;

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-audition.blue", "audition-test");
    assert!(report.ok, "{report:?}");
    document
}

fn range(document: &ProjectDocument) -> (f64, f64, bool) {
    let xml = document.project().unwrap().checked_save_xml().unwrap();
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let property = |name| {
        parsed
            .root_element()
            .children()
            .find(|child| child.has_tag_name(name))
            .unwrap()
            .text()
            .unwrap()
    };
    (
        property("renderStartTime").parse().unwrap(),
        property("renderEndTime").parse().unwrap(),
        property("loopRendering").parse().unwrap(),
    )
}

fn pitches(document: &ProjectDocument) -> Vec<f64> {
    document
        .to_csd()
        .unwrap()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "i1" {
                return None;
            }
            fields.nth(2)?.parse().ok()
        })
        .collect()
}

#[test]
fn selected_nested_phrase_uses_absolute_range_and_skips_unselected_bad_score() {
    let source = load(
        &XML.replace("i1 0 2 440 0.2", "not-a-note")
            .replace("name=\"Layer 1\"", "name=\"Layer 1\" muted=\"true\"")
            .replace(
                "name=\"Inner\"",
                "name=\"Inner\" muted=\"true\" solo=\"true\"",
            )
            .replace(
                "</blueData>",
                "<loopRendering>true</loopRendering></blueData>",
            ),
    );
    let original = source.project().unwrap().checked_save_xml().unwrap();
    let timeline = source.keyed_score_timeline();
    let nested = &timeline[0].layers[0].objects[1].layers[0].objects[0];
    let audition = source
        .clone()
        .into_audition_snapshot(&[nested.target.clone().unwrap()])
        .unwrap();
    let retained = audition.keyed_score_timeline();
    assert_eq!(retained[0].layers[0].objects.len(), 1);
    let layer = &retained[0].layers[0].objects[0].layers[0];
    assert!(!retained[0].layers[0].muted && !layer.muted && !layer.solo);
    assert_ne!(layer.objects[0].key, nested.key);
    assert_eq!(range(&audition), (2., 4., false));
    assert_eq!(pitches(&audition), [550.]);
    assert_ne!(audition.document_id(), source.document_id());
    assert_eq!(
        source.project().unwrap().checked_save_xml().unwrap(),
        original
    );
}

#[test]
fn selected_siblings_and_covered_descendants_play_once_in_timeline_order() {
    let source = load(XML);
    let timeline = source.keyed_score_timeline();
    let group = &timeline[0];
    let objects = &group.layers[0].objects;
    let root_leaf = objects[0].target.clone().unwrap();
    let parent = objects[1].key.to_opaque_id();
    let child = objects[1].layers[0].objects[0].target.clone().unwrap();
    let audition = source
        .clone()
        .into_audition_snapshot(&[child.clone(), parent, root_leaf])
        .unwrap();
    assert_eq!(range(&audition), (0., 4., false));
    assert_eq!(pitches(&audition), [440., 550.]);

    let root = source
        .into_audition_snapshot(&[child, group.key.to_opaque_id()])
        .unwrap();
    assert_eq!(range(&root), (0., 4., false));
    assert_eq!(pitches(&root), [440., 550.]);
}

#[test]
fn duplicate_foreign_and_transformed_paths_report_an_error() {
    let source = load(XML);
    let timeline = source.keyed_score_timeline();
    let id = timeline[0].layers[0].objects[0].target.clone().unwrap();
    assert!(
        source
            .clone()
            .into_audition_snapshot(&[])
            .unwrap_err()
            .contains("requires")
    );
    assert!(
        source
            .clone()
            .into_audition_snapshot(&[id.clone(), id.clone()])
            .unwrap_err()
            .contains("duplicate")
    );
    assert!(
        load(XML)
            .into_audition_snapshot(&[id])
            .unwrap_err()
            .contains("different document")
    );

    let transformed = load(&XML.replace(
        "<name>Nested</name>\n          <timeBehavior>2</timeBehavior>",
        "<name>Nested</name>\n          <timeBehavior>0</timeBehavior>",
    ));
    let target = transformed.keyed_score_timeline()[0].layers[0].objects[1].layers[0].objects[0]
        .target
        .clone()
        .unwrap();
    assert!(
        transformed
            .into_audition_snapshot(&[target])
            .unwrap_err()
            .contains("scaled or repeated")
    );
}
#[test]
fn selected_voices_keep_master_mute_and_mixer_tail() {
    let xml = include_str!("../../../fixtures/automation-gain.blue")
        .replace("<level>-6</level>", "<level>-6</level><muted>true</muted>")
        .replace("<extraRenderTime>0", "<extraRenderTime>1.5");
    let doc = load(&xml);
    let targets = doc.score_targets();
    let snapshot = doc
        .into_audition_snapshot(&[targets[0].id.clone()])
        .unwrap();
    let saved = snapshot.project().unwrap().checked_save_xml().unwrap();
    let root = roxmltree::Document::parse(&saved).unwrap();
    let master = root
        .descendants()
        .find(|n| {
            n.has_tag_name("channel")
                && n.children()
                    .any(|c| c.has_tag_name("name") && c.text() == Some("Master"))
        })
        .unwrap();
    assert!(
        master
            .children()
            .any(|n| n.has_tag_name("muted") && n.text() == Some("true"))
    );
    assert_eq!(range(&snapshot), (0., 7.5, false));
}
