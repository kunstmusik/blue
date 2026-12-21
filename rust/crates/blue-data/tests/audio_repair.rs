use blue_data::project::{
    AudioRepairReplacement, ChangeKind, EditError, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "repair.blue", "repair");
    assert!(report.ok, "{report:?}");
    doc
}

fn source() -> String {
    XML.replace(
        "    <trackLayerGroup",
        r#"<soundObject type="blue.soundObject.PolyObject">
          <soundLayer><soundObject type="blue.soundObject.PolyObject">
            <soundLayer><soundObject type="blue.soundObject.AudioFile">
              <name>Legacy file</name><soundFileName>mono.wav</soundFileName>
            </soundObject></soundLayer>
          </soundObject></soundLayer>
        </soundObject>
        <trackLayerGroup"#,
    )
    .replacen(
        "<numChannels>1</numChannels>",
        r#"<numChannels>1</numChannels><fileStart>0.25</fileStart><audioTiming version="1" mode="original" endSeconds="0.75"/>"#,
        1,
    )
    .replacen(
        "<track name=\"Mono\" uniqueId=\"mono-track\">",
        r#"<track name="Mono" uniqueId="mono-track">
            <soundObject type="blue.soundObject.PolyObject"><soundLayer>
              <soundObject type="blue.soundObject.AudioFile">
                <soundFileName>mono.wav</soundFileName>
              </soundObject>
            </soundLayer></soundObject>"#,
        1,
    )
    .replace(
        "</blueData>",
        r##"<clips version="1"><scene id="scene" name="Scene" color="#abcdef">
          <clip id="first" groupId="track-audio" trackId="mono-track" mode="oneShot">
            <audioClip><name>Clip</name><audioFile>mono.wav</audioFile><duration>1</duration></audioClip>
          </clip>
          <clip id="second" groupId="track-audio" trackId="stereo-track" mode="oneShot">
            <audioClip><name>Later</name><audioFile>later.wav</audioFile><duration>1</duration></audioClip>
          </clip>
        </scene></clips></blueData>"##,
    )
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn replacement(original: &str, duration: f64) -> AudioRepairReplacement {
    AudioRepairReplacement {
        original_path: original.into(),
        replacement_path: "media/replacement.wav".into(),
        channels: 2,
        duration_seconds: duration,
    }
}

fn repair(doc: &ProjectDocument, replacements: Vec<AudioRepairReplacement>) -> ProjectOperation {
    ProjectOperation::AudioRepair(doc.audio_repair_patch(replacements))
}

#[test]
fn repair_applies_selected_paths_once_and_restores_exact_graph_and_keys() {
    let mut doc = load(&source());
    assert_eq!(
        doc.repairable_audio_paths(),
        ["mono.wav", "stereo.wav", "later.wav"]
    );
    let before = save(&doc);
    let clean = doc.history_state();
    let timeline = doc.keyed_score_timeline();
    let initial_clips = serde_json::to_value(doc.clips_snapshot().unwrap().scenes).unwrap();
    let stale = repair(&doc, vec![replacement("mono.wav", 2.)]);
    let operation = repair(
        &doc,
        vec![replacement("mono.wav", 2.), replacement("stereo.wav", 2.)],
    );
    let change = doc.submit(operation).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::AudioAssetsRelinked);
    assert!(change.inverse.live_edit().is_none());
    assert_eq!(
        doc.repairable_audio_paths(),
        ["media/replacement.wav", "later.wav"]
    );
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let saved = save(&doc);
    assert_eq!(saved.matches(">media/replacement.wav<").count(), 6);
    assert_eq!(save(&load(&saved)), saved);
    let changed = doc.keyed_score_timeline();
    for (before, after) in timeline[1].layers.iter().zip(&changed[1].layers) {
        for (before, after) in before.clips.iter().zip(&after.clips) {
            assert_eq!(after.key, before.key);
            assert_eq!(after.slot, before.slot);
            assert_eq!(after.start_beat, before.start_beat);
            assert_eq!(after.duration_beats, before.duration_beats);
            assert_eq!(
                after.media.source_start_seconds,
                before.media.source_start_seconds
            );
            assert_eq!(
                after.media.source_end_seconds,
                before.media.source_end_seconds
            );
        }
    }
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(
        serde_json::to_value(doc.clips_snapshot().unwrap().scenes).unwrap(),
        initial_clips
    );
    assert_eq!(doc.keyed_score_timeline(), timeline);
    assert_eq!(doc.history_state(), clean);
    assert_eq!(doc.revision(), 2);

    for (edits, error) in [
        (
            vec![replacement("later.wav", 2.), replacement("mono.wav", 0.5)],
            EditError::AudioClipMediaTooShort,
        ),
        (
            vec![
                replacement("later.wav", 2.),
                replacement("not-in-project.wav", 2.),
            ],
            EditError::InvalidAudioRepair,
        ),
        (
            vec![replacement("mono.wav", 2.), replacement("mono.wav", 2.)],
            EditError::InvalidAudioRepair,
        ),
    ] {
        assert_eq!(doc.submit(repair(&doc, edits)).unwrap_err(), error);
        assert_eq!(doc.revision(), 2);
        assert_eq!(save(&doc), before);
        assert_eq!(doc.history_state(), clean);
    }
    assert!(doc.submit(repair(&doc, vec![])).unwrap().is_none());
    let reapplied = doc.replay(&redo.inverse).unwrap();
    assert_eq!(reapplied.kind, ChangeKind::AudioAssetsRelinked);
    assert_eq!(save(&doc), saved);
    assert_eq!(doc.keyed_score_timeline(), changed);
}
