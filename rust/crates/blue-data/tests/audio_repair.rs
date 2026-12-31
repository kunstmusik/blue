use blue_data::project::{
    AudioRepairReplacement, ChangeKind, EditError, HostReply, HostRequest, ProjectDocument,
    ProjectOperation,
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

#[test]
fn phase169_repairs_frozen_sources_and_shared_definitions_without_rekeying() {
    const PLACE: &str = include_str!("../../../fixtures/sine.blue");
    let xml = PLACE
        .replacen(
            "</soundLayer>",
            r#"<soundObject type="FrozenSoundObject"><name>Frozen study</name>
            <subjectiveDuration>1</subjectiveDuration><numChannels>2</numChannels><frozenWaveFileName>freeze0.wav</frozenWaveFileName>
            <soundObject type="AudioFile"><subjectiveDuration>1</subjectiveDuration><soundFileName>thaw.wav</soundFileName></soundObject>
            </soundObject>
            <soundObject type="Instance"><subjectiveDuration>1</subjectiveDuration><soundObjectReference soundObjectLibraryID="0"/></soundObject>
            </soundLayer>"#,
            1,
        )
        .replacen(
            "<score>",
            r#"<soundObjectLibrary>
            <soundObject type="AudioFile"><name>Shared recording</name>
            <subjectiveDuration>1</subjectiveDuration><soundFileName>library.wav</soundFileName></soundObject>
            </soundObjectLibrary><score>"#,
            1,
        );
    let mut doc = load(&xml);
    assert_eq!(
        doc.repairable_audio_paths(),
        ["freeze0.wav", "thaw.wav", "library.wav"]
    );
    let before = save(&doc);
    let id = doc.project_sound_objects()[0].id.clone();
    let linked = doc.project_sound_objects()[0].linked_instance_count;
    assert_eq!(linked, 1);
    let mut mono = replacement("freeze0.wav", 2.);
    mono.channels = 1;
    let invalid = repair(&doc, vec![replacement("library.wav", 2.), mono]);
    assert_eq!(
        doc.submit(invalid).unwrap_err(),
        EditError::FrozenMediaChannels
    );
    assert_eq!(save(&doc), before);
    assert_eq!(doc.revision(), 0);

    let mut frozen = replacement("freeze0.wav", 2.);
    frozen.replacement_path = "media/frozen.wav".into();
    let mut private = replacement("thaw.wav", 2.);
    private.replacement_path = "media/thaw.wav".into();
    let valid = repair(&doc, vec![frozen, private, replacement("library.wav", 2.)]);
    let changed = doc.submit(valid).unwrap().unwrap();
    assert_eq!(changed.kind, ChangeKind::AudioAssetsRelinked);
    let post = save(&doc);
    let reopened = load(&post);
    assert_eq!(save(&reopened), post);
    assert_eq!(
        reopened.repairable_audio_paths(),
        [
            "media/frozen.wav",
            "media/thaw.wav",
            "media/replacement.wav"
        ]
    );
    assert_eq!(reopened.project_sound_objects()[0].id, id);
    assert_eq!(
        reopened.project_sound_objects()[0].linked_instance_count,
        linked
    );
    assert!(post.contains("<numChannels>2</numChannels>"));
    let verify_generation = |doc: &ProjectDocument, active_path: &str, absent: &str| {
        for disk in [false, true] {
            let csd = doc
                .compile_with_host(disk, &mut |request| {
                    let HostRequest::Audio { path } = request else {
                        panic!("unexpected request: {request:?}");
                    };
                    assert!(
                        path == active_path || path == "media/replacement.wav",
                        "{path}"
                    );
                    Ok(HostReply::Audio {
                        path,
                        channels: 2,
                        sample_rate: 48_000,
                        frames: 96_000,
                    })
                })
                .unwrap();
            assert!(csd.contains(active_path));
            assert!(csd.contains("media/replacement.wav"));
            assert!(!csd.contains(absent));
        }
    };
    verify_generation(&reopened, "media/frozen.wav", "media/thaw.wav");
    let mut unfrozen = reopened;
    let key = unfrozen.keyed_score_timeline()[0].layers[0].objects[1]
        .key
        .to_opaque_id();
    assert_eq!(
        unfrozen
            .submit(unfrozen.unfreeze_operation(key))
            .unwrap_err(),
        EditError::FreezeOriginal
    );
    let redo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), post);
}

#[test]
fn pattern_rows_repair_frozen_output_and_retained_original_together() {
    let xml = XML.replace(
        "  </score>",
        r#"
      <patternsLayerGroup name="Beats"><patternLayers>
        <patternLayer name="Frozen"><soundObject type="FrozenSoundObject">
          <subjectiveDuration>1</subjectiveDuration><numChannels>2</numChannels>
          <frozenWaveFileName>pattern.wav</frozenWaveFileName>
          <soundObject type="AudioFile"><subjectiveDuration>1</subjectiveDuration>
          <soundFileName>inside.wav</soundFileName></soundObject>
        </soundObject><patternData>1</patternData></patternLayer>
      </patternLayers></patternsLayerGroup></score>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    assert!(
        doc.repairable_audio_paths()
            .ends_with(&["pattern.wav".into(), "inside.wav".into()])
    );
    let op = repair(
        &doc,
        vec![
            replacement("pattern.wav", 2.),
            replacement("inside.wav", 2.),
        ],
    );
    let changed = doc.submit(op).unwrap().unwrap();
    let after = save(&doc);
    assert_eq!(after.matches("media/replacement.wav").count(), 2);
    assert_eq!(save(&load(&after)), after);
    let undone = doc.replay(&changed.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn live_audio_repair_includes_disabled_and_nested_cells_and_shares_score_paths() {
    let xml = source().replace(
        "</blueData>",
        r#"<liveData><liveObjectBins columns="1" rows="2"><bin>
          <liveObject uniqueId="off"><enabled>false</enabled>
            <soundObject type="blue.soundObject.AudioFile"><name>Take</name>
              <soundFileName>live.wav</soundFileName><csoundPostCode>outs aChannel1, aChannel1</csoundPostCode>
            </soundObject>
          </liveObject>
          <liveObject uniqueId="on"><enabled>true</enabled>
            <soundObject type="blue.soundObject.PolyObject"><soundLayer muted="true">
              <soundObject type="blue.soundObject.AudioFile"><soundFileName>mono.wav</soundFileName></soundObject>
            </soundLayer></soundObject>
          </liveObject>
        </bin></liveObjectBins></liveData></blueData>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let clean = doc.history_state();
    let cells = doc.blue_live().unwrap().cells;
    assert_eq!(
        doc.repairable_audio_paths(),
        ["mono.wav", "stereo.wav", "later.wav", "live.wav"]
    );
    let operation = repair(
        &doc,
        vec![replacement("live.wav", 2.), replacement("mono.wav", 2.)],
    );
    let change = doc.submit(operation).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::AudioAssetsRelinked);
    let after = save(&doc);
    assert_ne!(doc.history_state(), clean);
    assert_eq!(doc.blue_live().unwrap().cells, cells);
    // The canonical writer puts Live before the Score and Clips. Two Live
    // references and five other owners share the same replacement path.
    let (_, tail) = after.split_once("<liveData>").unwrap();
    let (live, _) = tail.split_once("</liveData>").unwrap();
    assert_eq!(after.matches(">media/replacement.wav<").count(), 7);
    assert!(!after.contains(">live.wav<"));
    assert_eq!(
        doc.repairable_audio_paths(),
        ["media/replacement.wav", "stereo.wav", "later.wav"]
    );
    assert_eq!(live.matches(">media/replacement.wav<").count(), 2);
    assert!(live.contains("outs aChannel1, aChannel1"));
    assert!(!after.contains(">mono.wav<"));
    assert_eq!(save(&load(&after)), after);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.history_state(), clean);
    let invalid = repair(
        &doc,
        vec![replacement("live.wav", 2.), replacement("missing.wav", 2.)],
    );
    assert_eq!(
        doc.submit(invalid).unwrap_err(),
        EditError::InvalidAudioRepair
    );
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), after);
}
