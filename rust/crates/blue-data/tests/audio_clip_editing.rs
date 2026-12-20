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
