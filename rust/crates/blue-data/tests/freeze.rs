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

#[test]
fn mixed_freeze_batch_toggles_each_slot_in_one_history_step() {
    let mut doc = fixture();
    let first = key(&doc, 0);
    let second = key(&doc, 1);
    let targets = doc.score_targets();
    let first_target = targets[0].id.clone();
    let second_target = targets[1].id.clone();
    let freeze_first = doc
        .freeze_operation(first_target.clone(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    doc.submit(freeze_first).unwrap().unwrap();
    let mixed = save(&doc);
    let mixed_state = doc.history_state();
    let revision = doc.revision();

    let freeze_second = doc
        .freeze_operation(second_target.clone(), "freeze1.wav".into(), 2, 2.1)
        .unwrap();
    let restore_first = doc.unfreeze_operation(format!("placement:{first_target}"));
    let batch = doc
        .freeze_batch_operation(vec![freeze_second, restore_first])
        .unwrap();
    let ProjectOperation::Freeze(ref patch) = batch else {
        panic!("expected a Freeze batch");
    };
    assert_eq!(patch.label(), "Freeze / Unfreeze SoundObjects");
    let changed = doc.submit(batch).unwrap().unwrap();
    assert_eq!(doc.revision(), revision + 1);
    assert_eq!(
        changed.kind,
        blue_data::project::ChangeKind::Freeze {
            text_targets: vec![second_target.clone(), first_target.clone()],
        }
    );
    assert_eq!(key(&doc, 0), first);
    assert_eq!(key(&doc, 1), second);
    assert_eq!(doc.freeze_mode(&first_target), Ok(FreezeMode::Freeze));
    assert_eq!(doc.freeze_mode(&second_target), Ok(FreezeMode::Unfreeze));
    let toggled = save(&doc);
    let toggled_state = doc.history_state();
    assert!(toggled.contains("<frozenWaveFileName>freeze1.wav</frozenWaveFileName>"));
    assert!(!toggled.contains("freeze0.wav"));
    let reopened = load(&toggled);
    assert_eq!(save(&reopened), toggled);
    let reopened_first = key(&reopened, 0).to_opaque_id();
    let reopened_second = key(&reopened, 1).to_opaque_id();
    assert_eq!(
        reopened.freeze_mode(&reopened_first),
        Ok(FreezeMode::Freeze)
    );
    assert_eq!(
        reopened.freeze_mode(&reopened_second),
        Ok(FreezeMode::Unfreeze)
    );

    let undone = doc.replay(&changed.inverse).unwrap();
    assert_eq!(doc.revision(), revision + 2);
    assert_eq!(undone.kind, changed.kind);
    assert_eq!(save(&doc), mixed);
    assert_eq!(doc.history_state(), mixed_state);
    assert_eq!(key(&doc, 0), first);
    assert_eq!(key(&doc, 1), second);
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(doc.revision(), revision + 3);
    assert_eq!(save(&doc), toggled);
    assert_eq!(doc.history_state(), toggled_state);
}

#[test]
fn all_frozen_selection_can_restore_after_reopening_without_media() {
    let mut doc = fixture();
    let original = save(&doc);
    let freeze_both = (0..2)
        .map(|slot| {
            doc.freeze_operation(
                key(&doc, slot).to_opaque_id(),
                format!("freeze{slot}.wav"),
                2,
                2.,
            )
            .unwrap()
        })
        .collect();
    let batch = doc.freeze_batch_operation(freeze_both).unwrap();
    doc.submit(batch).unwrap().unwrap();
    let frozen = save(&doc);
    let mut reopened = load(&frozen);
    let restore_both = (0..2)
        .map(|slot| reopened.unfreeze_operation(key(&reopened, slot).to_opaque_id()))
        .collect();
    let batch = reopened.freeze_batch_operation(restore_both).unwrap();
    let result = reopened.submit(batch).unwrap().unwrap();
    assert_eq!(save(&reopened), original);
    let undone = reopened.replay(&result.inverse).unwrap();
    assert_eq!(save(&reopened), frozen);
    reopened.replay(&undone.inverse).unwrap();
    assert_eq!(save(&reopened), original);
}

#[test]
fn batch_rejects_aliases_duplicate_artifacts_and_invalid_members_atomically() {
    let doc = fixture();
    let targets = doc.score_targets();
    let first_target = targets[0].id.clone();
    let second_target = targets[1].id.clone();
    let first = doc
        .freeze_operation(first_target.clone(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    let duplicate_target = doc
        .freeze_operation(
            format!("placement:{first_target}"),
            "freeze1.wav".into(),
            2,
            2.,
        )
        .unwrap();
    let duplicate_artifact = doc
        .freeze_operation(second_target.clone(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    let unsupported = doc.unfreeze_operation(second_target.clone());
    let nested = doc.freeze_batch_operation(vec![first.clone()]).unwrap();
    let plain_text = ProjectOperation::Text(doc.patch(None, ProjectEdit::default()));
    let foreign = fixture();
    let foreign = foreign.unfreeze_operation(key(&foreign, 1).to_opaque_id());
    let before = save(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    assert_eq!(
        doc.freeze_batch_operation(vec![]).unwrap_err(),
        EditError::EmptyScoreSelection
    );
    for (invalid, error) in [
        (duplicate_target, EditError::DuplicateScoreTarget),
        (duplicate_artifact, EditError::FreezeMediaReserved),
        (unsupported, EditError::FreezeOriginal),
        (nested, EditError::FreezePlacement),
        (plain_text, EditError::FreezePlacement),
        (foreign, EditError::WrongDocument),
    ] {
        assert_eq!(
            doc.freeze_batch_operation(vec![first.clone(), invalid])
                .unwrap_err(),
            error
        );
        assert_eq!(save(&doc), before);
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.revision(), revision);
    }
}

#[test]
fn prepared_batches_reject_stale_and_divergent_source_snapshots() {
    let mut doc = fixture();
    let targets = doc.score_targets();
    let first_target = targets[0].id.clone();
    let second_target = targets[1].id.clone();
    let first = doc
        .freeze_operation(first_target.clone(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    let second = doc
        .freeze_operation(second_target.clone(), "freeze1.wav".into(), 2, 2.)
        .unwrap();
    let prepared = doc
        .freeze_batch_operation(vec![first.clone(), second.clone()])
        .unwrap();
    let mut diverged = doc.clone();
    diverged.submit(second.clone()).unwrap().unwrap();
    doc.submit(first).unwrap().unwrap();
    assert_eq!(doc.revision(), diverged.revision());
    let local = doc.unfreeze_operation(first_target);
    let remote = diverged.unfreeze_operation(second_target);
    assert_eq!(
        doc.freeze_batch_operation(vec![local.clone(), remote])
            .unwrap_err(),
        EditError::HistoryStateMismatch
    );
    let before = save(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    assert_eq!(
        doc.freeze_batch_operation(vec![local, second]).unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(doc.submit(prepared).unwrap_err(), EditError::StaleRevision);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(save(&doc), before);
}

const TRACKER: &str = include_str!("../../../fixtures/tracker-freeze.blue");

#[test]
fn tracker_freeze_retains_grid_timing_identity_and_restores_without_audio() {
    let mut doc = load(TRACKER);
    let sibling = key(&doc, 0);
    let grid = key(&doc, 1);
    let id = grid.to_opaque_id();
    assert_eq!(doc.freeze_mode(&id), Ok(FreezeMode::Freeze));
    let xml = save(&doc);
    let live = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    for score in [&live, &disk] {
        assert!(
            score.lines().any(|line| line == "i1\t3.0\t1\t440\t0.2"),
            "{score}"
        );
    }
    let isolated = doc.clone().into_freeze_render_snapshot(&id).unwrap();
    let csd = isolated.to_disk_csd().unwrap();
    assert!(
        csd.lines().any(|line| line == "i1\t1.0\t1\t440\t0.2"),
        "{csd}"
    );
    assert!(!csd.contains("\t660\t"));
    let edit = doc
        .freeze_operation(id.clone(), "freeze0.wav".into(), 2, 2.)
        .unwrap();
    let before = doc.history_state();
    let changed = doc.submit(edit.clone()).unwrap().unwrap();
    let frozen = save(&doc);
    assert_eq!(doc.freeze_mode(&id), Ok(FreezeMode::Unfreeze));
    assert!(doc.sound_object_content(&id).is_err());
    assert_eq!(key(&doc, 0), sibling);
    assert_eq!(key(&doc, 1), grid);
    let object = &doc.keyed_score_timeline()[0].layers[0].objects[1];
    assert_eq!((object.start_beat, object.duration_beats), (2., 2.));
    let undo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(doc.history_state(), before);
    assert_eq!(save(&doc), xml);
    assert_eq!(doc.submit(edit).unwrap_err(), EditError::StaleRevision);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), frozen);

    let mut reopened = load(&frozen);
    assert_eq!(save(&reopened), frozen);
    let restored_key = key(&reopened, 1);
    let restore = reopened.unfreeze_operation(restored_key.to_opaque_id());
    reopened.submit(restore).unwrap().unwrap();
    assert_eq!(key(&reopened, 1), restored_key);
    assert_eq!(save(&reopened), xml);
    assert_eq!(reopened.to_csd().unwrap(), live);
    assert_eq!(reopened.to_disk_csd().unwrap(), disk);
}

#[test]
fn tracker_freeze_rejects_a_processed_context_before_staging() {
    let doc = load(&TRACKER.replace(
        "</blueData>",
        "<globalOrcSco><globalSco>f 1 0 16 10 1</globalSco></globalOrcSco></blueData>",
    ));
    let target = key(&doc, 1).to_opaque_id();
    assert_eq!(
        doc.freeze_mode(&target),
        Err(EditError::FreezeRenderContext)
    );
    assert_eq!(
        doc.into_freeze_render_snapshot(&target).unwrap_err(),
        EditError::FreezeRenderContext
    );
}
