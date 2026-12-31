use blue_data::project::{ProjectDocument, ProjectEdit, ProjectSoundObject};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn instance(id: &str) -> String {
    format!(
        r#"<soundObject type="Instance">
          <soundObjectReference soundObjectLibraryID="{id}"/>
        </soundObject>"#
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "project-library.blue", "library");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn library_counts_direct_links_in_every_stored_surface() {
    let first = instance("first");
    let historical = instance("1");
    let alias = instance("alias");
    let unbound = instance("null");
    let library = format!(
        r#"<soundObjectLibrary>
            <soundObject type="GenericScore" objRefId="first">
              <name>Same &amp; Names</name><score>i1 0 2 440 0.2</score>
            </soundObject>
            <soundObject type="GenericScore">
              <name>Same &amp; Names</name><score>i1 0 2 660 0.2</score>
              <subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>
            </soundObject>
            <soundObject type="Instance" objRefId="alias">
              <soundObjectReference soundObjectLibraryID="first"/>
            </soundObject>
            <soundObject type="PolyObject" objRefId="container">
              <soundLayer>{first}{unbound}</soundLayer>
            </soundObject>
        </soundObjectLibrary>"#
    );
    let live = format!(
        r#"<liveData><liveObjectBins columns="1" rows="1"><bin>
          <liveObject uniqueId="cell">{first}</liveObject>
        </bin></liveObjectBins></liveData>"#
    );
    let tracks = format!(
        r#"<trackLayerGroup uniqueId="group"><tracks>
          <track uniqueId="one">{first}</track><track uniqueId="two"/>
        </tracks></trackLayerGroup>"#
    );
    let patterns = format!(
        r#"<patternsLayerGroup><patternLayers>
          <patternLayer>{first}<patternData>1</patternData></patternLayer>
        </patternLayers></patternsLayerGroup>"#
    );
    let clips = format!(
        r##"<clips version="1"><scene id="scene" name="Scene" color="#abcdef">
          <clip id="a" groupId="group" trackId="one" mode="loop">{first}</clip>
          <clip id="b" groupId="group" trackId="two" mode="loop">{alias}</clip>
        </scene></clips>"##
    );
    let nested = format!(
        r#"<soundObject type="PolyObject"><soundLayer>{first}</soundLayer></soundObject>
           <soundObject type="FrozenSoundObject">
              <frozenWaveFileName>reference.wav</frozenWaveFileName>{first}
           </soundObject>{alias}{alias}{historical}"#
    );
    let project = SINE
        .replacen("</soundLayer>", &format!("{nested}</soundLayer>"), 1)
        .replacen("<score>", &format!("{library}{live}<score>"), 1)
        .replace(
            "</score>\n</blueData>",
            &format!("{tracks}{patterns}</score>{clips}</blueData>"),
        );
    let doc = load(&project);
    let rows = doc.project_sound_objects();
    let [first_row, historical_row, alias_row, container_row] = rows.as_slice() else {
        panic!("expected four library definitions: {rows:?}");
    };
    assert_eq!(
        first_row,
        &ProjectSoundObject {
            id: "first".into(),
            name: "Same & Names".into(),
            kind: "blue.soundObject.GenericScore",
            linked_instance_count: 8,
            duration_beats: Some(4.),
        }
    );
    assert_eq!(historical_row.name, first_row.name);
    assert_eq!(historical_row.kind, first_row.kind);
    assert_ne!(historical_row.id, first_row.id);
    assert_ne!(historical_row.id, "1");
    assert_eq!(historical_row.linked_instance_count, 1);
    assert_eq!(historical_row.duration_beats, Some(1.));
    assert_eq!(alias_row.id, "alias");
    assert_eq!(alias_row.linked_instance_count, 3);
    assert_eq!(container_row.id, "container");
    assert_eq!(container_row.linked_instance_count, 0);

    let first_xml = doc.project_sound_object_xml("first").unwrap();
    let historical_xml = doc.project_sound_object_xml(&historical_row.id).unwrap();
    assert!(first_xml.contains("<score>i1 0 2 440 0.2</score>"));
    assert!(first_xml.contains("<name>Same &amp; Names</name>"));
    assert!(!first_xml.contains("objRefId="));
    assert!(historical_xml.contains("<score>i1 0 2 660 0.2</score>"));
    assert!(historical_xml.contains("<frameCount>44100</frameCount>"));
    assert!(
        doc.project_sound_object_xml("alias")
            .unwrap()
            .contains(r#"soundObjectLibraryID="first""#)
    );
    assert_eq!(doc.project_sound_object_xml("1"), None);
    assert_eq!(doc.project_sound_object_xml("missing"), None);
    let alias_preview = doc.project_sound_object_preview("alias").unwrap();
    assert_eq!(alias_preview.object_type, "blue.soundObject.Instance");
    assert!(
        alias_preview
            .fields
            .contains(&("Definition ID".into(), "first".into()))
    );
    assert_eq!(doc.project_sound_object_preview("missing"), None);
    assert_eq!(load(&save(&doc)).project_sound_objects(), rows);
}

#[test]
fn inspection_preserves_authority_xml_and_inactive_script_text() {
    let script = r#"<soundObjectLibrary>
        <soundObject type="JavaScriptObject" objRefId="script" onLoadProcessable="true">
            <name>Inactive script</name>
            <javaScriptCode>throw new Error("&lt;unexecuted&gt;");
  </javaScriptCode>
        </soundObject>
    </soundObjectLibrary><score>"#;
    let project = SINE.replacen("<score>", script, 1);
    let mut doc = load(&project);
    let before = save(&doc);
    let patch = doc.patch(None, ProjectEdit::default());
    let history = doc.history_state();
    let expected = doc.project_sound_objects();
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].kind, "blue.soundObject.JavaScriptObject");
    assert_eq!(expected[0].linked_instance_count, 0);
    for _ in 0..2 {
        let preview = doc.project_sound_object_preview("script").unwrap();
        assert_eq!(
            preview.code.as_deref(),
            Some(concat!(r#"throw new Error("<unexecuted>");"#, "\n  "))
        );
        let xml = doc.project_sound_object_xml("script").unwrap();
        assert!(xml.contains(r#"onLoadProcessable="true""#));
        assert!(xml.contains(
            "<javaScriptCode>throw new Error(\"&lt;unexecuted&gt;\");\n  </javaScriptCode>"
        ));
    }

    let unsupported = project.replace("JavaScriptObject", "UnsupportedThing");
    let report = doc.load_xml(&unsupported, "unsupported.blue", "candidate");
    assert!(!report.ok);
    assert_eq!(doc.project_sound_objects(), expected);
    assert_eq!(doc.revision(), patch.revision);
    assert_eq!(
        doc.patch(None, ProjectEdit::default()).document,
        patch.document
    );
    assert_eq!(doc.history_state(), history);
    assert_eq!(save(&doc), before);
}

#[test]
fn an_empty_library_and_an_unloaded_document_have_no_definition_views() {
    for doc in [ProjectDocument::default(), load(SINE)] {
        assert!(doc.project_sound_objects().is_empty());
        assert_eq!(doc.project_sound_object_xml("first"), None);
    }
}
