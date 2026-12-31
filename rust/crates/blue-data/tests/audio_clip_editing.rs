use blue_data::project::{
    AudioClipEdit, ChangeKind, CompileError, CsdOptions, EditError, HostReply, HostRequest,
    ProjectDocument, ProjectOperation, SelectionChange,
};

const XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str, document: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "audio.blue", document);
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn edit(doc: &ProjectDocument, target: &str, edit: AudioClipEdit) -> ProjectOperation {
    ProjectOperation::AudioClip(doc.audio_clip_patch(target.into(), edit))
}

fn create() -> AudioClipEdit {
    AudioClipEdit::Create {
        name: "Take".into(),
        path: "take.wav".into(),
        channels: 1,
        duration_seconds: 2.,
        start_beat: 2.,
    }
}

#[test]
fn create_trim_fade_move_and_history_preserve_mixed_order_and_keys() {
    let mut doc = load(XML, "edit");
    let original = xml(&doc);
    let saved = doc.history_state();
    let original_track = doc.keyed_score_timeline()[0].layers[0].clone();
    let layer = original_track.key.to_opaque_id();
    let added = doc.submit(edit(&doc, &layer, create())).unwrap().unwrap();
    let ChangeKind::Selection(SelectionChange::Added { ref targets }) = added.kind else {
        panic!("expected added clip");
    };
    let key = &targets[0].clone();
    let with_take = doc.keyed_score_timeline()[0].layers[0].clone();
    assert_eq!(with_take.objects, original_track.objects);
    assert_eq!(with_take.clips[..2], original_track.clips);
    assert_eq!(with_take.clips[2].slot, 4);
    assert_eq!(with_take.clips[2].key.to_opaque_id(), *key);
    assert_eq!(with_take.clips[2].duration_beats, Some(4.));

    let stale = edit(&doc, key, AudioClipEdit::TrimLeft { start_beat: 2.5 });
    let trim_right = doc
        .submit(edit(&doc, key, AudioClipEdit::TrimRight { end_beat: 5. }))
        .unwrap()
        .unwrap();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let trim_left_edit = AudioClipEdit::TrimLeft { start_beat: 3. };
    let (preview, media) = doc.preview_audio_clip(key, &trim_left_edit).unwrap();
    assert_eq!(preview, (3., 2.));
    assert_eq!(media.source_start_seconds, 0.5);
    assert_eq!(media.source_end_seconds, Some(1.5));
    let trim_left = doc
        .submit(edit(&doc, key, trim_left_edit))
        .unwrap()
        .unwrap();
    let invalid = edit(&doc, key, AudioClipEdit::FadeIn { seconds: 2. });
    let before_error = xml(&doc);
    let revision = doc.revision();
    assert_eq!(
        doc.submit(invalid).unwrap_err(),
        EditError::InvalidAudioClipFades
    );
    assert_eq!(xml(&doc), before_error);
    assert_eq!(doc.revision(), revision);
    let fade = doc
        .submit(edit(&doc, key, AudioClipEdit::FadeOut { seconds: 0.25 }))
        .unwrap()
        .unwrap();
    let moved = doc
        .submit(edit(&doc, key, AudioClipEdit::Move { start_beat: 8. }))
        .unwrap()
        .unwrap();
    let after = xml(&doc);
    let reopened = load(&after, "reopened");
    assert_eq!(xml(&reopened), after);
    let clip = &reopened.keyed_score_timeline()[0].layers[0].clips[2];
    assert_eq!(clip.start_beat, Some(8.));
    assert_eq!(clip.duration_beats, Some(2.));
    assert_eq!(clip.media.source_start_seconds, 0.5);
    assert_eq!(clip.media.source_end_seconds, Some(1.5));
    assert_eq!(clip.media.fade_out_seconds, 0.25);

    let mut redo = Vec::new();
    for operation in [moved, fade, trim_left, trim_right, added] {
        redo.push(doc.replay(&operation.inverse).unwrap().inverse);
    }
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.keyed_score_timeline()[0].layers[0], original_track);
    assert_eq!(
        doc.submit(edit(&doc, key, AudioClipEdit::Move { start_beat: 2. }))
            .unwrap_err(),
        EditError::MissingClipTarget
    );
    for operation in redo.iter().rev() {
        doc.replay(operation).unwrap();
    }
    assert_eq!(xml(&doc), after);
    assert_eq!(
        doc.keyed_score_timeline()[0].layers[0].clips[2]
            .key
            .to_opaque_id(),
        *key
    );
    assert!(
        doc.submit(edit(&doc, key, AudioClipEdit::Move { start_beat: 8. }))
            .unwrap()
            .is_none()
    );
}

#[test]
fn clips_without_recording_duration_allow_inward_trim_but_reject_expansion() {
    for (settings, expected_end) in [
        ("<looping>false</looping>", None),
        ("<looping>true</looping>", None),
        (
            r#"<audioTiming version="1" mode="original" endSeconds="0.75"/>"#,
            Some(0.625),
        ),
    ] {
        let source = XML.replacen(
            "<looping>false</looping>",
            &format!("<fileStart>0.25</fileStart>{settings}"),
            1,
        );
        let mut doc = load(&source, "unknown-duration");
        let before = xml(&doc);
        let clip = &doc.keyed_score_timeline()[0].layers[0].clips[0];
        let key = clip.key.to_opaque_id();
        assert_eq!(clip.start_beat, Some(2.));
        assert_eq!(clip.duration_beats, Some(1.));

        let revision = doc.revision();
        for op in [
            AudioClipEdit::TrimLeft { start_beat: 1.75 },
            AudioClipEdit::TrimRight { end_beat: 3.25 },
        ] {
            assert_eq!(
                doc.submit(edit(&doc, &key, op)).unwrap_err(),
                EditError::InvalidAudioClipGeometry
            );
        }
        assert_eq!(xml(&doc), before);
        assert_eq!(doc.revision(), revision);

        let left = doc
            .submit(edit(
                &doc,
                &key,
                AudioClipEdit::TrimLeft { start_beat: 2.25 },
            ))
            .unwrap()
            .unwrap();
        let right_trim = AudioClipEdit::TrimRight { end_beat: 2.75 };
        let (bounds, media) = doc.preview_audio_clip(&key, &right_trim).unwrap();
        assert_eq!(bounds, (2.25, 0.5));
        assert_eq!(media.source_start_seconds, 0.375);
        assert_eq!(media.source_end_seconds, expected_end);
        let right = doc.submit(edit(&doc, &key, right_trim)).unwrap().unwrap();
        let after = xml(&doc);
        assert_eq!(xml(&load(&after, "reopened-trim")), after);
        let clip = &doc.keyed_score_timeline()[0].layers[0].clips[0];
        assert_eq!(clip.key.to_opaque_id(), key);
        assert_eq!(clip.media, media);

        let redo_right = doc.replay(&right.inverse).unwrap();
        let redo_left = doc.replay(&left.inverse).unwrap();
        assert_eq!(xml(&doc), before);
        doc.replay(&redo_left.inverse).unwrap();
        doc.replay(&redo_right.inverse).unwrap();
        assert_eq!(xml(&doc), after);
    }
}

#[test]
fn trim_preserves_authored_fades_and_rejects_an_interval_they_do_not_fit() {
    let mut doc = load(XML, "trim-fades");
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    doc.submit(edit(&doc, &layer, create())).unwrap().unwrap();
    let key = doc.keyed_score_timeline()[0].layers[0].clips[2]
        .key
        .to_opaque_id();
    for op in [
        AudioClipEdit::FadeIn { seconds: 0.75 },
        AudioClipEdit::FadeOut { seconds: 0.75 },
    ] {
        doc.submit(edit(&doc, &key, op)).unwrap().unwrap();
    }
    let fit = AudioClipEdit::TrimRight { end_beat: 5. };
    let fitted = doc.submit(edit(&doc, &key, fit)).unwrap().unwrap();
    let after = xml(&doc);
    let undo = doc.replay(&fitted.inverse).unwrap();
    let before = xml(&doc);
    let revision = doc.revision();
    let history = doc.history_state();
    for op in [
        AudioClipEdit::TrimLeft { start_beat: 4. },
        AudioClipEdit::TrimRight { end_beat: 4. },
    ] {
        assert!(matches!(
            doc.preview_audio_clip(&key, &op),
            Err(EditError::InvalidAudioClipFades)
        ));
        assert_eq!(
            doc.submit(edit(&doc, &key, op)).unwrap_err(),
            EditError::InvalidAudioClipFades
        );
    }
    assert_eq!(xml(&doc), before);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), history);

    doc.replay(&undo.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    let clip = &doc.keyed_score_timeline()[0].layers[0].clips[2];
    assert_eq!(clip.duration_beats, Some(3.));
    assert_eq!(clip.media.fade_in_seconds, 0.75);
    assert_eq!(clip.media.fade_out_seconds, 0.75);

    // The recorded bounds permit restoring the full excerpt by expanding it.
    doc.submit(edit(&doc, &key, AudioClipEdit::TrimRight { end_beat: 6. }))
        .unwrap()
        .unwrap();
    assert_eq!(xml(&doc), before);
}

#[test]
fn original_audio_uses_elapsed_time_from_placement_and_csd_fade_keeps_render_seek() {
    let source = XML
        .replace(
            "<tempoPoint beat=\"0\" tempo=\"120\"/>",
            "<tempoPoint beat=\"0\" tempo=\"60\"/><tempoPoint beat=\"2\" tempo=\"120\"/>",
        )
        .replace(
            "<audioFile>mono.wav</audioFile>",
            "<audioFile>take.wav</audioFile>",
        )
        .replace(
            "<audioFile>stereo.wav</audioFile>",
            "<audioFile>take.wav</audioFile>",
        )
        .replace(
            "<numChannels>2</numChannels>",
            "<numChannels>1</numChannels>",
        )
        .replace(
            "</blueData>",
            "<renderStartTime>2.5</renderStartTime></blueData>",
        );
    let mut doc = load(&source, "tempo");
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let added = doc.submit(edit(&doc, &layer, create())).unwrap().unwrap();
    let ChangeKind::Selection(SelectionChange::Added { ref targets }) = added.kind else {
        panic!("expected created clip");
    };
    let key = &targets[0].clone();
    let clip = &doc.keyed_score_timeline()[0].layers[0].clips[2];
    assert_eq!(clip.start_beat, Some(2.));
    assert_eq!(clip.duration_beats, Some(4.));
    doc.submit(edit(&doc, key, AudioClipEdit::FadeIn { seconds: 0.5 }))
        .unwrap();
    let csd = doc
        .compile_with_host(false, &mut |request| {
            assert!(matches!(request, HostRequest::Audio { .. }));
            Ok(HostReply::Audio {
                path: "take.wav".into(),
                channels: 1,
                sample_rate: 100,
                frames: 200,
            })
        })
        .unwrap();
    assert!(csd.contains("aClipTime line p5, p3, p5 + p3"));
    assert!(csd.contains("aFadeIn limit aClipTime / 0.5, 0, 1"));
    assert!(
        csd.lines()
            .filter(|line| line.starts_with('i'))
            .any(|line| {
                line.split_whitespace()
                    .collect::<Vec<_>>()
                    .ends_with(&["0.25", "0.25", "2"])
            }),
        "{csd}"
    );
}

fn excerpt_source() -> String {
    include_str!("../../../fixtures/scheduled-track-media.blue")
        .replace(
            "<fileStart>0.125</fileStart>",
            r#"<audioDuration>4</audioDuration><fileStart>0.125</fileStart>
               <audioTiming version="1" mode="original" endSeconds="1.125"/>
               <fadeOut>0.25</fadeOut>"#,
        )
        .replace(
            "<duration>0.75</duration>",
            r#"<subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>"#,
        )
        .replace("<renderEndTime>1.625", "<renderEndTime>2.5")
}

#[test]
fn disabled_project_tempo_uses_global_elapsed_time_for_preview_trim_and_move() {
    let source = excerpt_source()
        .replace("<startTime>1</startTime>", "<startTime>0</startTime>")
        .replace(
            "</blueData>",
            "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco></blueData>",
        );
    let mut doc = load(&source, "global-clock");
    let original = xml(&doc);
    let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    for (op, placement, source_start, source_end) in [
        (
            AudioClipEdit::TrimRight { end_beat: 1.5 },
            (0., 1.5),
            0.125,
            0.875,
        ),
        (
            AudioClipEdit::TrimLeft { start_beat: 0.5 },
            (0.5, 1.5),
            0.375,
            1.125,
        ),
        (
            AudioClipEdit::Move { start_beat: 3. },
            (3., 2.),
            0.125,
            1.125,
        ),
    ] {
        let (preview, media) = doc.preview_audio_clip(&key, &op).unwrap();
        assert_eq!(preview, placement);
        assert_eq!(media.source_start_seconds, source_start);
        assert_eq!(media.source_end_seconds, Some(source_end));
        let change = doc.submit(edit(&doc, &key, op)).unwrap().unwrap();
        let clip = &doc.keyed_score_timeline()[0].layers[0].clips[0];
        assert_eq!(clip.start_beat, Some(placement.0));
        assert_eq!(clip.duration_beats, Some(placement.1));
        assert_eq!(clip.media, media);
        assert_eq!(
            doc.track_clip_details(&key).unwrap().elapsed_seconds,
            Some(placement.1 / 2.)
        );
        doc.replay(&change.inverse).unwrap();
        assert_eq!(xml(&doc), original);
    }
}

#[test]
fn global_tempo_limits_fades_and_source_offsets_on_beat_based_clips() {
    let source = XML
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace(
            "</blueData>",
            "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco></blueData>",
        );
    let mut doc = load(&source, "beat-clock");
    let key = doc.keyed_score_timeline()[0].layers[0].clips[1]
        .key
        .to_opaque_id();
    assert_eq!(
        doc.track_clip_details(&key).unwrap().elapsed_seconds,
        Some(0.5)
    );
    let fade = AudioClipEdit::FadeIn { seconds: 0.75 };
    assert_eq!(
        doc.preview_audio_clip(&key, &fade).unwrap_err(),
        EditError::InvalidAudioClipFades
    );
    assert_eq!(
        doc.submit(edit(&doc, &key, fade)).unwrap_err(),
        EditError::InvalidAudioClipFades
    );
    let trim = AudioClipEdit::TrimLeft { start_beat: 6.5 };
    let (preview, media) = doc.preview_audio_clip(&key, &trim).unwrap();
    assert_eq!(preview, (6.5, 0.5));
    assert_eq!(media.source_start_seconds, 0.25);
    doc.submit(edit(&doc, &key, trim)).unwrap().unwrap();
    let details = doc.track_clip_details(&key).unwrap();
    assert_eq!(details.media, media);
    assert_eq!(details.elapsed_seconds, Some(0.25));
}

fn four_second_recording(request: HostRequest) -> Result<HostReply, String> {
    assert!(matches!(request, HostRequest::Audio { .. }));
    Ok(HostReply::Audio {
        path: "source.wav".into(),
        channels: 2,
        sample_rate: 48_000,
        frames: 192_000,
    })
}

fn compile_clip(source: &str, disk: bool) -> Result<String, CompileError> {
    load(source, "bounded-clock").compile_with_host(disk, &mut four_second_recording)
}

#[test]
fn original_excerpt_uses_source_end_and_keeps_fade_phase_at_mid_pass_entry() {
    let source =
        excerpt_source().replace("</blueData>", "<tables>f1 0 16 10 1</tables></blueData>");
    for disk in [false, true] {
        let csd = compile_clip(&source, disk).unwrap();
        assert!(csd.contains("f1 0 16 10 1"));
        assert!(csd.contains("aClipGate cmp aClipTime, \"<\", p6"));
        assert!(csd.contains("aChannel1 *= aClipGate"));
        assert!(csd.contains("aChannel2 *= aClipGate"));
        assert!(csd.contains("aFadeOut limit (p6 - aClipTime) / 0.25, 0, 1"));
        assert!(csd.contains("i1\t0.0\t0.75\t0.375\t0.25\t1\n"), "{csd}");
    }
}

#[test]
fn excerpt_rejects_a_clock_that_can_outlast_or_truncate_the_source_pass() {
    let source = excerpt_source();
    for (path, score) in [
        ("/blueData/globalOrcSco/globalSco", "t 0 30"),
        ("/blueData/globalOrcSco/globalSco", "t 0 120"),
        ("/blueData/globalOrcSco/globalSco", "s\nf1 0 16 10 1"),
        ("/blueData/tables", "f1 0 16 10 1\nt0 30"),
        ("/blueData/tables", "#include \"clock.sco\""),
        ("/blueData/arrangement", "t 0 30"),
        ("/blueData/arrangement", "s"),
    ] {
        let variant = if path == "/blueData/arrangement" {
            source.replace(
                "<arrangement/>",
                &format!(
                    r#"<arrangement><instrumentAssignment arrangementId="1" isEnabled="true">
                      <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                        <name>Score source</name><globalSco>{score}</globalSco>
                        <instrumentText>prints "test"</instrumentText>
                      </instrument>
                    </instrumentAssignment></arrangement>"#
                ),
            )
        } else {
            let extra = if path == "/blueData/tables" {
                format!("<tables>{score}</tables>")
            } else {
                format!("<globalOrcSco><globalSco>{score}</globalSco></globalOrcSco>")
            };
            source.replace("</blueData>", &format!("{extra}</blueData>"))
        };
        for disk in [false, true] {
            let error = compile_clip(&variant, disk).unwrap_err();
            assert_eq!(error.path, path, "{score}");
            assert!(error.message.contains("project tempo map"), "{error}");
        }
        let error = load(&variant, "playback-clock")
            .compile_playback_with_host(
                false,
                &Default::default(),
                CsdOptions::default(),
                &mut four_second_recording,
            )
            .unwrap_err();
        assert_eq!(error.path, path, "{score}");
    }
}

#[test]
fn excerpts_reject_score_and_track_processors_that_can_change_the_pass() {
    let chain = r#"<noteProcessorChain>
                     <noteProcessor type="blue.noteProcessor.AddProcessor">
                       <pfield>3</pfield><value>1</value>
                     </noteProcessor>
                   </noteProcessorChain>"#;
    for close in ["</score>", "</track>"] {
        let source = excerpt_source().replace(close, &format!("{chain}{close}"));
        let error = compile_clip(&source, false).unwrap_err();
        assert!(
            error.message.contains("unprocessed Score and Track clock"),
            "{error}"
        );
    }
}

#[test]
fn original_range_checks_fades_against_the_saved_source_span() {
    let source = excerpt_source()
        .replace("<startTime>1</startTime>", "<startTime>4096</startTime>")
        .replace("<fadeOut>0.25</fadeOut>", "<fadeIn>0.100000001</fadeIn>");
    let mut doc = load(&source, "large-start-fade");
    let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    let before = xml(&doc);
    let revision = doc.revision();
    let invalid = AudioClipEdit::SetSourceRange {
        start_seconds: 1.1,
        end_seconds: Some(1.2),
    };
    assert_eq!(
        doc.preview_audio_clip(&key, &invalid).unwrap_err(),
        EditError::InvalidAudioClipFades
    );
    assert_eq!(
        doc.submit(edit(&doc, &key, invalid)).unwrap_err(),
        EditError::InvalidAudioClipFades
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), before);

    doc.submit(edit(
        &doc,
        &key,
        AudioClipEdit::SetSourceRange {
            start_seconds: 1.1,
            end_seconds: Some(1.200000002),
        },
    ))
    .unwrap()
    .unwrap();
    let saved = xml(&doc);
    assert_eq!(xml(&load(&saved, "large-start-fade-reopened")), saved);
}

#[test]
fn entered_source_range_and_bpm_keep_repitch_calibration_and_stable_history() {
    use blue_data::project::AudioClipSpeedMode;
    let mut doc = load(&excerpt_source(), "range-bpm");
    let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    let saved = doc.history_state();
    let original = xml(&doc);
    let range = AudioClipEdit::SetSourceRange {
        start_seconds: 0.25,
        end_seconds: Some(1.75),
    };
    let range_change = doc.submit(edit(&doc, &key, range)).unwrap().unwrap();
    let bpm = AudioClipEdit::SetBpm { bpm: 90. };
    let (preview, source_preview) = doc.preview_audio_clip(&key, &bpm).unwrap();
    assert_eq!(preview, (1., 2.25));
    assert_eq!(source_preview.speed_mode, AudioClipSpeedMode::Sync);
    assert_eq!(source_preview.source_bpm, Some(90.));
    let active_bpm = doc.submit(edit(&doc, &key, bpm)).unwrap().unwrap();
    let tape = doc
        .submit(edit(
            &doc,
            &key,
            AudioClipEdit::SetSpeedMode {
                mode: AudioClipSpeedMode::Repitch,
            },
        ))
        .unwrap()
        .unwrap();
    let adjusted_range = doc
        .submit(edit(
            &doc,
            &key,
            AudioClipEdit::SetSourceRange {
                start_seconds: 0.5,
                end_seconds: Some(2.5),
            },
        ))
        .unwrap()
        .unwrap();

    let details = doc.track_clip_details(&key).unwrap();
    assert_eq!(details.duration, blue_data::time::TimeValue::Beats(3.));
    assert_eq!(details.media.speed_mode, AudioClipSpeedMode::Repitch);
    assert_eq!(details.media.source_bpm, Some(90.));
    assert_eq!(details.recording_duration_seconds, Some(4.));

    let adjusted_bpm = doc
        .submit(edit(&doc, &key, AudioClipEdit::SetBpm { bpm: 120. }))
        .unwrap()
        .unwrap();
    let saved_bpm = xml(&doc);
    assert_eq!(xml(&load(&saved_bpm, "range-reopened")), saved_bpm);
    let clip = doc.track_clip_details(&key).unwrap();
    assert_eq!(clip.duration, blue_data::time::TimeValue::Beats(4.));
    assert_eq!(clip.media.speed_mode, AudioClipSpeedMode::Repitch);
    assert_eq!(clip.media.source_end_seconds, Some(2.5));
    assert_eq!(clip.media.fade_out_seconds, 0.25);
    assert!(
        doc.submit(edit(&doc, &key, AudioClipEdit::SetBpm { bpm: 120. }))
            .unwrap()
            .is_none()
    );
    assert!(
        doc.submit(edit(
            &doc,
            &key,
            AudioClipEdit::SetSourceRange {
                start_seconds: 0.5,
                end_seconds: None,
            }
        ))
        .unwrap()
        .is_none()
    );

    let mut redo = Vec::new();
    for change in [adjusted_bpm, adjusted_range, tape, active_bpm, range_change] {
        redo.push(doc.replay(&change.inverse).unwrap().inverse);
    }
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.history_state(), saved);
    assert!(doc.track_clip_details(&key).is_some());
    for change in redo.iter().rev() {
        doc.replay(change).unwrap();
    }
    assert_eq!(xml(&doc), saved_bpm);
}

#[test]
fn seconds_entry_keeps_the_playback_start_and_resolves_through_project_tempo() {
    use blue_data::time::TimeValue;
    for reverse in [false, true] {
        let mut xml_source = excerpt_source().replace(
            "<score trackLayerMuteSoloMode=\"audio\">",
            r#"<score trackLayerMuteSoloMode="audio"><timeContext><tempoMap>
            <enabled>true</enabled><tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
            <tempoPoint beat="1.25" tempo="120"/>
            </tempoMap></timeContext>"#,
        );
        if reverse {
            xml_source = xml_source.replace(
                "<fadeOut>0.25</fadeOut>",
                r#"<fadeOut>0.25</fadeOut><audioProcessing version="1" reverse="true"/>"#,
            );
        }
        let mut doc = load(&xml_source, "exact-seconds");
        let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        let original = xml(&doc);
        let changed = doc
            .submit(edit(
                &doc,
                &key,
                AudioClipEdit::SetDuration { seconds: 0.625 },
            ))
            .unwrap()
            .unwrap();
        let details = doc.track_clip_details(&key).unwrap();
        assert_eq!(details.start, TimeValue::Beats(1.));
        assert_eq!(details.duration, TimeValue::Seconds(0.625));
        assert_eq!(details.elapsed_seconds, Some(0.625));
        let (_, length) = doc
            .preview_audio_clip(&key, &AudioClipEdit::SetDuration { seconds: 0.625 })
            .unwrap()
            .0;
        assert_eq!(length, 1.);
        assert_eq!(
            details.media.source_start_seconds,
            if reverse { 0.5 } else { 0.125 }
        );
        assert_eq!(
            details.media.source_end_seconds,
            Some(if reverse { 1.125 } else { 0.75 })
        );
        let edited = xml(&doc);
        assert_eq!(xml(&load(&edited, "seconds-reopened")), edited);
        let redo = doc.replay(&changed.inverse).unwrap();
        let revision = doc.revision();
        for (op, error) in [
            (
                AudioClipEdit::SetDuration { seconds: 0.125 },
                EditError::InvalidAudioClipFades,
            ),
            (
                AudioClipEdit::SetDuration { seconds: 4. },
                EditError::InvalidAudioClipGeometry,
            ),
            (
                AudioClipEdit::SetSourceRange {
                    start_seconds: -0.001,
                    end_seconds: Some(1.),
                },
                EditError::InvalidAudioClipGeometry,
            ),
            (
                AudioClipEdit::SetSourceRange {
                    start_seconds: 0.5,
                    end_seconds: Some(4.00001),
                },
                EditError::InvalidAudioClipGeometry,
            ),
            (
                AudioClipEdit::SetBpm { bpm: f64::INFINITY },
                EditError::InvalidAudioClipSpeed,
            ),
        ] {
            assert_eq!(doc.submit(edit(&doc, &key, op)).unwrap_err(), error);
            assert_eq!(doc.revision(), revision);
            assert_eq!(xml(&doc), original);
        }
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(xml(&doc), edited);
        let available = if reverse { 1.125 } else { 3.875 };
        doc.submit(edit(
            &doc,
            &key,
            AudioClipEdit::SetDuration {
                seconds: available + 0.0000005,
            },
        ))
        .unwrap()
        .unwrap();
        let fields = doc.track_clip_details(&key).unwrap();
        assert_eq!(fields.duration, TimeValue::Seconds(available));
        assert_eq!(
            fields.media.source_end_seconds,
            Some(if reverse { 1.125 } else { 4. })
        );
    }
}

#[test]
fn legacy_calibration_uses_recording_end_and_the_current_project_beats() {
    use blue_data::{project::AudioClipSpeedMode, time::TimeValue};
    let legacy = include_str!("../../../fixtures/scheduled-track-media.blue")
        .replace("<duration>0.75</duration>", "<duration>2</duration>");
    let with_end = legacy.replace(
        "<fileStart>0.125</fileStart>",
        "<fileStart>0.125</fileStart><audioDuration>2.125</audioDuration>",
    );
    for (kind, expected_mode, expected_bpm) in [
        (
            AudioClipEdit::SetSpeedMode {
                mode: AudioClipSpeedMode::Repitch,
            },
            AudioClipSpeedMode::Repitch,
            60.,
        ),
        (
            AudioClipEdit::FitToBeats { beats: 3. },
            AudioClipSpeedMode::Sync,
            90.,
        ),
        (
            AudioClipEdit::SetBpm { bpm: 105. },
            AudioClipSpeedMode::Sync,
            105.,
        ),
    ] {
        let mut doc = load(&with_end, "legacy-calibration");
        let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        let before = xml(&doc);
        let change = doc.submit(edit(&doc, &key, kind.clone())).unwrap().unwrap();
        let fields = doc.track_clip_details(&key).unwrap();
        assert_eq!(fields.media.source_start_seconds, 0.125);
        assert_eq!(fields.media.source_end_seconds, Some(2.125));
        assert_eq!(fields.media.speed_mode, expected_mode);
        assert_eq!(fields.media.source_bpm, Some(expected_bpm));
        assert_eq!(fields.duration, TimeValue::Beats(expected_bpm / 30.));
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(xml(&doc), before);
        doc.replay(&redo.inverse).unwrap();

        let mut unknown = load(&legacy, "without-recording-length");
        let key = unknown.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        assert_eq!(
            unknown
                .track_clip_details(&key)
                .unwrap()
                .recording_duration_seconds,
            None
        );
        let original = xml(&unknown);
        assert_eq!(
            unknown.submit(edit(&unknown, &key, kind)).unwrap_err(),
            EditError::InvalidAudioClipSpeed
        );
        assert_eq!(unknown.revision(), 0);
        assert_eq!(xml(&unknown), original);
    }
    for looping in [false, true] {
        let source = with_end.replace(
            "<looping>false</looping>",
            &format!("<looping>{looping}</looping>"),
        );
        let mut doc = load(&source, "legacy-source-start");
        let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        doc.submit(edit(
            &doc,
            &key,
            AudioClipEdit::SetSourceRange {
                start_seconds: 0.5,
                end_seconds: None,
            },
        ))
        .unwrap()
        .unwrap();
        let fields = doc.track_clip_details(&key).unwrap();
        assert_eq!(fields.media.source_start_seconds, 0.5);
        assert_eq!(fields.media.looping, looping);
        assert_eq!(fields.media.source_end_seconds, (!looping).then_some(2.125));
        assert_eq!(
            fields.duration,
            if looping {
                TimeValue::Beats(2.)
            } else {
                TimeValue::Seconds(1.625)
            }
        );
    }
}

#[test]
fn cross_track_move_keeps_clip_identity_excerpt_and_mixed_order_through_history() {
    use blue_data::time::TimeValue;

    let xml_source = XML
        .replacen(
            "<looping>false</looping>",
            r#"<audioDuration>2</audioDuration><fileStart>0.125</fileStart>
            <audioTiming version="1" mode="original" endSeconds="0.625"/>
            <fadeIn>0.125</fadeIn><fadeOut>0.25</fadeOut><looping>false</looping>"#,
            1,
        )
        .replace(
            "</track>\n      </tracks>",
            r#"<soundObject type="blue.soundObject.GenericScore"><name>Last phrase</name>
                 <startTime>10</startTime><subjectiveDuration>1</subjectiveDuration><score/>
               </soundObject></track>
      </tracks>"#,
        );
    let mut doc = load(&xml_source, "cross-track");
    let before = xml(&doc);
    let saved = doc.history_state();
    let group = doc.keyed_score_timeline().remove(0);
    let [mono, stereo] = group.layers.as_slice() else {
        panic!("expected two Tracks");
    };
    let clip = &mono.clips[0];
    let key = clip.key.to_opaque_id();
    let destination = stereo.key.to_opaque_id();
    let movement = AudioClipEdit::MoveToTrack {
        layer: destination,
        start_beat: 5.,
    };
    let before_details = doc.track_clip_details(&key).unwrap();
    assert_eq!(before_details.start, TimeValue::Seconds(1.));
    let (preview, media) = doc.preview_audio_clip(&key, &movement).unwrap();
    assert_eq!(preview, (5., 1.));
    assert_eq!(media, clip.media);
    assert_eq!(xml(&doc), before);

    let render = |document: &ProjectDocument| {
        document
            .compile_with_host(false, &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("{request:?}")
                };
                let channels = if path == "mono.wav" { 1 } else { 2 };
                Ok(HostReply::Audio {
                    path,
                    channels,
                    sample_rate: 100,
                    frames: 200,
                })
            })
            .unwrap()
    };
    let previous_csd = render(&doc);
    assert!(!previous_csd.contains("ga_bluemix_1_0 += aUpmix"));

    let moved = doc.submit(edit(&doc, &key, movement)).unwrap().unwrap();
    assert_eq!(moved.kind, ChangeKind::AudioClip);
    let timeline = doc.keyed_score_timeline().remove(0);
    let [source, target] = timeline.layers.as_slice() else {
        panic!("expected two Tracks");
    };
    assert_eq!(source.objects, mono.objects);
    assert_eq!(source.clips.len(), 1);
    assert_eq!(source.clips[0].key, mono.clips[1].key);
    assert_eq!(source.clips[0].slot, mono.clips[1].slot - 1);
    assert_eq!(target.objects, stereo.objects);
    assert_eq!(target.clips[0], stereo.clips[0]);
    assert_eq!(target.clips[1].key, clip.key);
    assert_eq!(target.clips[1].slot, 2);
    assert_eq!(target.clips[1].media, clip.media);
    let details = doc.track_clip_details(&key).unwrap();
    assert_eq!(details.start, TimeValue::Seconds(2.5));
    assert_eq!(details.duration, before_details.duration);
    assert_eq!(details.media, before_details.media);
    let moved_csd = render(&doc);
    assert!(moved_csd.contains("ga_bluemix_1_0 += aUpmix"));
    let after = xml(&doc);
    let reopened = load(&after, "cross-track-reopened");
    assert_eq!(xml(&reopened), after);
    assert_eq!(render(&reopened), moved_csd);

    let redo = doc.replay(&moved.inverse).unwrap().inverse;
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.keyed_score_timeline()[0], group);
    assert_eq!(xml(&doc), before);
    assert_eq!(render(&doc), previous_csd);
    doc.replay(&redo).unwrap();
    assert_eq!(xml(&doc), after);
    assert_eq!(doc.keyed_score_timeline()[0], timeline);
}

#[test]
fn cross_track_preview_and_edit_reject_bad_destinations_without_a_revision() {
    let project = XML.replace(
        "  </score>",
        r#"<soundObject type="blue.soundObject.PolyObject">
            <name>Ordinary score</name><startTime>0</startTime><subjectiveDuration>8</subjectiveDuration>
            <soundLayer name="Phrases"/>
        </soundObject></score>"#,
    );
    let foreign = load(&project, "foreign");
    let mut doc = load(&project, "move-invalid");
    let rows = doc.keyed_score_timeline();
    let source = &rows[0].layers[0];
    let destination = rows[0].layers[1].key.to_opaque_id();
    let key = source.clips[0].key.to_opaque_id();
    let before = xml(&doc);
    let revision = doc.revision();
    let saved = doc.history_state();

    for (layer, start_beat, error) in [
        (
            foreign.keyed_score_timeline()[0].layers[1]
                .key
                .to_opaque_id(),
            5.,
            EditError::InvalidLayerTarget,
        ),
        (
            rows[1].layers[0].key.to_opaque_id(),
            5.,
            EditError::InvalidLayerTarget,
        ),
        (destination, f64::NAN, EditError::InvalidAudioClipGeometry),
    ] {
        let op = AudioClipEdit::MoveToTrack { layer, start_beat };
        assert_eq!(doc.preview_audio_clip(&key, &op).unwrap_err(), error);
        assert_eq!(doc.submit(edit(&doc, &key, op)).unwrap_err(), error);
        assert_eq!(xml(&doc), before);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), saved);
    }
    let noop = AudioClipEdit::MoveToTrack {
        layer: source.key.to_opaque_id(),
        start_beat: source.clips[0].start_beat.unwrap(),
    };
    assert!(doc.submit(edit(&doc, &key, noop)).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
}

#[test]
fn a_copied_audio_clip_pastes_once_and_rejects_anything_else() {
    let authored = "<audioClip><name>Take</name><audioFile>media/take.wav</audioFile>\
        <numChannels>2</numChannels><audioDuration>4</audioDuration><fileStart>0.25</fileStart>\
        <startTime>1</startTime>\
        <subjectiveDuration type=\"BEATS\"><csoundBeats>1.5</csoundBeats></subjectiveDuration>\
        <audioTiming version=\"1\" mode=\"repitch\" endSeconds=\"1.25\" sourceBpm=\"90\"/>\
        <audioProcessing version=\"1\" reverse=\"true\"/>\
        <fadeIn>0.2</fadeIn><fadeInType>Slow</fadeInType><fadeOut>0.1</fadeOut>\
        <fadeOutType>Fast</fadeOutType><looping>true</looping>\
        <backgroundColor>255</backgroundColor></audioClip>";
    let source = XML.replacen("<audioClip>", &format!("{authored}<audioClip>"), 1);
    let mut doc = load(&source, "paste");
    let original = xml(&doc);
    let revision = doc.revision();
    let track = doc.keyed_score_timeline()[0].layers[0].clone();
    let layer = track.key.to_opaque_id();
    let copied = doc
        .copy_track_item_xml(&track.clips[0].key.to_opaque_id())
        .unwrap();
    for field in [
        "<audioFile>media/take.wav<",
        "mode=\"repitch\"",
        "endSeconds=\"1.25\"",
        "sourceBpm=\"90\"",
        "reverse=\"true\"",
        "<fadeIn>0.2<",
        "<fadeInType>Slow<",
        "<fadeOut>0.1<",
        "<fadeOutType>Fast<",
        "<looping>true<",
    ] {
        assert!(copied.contains(field), "{field} in {copied}");
    }
    let paste = |xml: &str, start_beat: f64| AudioClipEdit::Paste {
        xml: xml.into(),
        start_beat,
    };
    let group = "layer:missing";
    for (target, op, error) in [
        (
            layer.as_str(),
            paste("<soundObject type=\"GenericScore\"/>", 6.),
            EditError::InvalidClipContent,
        ),
        (
            layer.as_str(),
            paste(&copied.replace("media/take.wav", " "), 6.),
            EditError::InvalidClipContent,
        ),
        (
            layer.as_str(),
            paste("<audioClip>", 6.),
            EditError::InvalidClipContent,
        ),
        (
            layer.as_str(),
            paste(&copied, -1.),
            EditError::InvalidAudioClipGeometry,
        ),
        (
            layer.as_str(),
            paste(&copied, f64::NAN),
            EditError::InvalidAudioClipGeometry,
        ),
        (group, paste(&copied, 6.), EditError::InvalidLayerTarget),
    ] {
        let patch = edit(&doc, target, op.clone());
        assert_eq!(doc.submit(patch).unwrap_err(), error, "{target} {op:?}");
        assert_eq!(xml(&doc), original);
        assert_eq!(doc.revision(), revision);
    }
    let patch = edit(&doc, &layer, paste(&copied, 6.));
    let added = doc.submit(patch).unwrap().unwrap();
    let ChangeKind::Selection(SelectionChange::Added { ref targets }) = added.kind else {
        panic!("expected a pasted clip");
    };
    // Everything but the start survives.
    let moved = copied.replacen("<csoundBeats>1<", "<csoundBeats>6<", 1);
    assert_eq!(doc.copy_track_item_xml(&targets[0]).unwrap(), moved);
    let pasted = doc.keyed_score_timeline()[0].layers[0].clips.clone();
    assert_eq!(pasted.last().unwrap().start_beat, Some(6.));
    doc.replay(&added.inverse).unwrap();
    assert_eq!(xml(&doc), original);

    // Only Track layers hold audio.
    let mut score = load(include_str!("../../../fixtures/sine.blue"), "sound");
    let before = xml(&score);
    let sound_layer = score.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let patch = edit(&score, &sound_layer, paste(&copied, 0.));
    assert_eq!(
        score.submit(patch).unwrap_err(),
        EditError::InvalidLayerTarget
    );
    assert_eq!(xml(&score), before);
}

#[test]
fn rename_preserves_clip_keys_media_and_interleaved_slots_through_replay() {
    let mut doc = load(XML, "rename");
    let original = xml(&doc);
    let saved = doc.history_state();
    let timeline = doc.keyed_score_timeline();
    let mut expected = timeline.clone();
    let clip = &mut expected[0].layers[0].clips[1];
    let key = clip.key.to_opaque_id();
    clip.name = "Room & voice".into();
    let rename = AudioClipEdit::Rename {
        name: clip.name.clone(),
    };
    let change = doc.submit(edit(&doc, &key, rename)).unwrap().unwrap();
    let edited = xml(&doc);
    let changed = doc.history_state();
    assert_ne!(changed, saved);
    assert_eq!(doc.keyed_score_timeline(), expected);
    assert_eq!(
        load(&edited, "reopened").keyed_score_timeline()[0].layers[0].clips[1].name,
        "Room & voice"
    );

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), changed);
    assert_eq!(xml(&doc), edited);
    assert_eq!(doc.keyed_score_timeline(), expected);
}
