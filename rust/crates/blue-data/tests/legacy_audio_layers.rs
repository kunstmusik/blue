use blue_data::project::ProjectDocument;

fn saved(xml: &str) -> String {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "audio.blue", "test");
    assert!(report.ok, "{report:?}");
    doc.project().unwrap().save_xml()
}

#[test]
fn mixed_legacy_layers_keep_order_content_and_canonical_identity() {
    let xml = r#"<blueData version="2.9.2"><score>
    <audioLayerGroup name="A" uniqueId="g">
      <layer name="third" uniqueId="t"/>
      <audioLayers><audioLayer name="second" uniqueId=" t " solo="true" heightIndex="2">
        <audioClip><name>field</name><audioFile>field.wav</audioFile>
        <numChannels>2</numChannels><audioDuration>8</audioDuration>
        <start>1</start><duration>3</duration></audioClip>
        <parameterId>param</parameterId>
      </audioLayer></audioLayers>
      <defaultHeightIndex>3</defaultHeightIndex>
      <tracks><track name="first" uniqueId="migrated-track-1"><noteProcessorChain/></track></tracks>
      <audioLayer name="fourth"/>
    </audioLayerGroup>
    <trackLayerGroup name="later" uniqueId="g"><tracks><track uniqueId="migrated-track-1"/></tracks></trackLayerGroup>
    </score></blueData>"#;
    let canonical = saved(xml);
    assert_eq!(saved(&canonical), canonical);
    assert!(!canonical.contains("audioLayer"));
    let parsed = roxmltree::Document::parse(&canonical).unwrap();
    let tracks: Vec<_> = parsed
        .descendants()
        .filter(|n| n.has_tag_name("track"))
        .collect();
    for (track, (name, id)) in tracks.iter().zip([
        ("first", "migrated-track-2"),
        ("second", "t"),
        ("third", "migrated-track-3"),
        ("fourth", "migrated-track-4"),
    ]) {
        assert_eq!(track.attribute("name"), Some(name));
        assert_eq!(track.attribute("uniqueId"), Some(id));
        assert_eq!(
            track
                .children()
                .filter(|n| n.has_tag_name("noteProcessorChain"))
                .count(),
            1
        );
    }
    assert_eq!(tracks.len(), 5);
    assert_eq!(tracks[4].attribute("uniqueId"), Some("migrated-track-1"));
    assert_eq!(tracks[1].attribute("solo"), Some("true"));
    assert_eq!(tracks[1].attribute("heightIndex"), Some("2"));
    assert!(canonical.contains("uniqueId=\"migrated-group-1\""));
    assert!(canonical.contains("<defaultHeightIndex>3</defaultHeightIndex>"));
    assert!(canonical.contains("<audioFile>field.wav</audioFile>"));
    assert!(canonical.contains("<parameterId>param</parameterId>"));
}

#[test]
fn malformed_legacy_data_rejects_replacement_at_original_path() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml("<blueData/>", "prior", "prior").ok);
    let before = doc.project().unwrap().save_xml();
    for content in [
        "<audioLayers/><audioLayers/>",
        "<tracks hidden='true'/>",
        "<audioLayers>lost</audioLayers>",
        "<layer><noteProcessorChain><processor/></noteProcessorChain></layer>",
        "<audioLayer><instrument/></audioLayer>",
        "<audioLayers><layer><audioClip><unrecognized/></audioClip></layer></audioLayers>",
        "<tracks><track><unknown/></track></tracks>",
    ] {
        let xml = format!(
            "<blueData><score><audioLayerGroup>{content}</audioLayerGroup></score></blueData>"
        );
        let report = doc.load_xml(&xml, "bad", "test");
        assert!(!report.ok, "{content}");
        let error = report.diagnostics.last().unwrap();
        assert!(
            error.issue.path.contains("/audioLayerGroup[1]"),
            "{error:?}"
        );
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn generated_ids_never_take_a_mixer_link_from_a_later_layer() {
    let input = r#"<blueData><score>
    <audioLayerGroup><layer/></audioLayerGroup>
    <audioLayerGroup uniqueId="migrated-group-1"><audioLayer name="wind" uniqueId="migrated-track-1"/></audioLayerGroup>
    </score><mixer><channelListGroups><channelList association="migrated-group-1">
    <channel association="migrated-track-1"><name>wind</name></channel>
    <channel><association>migrated-track-2</association><name>unrelated</name></channel>
    </channelList></channelListGroups></mixer></blueData>"#;
    let xml = saved(input);
    assert_eq!(saved(&xml), xml);
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let ids: Vec<_> = parsed
        .descendants()
        .filter(|n| n.has_tag_name("track") || n.has_tag_name("trackLayerGroup"))
        .map(|n| n.attribute("uniqueId").unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "migrated-group-2",
            "migrated-track-3",
            "migrated-group-1",
            "migrated-track-1"
        ]
    );
    for bad in [
        input.replace("<layer/>", r#"<layer uniqueId="migrated-track-1"/>"#),
        input.replace("migrated-track-1", " migrated-track-1 "),
    ] {
        let failure = ProjectDocument::default().load_xml(&bad, "bad", "test");
        assert!(!failure.ok);
        assert_eq!(failure.diagnostics.last().unwrap().issue.code, "reference");
    }
}

#[test]
fn trimming_a_legacy_id_must_not_capture_an_unrelated_mixer_link() {
    let mut doc = ProjectDocument::default();
    let initial = r#"<blueData><score trackLayerMuteSoloMode="audio">
      <audioLayerGroup uniqueId="g"><audioLayer uniqueId="t"/></audioLayerGroup>
    </score><mixer><enabled>true</enabled><channelListGroups><channelList association="g">
      <channel association="t"><name>Other</name><muted>true</muted></channel>
    </channelList></channelListGroups></mixer></blueData>"#;
    assert!(doc.load_xml(initial, "initial", "original").ok);
    let before = doc.project().unwrap().save_xml();
    let id = doc.document_id().to_owned();
    let revision = doc.revision();
    let history = doc.history_state();
    for (key, suffix) in [("g", ""), ("t", "/audioLayer[1]")] {
        let xml = initial.replace(
            &format!(r#"uniqueId="{key}""#),
            &format!(r#"uniqueId=" {key} ""#),
        );
        let report = doc.load_xml(&xml, "bad", "replacement");
        assert!(!report.ok, "{key}");
        let issue = &report.diagnostics.last().unwrap().issue;
        assert_eq!(issue.code, "reference");
        assert_eq!(
            issue.path,
            format!("/blueData/score[1]/audioLayerGroup[1]{suffix}/@uniqueId")
        );
        assert_eq!(doc.document_id(), id);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), history);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn null_is_a_mixer_sentinel_but_a_literal_clip_target() {
    let input = r#"<blueData><score><audioLayerGroup uniqueId="g"><audioLayer uniqueId=" null "/></audioLayerGroup></score>
    <mixer><channelListGroups><channelList association="g"><channel><association>null</association><name>Other</name></channel></channelList></channelListGroups></mixer></blueData>"#;
    let xml = saved(input);
    assert!(xml.contains(r#"uniqueId="null""#));
    assert_eq!(saved(&xml), xml);
    let linked = input.replace("</blueData>", r##"<clips version="1"><scene id="s" name="S" color="#ffffff"><stop groupId="g" trackId="null"/></scene></clips></blueData>"##);
    let report = ProjectDocument::default().load_xml(&linked, "bad", "test");
    assert!(!report.ok);
    let issue = &report.diagnostics.last().unwrap().issue;
    assert_eq!(issue.code, "reference");
    assert!(issue.path.ends_with("/audioLayer[1]/@uniqueId"));
}

#[test]
fn generating_a_track_id_must_not_bind_a_dangling_clip() {
    let xml = r##"<blueData><score><audioLayerGroup uniqueId="g"><audioLayer uniqueId="&#xFEFF;"/></audioLayerGroup></score><clips version="1"><scene id="s" name="S" color="#ffffff"><stop groupId="g" trackId="migrated-track-1"/></scene></clips></blueData>"##;
    let report = ProjectDocument::default().load_xml(xml, "bad", "test");
    assert!(!report.ok);
    assert!(
        report
            .diagnostics
            .last()
            .unwrap()
            .issue
            .path
            .ends_with("/@trackId"),
        "{report:?}"
    );
    let valid = xml.replace("&#xFEFF;", "migrated-track-1");
    let xml = saved(&valid);
    assert_eq!(saved(&xml), xml);
}

#[test]
fn migrated_track_instances_check_the_target_at_the_original_source() {
    let xml = r#"<blueData><score><audioLayerGroup><tracks><track><soundObject type="Instance"><soundObjectReference soundObjectLibraryID="x"/></soundObject></track></tracks></audioLayerGroup></score></blueData>"#;
    for (entry, suffix) in [
        ("", "/soundObjectReference[1]/@soundObjectLibraryID"),
        (
            r#"<soundObjectLibrary><soundObject type="PolyObject" objRefId="x"/></soundObjectLibrary>"#,
            "/@type",
        ),
    ] {
        let input = xml.replace("<score>", &format!("{entry}<score>"));
        let report = ProjectDocument::default().load_xml(&input, "bad", "test");
        assert_eq!(report.ok, !entry.is_empty());
        if report.ok {
            assert_eq!(
                report.diagnostics.last().unwrap().issue.code,
                "TRACK-ELECTRON-PLACEMENT"
            );
            let canonical = saved(&input);
            assert_eq!(saved(&canonical), canonical);
        }
        assert_eq!(
            report.diagnostics.last().unwrap().issue.path,
            format!(
                "/blueData/score[1]/audioLayerGroup[1]/tracks[1]/track[1]/soundObject[1]{suffix}"
            )
        );
    }
}

#[test]
fn missing_track_targets_keep_nested_paths_through_frozen_and_poly_wrappers() {
    let xml = r#"<blueData><score><audioLayerGroup><tracks><track>
        <soundObject type="PolyObject">
          <soundLayer><soundObject type="GenericScore"/></soundLayer>
          <soundLayer><soundObject type="FrozenSoundObject">
            <soundObject type="Instance"><soundObjectReference soundObjectLibraryID="missing"/></soundObject>
          </soundObject></soundLayer>
        </soundObject>
    </track></tracks></audioLayerGroup></score></blueData>"#;
    let report = ProjectDocument::default().load_xml(xml, "bad", "test");
    assert!(!report.ok);
    assert_eq!(
        report.diagnostics.last().unwrap().issue.path,
        "/blueData/score[1]/audioLayerGroup[1]/tracks[1]/track[1]/soundObject[1]/soundLayer[2]/soundObject[1]/soundObject[1]/soundObjectReference[1]/@soundObjectLibraryID"
    );
}

fn legacy_track_volume(resolution: &str, value: &str) -> String {
    format!(
        r#"<blueData version="2.3.0">
  <mixer><enabled>true</enabled><channelListGroups><channelList association="g">
    <channel association="t"><name>Track</name><outChannel>Master</outChannel>
      <parameter name="Volume" label="dB" uniqueId="gain" min="-96" max="12"
                 value="0" enabled="true" {resolution}>
        <points><point time="0" value="-12"/><point time="2" value="{value}"/></points>
      </parameter>
    </channel>
  </channelList></channelListGroups><channel><name>Master</name></channel></mixer>
  <score><audioLayerGroup name="Mix" uniqueId="g"><audioLayers>
    <audioLayer name="Track" uniqueId="t" automationSelectedIndex="0">
      <parameterId>gain</parameterId>
    </audioLayer>
  </audioLayers></audioLayerGroup></score>
</blueData>"#
    )
}

#[test]
fn exact_legacy_track_points_survive_absolute_line_migration() {
    for (attributes, resolution, value) in [
        (r#"resolution="0.5""#, "0.5", "-3"),
        (r#"resolution="0.500004""#, "0.5", "-3.5"),
        (r#"resolution="2" bdresolution="0.250""#, "0.250", "-3.25"),
    ] {
        let xml = saved(&legacy_track_volume(attributes, value));
        assert_eq!(saved(&xml), xml);
        assert!(xml.contains("<parameterId>gain</parameterId>"));
        let parsed = roxmltree::Document::parse(&xml).unwrap();
        let parameter = parsed
            .descendants()
            .find(|n| n.attribute("uniqueId") == Some("gain"))
            .unwrap();
        assert_eq!(parameter.attribute("automationEnabled"), Some("true"));
        let line = parameter
            .children()
            .find(|n| n.has_tag_name("line"))
            .unwrap();
        assert_eq!(line.attribute("version"), Some("2"));
        for node in [parameter, line] {
            assert_eq!(node.attribute("bdresolution"), Some(resolution));
        }
        let points: Vec<_> = line
            .children()
            .filter(|n| n.has_tag_name("linePoint"))
            .map(|p| {
                (
                    p.attribute("x").unwrap(),
                    p.attribute("y").unwrap().parse::<f64>().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            points,
            [("0.0", -12.), ("2.0", value.parse::<f64>().unwrap())]
        );
    }
}

#[test]
fn lossy_legacy_track_points_reject_the_whole_replacement() {
    let mut doc = ProjectDocument::default();
    let fixture = |value| legacy_track_volume(r#"resolution="0.5""#, value);
    assert!(doc.load_xml(&fixture("-3"), "initial", "original").ok);
    let before = doc.project().unwrap().save_xml();
    let id = doc.document_id().to_owned();
    let revision = doc.revision();
    let history = doc.history_state();
    for value in ["-3.25", "-3.000000000000001", "-96.5", "12.5"] {
        let report = doc.load_xml(&fixture(value), "bad", "replacement");
        assert!(!report.ok, "{value}");
        let issue = &report.diagnostics.last().unwrap().issue;
        assert_eq!(
            issue.path,
            "/blueData/mixer[1]/channelListGroups[1]/channelList[1]/channel[1]/parameter[1]/points[1]/point[2]"
        );
        assert_eq!(doc.document_id(), id);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), history);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}
