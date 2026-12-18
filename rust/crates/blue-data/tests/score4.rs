//! Shared identity, nested score edits and generation failures.
use blue_data::project::{ProjectDocument, ProjectEdit};

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");
fn load(xml: &str) -> ProjectDocument {
    let mut d = ProjectDocument::default();
    let report = d.load_xml(xml, "score.blue", "score");
    assert!(report.ok, "{:?}", report.diagnostics);
    d
}

#[test]
fn nested_edit_undo_and_redo_keep_unrelated_layers() {
    let xml = SINE
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer>
            <soundObject type="blue.soundObject.PolyObject"><soundLayer>"#,
        )
        .replace(
            "</soundLayer>",
            r#"</soundLayer></soundObject></soundLayer>
            <soundLayer muted="true">
              <soundObject type="blue.soundObject.GenericScore">
                <score>i1 0 2 777</score>
              </soundObject>
            </soundLayer>"#,
        );
    let mut d = load(&xml);
    let before = d.project().unwrap().save_xml();
    let undo = d
        .edit(ProjectEdit {
            score_text: Some("i1 0 2 220".into()),
            ..Default::default()
        })
        .unwrap();
    let after = d.project().unwrap().save_xml();
    assert!(after.contains("i1 0 2 777"));
    let csd = d.to_csd().unwrap();
    assert!(csd.contains("i1\t0.0\t4\t220"));
    assert!(!csd.contains("\t777"));
    let redo = d.edit(undo).unwrap();
    assert_eq!(d.project().unwrap().save_xml(), before);
    d.edit(redo).unwrap();
    assert_eq!(d.project().unwrap().save_xml(), after);
}

#[test]
fn missing_edit_target_leaves_title_unchanged() {
    let xml = SINE
        .replace("blue.soundObject.GenericScore", "blue.soundObject.Comment")
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<commentText>keep</commentText>",
        );
    let mut d = load(&xml);
    let before = d.project().unwrap().save_xml();
    assert!(
        d.edit(ProjectEdit {
            instrument: None,
            title: Some("new".into()),
            score_text: Some(String::new())
        })
        .is_err()
    );
    assert_eq!(d.project().unwrap().save_xml(), before);
}

#[test]
fn missing_audio_in_both_profiles_keeps_source() {
    let file = r#"<soundObject type="blue.soundObject.AudioFile">
        <soundFileName>media/room.wav</soundFileName>
    </soundObject></soundLayer>"#;
    let clip = r#"<trackLayerGroup uniqueId="group"><tracks><track uniqueId="track">
        <audioClip><audioFile>media/room.wav</audioFile><duration>1</duration></audioClip>
    </track></tracks></trackLayerGroup></score>"#;
    for xml in [
        SINE.replace("</soundLayer>", file),
        SINE.replace("  </score>", clip),
    ] {
        let doc = load(&xml);
        let before = doc.project().unwrap().save_xml();
        for err in [doc.to_csd().unwrap_err(), doc.to_disk_csd().unwrap_err()] {
            assert!(err.path.starts_with("/blueData/score/"));
            assert!(err.message.contains("media/room.wav"));
        }
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn invalid_library_graph_replacement_is_atomic() {
    let mut d = load(SINE);
    let before = d.project().unwrap().save_xml();
    for id in ["absent", "self"] {
        let library = format!(
            r#"<soundObjectLibrary>
            <soundObject type="blue.soundObject.Instance" objRefId="self">
              <soundObjectReference soundObjectLibraryID="{id}"/>
            </soundObject>
        </soundObjectLibrary><score>"#
        );
        let xml = SINE.replacen("<score>", &library, 1);
        assert!(!d.load_xml(&xml, "invalid", "root").ok);
        assert_eq!(d.project().unwrap().save_xml(), before);
    }
}

#[test]
fn bounded_generation_rejects_zero_step() {
    let xml = SINE.replace("</soundLayer>",r#"<soundObject type="blue.soundObject.JMask"><field>
        <parameter><generator type="blue.soundObject.jmask.Constant"/></parameter>
        <parameter><generator type="blue.soundObject.jmask.Constant"><value>0</value></generator></parameter>
        <parameter><generator type="blue.soundObject.jmask.Constant"/></parameter>
    </field></soundObject></soundLayer>"#);
    let d = load(&xml);
    assert!(d.to_csd().unwrap_err().message.contains("positive"));
}

#[test]
fn script_sources_are_inert_and_recoverable() {
    for (kind, key) in [
        ("PythonObject", "pythonCode"),
        ("JavaScriptObject", "javaScriptCode"),
        ("ClojureObject", "clojureCode"),
        ("External", "text"),
    ] {
        let xml = SINE.replace(
            "</soundLayer>",
            &format!(
                r#"<soundObject type="blue.soundObject.{kind}">
                <{key}>  score = "test"  </{key}>
            </soundObject></soundLayer>"#,
            ),
        );
        let doc = load(&xml);
        let before = doc.project().unwrap().save_xml();
        assert!(before.contains("  score = \"test\"  "));
        for error in [doc.to_csd().unwrap_err(), doc.to_disk_csd().unwrap_err()] {
            assert!(error.message.contains(kind));
            assert!(error.message.contains("runtime"));
        }
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn track_audio_uses_project_rate_and_only_demands_assets_in_window() {
    let xml = SINE
        .replace("<sampleRate>44100", "<sampleRate>48000")
        .replace(
            "  </score>",
            r#"
        <trackLayerGroup uniqueId="timeline"><tracks>
          <track uniqueId="soundscape"><audioClip>
            <audioFile>media/room.wav</audioFile>
            <startTime type="FRAME"><frameNumber>96000</frameNumber></startTime>
            <subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>
          </audioClip></track>
        </tracks></trackLayerGroup>
      </score>"#,
        );
    let bounded = |start, end| {
        load(&xml.replace("</blueData>",&format!(
        "<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>"
    )))
    };
    assert!(bounded(0., 2.).to_csd().is_ok());
    assert!(bounded(3., 4.).to_csd().is_ok());
    let missing = bounded(2., 2.1).to_csd().unwrap_err();
    assert!(missing.message.contains("soundscape"));
    assert!(missing.message.contains("media/room.wav"));
}

#[test]
fn typed_placement_survives_render_and_reload() {
    let xml = SINE.replace(
        "</soundLayer>",
        r#"
        <soundObject type="blue.soundObject.GenericScore">
          <startTime type="BBT"><bar>2</bar><beat>1</beat><ticks>480</ticks></startTime>
          <subjectiveDuration type="FRAME"><frameCount>22050</frameCount></subjectiveDuration>
          <score>i1 0 1 330 0.3</score>
        </soundObject>
        </soundLayer>"#,
    );
    let doc = load(&xml);
    let before = doc.project().unwrap().save_xml();
    assert!(before.contains(r#"<startTime type="BBT">"#));
    assert!(before.contains(r#"<subjectiveDuration type="FRAME">"#));
    let csd = doc.to_disk_csd().unwrap();
    assert!(csd.contains("i1\t4.5\t0.5\t330\t0.3"));
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert_eq!(load(&before).to_disk_csd().unwrap(), csd);
}
