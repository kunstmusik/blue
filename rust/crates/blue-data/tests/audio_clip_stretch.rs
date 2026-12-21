use blue_data::project::{
    AudioClipEdit, AudioClipSpeedMode, EditError, ProjectDocument, ProjectOperation,
};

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

#[test]
fn calibrated_duration_changes_preserve_source_and_replay_the_same_placement() {
    let input = XML.replacen(
        "<numChannels>1</numChannels>",
        "<numChannels>1</numChannels><fileStart>0.25</fileStart><audioTiming version=\"1\" mode=\"original\" endSeconds=\"0.75\"/>",
        1,
    );
    let mut doc = load(&input, "first");
    let original = xml(&doc);
    let saved = doc.history_state();
    let clip = doc.keyed_score_timeline()[0].layers[0].clips[0].clone();
    let key = clip.key.to_opaque_id();
    let edit = |doc: &mut ProjectDocument, op| {
        doc.submit(ProjectOperation::AudioClip(
            doc.audio_clip_patch(key.clone(), op),
        ))
    };

    // Electron calibrates an unmarked bounded excerpt to the displayed
    // project beats on first switching from Original to Re-Pitch.
    let mut automatic = doc.clone();
    let change = edit(
        &mut automatic,
        AudioClipEdit::SetSpeedMode {
            mode: AudioClipSpeedMode::Repitch,
        },
    )
    .unwrap()
    .unwrap();
    let calibrated = &automatic.keyed_score_timeline()[0].layers[0].clips[0];
    assert_eq!(calibrated.duration_beats, clip.duration_beats);
    assert_eq!(calibrated.media.source_bpm, Some(120.));
    assert_eq!(calibrated.media.speed_mode, AudioClipSpeedMode::Repitch);
    automatic.replay(&change.inverse).unwrap();
    assert_eq!(xml(&automatic), original);
    assert_eq!(
        edit(&mut doc, AudioClipEdit::FitToBeats { beats: 0. }).unwrap_err(),
        EditError::InvalidAudioClipSpeed
    );
    assert_eq!(doc.revision(), 0);
    assert_eq!(doc.history_state(), saved);
    let fit = edit(&mut doc, AudioClipEdit::FitToBeats { beats: 4. })
        .unwrap()
        .unwrap();
    let changed = &doc.keyed_score_timeline()[0].layers[0].clips[0];
    assert_eq!(changed.key, clip.key);
    assert_eq!(changed.slot, clip.slot);
    assert_eq!(changed.start_beat, Some(2.));
    assert_eq!(changed.duration_beats, Some(4.));
    assert_eq!(changed.media.speed_mode, AudioClipSpeedMode::Sync);
    assert_eq!(changed.media.source_bpm, Some(480.));
    assert_eq!(changed.media.source_start_seconds, 0.25);
    assert_eq!(changed.media.source_end_seconds, Some(0.75));
    assert_eq!(
        changed.media.source_ranges(0.25..0.5, 0.5..1., 4.),
        [Some(0.375..0.5), None],
    );
    let fitted = xml(&doc);
    assert_eq!(xml(&load(&fitted, "reopened")), fitted);

    let undo_fit = doc.replay(&fit.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), original);
    assert!(
        edit(
            &mut doc,
            AudioClipEdit::SetSpeedMode {
                mode: AudioClipSpeedMode::Original
            }
        )
        .unwrap()
        .is_none()
    );
    doc.replay(&undo_fit.inverse).unwrap();
    assert_eq!(xml(&doc), fitted);

    edit(
        &mut doc,
        AudioClipEdit::SetSpeedMode {
            mode: AudioClipSpeedMode::Repitch,
        },
    )
    .unwrap()
    .unwrap();
    let repitched = xml(&doc);
    assert!(repitched.contains("mode=\"repitch\""));
    assert_eq!(xml(&load(&repitched, "repitched")), repitched);
    edit(&mut doc, AudioClipEdit::FitToBeats { beats: 6. })
        .unwrap()
        .unwrap();
    let resized = &doc.keyed_score_timeline()[0].layers[0].clips[0];
    assert_eq!(resized.duration_beats, Some(6.));
    assert_eq!(resized.media.speed_mode, AudioClipSpeedMode::Repitch);
    assert_eq!(resized.media.source_start_seconds, 0.25);
    assert_eq!(resized.media.source_end_seconds, Some(0.75));

    edit(
        &mut doc,
        AudioClipEdit::SetSpeedMode {
            mode: AudioClipSpeedMode::Original,
        },
    )
    .unwrap()
    .unwrap();
    let restored = &doc.keyed_score_timeline()[0].layers[0].clips[0];
    assert_eq!(restored.duration_beats, Some(1.));
    assert_eq!(restored.media.source_bpm, Some(720.));
    assert_eq!(restored.media.source_end_seconds, Some(0.75));
}

#[test]
fn refitting_the_displayed_duration_preserves_calibration_and_history() {
    let input = XML
        .replacen(
            "<numChannels>1</numChannels>",
            "<numChannels>1</numChannels><audioTiming version=\"1\" mode=\"original\" endSeconds=\"1.059\"/>",
            1,
        )
        .replacen("<totalSeconds>0.5</totalSeconds>", "<totalSeconds>1.059</totalSeconds>", 1);
    let mut doc = load(&input, "rounded-fit");
    let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    let fit = |doc: &mut ProjectDocument, beats| {
        doc.submit(ProjectOperation::AudioClip(doc.audio_clip_patch(
            key.clone(),
            AudioClipEdit::FitToBeats { beats },
        )))
    };

    assert!(fit(&mut doc, 4.0).unwrap().is_some());
    let duration = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .duration_beats
        .unwrap();
    assert_eq!(duration, 4.0_f64.next_up());
    let fitted = xml(&doc);
    let revision = doc.revision();
    let history = doc.history_state();
    for beats in [duration, 4.0] {
        assert!(fit(&mut doc, beats).unwrap().is_none());
    }
    for beats in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert_eq!(
            fit(&mut doc, beats).unwrap_err(),
            EditError::InvalidAudioClipSpeed
        );
    }
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), history);
    assert_eq!(xml(&doc), fitted);
    assert!(
        fit(&mut doc, f64::from_bits(duration.to_bits() + 5))
            .unwrap()
            .is_some()
    );
}
