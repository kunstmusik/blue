use blue_data::project::{
    ChangeKind, ClipLibrarySource, ClipMode, ClipsCellContent, ClipsEdit, ClipsExpected,
    ClipsPlacementRequest, ClipsSlot, EditError, ProjectChange, ProjectDocument, ProjectOperation,
    SelectionChange,
};

const SCORE: &str = r#"<blueData><score>
<timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>
<trackLayerGroup name="Group" uniqueId="group"><tracks>
  <track name="Music" uniqueId="music"/>
  <track name="Media" uniqueId="media"/>
</tracks></trackLayerGroup>
</score></blueData>"#;

const SOUND: &str = r#"<soundObject type="blue.soundObject.GenericScore">
  <name>Phrase</name><startTime>2</startTime><subjectiveDuration>1</subjectiveDuration>
  <score>i1 0 1 440</score>
</soundObject>"#;

const AUDIO: &str = r#"<audioClip><name>Media</name><audioFile>../assets/test.wav</audioFile>
  <numChannels>2</numChannels><audioDuration>3</audioDuration><fileStart>0.25</fileStart>
  <startTime>1</startTime><duration>1</duration><looping>true</looping>
</audioClip>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "clips-transfer.blue", "transfer");
    assert!(report.ok, "{report:?}");
    document
}

fn canonical(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn command(document: &mut ProjectDocument, edit: ClipsEdit) -> ProjectChange {
    let patch = document.clips_patch(edit);
    document
        .submit(ProjectOperation::Clips(patch))
        .unwrap()
        .unwrap()
}

fn scene(document: &mut ProjectDocument) -> String {
    command(document, ClipsEdit::CreateScene {});
    document
        .clips_snapshot()
        .unwrap()
        .scenes
        .last()
        .unwrap()
        .id
        .clone()
}

fn slot(scene: &str, track: &str) -> ClipsSlot {
    ClipsSlot {
        scene_id: scene.into(),
        group_id: "group".into(),
        track_id: track.into(),
    }
}

fn clip_id(document: &ProjectDocument, slot: &ClipsSlot) -> String {
    let view = document.clips_snapshot().unwrap();
    let scene = view
        .scenes
        .iter()
        .find(|scene| scene.id == slot.scene_id)
        .unwrap();
    let cell = scene
        .cells
        .iter()
        .find(|cell| cell.track_id == slot.track_id)
        .unwrap();
    let ClipsCellContent::Clip { id, .. } = &cell.content else {
        panic!("expected clip")
    };
    id.clone()
}

fn paste(document: &mut ProjectDocument, slot: ClipsSlot, xml: &str) -> ProjectChange {
    command(
        document,
        ClipsEdit::PasteLibraryClip {
            slot,
            expected: ClipsExpected::Keep,
            source: ClipLibrarySource::Xml { xml: xml.into() },
        },
    )
}

fn request(
    scene_id: String,
    start_beat: f64,
    duration_beats: Option<f64>,
) -> ClipsPlacementRequest {
    ClipsPlacementRequest {
        scene_id,
        clip_id: None,
        start_beat,
        duration_beats,
    }
}

#[test]
fn imports_detached_objects_and_preserves_intentional_linked_definitions() {
    let source = SCORE.replace(
        "<score>",
        &format!(
            "<soundObjectLibrary>{}</soundObjectLibrary><score>",
            SOUND.replace("type=", "objRefId=\"7\" type=")
        ),
    );
    let mut document = load(&source);
    let definition = document.project_sound_objects()[0].id.clone();
    let row = scene(&mut document);
    let linked = slot(&row, "music");
    let copied = slot(&row, "media");
    command(
        &mut document,
        ClipsEdit::PasteLibraryClip {
            slot: linked.clone(),
            expected: ClipsExpected::Keep,
            source: ClipLibrarySource::ProjectDefinition {
                definition_id: definition.clone(),
                linked: true,
            },
        },
    );
    command(
        &mut document,
        ClipsEdit::PasteLibraryClip {
            slot: copied.clone(),
            expected: ClipsExpected::Keep,
            source: ClipLibrarySource::ProjectDefinition {
                definition_id: definition.clone(),
                linked: false,
            },
        },
    );
    assert_eq!(document.project_sound_objects().len(), 1);
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
    assert_eq!(
        document
            .clips_clip_text(&copied, &clip_id(&document, &copied))
            .unwrap(),
        "i1 0 1 440"
    );
    let duplicated = scene(&mut document);
    let dest = slot(&duplicated, "media");
    let linked_id = clip_id(&document, &linked);
    command(
        &mut document,
        ClipsEdit::CopyClip {
            source: linked.clone(),
            destination: dest.clone(),
            expected: ClipsExpected::Keep,
            clip_id: linked_id,
        },
    );
    assert_ne!(clip_id(&document, &dest), clip_id(&document, &linked));
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 2);
    assert_eq!(
        canonical(&load(&canonical(&document))),
        canonical(&document)
    );

    let clipboard_instance = format!(
        "<soundObject type=\"blue.soundObject.Instance\"><soundObjectReference soundObjectLibraryID=\"{definition}\"/></soundObject>"
    );
    let patch = document.clips_patch(ClipsEdit::PasteLibraryClip {
        slot: slot(&duplicated, "music"),
        expected: ClipsExpected::Keep,
        source: ClipLibrarySource::Xml {
            xml: clipboard_instance,
        },
    });
    assert_eq!(
        document.submit(ProjectOperation::Clips(patch)).unwrap_err(),
        EditError::ProjectBoundSoundObject
    );
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 2);
}

#[test]
fn copies_score_sound_and_audio_only_to_their_owning_track() {
    let source = SCORE.replace(
        "<track name=\"Music\" uniqueId=\"music\"/>",
        &format!("<track name=\"Music\" uniqueId=\"music\">{SOUND}{AUDIO}</track>"),
    );
    let mut document = load(&source);
    let row = scene(&mut document);
    let timeline = document.keyed_score_timeline();
    let sound = timeline[0].layers[0].objects[0].key.to_opaque_id();
    let media = timeline[0].layers[0].clips[0].key.to_opaque_id();
    let xml = document.copy_track_item_xml(&media).unwrap();
    let paste = command(
        &mut document,
        ClipsEdit::PasteClip {
            slot: slot(&row, "media"),
            expected: ClipsExpected::Keep,
            xml,
            mode: ClipMode::OneShot,
        },
    );
    assert_eq!(
        canonical(&document).matches("../assets/test.wav").count(),
        2
    );
    document.replay(&paste.inverse).unwrap();
    let wrong = document.clips_patch(ClipsEdit::CopyScoreClip {
        slot: slot(&row, "media"),
        expected: ClipsExpected::Keep,
        source: sound.clone(),
    });
    assert_eq!(
        document.submit(ProjectOperation::Clips(wrong)).unwrap_err(),
        EditError::InvalidClipsDestination
    );
    let target = slot(&row, "music");
    command(
        &mut document,
        ClipsEdit::CopyScoreClip {
            slot: target.clone(),
            expected: ClipsExpected::Keep,
            source: sound,
        },
    );
    let clip = clip_id(&document, &target);
    assert_eq!(
        document.clips_clip_text(&target, &clip).unwrap(),
        "i1 0 1 440"
    );
    let copied = command(
        &mut document,
        ClipsEdit::CopyScoreClip {
            slot: target.clone(),
            expected: ClipsExpected::Clip {
                clip_id: clip.clone(),
            },
            source: media,
        },
    );
    assert_ne!(clip_id(&document, &target), clip);
    assert_eq!(document.keyed_score_timeline(), timeline);
    let after = canonical(&document);
    assert_eq!(canonical(&load(&after)), after);
    let redo = document.replay(&copied.inverse).unwrap();
    assert_eq!(clip_id(&document, &target), clip);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(canonical(&document), after);
}

#[test]
fn places_a_finite_scene_as_one_undoable_batch_with_fresh_score_keys() {
    let mut document = load(SCORE);
    let row = scene(&mut document);
    let music = slot(&row, "music");
    paste(&mut document, music.clone(), SOUND);
    paste(&mut document, slot(&row, "media"), AUDIO);
    let source_id = clip_id(&document, &music);
    command(
        &mut document,
        ClipsEdit::UpdateClip {
            slot: music.clone(),
            clip_id: source_id,
            name: None,
            color: None,
            mode: Some(ClipMode::Loop),
        },
    );
    let prior = canonical(&document);
    let preview = document
        .preview_clips_placement(&request(row, 4.75, Some(3.)))
        .unwrap();
    assert_eq!(preview.start_beat, 4.75);
    assert_eq!(preview.duration_beats, 3.);
    assert!(preview.blockers.is_empty());
    assert_eq!(
        preview
            .placements
            .iter()
            .map(|row| (row.track_id.as_str(), row.start_beat))
            .collect::<Vec<_>>(),
        [
            ("music", 4.75),
            ("music", 5.75),
            ("music", 6.75),
            ("media", 4.75)
        ]
    );
    assert_eq!(canonical(&document), prior);
    let change = document
        .submit(ProjectOperation::ClipsPlacement(preview.patch()))
        .unwrap()
        .unwrap();
    let ChangeKind::Selection(SelectionChange::Added { targets }) = change.kind else {
        panic!("score selection")
    };
    assert_eq!(targets.len(), 4);
    assert!(targets[3].starts_with("clip:"));
    assert!(change.inverse.live_edit().is_none());
    let after = canonical(&document);
    let placed = document.keyed_score_timeline();
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(canonical(&document), prior);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), placed);
    assert_eq!(canonical(&document), after);
    assert_eq!(canonical(&load(&after)), after);
}

#[test]
fn blocks_stale_overlapping_and_unrepresentable_placements_atomically() {
    let source = SCORE.replace(
        "<track name=\"Music\" uniqueId=\"music\"/>",
        &format!("<track name=\"Music\" uniqueId=\"music\">{SOUND}</track>"),
    );
    let mut document = load(&source);
    let id = scene(&mut document);
    paste(&mut document, slot(&id, "music"), SOUND);
    paste(&mut document, slot(&id, "media"), AUDIO);
    let original = canonical(&document);
    let blocked = document
        .preview_clips_placement(&request(id.clone(), 2., None))
        .unwrap();
    assert!(blocked.blockers[0].contains("overlaps"));
    assert_eq!(
        document
            .submit(ProjectOperation::ClipsPlacement(blocked.patch()))
            .unwrap_err(),
        EditError::ClipsPlacementBlocked
    );
    let partial = document
        .preview_clips_placement(&request(id.clone(), 3., Some(0.5)))
        .unwrap();
    assert!(partial.blockers[0].contains("cannot be copied faithfully"));
    assert_eq!(canonical(&document), original);
    let touching = document
        .preview_clips_placement(&request(id, 3., Some(1.)))
        .unwrap();
    assert!(touching.blockers.is_empty());
    scene(&mut document);
    let state = document.history_state();
    assert_eq!(
        document
            .submit(ProjectOperation::ClipsPlacement(touching.patch()))
            .unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(document.history_state(), state);
}

#[test]
fn trims_supported_audio_prefix_and_reopens_source_timing_without_media_access() {
    let mut document = load(SCORE);
    let id = scene(&mut document);
    let media = slot(&id, "media");
    let audio = AUDIO.replace("<duration>1</duration>", "<subjectiveDuration type=\"SECONDS\"><totalSeconds>1</totalSeconds></subjectiveDuration><audioTiming version=\"1\" mode=\"original\" endSeconds=\"1.25\"/><audioProcessing version=\"1\" reverse=\"true\"/>");
    paste(&mut document, media, &audio);
    let prepared = document
        .preview_clips_placement(&request(id, 0., Some(0.5)))
        .unwrap();
    assert!(prepared.blockers.is_empty());
    assert!(prepared.placements[0].partial);
    document
        .submit(ProjectOperation::ClipsPlacement(prepared.patch()))
        .unwrap()
        .unwrap();
    let result = canonical(&document);
    assert!(result.contains("<fileStart>0.75</fileStart>"), "{result}");
    assert!(result.contains("<fileStart>0.25</fileStart>"), "{result}");
    assert!(result.contains("reverse=\"true\""));
    assert_eq!(canonical(&load(&result)), result);
}

#[test]
fn preview_wire_request_requires_named_fields_and_omits_absent_options() {
    assert!(serde_json::from_str::<ClipsPlacementRequest>(r#"["scene",null,0,null]"#).is_err());
    assert_eq!(
        serde_json::to_value(request("scene".into(), 0., None)).unwrap(),
        serde_json::json!({"sceneId":"scene","startBeat":0.})
    );
}

#[test]
fn original_audio_uses_score_tempo_for_repeats_overlap_and_prefixes() {
    let mut doc = load(&SCORE.replace(
        "<score>",
        "<globalOrcSco><globalSco>; lead\nt 0 120 ; tempo</globalSco></globalOrcSco><score>",
    ));
    let row = scene(&mut doc);
    let audio=AUDIO.replace("<duration>1</duration>",r#"<subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration><audioTiming version="1" mode="original" endSeconds="1.25"/>"#);
    paste(&mut doc, slot(&row, "media"), &audio);
    let preview = doc
        .preview_clips_placement(&request(row.clone(), 0., None))
        .unwrap();
    assert_eq!(preview.duration_beats, 2.);
    doc.submit(ProjectOperation::ClipsPlacement(preview.patch()))
        .unwrap()
        .unwrap();
    let overlap = doc
        .preview_clips_placement(&request(row.clone(), 1.5, None))
        .unwrap();
    assert!(!overlap.blockers.is_empty());
    let touching = doc
        .preview_clips_placement(&request(row.clone(), 2., Some(1.)))
        .unwrap();
    assert!(touching.blockers.is_empty(), "{touching:?}");
    doc.submit(ProjectOperation::ClipsPlacement(touching.patch()))
        .unwrap()
        .unwrap();
    let saved = canonical(&doc);
    assert!(saved.contains("endSeconds=\"0.75\""), "{saved}");
    assert_eq!(canonical(&load(&saved)), saved);
    let huge = doc
        .preview_clips_placement(&request(row, 1e12, None))
        .unwrap();
    assert!(!huge.blockers.is_empty());
    assert!(
        doc.submit(ProjectOperation::ClipsPlacement(huge.patch()))
            .is_err()
    );
    assert_eq!(canonical(&doc), saved);
}

#[test]
fn linked_library_clip_retains_seconds_through_tempo_edits_and_reopen() {
    use blue_data::{
        project::{ScoreTimingEdit, SelectionEdit},
        time::{Curve, TempoPoint},
    };

    let definition = SOUND.replace(
        "<subjectiveDuration>1</subjectiveDuration>",
        "<subjectiveDuration type=\"SECONDS\"><totalSeconds>1</totalSeconds></subjectiveDuration>",
    );
    let source = SCORE.replace(
        "<score>",
        &format!(
            "<soundObjectLibrary>{}</soundObjectLibrary><score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"60\"/></tempoMap></timeContext>",
            definition.replacen("type=", "objRefId=\"7\" type=", 1)
        ),
    );
    let mut document = load(&source);
    let definition_id = document.project_sound_objects()[0].id.clone();
    let row = scene(&mut document);
    command(
        &mut document,
        ClipsEdit::PasteLibraryClip {
            slot: slot(&row, "music"),
            expected: ClipsExpected::Keep,
            source: ClipLibrarySource::ProjectDefinition {
                definition_id: definition_id.clone(),
                linked: true,
            },
        },
    );
    let track = document.keyed_score_timeline()[0].layers[0]
        .key
        .to_opaque_id();
    let ordinary = document.selection_patch(SelectionEdit::InsertShared {
        id: definition_id,
        layer: track,
        start: 4.,
        linked: true,
    });
    document
        .submit(ProjectOperation::Selection(ordinary))
        .unwrap()
        .unwrap();
    let timing = document.score_timing_patch(ScoreTimingEdit::ReplaceTempo {
        points: vec![TempoPoint {
            beat: 0.,
            bpm: 120.,
            curve: Curve::Constant,
        }],
    });
    document
        .submit(ProjectOperation::ScoreTiming(timing))
        .unwrap()
        .unwrap();
    let reopened = load(&canonical(&document));
    assert_eq!(
        reopened.keyed_score_timeline()[0].layers[0].objects[0].duration_beats,
        1.
    );
    let view = reopened.clips_snapshot().unwrap();
    let ClipsCellContent::Clip { duration_beats, .. } = &view.scenes[0].cells[0].content else {
        panic!("linked clip should survive reload")
    };
    assert_eq!(*duration_beats, 2.);
}

#[test]
fn library_clip_rejects_external_tunings_in_detached_and_linked_sources() {
    let tuned = SOUND.replace(
        "</soundObject>",
        r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.TuningProcessor">
          <pfield>4</pfield><scale>unavailable.scl</scale>
        </noteProcessor></noteProcessorChain></soundObject>"#,
    );
    let source = SCORE.replace(
        "<score>",
        &format!(
            r#"<soundObjectLibrary>{}<soundObject objRefId="wrapper" type="FrozenSoundObject">
            <frozenWaveFileName>frozen.wav</frozenWaveFileName>
            <soundObject type="Instance"><soundObjectReference soundObjectLibraryID="tuned"/></soundObject>
            </soundObject></soundObjectLibrary><score>"#,
            tuned.replacen("type=", "objRefId=\"tuned\" type=", 1)
        ),
    );
    let mut document = load(&source);
    let wrapper = document.project_sound_objects()[1].id.clone();
    let row = scene(&mut document);
    let target = slot(&row, "music");
    command(
        &mut document,
        ClipsEdit::SetStop {
            slot: target.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let before = canonical(&document);
    let revision = document.revision();
    for source in [
        ClipLibrarySource::Xml { xml: tuned },
        ClipLibrarySource::ProjectDefinition {
            definition_id: wrapper.clone(),
            linked: false,
        },
        ClipLibrarySource::ProjectDefinition {
            definition_id: wrapper,
            linked: true,
        },
    ] {
        let patch = document.clips_patch(ClipsEdit::PasteLibraryClip {
            slot: target.clone(),
            expected: ClipsExpected::Stop,
            source,
        });
        assert_eq!(
            document.submit(ProjectOperation::Clips(patch)).unwrap_err(),
            EditError::UnresolvedClipLibraryTuning
        );
        assert_eq!(document.revision(), revision);
        assert_eq!(canonical(&document), before);
    }
}

#[test]
fn depths_admitted_standalone_still_fit_the_clips_wrappers() {
    let frozen = r#"<soundObject type="FrozenSoundObject"><frozenWaveFileName>frozen.wav</frozenWaveFileName>"#;
    let nested = |count| {
        format!(
            "{}{SOUND}{}",
            frozen.repeat(count),
            "</soundObject>".repeat(count)
        )
    };
    let mut document = load(SCORE);
    let row = scene(&mut document);
    let target = slot(&row, "music");
    command(
        &mut document,
        ClipsEdit::SetStop {
            slot: target.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let before = canonical(&document);
    let revision = document.revision();
    let edit = |count| ClipsEdit::PasteLibraryClip {
        slot: target.clone(),
        expected: ClipsExpected::Stop,
        source: ClipLibrarySource::Xml { xml: nested(count) },
    };
    let rejected = document.clips_patch(edit(59));
    assert_eq!(
        document
            .submit(ProjectOperation::Clips(rejected))
            .unwrap_err(),
        EditError::ClipsXmlLimit
    );
    assert_eq!(canonical(&document), before);
    assert_eq!(document.revision(), revision);
    let accepted = command(&mut document, edit(58));
    assert_eq!(
        canonical(&load(&canonical(&document))),
        canonical(&document)
    );
    document.replay(&accepted.inverse).unwrap();
    assert_eq!(canonical(&document), before);
}

#[test]
fn duplicate_scene_checks_combined_project_xml_budget_and_restores_exact_state() {
    let chain = format!(
        "<noteProcessorChain>{}</noteProcessorChain>",
        r#"<noteProcessor type="blue.noteProcessor.RetrogradeProcessor"/>"#.repeat(88_000)
    );
    let sound = SOUND.replace("</soundObject>", &format!("{chain}</soundObject>"));
    let source = SCORE.replace(
        "</blueData>",
        &format!(
            r##"<clips version="1"><scene id="scene" name="Scene" color="#abcdef">
            <clip id="clip" groupId="group" trackId="music" mode="oneShot">{}</clip>
            </scene></clips></blueData>"##,
            sound.replace("<startTime>2", "<startTime>0")
        ),
    );
    let mut document = load(&source);
    let before = canonical(&document);
    let history = document.history_state();
    let revision = document.revision();
    let duplicate = document.clips_patch(ClipsEdit::DuplicateScene {
        scene_id: "scene".into(),
    });
    assert_eq!(
        document
            .submit(ProjectOperation::Clips(duplicate))
            .unwrap_err(),
        EditError::ClipsXmlLimit
    );
    assert_eq!(document.history_state(), history);
    assert_eq!(document.revision(), revision);
    assert_eq!(canonical(&document), before);
}
#[test]
fn fractional_whole_cycles_and_repeated_preview_text_are_bounded() {
    for (period, span, count, name) in [
        ("0.57", 17.67, 31, "Music".to_owned()),
        ("0.07", 2.03, 29, "Music".to_owned()),
        ("0.1", 0.3, 3, "Music".to_owned()),
        ("0.01", 10., 1000, "a".repeat(65536)),
    ] {
        let mut doc = load(&SCORE.replace("Music", &name));
        let row = scene(&mut doc);
        let dest = slot(&row, "music");
        paste(
            &mut doc,
            dest.clone(),
            &SOUND.replace(
                ">1</subjectiveDuration>",
                &format!(">{period}</subjectiveDuration>"),
            ),
        );
        let clip_id = clip_id(&doc, &dest);
        command(
            &mut doc,
            ClipsEdit::UpdateClip {
                slot: dest,
                clip_id,
                name: None,
                color: None,
                mode: Some(ClipMode::Loop),
            },
        );
        let preview = doc
            .preview_clips_placement(&request(row, 0., Some(span)))
            .unwrap();
        if name.len() > 100 {
            assert!(preview.placements.is_empty());
            assert!(!preview.blockers.is_empty());
        } else {
            assert!(preview.blockers.is_empty(), "{:?}", preview.blockers);
            assert_eq!(preview.placements.len(), count);
        }
    }
}
#[test]
fn snapshot_from_a_root_track_preserves_the_project_definition() {
    let source=SCORE.replace("<score>",&format!("<soundObjectLibrary>{}</soundObjectLibrary><score>", SOUND.replace("type=", "objRefId=\"7\" type="))).replace(r#"<track name="Music" uniqueId="music"/>"#,r#"<track name="Music" uniqueId="music"><soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="7"/></soundObject></track>"#);
    let mut doc = load(&source);
    let row = scene(&mut doc);
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let xml = doc.copy_track_item_xml(&key).unwrap();
    let change = command(
        &mut doc,
        ClipsEdit::PasteClip {
            slot: slot(&row, "media"),
            expected: ClipsExpected::Keep,
            xml,
            mode: ClipMode::OneShot,
        },
    );
    assert_eq!(doc.project_sound_objects()[0].linked_instance_count, 2);
    assert_eq!(canonical(&load(&canonical(&doc))), canonical(&doc));
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.project_sound_objects()[0].linked_instance_count, 1);
}
