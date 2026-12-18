use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

fn object(kind: &str, fields: &str) -> String {
    format!(r#"<soundObject type="blue.soundObject.{kind}">{fields}</soundObject>"#)
}
fn grid(value: &str) -> String {
    format!(
        r#"<tracks><steps>1</steps><track><columns><column><type>2</type></column></columns><trackerNotes><trackerNote><pitch>{value}</pitch><otherField val=" extra "/></trackerNote></trackerNotes></track></tracks>"#
    )
}

#[test]
fn standalone_owners_canonicalize_without_losing_inactive_data() {
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::SoundObject,
            origin,
            label: "test".into(),
            id_prefix: "item".into(),
        };
        for (kind, fields, expected) in [
            (
                "Sound",
                "<instrumentText>  body\n </instrumentText>",
                "<instrumentText>  body\n </instrumentText>",
            ),
            (
                "ObjectBuilder",
                "<isExternal>true</isExternal><code> inactive </code>",
                "languageType=\"EXTERNAL\"",
            ),
            (
                "TrackerObject",
                grid("63").as_str(),
                "<field val=\" extra \"/>",
            ),
            (
                "LineObject",
                r#"<line min="0" max="1" version="2"><linePoint x="0" y="0"/></line>"#,
                "name=\"line0\"",
            ),
        ] {
            let input = object(kind, fields);
            let result = read_resource_xml(&input, &source);
            assert!(result.report.ok, "{:?}", result.report);
            let item = result.value.unwrap();
            let saved = item.clone().save_xml();
            assert_eq!(saved, item.save_xml());
            assert!(saved.contains(expected), "{saved}");
            assert_eq!(
                read_resource_xml(&saved, &source).value.unwrap().save_xml(),
                saved
            );
        }
        for (kind, fields) in [
            ("Sound", "<instrumentText><bad/></instrumentText>"),
            ("ObjectBuilder", "<syntaxType>bad</syntaxType>"),
            ("TrackerObject", grid("128").as_str()),
            (
                "LineObject",
                r#"<line name="a" min="0" max="1"/><line name="a" min="0" max="1"/>"#,
            ),
        ] {
            let result = read_resource_xml(&object(kind, fields), &source);
            assert!(result.value.is_none());
            assert!(!result.report.ok);
        }
    }
}

#[test]
fn empty_typed_objects_preserve_the_document_during_generation() {
    for kind in ["LineObject", "TrackerObject"] {
        let xml = SINE.replace(
            "</soundLayer>",
            &format!("{}</soundLayer>", object(kind, "")),
        );
        let mut d = ProjectDocument::default();
        let report = d.load_xml(&xml, "objects.blue", "test");
        assert!(report.ok, "{:?}", report);
        let before = d.project().unwrap().save_xml();
        let csd = d.to_csd().unwrap();
        assert_eq!(csd, d.to_csd().unwrap());
        assert!(csd.contains("i1\t0.0\t2\t440\t0.2"));
        assert_eq!(before, d.project().unwrap().save_xml());
    }
}
