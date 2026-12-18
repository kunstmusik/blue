use blue_data::project::{ProjectDocument, ProjectEdit};
const XML: &str = include_str!("targets.blue");

#[test]
fn nested_targets_are_document_local() {
    let mut doc = ProjectDocument::default();
    assert!(doc.score_timeline().is_empty());
    assert!(doc.load_xml(XML, "targets.blue", "shared").ok);
    let groups = doc.score_timeline();
    let objects = &groups[0].layers[0].objects;
    let inner = &objects[1].layers[0].objects[0];
    assert_eq!(objects[1].start_beat, 2.);
    assert_eq!(inner.start_beat, 0.);
    assert_eq!(objects[0].name, inner.name);
    assert_eq!(objects[1].target, None);
    let targets = doc.score_targets();
    assert_eq!(objects[0].target.as_ref(), Some(&targets[0].id));
    assert_eq!(inner.target.as_ref(), Some(&targets[1].id));
    let patch = doc.patch(
        inner.target.clone(),
        ProjectEdit {
            instrument: None,
            title: None,
            score_text: Some("changed".into()),
        },
    );
    doc.apply_patch(patch).unwrap();
    assert_eq!(doc.score_timeline(), groups);
    assert_eq!(doc.score_targets()[0], targets[0]);
    let saved = doc.project().unwrap().save_xml();
    assert!(doc.load_xml(&saved, "saved.blue", "shared").ok);
    let reloaded = doc.score_timeline();
    let target = &reloaded[0].layers[0].objects[1].layers[0].objects[0].target;
    assert_ne!(target, &inner.target);
    assert_eq!(target.as_ref(), Some(&doc.score_targets()[1].id));
    assert_eq!(doc.score_targets()[1].text, "changed");
}

#[test]
fn tracks_and_pattern_sources_preserve_authored_rows() {
    let xml = XML.replace(
        "  </score>",
        r#"
    <trackLayerGroup uniqueId="tracks" name="Tracks"><tracks>
      <track name="Empty" uniqueId="empty" muted="true"/>
      <track uniqueId="mixed" solo="true">
        <soundObject type="blue.soundObject.Comment"/>
        <audioClip><audioFile>media/room.wav</audioFile><duration>1</duration></audioClip>
        <soundObject type="blue.soundObject.GenericScore">
          <startTime type="FRAME"><frameNumber>88200</frameNumber></startTime>
          <subjectiveDuration type="SECONDS"><totalSeconds>1.5</totalSeconds></subjectiveDuration>
          <backgroundColor>-1234</backgroundColor>
        </soundObject>
      </track>
    </tracks></trackLayerGroup>
    <patternsLayerGroup name="Patterns"><patternLayers>
      <patternLayer name="Pulse" muted="true">
        <soundObject type="blue.soundObject.GenericScore"><startTime>3</startTime></soundObject>
        <patternData>10101</patternData>
      </patternLayer>
    </patternLayers></patternsLayerGroup>
    </score>"#,
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "mixed.blue", "mixed");
    assert!(report.ok, "{report:?}");
    let groups = doc.score_timeline();
    assert_eq!(
        groups.iter().map(|g| g.kind).collect::<Vec<_>>(),
        ["poly", "tracks", "patterns"]
    );
    let tracks = &groups[1].layers;
    assert!(tracks[0].muted && tracks[0].objects.is_empty());
    assert!(tracks[1].solo);
    assert_eq!(tracks[1].audio_clip_count, 1);
    let objects = &tracks[1].objects;
    assert_eq!(objects.len(), 2);
    assert_eq!(objects[0].kind, "blue.soundObject.Comment");
    assert_eq!(objects[0].target, None);
    let score = &objects[1];
    assert_eq!(
        (score.start_beat, score.duration_beats, score.color),
        (2., 1.5, -1234)
    );
    let targets = doc.score_targets();
    assert_eq!(score.target.as_ref(), Some(&targets[2].id));
    let row = &groups[2].layers[0];
    assert!(row.muted);
    assert_eq!(row.name, "Pulse");
    assert_eq!(row.objects.len(), 1);
    assert_eq!(row.objects[0].start_beat, 3.);
    assert_eq!(row.objects[0].target.as_ref(), Some(&targets[3].id));
}

#[test]
fn score_end_includes_audio_and_triggered_patterns_only() {
    let audio = r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="clip">
        <audioClip><audioFile>example.wav</audioFile><startTime>10</startTime><duration>2</duration></audioClip>
    </track></tracks></trackLayerGroup>"#;
    let pattern = r#"<patternsLayerGroup><patternBeatsLength>4</patternBeatsLength><patternLayers>
        <patternLayer><soundObject type="blue.soundObject.GenericScore">
            <startTime>52</startTime><subjectiveDuration>1</subjectiveDuration>
        </soundObject><patternData>10001</patternData></patternLayer>
    </patternLayers></patternsLayerGroup>"#;
    for (extra, end) in [
        (audio.to_owned(), 12.),
        (pattern.replace("10001", "00000"), 4.),
        (format!("{audio}{pattern}"), 17.),
    ] {
        let mut doc = ProjectDocument::default();
        let xml = XML.replace("  </score>", &format!("{extra}</score>"));
        let report = doc.load_xml(&xml, "end.blue", "end");
        assert!(report.ok, "{report:?}");
        let t = doc.transport().unwrap();
        assert_eq!(t.score_end, end);
        assert_eq!(t.next_marker(), Some(end));
    }
}
