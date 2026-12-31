use blue_data::project::{AudioClipEdit, ChangeKind, EditError, ProjectDocument, ProjectOperation};

const XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "test.blue", id);
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn relink(doc: &ProjectDocument, target: &str, duration_seconds: f64) -> ProjectOperation {
    ProjectOperation::AudioClip(doc.audio_clip_patch(
        target.into(),
        AudioClipEdit::Relink {
            path: "media/replacement.wav".into(),
            channels: 2,
            duration_seconds,
        },
    ))
}

#[test]
fn media_swap_keeps_the_selected_key_and_authored_pass_across_replay_and_reload() {
    let original = XML.replacen(
        "<numChannels>1</numChannels>",
        "<numChannels>1</numChannels><fileStart>0.5</fileStart><audioTiming version=\"1\" mode=\"original\" endSeconds=\"1\"/>",
        1,
    );
    let mut doc = load(&original, "first");
    let before = xml(&doc);
    let saved = doc.history_state();
    let clips = &doc.keyed_score_timeline()[0].layers[0].clips;
    let target = clips[0].key.to_opaque_id();
    let stale = relink(&doc, &target, 1.25);

    assert_eq!(
        doc.submit(relink(&doc, &target, 0.75)).unwrap_err(),
        EditError::AudioClipMediaTooShort
    );
    assert_eq!(doc.revision(), 0);
    assert_eq!(xml(&doc), before);

    let edit = doc.submit(stale.clone()).unwrap().unwrap();
    assert_eq!(
        edit.kind,
        ChangeKind::AudioClipMedia {
            previous: "mono.wav".into(),
            current: "media/replacement.wav".into(),
        }
    );
    assert_ne!(doc.history_state(), saved);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let after = xml(&doc);
    assert!(after.contains("<audioFile>media/replacement.wav</audioFile>"));
    let saved_xml = roxmltree::Document::parse(&after).unwrap();
    let saved_clip = saved_xml
        .descendants()
        .find(|node| node.has_tag_name("audioClip"))
        .unwrap();
    let field = |name| {
        saved_clip
            .children()
            .find(|node| node.has_tag_name(name))
            .and_then(|node| node.text())
    };
    assert_eq!(field("numChannels"), Some("2"));
    assert_eq!(field("audioDuration"), Some("1.25"));
    let changed = &doc.keyed_score_timeline()[0].layers[0].clips;
    assert_eq!(changed[0].key, clips[0].key);
    assert_eq!(changed[0].slot, clips[0].slot);
    assert_eq!(changed[0].start_beat, clips[0].start_beat);
    assert_eq!(changed[0].duration_beats, clips[0].duration_beats);
    assert_eq!(changed[0].media.source_start_seconds, 0.5);
    assert_eq!(changed[0].media.source_end_seconds, Some(1.));
    assert_eq!(changed[1], clips[1]);
    assert_eq!(xml(&load(&after, "reopened")), after);

    assert!(doc.submit(relink(&doc, &target, 1.25)).unwrap().is_none());
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(
        redo.kind,
        ChangeKind::AudioClipMedia {
            previous: "media/replacement.wav".into(),
            current: "mono.wav".into(),
        }
    );
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), before);
    assert_eq!(doc.revision(), 2);
    assert_eq!(
        doc.submit(relink(&doc, &target, 0.5)).unwrap_err(),
        EditError::AudioClipMediaTooShort
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.revision(), 3);
    assert_eq!(xml(&doc), after);
}
