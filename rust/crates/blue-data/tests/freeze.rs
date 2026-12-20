use blue_data::project::{
    EditError, FreezeMode, HostReply, HostRequest, PlacementKey, ProjectDocument, ProjectEdit,
    ProjectOperation,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn load(source: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(source, "freeze.blue", "freeze");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn key(doc: &ProjectDocument, slot: usize) -> PlacementKey {
    doc.keyed_score_timeline()[0].layers[0].objects[slot]
        .key
        .clone()
}

fn fixture() -> ProjectDocument {
    let (_, tail) = SINE
        .split_once(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let (object, _) = tail.split_once("</soundObject>").unwrap();
    let another = format!(
        r#"<soundObject type="blue.soundObject.GenericScore">{}</soundObject>"#,
        object.replace("440", "660")
    );
    load(&SINE.replace("</soundLayer>", &format!("{another}</soundLayer>")))
}

#[test]
fn freeze_isolates_one_same_name_placement_and_restores_exact_history() {
    let mut doc = fixture();
    let first = key(&doc, 0);
    let second = key(&doc, 1);
    let target = second.to_opaque_id();
    let before = save(&doc);
    let saved_state = doc.history_state();

    let prepared = doc.clone().into_freeze_render_snapshot(&target).unwrap();
    let csd = prepared.to_disk_csd().unwrap();
    assert!(!csd.contains("\t440\t"));
    assert!(csd.contains("\t660\t"));
    assert_eq!(save(&doc), before);

    let operation = doc
        .freeze_operation(target.clone(), "freeze0.wav".into(), 2, 2.1)
        .unwrap();
    let freeze = doc.submit(operation.clone()).unwrap().unwrap();
    let frozen_state = doc.history_state();
    assert_ne!(frozen_state, saved_state);
    assert_eq!(key(&doc, 0), first);
    assert_eq!(key(&doc, 1), second);
    assert_eq!(doc.score_targets().len(), 1);
    assert_eq!(doc.freeze_mode(&target), Ok(FreezeMode::Unfreeze));
    let frozen = save(&doc);
    assert!(frozen.contains("<frozenWaveFileName>freeze0.wav</frozenWaveFileName>"));
    assert!(frozen.contains("<score>i1 0 2 660 0.2</score>"));

    let undo = doc.replay(&freeze.inverse).unwrap();
    assert_eq!(doc.history_state(), saved_state);
    assert_eq!(save(&doc), before);
    assert_eq!(doc.submit(operation).unwrap_err(), EditError::StaleRevision);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), frozen);
    assert_eq!(doc.history_state(), frozen_state);

    let unfreeze = doc
        .submit(doc.unfreeze_operation(target.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(key(&doc, 1), second);
    let undo = doc.replay(&unfreeze.inverse).unwrap();
    assert_eq!(doc.history_state(), frozen_state);
    assert_eq!(save(&doc), frozen);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), before);
}

#[test]
fn saved_wrapper_plays_only_verified_wave_and_can_restore_source_without_media() {
    let mut doc = fixture();
    let target = key(&doc, 1).to_opaque_id();
    let edit = doc
        .freeze_operation(target, "freeze0.wav".into(), 2, 2.1)
        .unwrap();
    doc.submit(edit).unwrap().unwrap();
    let frozen = save(&doc);
    let mut reopened = load(&frozen);
    let target = key(&reopened, 1).to_opaque_id();
    assert_eq!(save(&reopened), frozen);
    assert!(
        reopened
            .to_disk_csd()
            .unwrap_err()
            .message
            .contains("FrozenSoundObject")
    );
    for disk in [false, true] {
        let csd = reopened
            .compile_with_host(disk, &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("unexpected host request: {request:?}");
                };
                assert_eq!(path, "freeze0.wav");
                Ok(HostReply::Audio {
                    path: "/project/media \"study\".wav".into(),
                    channels: 2,
                    sample_rate: 44100,
                    frames: 92610,
                })
            })
            .unwrap();
        assert!(csd.contains("diskin2\t\"/project/media \\\"study\\\".wav\""));
        assert!(csd.contains("\t440\t"));
        assert!(!csd.contains("\t660\t"));

        let error = reopened
            .compile_with_host(disk, &mut |_| Err("missing WAV".into()))
            .unwrap_err();
        assert!(error.message.contains("missing WAV"));
    }
    reopened
        .submit(reopened.unfreeze_operation(target))
        .unwrap()
        .unwrap();
    assert!(reopened.to_disk_csd().unwrap().contains("\t660\t"));
}

#[test]
fn invalid_or_stale_freeze_does_not_change_project_or_redo() {
    let mut doc = fixture();
    let target = key(&doc, 0).to_opaque_id();
    let before = save(&doc);
    let change = doc
        .submit(ProjectOperation::Text(doc.patch(
            None,
            ProjectEdit {
                title: Some("New title".into()),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap();
    let undo = doc.replay(&change.inverse).unwrap();
    let revision = doc.revision();
    for (file, channels, seconds, error) in [
        ("../freeze0.wav", 2, 1., EditError::FreezeMedia),
        ("freeze0.wav", 3, 1., EditError::FreezeMedia),
        ("freeze0.wav", 2, f64::NAN, EditError::FreezeDuration),
    ] {
        assert_eq!(
            doc.freeze_operation(target.clone(), file.into(), channels, seconds)
                .unwrap_err(),
            error
        );
    }
    assert_eq!(
        doc.submit(doc.unfreeze_operation(target)).unwrap_err(),
        EditError::FreezeOriginal
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert!(save(&doc).contains("New title"));
}

#[test]
fn isolated_render_cannot_submit_live_edits_or_reuse_live_history() {
    let mut live = fixture();
    let change = live
        .submit(ProjectOperation::Text(live.patch(
            None,
            ProjectEdit {
                title: Some("Live project".into()),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap();
    let title_before = save(&live);
    let live_selection = key(&live, 1).to_opaque_id();
    let mut isolated = live
        .clone()
        .into_freeze_render_snapshot(&live_selection)
        .unwrap();
    assert_ne!(isolated.document_id(), live.document_id());
    assert_ne!(isolated.history_state(), live.history_state());
    assert_eq!(
        isolated.replay(&change.inverse).unwrap_err(),
        EditError::WrongDocument
    );

    let scratch_target = isolated.score_targets()[0].id.clone();
    let scratch_edit = ProjectOperation::Text(isolated.patch(
        Some(scratch_target),
        ProjectEdit {
            score_text: Some("i1 0 2 110 0.2".into()),
            ..Default::default()
        },
    ));
    assert_eq!(
        live.submit(scratch_edit).unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!(save(&live), title_before);
    assert!(isolated.to_disk_csd().unwrap().contains("\t660\t"));
}

#[test]
fn freeze_rejects_disk_channels_that_do_not_fit_realtime() {
    let xml = SINE.replace("<channels>2</channels>", "<channels>1</channels>");
    let doc = load(&xml);
    let target = key(&doc, 0).to_opaque_id();
    assert_eq!(
        doc.clone()
            .into_freeze_render_snapshot(&target)
            .unwrap_err(),
        EditError::FreezeChannels
    );
    assert_eq!(
        doc.freeze_operation(target, "freeze0.wav".into(), 2, 2.)
            .unwrap_err(),
        EditError::FreezeChannels
    );
}

#[test]
fn freeze_cannot_supply_an_artifact_referenced_by_inactive_or_nested_sources() {
    let xml = SINE.replace(
        "</soundLayer>",
        r#"</soundLayer>
        <soundLayer name="Muted" muted="true">
          <soundObject type="FrozenSoundObject">
            <frozenWaveFileName>./freeze0.wav</frozenWaveFileName>
            <soundObject type="AudioFile"><soundFileName>lost\FREEZE1.WAV</soundFileName></soundObject>
          </soundObject>
        </soundLayer>"#,
    );
    let xml = xml.replacen(
        "<score>",
        r#"<soundObjectLibrary><soundObject type="AudioFile">
            <soundFileName>/missing/freeze2.wav</soundFileName>
        </soundObject></soundObjectLibrary><score>"#,
        1,
    );
    let doc = load(&xml);
    let target = key(&doc, 0).to_opaque_id();
    let paths = doc.project().unwrap().stored_audio_paths();
    assert!(paths.contains("./freeze0.wav"));
    assert!(paths.contains(r"lost\FREEZE1.WAV"));
    assert!(paths.contains("/missing/freeze2.wav"));
    for file in ["freeze0.wav", "freeze1.wav", "freeze2.wav"] {
        assert_eq!(
            doc.freeze_operation(target.clone(), file.into(), 2, 2.)
                .unwrap_err(),
            EditError::FreezeMediaReserved
        );
    }
    assert!(
        doc.freeze_operation(target, "freeze3.wav".into(), 2, 2.)
            .is_ok()
    );
}

#[test]
fn frozen_instance_counts_its_extra_level_in_the_expansion_depth() {
    fn instance(id: usize, reference: Option<usize>) -> String {
        let definition = reference.map_or_else(String::new, |id| format!(" objRefId=\"{id}\""));
        format!(
            r#"<soundObject type="Instance"{definition}>
                <subjectiveDuration>2</subjectiveDuration>
                <soundObjectReference soundObjectLibraryID="{id}"/>
            </soundObject>"#
        )
    }
    let mut definitions = (0..61)
        .map(|id| instance(id + 1, Some(id)))
        .collect::<String>();
    definitions.push_str(
        r#"<soundObject type="GenericScore" objRefId="61">
            <subjectiveDuration>2</subjectiveDuration><score>i1 0 2 440 0.2</score>
        </soundObject>"#,
    );
    let xml = SINE
        .replacen(
            "\n  <score>",
            &format!("\n  <soundObjectLibrary>{definitions}</soundObjectLibrary>\n  <score>"),
            1,
        )
        .replace(
            "</soundLayer>",
            &format!("{}{}</soundLayer>", instance(0, None), instance(1, None)),
        );
    let mut doc = load(&xml);
    let before = save(&doc);
    let revision = doc.revision();
    assert_eq!(
        doc.freeze_operation(key(&doc, 1).to_opaque_id(), "freeze0.wav".into(), 2, 2.)
            .unwrap_err(),
        EditError::InvalidSharedSoundObjectReference
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), before);

    let allowed = doc
        .freeze_operation(key(&doc, 2).to_opaque_id(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    doc.submit(allowed).unwrap().unwrap();
    let frozen = save(&doc);
    assert_eq!(save(&load(&frozen)), frozen);
}

#[test]
fn freeze_patch_rejects_a_divergent_snapshot_at_the_same_revision() {
    let mut left = fixture();
    let mut right = left.clone();
    let placement = key(&left, 1);
    let target = placement.to_opaque_id();
    let text_target = left
        .score_targets()
        .into_iter()
        .find(|entry| left.score_placement_key(&entry.id).as_ref() == Some(&placement))
        .unwrap()
        .id;
    for (doc, pitch) in [(&mut left, 700), (&mut right, 800)] {
        let operation = ProjectOperation::Text(doc.patch(
            Some(text_target.clone()),
            ProjectEdit {
                score_text: Some(format!("i1 0 2 {pitch} 0.2")),
                ..Default::default()
            },
        ));
        doc.submit(operation).unwrap().unwrap();
    }
    assert_eq!(left.document_id(), right.document_id());
    assert_eq!(left.revision(), right.revision());
    assert_ne!(left.history_state(), right.history_state());
    let operation = left
        .freeze_operation(target, "freeze0.wav".into(), 2, 2.)
        .unwrap();
    let before = save(&right);
    let state = right.history_state();
    assert_eq!(
        right.submit(operation).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_eq!(right.history_state(), state);
    assert_eq!(save(&right), before);
}

#[test]
fn frozen_media_overlapping_a_fractional_render_start_plays_from_zero() {
    let xml = SINE
        .replace("blue.soundObject.GenericScore", "FrozenSoundObject")
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<numChannels>2</numChannels><frozenWaveFileName>freeze0.wav</frozenWaveFileName>",
        )
        .replace(
            "            <csoundBeats>0</csoundBeats>",
            "            <csoundBeats>0.2</csoundBeats>",
        )
        .replace(
            "</blueData>",
            "<renderStartTime>0.9</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
        );
    let doc = load(&xml);
    let csd = doc
        .compile_with_host(false, &mut |request| {
            assert_eq!(
                request,
                HostRequest::Audio {
                    path: "freeze0.wav".into()
                }
            );
            Ok(HostReply::Audio {
                path: "/project/freeze0.wav".into(),
                channels: 2,
                sample_rate: 44100,
                frames: 88200,
            })
        })
        .unwrap();
    let event = csd.lines().find(|line| line.starts_with("i2\t"));
    let fields: Vec<_> = event
        .expect("overlapping WAV should play")
        .split('\t')
        .collect();
    assert_eq!(fields[1], "0.0");
    assert!((fields[2].parse::<f64>().unwrap() - 1.3).abs() < 1e-12);
    assert!((fields[3].parse::<f64>().unwrap() - 0.7).abs() < 1e-12);
}
