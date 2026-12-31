use blue_data::project::{
    ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOperation, ScoreClipboard,
    SelectionChange, SelectionEdit, SelectionMove, SelectionPatch,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "selection.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn fixture() -> String {
    XML.replace(
        "\n  </score>",
        r#"<trackLayerGroup uniqueId="tracks"><tracks>
             <track uniqueId="mixed">
               <audioClip><audioFile>opening.wav</audioFile><duration>1</duration></audioClip>
               <soundObject type="blue.soundObject.GenericScore">
                 <name>Mixed Alpha</name>
                 <startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>
                 <subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration>
                 <score>i1 0 2 880 0.2</score>
               </soundObject>
               <audioClip><audioFile>middle.wav</audioFile><duration>1</duration></audioClip>
               <soundObject type="blue.soundObject.GenericScore">
                 <name>Mixed Beta</name>
                 <startTime>3</startTime>
                 <score>i1 0 2 990 0.2</score>
               </soundObject>
               <audioClip><audioFile>closing.wav</audioFile><duration>1</duration></audioClip>
             </track>
             <track uniqueId="destination">
               <audioClip><audioFile>destination.wav</audioFile><duration>1</duration></audioClip>
             </track>
           </tracks></trackLayerGroup></score>"#,
    )
}

fn selection(
    document: &mut ProjectDocument,
    edit: SelectionEdit,
) -> Result<Option<ProjectChange>, EditError> {
    let patch = document.selection_patch(edit);
    document.submit(ProjectOperation::Selection(patch))
}

fn changed(result: ProjectChange) -> SelectionChange {
    let ChangeKind::Selection(change) = result.kind else {
        panic!("expected a score selection change");
    };
    change
}

#[test]
fn track_transforms_restore_interleaved_starts_keys_and_units() {
    use blue_data::project::SelectionTransform::*;
    let xml = fixture().replace(
        "opening.wav</audioFile><duration>1",
        r#"opening.wav</audioFile><startTime type="SECONDS"><totalSeconds>5</totalSeconds></startTime><duration>3"#,
    );
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let clip = row.clips[0].key.to_opaque_id();
    let object = row.objects[0].target.clone().unwrap();
    let before = save(&doc);
    let saved = doc.history_state();
    for (transform, expected) in [
        (AlignLeft, [1., 1.]),
        (AlignCenter, [3.5, 3.]),
        (AlignRight, [6., 5.]),
        (FollowTheLeader, [1., 3.]),
        (Reverse, [6., 1.]),
        (Shift { beats: 1. }, [2., 6.]),
    ] {
        let op = SelectionEdit::Transform {
            targets: vec![object.clone(), clip.clone()],
            transform,
        };
        let patch = doc.selection_patch(op.clone());
        let commit = selection(&mut doc, op).unwrap().unwrap();
        let after = doc.keyed_score_timeline();
        let edited = &after[1].layers[0];
        assert_eq!(
            [
                edited.objects[0].start_beat,
                edited.clips[0].start_beat.unwrap()
            ],
            expected
        );
        assert_eq!(edited.objects[0].key, row.objects[0].key);
        assert_eq!(edited.clips[0].key, row.clips[0].key);
        assert_eq!(edited.clips[0].media, row.clips[0].media);
        assert_eq!(edited.clips[0].duration_beats, Some(3.));
        assert_eq!(edited.objects[1], row.objects[1]);
        assert_eq!(edited.clips[1..], row.clips[1..]);
        let xml = save(&doc);
        in_order(
            &xml,
            &[
                "opening.wav",
                "Mixed Alpha",
                "middle.wav",
                "Mixed Beta",
                "closing.wav",
            ],
        );
        assert!(xml.contains(r#"<startTime type="SECONDS">"#));
        assert!(xml.contains(r#"<startTime type="FRAME">"#));
        assert_eq!(save(&load(&xml)), xml);
        assert_eq!(
            doc.submit(ProjectOperation::Selection(patch)).unwrap_err(),
            EditError::StaleRevision
        );
        let undo = doc.replay(&commit.inverse).unwrap();
        assert_eq!(doc.history_state(), saved);
        assert_eq!(doc.keyed_score_timeline(), initial);
        assert_eq!(save(&doc), before);
        let redo = doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), after);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(
            changed(redo),
            SelectionChange::Moved {
                targets: vec![clip.clone(), object.clone()]
            }
        );
    }
}

#[test]
fn track_follow_uses_playback_spans_but_keeps_authored_seconds_positions() {
    use blue_data::project::SelectionTransform::*;
    let xml = fixture()
        .replace("</blueData>", "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco></blueData>")
        .replace("opening.wav</audioFile><duration>1</duration>", r#"opening.wav</audioFile>
            <audioDuration>4</audioDuration>
            <audioTiming version="1" mode="original" endSeconds="1"/>
            <startTime type="SECONDS"><totalSeconds>0</totalSeconds></startTime>
            <subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>"#)
        .replace("<startTime>3</startTime>", "<startTime>5</startTime>");
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    assert_eq!(row.clips[0].duration_beats, Some(2.));
    assert_eq!(
        doc.score_layer_entries(&[1], 0, 10).unwrap()[0].duration_beats,
        2.
    );
    let clip = row.clips[0].key.to_opaque_id();
    let follow = SelectionEdit::Transform {
        targets: vec![clip.clone(), row.objects[1].target.clone().unwrap()],
        transform: FollowTheLeader,
    };
    let aligned = selection(&mut doc, follow).unwrap().unwrap();
    assert_eq!(
        doc.keyed_score_timeline()[1].layers[0].objects[1].start_beat,
        2.
    );
    let shift = SelectionEdit::Transform {
        targets: vec![clip],
        transform: Shift { beats: 1. },
    };
    let moved = selection(&mut doc, shift).unwrap().unwrap();
    let edited = doc.keyed_score_timeline();
    let excerpt = &edited[1].layers[0].clips[0];
    assert_eq!(excerpt.start_beat, Some(1.));
    assert_eq!(excerpt.duration_beats, Some(2.));
    assert_eq!(excerpt.media, row.clips[0].media);
    assert!(save(&doc).contains(r#"<startTime type="SECONDS">"#));
    assert_eq!(
        load(&save(&doc)).keyed_score_timeline()[1].layers[0].clips[0].start_beat,
        Some(1.)
    );
    doc.replay(&moved.inverse).unwrap();
    doc.replay(&aligned.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), initial);
}

#[test]
fn follow_packs_the_next_track_item_against_the_moved_excerpt() {
    // The excerpt starts in the 60 BPM region. Follow moves it to the
    // earlier 120 BPM plateau where a second occupies two beats.
    let xml = fixture()
        .replace("</blueData>", "<globalOrcSco><globalSco>t 0 120 4 120 5 60</globalSco></globalOrcSco></blueData>")
        .replace("middle.wav</audioFile><duration>1</duration>", r#"middle.wav</audioFile>
            <audioDuration>4</audioDuration><audioTiming version="1" mode="original" endSeconds="1"/>
            <startTime>6</startTime><subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>"#)
        .replace("closing.wav</audioFile><duration>", "closing.wav</audioFile><startTime>9</startTime><duration>");
    let mut doc = load(&xml);
    let original = doc.keyed_score_timeline();
    let clips = &original[1].layers[0].clips;
    assert_eq!(clips[1].duration_beats, Some(1.));
    let result = selection(
        &mut doc,
        SelectionEdit::Transform {
            targets: clips
                .iter()
                .rev()
                .map(|clip| clip.key.to_opaque_id())
                .collect(),
            transform: blue_data::project::SelectionTransform::FollowTheLeader,
        },
    )
    .unwrap()
    .unwrap();
    let check = |doc: &ProjectDocument| {
        let snapshot = doc.keyed_score_timeline();
        let clips = &snapshot[1].layers[0].clips;
        assert_eq!(clips[1].start_beat, Some(1.));
        assert_eq!(clips[1].duration_beats, Some(2.));
        assert_eq!(clips[2].start_beat, Some(3.));
    };
    check(&doc);
    check(&load(&save(&doc)));
    let undo = doc.replay(&result.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
    doc.replay(&undo.inverse).unwrap();
    check(&doc);
}

#[test]
fn track_alignment_retains_fractional_anchors_and_redo() {
    use blue_data::project::SelectionTransform::*;
    let xml = fixture()
        .replace(
            "<duration>1</duration>",
            "<start>0.1</start><duration>1</duration>",
        )
        .replace(
            "closing.wav</audioFile><start>0.1</start><duration>1",
            "closing.wav</audioFile><start>0.3</start><duration>0.5",
        );
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let mut keys: Vec<_> = row
        .clips
        .iter()
        .take(2)
        .map(|c| c.key.to_opaque_id())
        .collect();
    let edit = |transform, keys: &[String]| SelectionEdit::Transform {
        targets: keys.to_vec(),
        transform,
    };
    let change = selection(&mut doc, edit(Shift { beats: 1. }, &keys))
        .unwrap()
        .unwrap();
    let undo = doc.replay(&change.inverse).unwrap();
    let revision = doc.revision();
    for align in [AlignRight, AlignCenter] {
        assert!(selection(&mut doc, edit(align, &keys)).unwrap().is_none());
    }
    assert_eq!(doc.revision(), revision);
    let redo = doc.replay(&undo.inverse).unwrap();
    doc.replay(&redo.inverse).unwrap();
    keys.push(row.clips[2].key.to_opaque_id());
    for align in [AlignRight, AlignCenter] {
        let result = selection(&mut doc, edit(align, &keys)).unwrap().unwrap();
        assert_eq!(
            doc.keyed_score_timeline()[1].layers[0].clips[0].start_beat,
            Some(0.1)
        );
        doc.replay(&result.inverse).unwrap();
    }
    assert_eq!(doc.keyed_score_timeline(), initial);
}

#[test]
fn track_reverse_rounds_clock_fields_after_reflecting_the_occupied_interval() {
    use blue_data::project::SelectionTransform::*;
    let xml = fixture()
        .replace("opening.wav</audioFile><duration>1", "opening.wav</audioFile><start>2</start><duration>1.9375")
        .replace(r#"<startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>"#, r#"<startTime type="TIME"><hours>0</hours><minutes>0</minutes><seconds>0</seconds><milliseconds>100</milliseconds></startTime>"#)
        .replace("<totalSeconds>2</totalSeconds>", "<totalSeconds>1</totalSeconds>");
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let reverse = SelectionEdit::Transform {
        targets: vec![
            row.objects[0].target.clone().unwrap(),
            row.clips[0].key.to_opaque_id(),
        ],
        transform: Reverse,
    };
    let change = selection(&mut doc, reverse).unwrap().unwrap();
    assert!(save(&doc).contains("<milliseconds>937</milliseconds>"));
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), initial);
}

#[test]
fn track_objects_use_interval_reflection_without_selected_audio() {
    use blue_data::project::SelectionTransform::*;
    let xml = fixture().replace(
        "<startTime>3</startTime>",
        "<startTime>5</startTime><subjectiveDuration>3</subjectiveDuration>",
    );
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let edit = SelectionEdit::Transform {
        targets: row
            .objects
            .iter()
            .map(|o| o.target.clone().unwrap())
            .collect(),
        transform: Reverse,
    };
    let change = selection(&mut doc, edit).unwrap().unwrap();
    let after = doc.keyed_score_timeline();
    let edited = &after[1].layers[0];
    assert_eq!(edited.objects[0].start_beat, 6.);
    assert_eq!(edited.objects[1].start_beat, 1.);
    assert_eq!(edited.clips, row.clips);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), initial);
}

#[test]
fn track_clip_shift_and_cross_row_follow_preserve_owners() {
    use blue_data::project::SelectionTransform::*;
    let mut doc = load(&fixture());
    let initial = doc.keyed_score_timeline();
    let rows = &initial[1].layers;
    let destination = rows[1].clips[0].key.to_opaque_id();
    let shift = SelectionEdit::Transform {
        targets: vec![destination.clone()],
        transform: Shift { beats: 5. },
    };
    let moved = selection(&mut doc, shift).unwrap().unwrap();
    let follow = SelectionEdit::Transform {
        targets: vec![destination, rows[0].objects[0].target.clone().unwrap()],
        transform: FollowTheLeader,
    };
    let aligned = selection(&mut doc, follow).unwrap().unwrap();
    let after = doc.keyed_score_timeline();
    assert_eq!(after[1].layers[1].clips[0].start_beat, Some(3.));
    assert_eq!(after[1].layers[1].clips[0].key, rows[1].clips[0].key);
    assert_eq!(after[1].layers[0], rows[0]);
    doc.replay(&aligned.inverse).unwrap();
    assert_eq!(
        doc.keyed_score_timeline()[1].layers[1].clips[0].start_beat,
        Some(5.)
    );
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), initial);
}

#[test]
fn track_audio_replacement_checks_effective_target_span_before_swapping() {
    let base = fixture().replace(
        "</blueData>",
        "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco></blueData>",
    );
    let bounded = r#"<audioDuration>4</audioDuration><audioTiming version="1" mode="original" endSeconds="1"/>
        <subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>"#;
    for placement in [bounded, "<duration>0</duration>"] {
        let mut doc = load(&base.replace(
            "closing.wav</audioFile><duration>1</duration>",
            &format!("closing.wav</audioFile>{placement}"),
        ));
        let initial = doc.keyed_score_timeline();
        let row = &initial[1].layers[0];
        if placement == bounded {
            assert_eq!(row.clips[2].duration_beats, Some(2.));
        }
        let xml = doc
            .copy_track_item_xml(&row.clips[0].key.to_opaque_id())
            .unwrap();
        let targets = vec![
            row.clips[1].key.to_opaque_id(),
            row.clips[2].key.to_opaque_id(),
        ];
        let saved = save(&doc);
        let state = doc.history_state();
        let version = doc.revision();
        assert!(!doc.can_replace_track_audio(&targets, &xml));
        assert_eq!(
            selection(&mut doc, SelectionEdit::ReplaceTrackAudio { targets, xml }).unwrap_err(),
            EditError::InvalidAudioClipGeometry
        );
        assert_eq!(save(&doc), saved);
        assert_eq!(doc.keyed_score_timeline(), initial);
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.revision(), version);
    }
}

#[test]
fn track_audio_replacement_accepts_identical_fractional_endpoints() {
    let mut doc = load(&fixture().replace(
        "closing.wav</audioFile><duration>1</duration>",
        r#"closing.wav</audioFile><startTime>5</startTime><audioDuration>4</audioDuration>
           <audioTiming version="1" mode="original" endSeconds="0.1"/>
           <subjectiveDuration type="SECONDS"><totalSeconds>0.1</totalSeconds></subjectiveDuration>"#,
    ));
    let timeline = doc.keyed_score_timeline();
    let clips = &timeline[1].layers[0].clips;
    let targets = vec![clips[2].key.to_opaque_id()];
    let xml = doc
        .copy_track_item_xml(&clips[0].key.to_opaque_id())
        .unwrap();
    assert!(doc.can_replace_track_audio(&targets, &xml));
    let change = selection(&mut doc, SelectionEdit::ReplaceTrackAudio { targets, xml })
        .unwrap()
        .unwrap();
    let result = &doc.keyed_score_timeline()[1].layers[0].clips[2];
    assert_eq!(result.start_beat, Some(5.));
    assert_eq!(result.duration_beats, Some(0.1));
    assert_eq!(
        result.start_beat.unwrap() + result.duration_beats.unwrap(),
        5.1
    );
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), timeline);
}

#[test]
fn track_audio_replacement_keeps_donor_excerpt_and_rejects_a_known_overrun() {
    let mut doc = load(&fixture());
    let initial = doc.keyed_score_timeline();
    let target = initial[1].layers[0].clips[2].key.to_opaque_id();
    let payload = r#"<audioClip><audioFile>offline.wav</audioFile><audioDuration>4</audioDuration>
        <fileStart>1</fileStart><audioTiming version="1" mode="original" endSeconds="3"/>
        <subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration></audioClip>"#;
    let edit = |xml| SelectionEdit::ReplaceTrackAudio {
        targets: vec![target.clone()],
        xml,
    };
    let overrun = payload.replace("<audioDuration>4", "<audioDuration>2");
    let before = save(&doc);
    assert!(selection(&mut doc, edit(overrun)).is_err());
    assert_eq!(save(&doc), before);
    assert_eq!(doc.keyed_score_timeline(), initial);
    let commit = selection(&mut doc, edit(payload.to_owned()))
        .unwrap()
        .unwrap();
    let saved = save(&doc);
    assert!(saved.contains("offline.wav"));
    assert!(saved.contains(r#"endSeconds="3"#));
    assert_eq!(save(&load(&saved)), saved);
    doc.replay(&commit.inverse).unwrap();
    assert_eq!(save(&doc), before);
}

#[test]
fn track_audio_replacement_preserves_slots_units_and_history_and_rejects_a_bad_batch() {
    let xml = fixture().replace(
        "closing.wav</audioFile><duration>1</duration>",
        r#"closing.wav</audioFile><startTime type="SECONDS"><totalSeconds>2.5</totalSeconds></startTime><subjectiveDuration type="SECONDS"><totalSeconds>1.5</totalSeconds></subjectiveDuration><looping>false</looping>"#,
    );
    let mut doc = load(&xml);
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let donor = row.clips[0].key.to_opaque_id();
    let first = row.clips[1].key.to_opaque_id();
    let second = row.clips[2].key.to_opaque_id();
    let payload = doc.copy_track_item_xml(&donor).unwrap();
    let targets = vec![first.clone(), second.clone()];
    assert!(doc.can_replace_track_audio(&targets, &payload));
    let edit = |targets, xml| SelectionEdit::ReplaceTrackAudio { targets, xml };
    let before = save(&doc);
    let commit = selection(&mut doc, edit(targets.clone(), payload.clone()))
        .unwrap()
        .unwrap();
    let after = doc.keyed_score_timeline();
    let replaced = &after[1].layers[0];
    assert_eq!(replaced.objects, row.objects);
    assert_eq!(replaced.clips[0], row.clips[0]);
    assert_ne!(replaced.clips[1].key, replaced.clips[2].key);
    for i in 1..=2 {
        assert_ne!(replaced.clips[i].key, row.clips[i].key);
        assert_eq!(replaced.clips[i].start_beat, row.clips[i].start_beat);
        assert_eq!(
            replaced.clips[i].duration_beats,
            row.clips[i].duration_beats
        );
    }
    let saved = save(&doc);
    assert_eq!(saved.matches("opening.wav").count(), 3);
    for field in ["<totalSeconds>2.5", "<totalSeconds>1.5"] {
        assert!(before.contains(field));
        assert_eq!(saved.matches(field).count(), before.matches(field).count());
    }
    assert_eq!(save(&load(&saved)), saved);
    let undo = doc.replay(&commit.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.keyed_score_timeline(), initial);
    let state = doc.history_state();
    let revision = doc.revision();
    let short = "<audioClip><audioFile>missing.wav</audioFile><audioDuration>1</audioDuration><looping>false</looping><duration>1</duration></audioClip>";
    for (ids, xml, reason) in [
        (targets.clone(), short, EditError::InvalidAudioClipGeometry),
        (
            targets.clone(),
            "<audioClip><audioFile>missing.wav</audioFile><duration>0</duration></audioClip>",
            EditError::InvalidAudioClipGeometry,
        ),
        (
            targets.clone(),
            "<soundObject/>",
            EditError::InvalidClipContent,
        ),
        (
            vec![first.clone(), first.clone()],
            &payload,
            EditError::DuplicateScoreTarget,
        ),
        (
            vec![first, row.objects[0].target.clone().unwrap()],
            &payload,
            EditError::InvalidClipTarget,
        ),
    ] {
        assert!(!doc.can_replace_track_audio(&ids, xml));
        assert_eq!(
            selection(&mut doc, edit(ids, xml.to_owned())).unwrap_err(),
            reason
        );
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.revision(), revision);
        assert_eq!(save(&doc), before);
        assert_eq!(doc.keyed_score_timeline(), initial);
    }
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), after);
    assert_eq!(save(&doc), saved);
}

#[test]
fn track_ties_follow_authored_order_and_rejections_preserve_redo() {
    use blue_data::project::SelectionTransform::*;
    let mut doc = load(&fixture());
    let initial = doc.keyed_score_timeline();
    let row = &initial[1].layers[0];
    let clip = row.clips[1].key.to_opaque_id();
    let object = row.objects[0].target.clone().unwrap();
    let root = initial[0].layers[0].objects[0].target.clone().unwrap();
    let before = save(&doc);
    let transform = |targets, transform| SelectionEdit::Transform { targets, transform };
    let commit = selection(
        &mut doc,
        transform(
            vec![
                object.clone(),
                clip.clone(),
                row.clips[0].key.to_opaque_id(),
            ],
            FollowTheLeader,
        ),
    )
    .unwrap()
    .unwrap();
    let after = doc.keyed_score_timeline();
    let moved = &after[1].layers[0];
    assert_eq!(moved.clips[0].start_beat, Some(0.));
    assert_eq!(moved.clips[1].start_beat, Some(1.));
    assert_eq!(moved.objects[0].start_beat, 2.);
    let undo = doc.replay(&commit.inverse).unwrap();
    let revision = doc.revision();
    let state = doc.history_state();
    assert!(
        selection(&mut doc, transform(vec![clip.clone()], Shift { beats: 0. }))
            .unwrap()
            .is_none()
    );
    for (op, error) in [
        (
            transform(vec![object.clone(), clip.clone()], Shift { beats: -1. }),
            EditError::InvalidAudioClipGeometry,
        ),
        (
            transform(vec![clip.clone(), clip.clone()], Reverse),
            EditError::DuplicateScoreTarget,
        ),
        (
            transform(vec![root, object.clone()], Reverse),
            EditError::MixedScoreSurfaces,
        ),
        (
            SelectionEdit::SetSubjectiveDurationToObjective {
                targets: vec![object, clip.clone()],
            },
            EditError::InvalidScoreTarget,
        ),
        (
            SelectionEdit::ConvertToPolyObject {
                targets: vec![clip],
                layer: initial[0].layers[0].key.to_opaque_id(),
            },
            EditError::InvalidScoreTarget,
        ),
    ] {
        assert_eq!(selection(&mut doc, op).unwrap_err(), error);
    }
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), after);
}

#[test]
fn selection_geometry_and_grouping_restore_keys_and_reject_stale_edits() {
    use blue_data::project::SelectionTransform::*;
    let xml=XML.replacen("<soundLayer name=\"Layer 1\">",r#"<soundLayer name="Layer 1"><soundObject type="blue.soundObject.GenericScore"><name>Second</name><startTime>4</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 660 0.2</score></soundObject>"#,1);
    let mut doc = load(&xml);
    let original = doc.keyed_score_timeline();
    let row = &original[0].layers[0];
    let targets: Vec<_> = row
        .objects
        .iter()
        .filter_map(|o| o.target.clone())
        .collect();
    assert_eq!(targets.len(), 2);
    let before = save(&doc);
    let saved = doc.history_state();
    for (transform, expected) in [
        (AlignLeft, [0., 0.]),
        (AlignCenter, [2.25, 1.75]),
        (AlignRight, [4., 3.]),
        (FollowTheLeader, [2., 0.]),
        (Reverse, [0., 4.]),
        (Shift { beats: 1. }, [5., 1.]),
    ] {
        let edit = SelectionEdit::Transform {
            targets: targets.clone(),
            transform,
        };
        let patch = doc.selection_patch(edit.clone());
        let change = selection(&mut doc, edit).unwrap().unwrap();
        let now = doc.keyed_score_timeline();
        let objects = &now[0].layers[0].objects;
        assert_eq!([objects[0].start_beat, objects[1].start_beat], expected);
        assert_eq!(objects[0].key, row.objects[0].key);
        assert!(doc.submit(ProjectOperation::Selection(patch)).is_err());
        doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), saved);
        assert_eq!(save(&doc), before);
    }
    let op = SelectionEdit::ConvertToPolyObject {
        targets: targets.clone(),
        layer: row.key.to_opaque_id(),
    };
    let change = selection(&mut doc, op).unwrap().unwrap();
    let grouped = doc.keyed_score_timeline();
    let group = grouped[0].layers[0].objects.last().unwrap();
    assert_eq!(group.layers[0].objects.len(), 2);
    assert_eq!(group.duration_beats, 5.);
    assert_eq!(group.layers[0].objects[0].start_beat, 4.);
    let xml = save(&doc);
    assert_eq!(load(&xml).to_csd().unwrap(), doc.to_csd().unwrap());
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
    assert_eq!(doc.history_state(), saved);
    assert!(
        selection(
            &mut doc,
            SelectionEdit::Transform {
                targets,
                transform: Shift { beats: -1. }
            }
        )
        .is_err()
    );
    assert_eq!(save(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), grouped);
}

#[test]
fn grouping_preserves_empty_rows_and_exact_mixed_unit_offsets() {
    let (header, _) = XML.split_once("<score>\n").unwrap();
    let xml = format!(
        r#"{header}<score>
        <soundObject type="blue.soundObject.PolyObject">
          <soundLayer name="Beat source">
            <soundObject type="blue.soundObject.GenericScore">
              <name>Beat Phrase</name>
              <startTime>0.125</startTime>
              <subjectiveDuration>2</subjectiveDuration>
              <score>i1 0 2 440 0.2</score>
            </soundObject>
          </soundLayer>
          <soundLayer name="Empty middle"/>
          <soundLayer name="Frame source">
            <soundObject type="blue.soundObject.GenericScore">
              <name>Frame Phrase</name>
              <startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>
              <subjectiveDuration type="SECONDS"><totalSeconds>0.5</totalSeconds></subjectiveDuration>
              <score>i1 0 0.5 660 0.2</score>
            </soundObject>
          </soundLayer>
        </soundObject></score></blueData>"#
    );
    let mut document = load(&xml);
    let original = document.keyed_score_timeline();
    let rows = &original[0].layers;
    let first = &rows[0].objects[0];
    let last = &rows[2].objects[0];
    assert_eq!(first.start_beat, 0.125);
    assert_eq!(last.start_beat, 1.);
    let before = save(&document);

    let grouped = selection(
        &mut document,
        SelectionEdit::ConvertToPolyObject {
            targets: vec![last.target.clone().unwrap(), first.target.clone().unwrap()],
            layer: rows[0].key.to_opaque_id(),
        },
    )
    .unwrap()
    .unwrap();
    let timeline = document.keyed_score_timeline();
    let group = timeline[0].layers[0].objects.last().unwrap();
    assert_eq!(group.start_beat, 0.125);
    assert_eq!(group.layers.len(), 3);
    assert!(group.layers[1].objects.is_empty());
    let first_child = &group.layers[0].objects[0];
    let last_child = &group.layers[2].objects[0];
    assert_eq!(first_child.name, first.name);
    assert_eq!(first_child.start_beat, 0.);
    assert_ne!(first_child.key, first.key);
    assert_eq!(last_child.name, last.name);
    assert_eq!(last_child.start_beat, 0.875);
    assert_eq!(last_child.duration_beats, last.duration_beats);
    assert_ne!(last_child.key, last.key);
    let after = save(&document);
    let reloaded = load(&after).keyed_score_timeline();
    let reloaded_group = reloaded[0].layers[0].objects.last().unwrap();
    assert_eq!(reloaded_group.layers.len(), 3);
    assert_eq!(
        reloaded_group.layers[2].objects[0].start_beat,
        last_child.start_beat
    );

    let redo = document.replay(&grouped.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), original);
    assert_eq!(save(&document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), timeline);
    assert_eq!(save(&document), after);
}

fn movement(target: &str, layer: &str) -> SelectionMove {
    SelectionMove {
        target: target.into(),
        layer: layer.into(),
    }
}

fn in_order(xml: &str, names: &[&str]) {
    let positions = names
        .iter()
        .map(|name| xml.find(name).unwrap())
        .collect::<Vec<_>>();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{names:?}"
    );
}

#[test]
fn cross_layer_move_keeps_keys_and_reverses_exact_clip_interleaving() {
    let mut document = load(&fixture());
    let initial = document.keyed_score_timeline();
    let initial_state = document.history_state();
    let original_xml = save(&document);
    let root = &initial[0].layers[0];
    let a = &initial[1].layers[0];
    let b = &initial[1].layers[1];
    let root_target = root.objects[0].target.as_deref().unwrap();
    let alpha = a.objects[0].target.as_deref().unwrap();
    let beta = a.objects[1].target.as_deref().unwrap();
    let a_id = a.key.to_opaque_id();
    let b_id = b.key.to_opaque_id();

    // Reversed input order cannot change authored insertion order.
    let edit = SelectionEdit::Move {
        moves: vec![
            movement(beta, &b_id),
            movement(alpha, &b_id),
            movement(root_target, &a_id),
        ],
        delta: 2.,
    };
    let applied = selection(&mut document, edit).unwrap().unwrap();
    let destination = document.keyed_score_timeline();
    let tiers = &destination[1].layers;
    assert_eq!(tiers[0].objects[0].key, root.objects[0].key);
    assert_eq!(tiers[1].objects[0].key, a.objects[0].key);
    assert_eq!(tiers[1].objects[1].key, a.objects[1].key);
    assert_eq!(tiers[0].objects[0].start_beat, 2.);
    assert_eq!(tiers[1].objects[0].start_beat, 3.);
    assert_eq!(tiers[1].objects[1].start_beat, 5.);
    assert_eq!(tiers[1].objects[0].duration_beats, 2.);
    assert_eq!(destination[0].layers[0].objects, [root.objects[1].clone()]);
    let moved_xml = save(&document);
    assert!(moved_xml.contains("<frameNumber>132300</frameNumber>"));
    assert!(moved_xml.contains(r#"<subjectiveDuration type="SECONDS">"#));
    in_order(
        &moved_xml,
        &[
            "opening.wav",
            "middle.wav",
            "closing.wav",
            "destination.wav",
            "Mixed Alpha",
            "Mixed Beta",
        ],
    );
    assert_eq!(save(&load(&moved_xml)), moved_xml);
    let applied_state = document.history_state();

    let undone = document.replay(&applied.inverse).unwrap();
    assert_eq!(document.history_state(), initial_state);
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(save(&document), original_xml);

    let redone = document.replay(&undone.inverse).unwrap();
    assert_eq!(document.history_state(), applied_state);
    assert_eq!(document.keyed_score_timeline(), destination);
    assert_eq!(save(&document), moved_xml);
    assert_eq!(
        changed(redone),
        SelectionChange::Moved {
            targets: [root_target, alpha, beta].map(str::to_owned).to_vec(),
        }
    );
}

#[test]
fn detached_cut_and_paste_keep_relative_positions_and_fresh_identity() {
    let mut document = load(&fixture());
    let initial = document.keyed_score_timeline();
    let root = &initial[0].layers[0];
    let a = &initial[1].layers[0];
    let b = &initial[1].layers[1];
    let original_xml = save(&document);
    let root_target = root.objects[0].target.as_deref().unwrap();
    let alpha = a.objects[0].target.as_deref().unwrap();
    let targets = vec![alpha.into(), root_target.into()];
    let clipboard = document.copy_score_selection(&targets).unwrap();
    assert_eq!(save(&document), original_xml);
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(clipboard.entries[1].layer_offset, 1);
    assert_eq!(clipboard.entries[1].start_offset, 1.);
    assert_eq!(clipboard.entries[1].start_time_base, "FRAME");
    assert_eq!(clipboard.entries[1].duration_time_base, "SECONDS");
    let serialized = serde_json::to_string(&clipboard).unwrap();
    assert!(!serialized.contains(root_target));
    assert!(!serialized.contains(alpha));
    let clipboard: ScoreClipboard = serde_json::from_str(&serialized).unwrap();

    let removed = selection(&mut document, SelectionEdit::Remove { targets })
        .unwrap()
        .unwrap();
    let after_cut = document.keyed_score_timeline();
    let cut_xml = save(&document);
    assert!(
        document
            .copy_score_selection(&[root_target.into()])
            .is_err()
    );
    assert!(document.copy_score_selection(&[alpha.into()]).is_err());

    let paste = SelectionEdit::Paste {
        clipboard,
        layer: a.key.to_opaque_id(),
        start: 4.,
    };
    let pasted = selection(&mut document, paste.clone()).unwrap().unwrap();
    let after_paste = document.keyed_score_timeline();
    let paste_xml = save(&document);
    assert!(paste_xml.contains("<frameNumber>220500</frameNumber>"));
    assert!(paste_xml.contains(r#"<subjectiveDuration type="SECONDS">"#));
    let added_targets = match &pasted.kind {
        ChangeKind::Selection(SelectionChange::Added { targets }) => targets.clone(),
        _ => panic!("expected added targets"),
    };
    assert_eq!(after_paste[1].layers[0].objects[1].start_beat, 4.);
    assert_eq!(after_paste[1].layers[1].objects[0].start_beat, 5.);
    assert_eq!(after_paste[1].layers[1].objects[0].name, "Mixed Alpha");
    assert_eq!(
        after_paste[1].layers[1].audio_clip_count,
        b.audio_clip_count
    );
    assert!(!added_targets.contains(&root_target.to_owned()));
    assert!(!added_targets.contains(&alpha.to_owned()));

    let paste_redo = document.replay(&pasted.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), after_cut);
    assert_eq!(save(&document), cut_xml);
    let remove_redo = document.replay(&removed.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(save(&document), original_xml);
    document.replay(&remove_redo.inverse).unwrap();
    let reapplied = document.replay(&paste_redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), after_paste);
    assert_eq!(save(&document), paste_xml);
    assert_eq!(
        changed(reapplied),
        SelectionChange::Added {
            targets: added_targets
        }
    );
}

#[test]
fn invalid_members_and_valid_no_ops_leave_redo_and_xml_intact() {
    let mut document = load(&fixture());
    let initial = document.keyed_score_timeline();
    let root = &initial[0].layers[0];
    let a = &initial[1].layers[0];
    let b = &initial[1].layers[1];
    let top = root.objects[0].target.as_deref().unwrap();
    let nested = root.objects[1].layers[0].objects[0]
        .target
        .as_deref()
        .unwrap();
    let alpha = a.objects[0].target.as_deref().unwrap();
    let beta = a.objects[1].target.as_deref().unwrap();
    let root_id = root.key.to_opaque_id();
    let a_id = a.key.to_opaque_id();
    let b_id = b.key.to_opaque_id();
    let stale = document.selection_patch(SelectionEdit::Remove {
        targets: vec![top.into()],
    });
    let moved = selection(
        &mut document,
        SelectionEdit::Move {
            moves: vec![movement(top, &root_id)],
            delta: 1.,
        },
    )
    .unwrap()
    .unwrap();
    let redo = document.replay(&moved.inverse).unwrap();
    let before = save(&document);
    let revision = document.revision();
    let state = document.history_state();
    assert!(matches!(
        document.submit(ProjectOperation::Selection(stale)),
        Err(EditError::StaleRevision)
    ));

    let mixed = document.copy_score_selection(&[top.into(), nested.into()]);
    assert_eq!(mixed, Err(EditError::MixedScoreSurfaces));
    let base_clipboard = document
        .copy_score_selection(&[top.into(), alpha.into()])
        .unwrap();
    for (edit, expected) in [
        (
            SelectionEdit::Remove {
                targets: vec![top.into(), "bad".into()],
            },
            EditError::InvalidScoreTarget,
        ),
        (
            SelectionEdit::Remove {
                targets: vec![top.into(), top.into()],
            },
            EditError::DuplicateScoreTarget,
        ),
        (
            SelectionEdit::Move {
                moves: vec![movement(alpha, &b_id), movement(beta, &a_id)],
                delta: 1.,
            },
            EditError::InconsistentSelectionMove,
        ),
        (
            SelectionEdit::Move {
                moves: vec![movement(top, &a_id), movement(alpha, &b_id)],
                delta: -0.5,
            },
            EditError::InvalidPlacementBounds,
        ),
        (
            SelectionEdit::Paste {
                clipboard: base_clipboard.clone(),
                layer: b_id,
                start: 1.,
            },
            EditError::ClipboardLayerOutOfRange,
        ),
    ] {
        assert!(matches!(selection(&mut document, edit), Err(error) if error == expected));
    }
    for forgery in [
        (
            "</soundObject>",
            "<soundObjectReference>dangling</soundObjectReference></soundObject>",
        ),
        ("</soundObject>", "<soundLayer/></soundObject>"),
        ("<score>i1 0 2 880 0.2</score>", ""),
        ("<name>Mixed Alpha</name>", ""),
        (
            "<subjectiveDuration type=\"BEATS\">\n    <csoundBeats>2</csoundBeats>\n  </subjectiveDuration>",
            "",
        ),
        (
            "blue.soundObject.GenericScore",
            "blue.soundObject.PolyObject",
        ),
        (
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>9</csoundBeats>",
        ),
    ] {
        let mut clipboard = base_clipboard.clone();
        let entry = &mut clipboard.entries[1];
        let changed_xml = entry.xml.replace(forgery.0, forgery.1);
        assert_ne!(entry.xml, changed_xml);
        entry.xml = changed_xml;
        assert!(matches!(
            selection(
                &mut document,
                SelectionEdit::Paste {
                    clipboard,
                    layer: a_id.clone(),
                    start: 1.
                }
            ),
            Err(EditError::InvalidScoreClipboard),
        ));
    }
    assert!(
        selection(
            &mut document,
            SelectionEdit::Move {
                moves: vec![movement(top, &root_id)],
                delta: 0.,
            }
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(save(&document), before);
    document.replay(&redo.inverse).unwrap();
}

#[test]
fn nested_moves_use_local_beats_and_leave_root_csd_reversible() {
    let xml = XML.replacen(
        "</soundLayer>",
        r#"</soundLayer><soundLayer name="Second inner"/>"#,
        1,
    );
    let mut document = load(&xml);
    let original = document.keyed_score_timeline();
    let csd = document.to_csd().unwrap();
    let disk = document.to_disk_csd().unwrap();
    let nested = &original[0].layers[0].objects[1];
    let child = &nested.layers[0].objects[0];
    let target = child.target.as_deref().unwrap();
    let moved = selection(
        &mut document,
        SelectionEdit::Move {
            moves: vec![movement(target, &nested.layers[1].key.to_opaque_id())],
            delta: 0.25,
        },
    )
    .unwrap()
    .unwrap();
    let intermediate = document.keyed_score_timeline();
    let child_after = &intermediate[0].layers[0].objects[1].layers[1].objects[0];
    assert_eq!(child.key, child_after.key);
    assert_eq!(child_after.start_beat, 0.25);
    assert_ne!(document.to_csd().unwrap(), csd);
    let redo = document.replay(&moved.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), original);
    assert_eq!(document.to_csd().unwrap(), csd);
    assert_eq!(document.to_disk_csd().unwrap(), disk);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), intermediate);
}

#[test]
fn selection_wire_requires_named_authorable_fields_at_every_level() {
    for kind in [
        "alignLeft",
        "alignRight",
        "alignCenter",
        "followTheLeader",
        "reverse",
    ] {
        use blue_data::project::SelectionTransform;
        assert!(
            serde_json::from_value::<SelectionTransform>(serde_json::json!({"kind":kind})).is_ok()
        );
        assert!(
            serde_json::from_value::<SelectionTransform>(
                serde_json::json!({"kind":kind,"beats":1})
            )
            .is_err()
        );
    }
    let document = load(XML);
    let timeline = document.keyed_score_timeline();
    let root = &timeline[0].layers[0];
    let targets = vec![root.objects[0].target.clone().unwrap()];
    let patch = document.selection_patch(SelectionEdit::Paste {
        clipboard: document.copy_score_selection(&targets).unwrap(),
        layer: root.key.to_opaque_id(),
        start: 1.,
    });
    let encoded = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<SelectionPatch>(encoded.clone()).unwrap(),
        patch
    );
    let mut forged = encoded.clone();
    forged["op"]["type"] = "restore".into();
    assert!(serde_json::from_value::<SelectionPatch>(forged).is_err());

    let mut forged = encoded.clone();
    forged["op"]["clipboard"]["entries"][0]["source"] = "runtime key".into();
    assert!(serde_json::from_value::<SelectionPatch>(forged).is_err());

    let mut forged = encoded;
    forged["op"]["clipboard"] = serde_json::json!([[]]);
    assert!(serde_json::from_value::<SelectionPatch>(forged).is_err());
    assert!(serde_json::from_str::<SelectionPatch>(
        r#"{"document":"doc","revision":0,"op":{"type":"move","moves":[["target","layer"]],"delta":1}}"#,
    ).is_err());
}

#[test]
fn paste_checks_the_canonical_depth_of_the_whole_phrase() {
    let mut xml = XML.replacen(
        "<score>i1 0 2 440 0.2</score>",
        r#"<noteProcessorChain>
             <noteProcessor type="blue.noteProcessor.TuningProcessor"/>
           </noteProcessorChain>
           <score>i1 0 2 440 0.2</score>"#,
        1,
    );
    let deep_layers = format!(
        "{}{}",
        r#"<soundObject type="blue.soundObject.PolyObject"><soundLayer>"#.repeat(28),
        "</soundLayer></soundObject>".repeat(28),
    );
    xml.insert_str(xml.rfind("</soundLayer>").unwrap(), &deep_layers);
    let mut document = load(&xml);
    let target = document.score_targets()[0].id.clone();
    let ordinary_target = document.score_targets()[1].id.clone();
    let clipboard = document.copy_score_selection(&[target]).unwrap();
    let ordinary = document.copy_score_selection(&[ordinary_target]).unwrap();
    let deepest = document.editable_score_layers().pop().unwrap();
    let initial = save(&document);
    let state = document.history_state();
    let revision = document.revision();

    assert!(matches!(
        selection(
            &mut document,
            SelectionEdit::Paste {
                clipboard,
                layer: deepest.id.clone(),
                start: 0.,
            }
        ),
        Err(EditError::LayerXmlLimit),
    ));
    assert_eq!(save(&document), initial);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);

    selection(
        &mut document,
        SelectionEdit::Paste {
            clipboard: ordinary,
            layer: deepest.id,
            start: 0.,
        },
    )
    .unwrap()
    .unwrap();
    let canonical = save(&document);
    assert_eq!(save(&load(&canonical)), canonical);
}

#[test]
fn an_explicit_empty_score_survives_clipboard_copy_and_paste() {
    let mut document = load(&XML.replace("i1 0 2 440 0.2", ""));
    let initial = document.keyed_score_timeline();
    let layer = &initial[0].layers[0];
    let source = layer.objects[0].target.clone().unwrap();
    let clipboard = document.copy_score_selection(&[source]).unwrap();
    let pasted = selection(
        &mut document,
        SelectionEdit::Paste {
            clipboard,
            layer: layer.key.to_opaque_id(),
            start: 1.,
        },
    )
    .unwrap()
    .unwrap();
    let SelectionChange::Added { targets } = changed(pasted) else {
        panic!("expected pasted target");
    };
    assert!(
        document
            .score_targets()
            .iter()
            .any(|target| target.id == targets[0] && target.text.is_empty())
    );
}

#[test]
fn mixed_clipboard_paste_and_grouped_paste_keep_gaps_and_rekey_descendants() {
    let source = fixture().replacen(
        "</soundLayer>\n    </soundObject>",
        r#"</soundLayer><soundLayer name="Gap"/>
        <soundLayer name="Annotations">
          <soundObject type="Comment">
            <name>Clipboard caption</name><startTime>5</startTime>
            <subjectiveDuration type="SECONDS"><totalSeconds>0.5</totalSeconds></subjectiveDuration>
            <commentText>Keep my text.</commentText>
          </soundObject>
        </soundLayer></soundObject>"#,
        1,
    );
    let mut document = load(&source);
    let initial = document.keyed_score_timeline();
    let before = save(&document);
    let layers = &initial[0].layers;
    let root = &layers[0];
    let nested = &root.objects[1];
    let child = &nested.layers[0].objects[0];
    let caption = &layers[2].objects[0];
    let track = initial[1].layers[0].key.to_opaque_id();

    let clipboard = document
        .copy_score_selection(&[caption.key.to_opaque_id(), nested.key.to_opaque_id()])
        .unwrap();
    assert!(clipboard.linked_document.is_none());
    assert_eq!(
        clipboard
            .entries
            .iter()
            .map(|entry| (entry.layer_offset, entry.start_offset))
            .collect::<Vec<_>>(),
        [(0, 0.), (2, 3.)]
    );
    let clipboard: ScoreClipboard =
        serde_json::from_value(serde_json::to_value(&clipboard).unwrap()).unwrap();

    let revision = document.revision();
    let mut excessive_gap = clipboard.clone();
    excessive_gap.entries[1].layer_offset = u32::MAX;
    for (op, expected) in [
        (
            SelectionEdit::PasteAsPolyObject {
                layer: root.key.to_opaque_id(),
                start: 8.,
                clipboard: excessive_gap,
            },
            EditError::InvalidScoreClipboard,
        ),
        (
            SelectionEdit::PasteAsPolyObject {
                layer: track,
                start: 8.,
                clipboard: clipboard.clone(),
            },
            EditError::TrackPolyObject,
        ),
    ] {
        assert_eq!(selection(&mut document, op).unwrap_err(), expected);
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(save(&document), before);

    let pasted = selection(
        &mut document,
        SelectionEdit::Paste {
            clipboard: clipboard.clone(),
            layer: root.key.to_opaque_id(),
            start: 8.,
        },
    )
    .unwrap()
    .unwrap();
    let direct = document.keyed_score_timeline();
    let direct_xml = save(&document);
    let pasted_poly = direct[0].layers[0].objects.last().unwrap();
    let pasted_caption = direct[0].layers[2].objects.last().unwrap();
    assert!(direct[0].layers[1].objects.is_empty());
    assert_eq!(
        (pasted_poly.start_beat, pasted_caption.start_beat),
        (8., 11.)
    );
    assert_eq!(pasted_caption.duration_beats, 0.5);
    assert_eq!(pasted_caption.name, caption.name);
    assert_ne!(pasted_poly.key, nested.key);
    assert_ne!(pasted_poly.layers[0].objects[0].key, child.key);
    assert_ne!(pasted_caption.key, caption.key);
    assert!(direct_xml.contains("Keep my text."));
    assert!(direct_xml.contains(r#"<subjectiveDuration type="SECONDS">"#));

    let grouped = selection(
        &mut document,
        SelectionEdit::PasteAsPolyObject {
            clipboard,
            layer: root.key.to_opaque_id(),
            start: 12.,
        },
    )
    .unwrap()
    .unwrap();
    let final_timeline = document.keyed_score_timeline();
    let group = final_timeline[0].layers[0].objects.last().unwrap();
    assert_eq!((group.start_beat, group.duration_beats), (12., 3.5));
    assert_eq!(group.layers.len(), 3);
    assert!(group.layers[1].objects.is_empty());
    let inner = &group.layers[0].objects[0];
    let caption_in_group = &group.layers[2].objects[0];
    assert_eq!((inner.start_beat, caption_in_group.start_beat), (0., 3.));
    assert_eq!(caption_in_group.name, caption.name);
    assert_ne!(inner.key, pasted_poly.key);
    assert_ne!(
        inner.layers[0].objects[0].key,
        pasted_poly.layers[0].objects[0].key
    );
    let grouped_xml = save(&document);
    assert_eq!(save(&load(&grouped_xml)), grouped_xml);

    let redo_group = document.replay(&grouped.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), direct);
    assert_eq!(save(&document), direct_xml);
    let redo_paste = document.replay(&pasted.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(save(&document), before);
    document.replay(&redo_paste.inverse).unwrap();
    document.replay(&redo_group.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), final_timeline);
    assert_eq!(save(&document), grouped_xml);
}

#[test]
fn linked_replacement_preserves_units_and_restores_track_clip_interleaving() {
    let fixture = fixture().replacen(
        "<score>",
        r#"<soundObjectLibrary><soundObject type="GenericScore" objRefId="shared">
          <name>Shared definition</name><score>i1 0 1 770 0.1</score>
        </soundObject></soundObjectLibrary><score>"#,
        1,
    ).replacen(
        "</soundLayer>\n    </soundObject>",
        r#"<soundObject type="Instance">
           <name>Linked buffer</name><startTime>6</startTime><subjectiveDuration>1</subjectiveDuration>
           <soundObjectReference soundObjectLibraryID="shared"/>
        </soundObject></soundLayer></soundObject>"#,
        1,
    );
    let mut document = load(&fixture);
    let initial = document.keyed_score_timeline();
    let before = save(&document);
    let root = &initial[0].layers[0];
    let track = &initial[1].layers[0];
    let copied = &root.objects[2];
    let nested = &root.objects[1];
    let alpha = &track.objects[0];
    let beta = &track.objects[1];
    let targets = vec![alpha.target.clone().unwrap(), nested.key.to_opaque_id()];
    let clipboard = document
        .copy_score_selection(&[copied.key.to_opaque_id()])
        .unwrap();
    assert!(clipboard.linked_document.is_some());
    assert!(document.can_replace_score_selection(&targets, &clipboard));
    let definition = document.project_sound_object_xml("shared").unwrap();
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
    in_order(
        &before,
        &[
            "opening.wav",
            "Mixed Alpha",
            "middle.wav",
            "Mixed Beta",
            "closing.wav",
        ],
    );

    let paste = SelectionEdit::Paste {
        clipboard: clipboard.clone(),
        layer: root.key.to_opaque_id(),
        start: 8.,
    };
    let mut foreign = ProjectDocument::default();
    assert!(foreign.load_xml(&fixture, "foreign.blue", "foreign").ok);
    let foreign_timeline = foreign.keyed_score_timeline();
    let foreign_root = &foreign_timeline[0].layers[0];
    let foreign_before = save(&foreign);
    let foreign_targets = vec![foreign_root.objects[0].target.clone().unwrap()];
    assert!(!foreign.can_replace_score_selection(&foreign_targets, &clipboard));
    assert_eq!(
        selection(
            &mut foreign,
            SelectionEdit::ReplaceWithBuffer {
                targets: foreign_targets,
                clipboard: clipboard.clone(),
            }
        )
        .unwrap_err(),
        EditError::InvalidScoreClipboard,
    );
    assert_eq!(
        selection(
            &mut foreign,
            SelectionEdit::Paste {
                clipboard: clipboard.clone(),
                layer: foreign_root.key.to_opaque_id(),
                start: 8.,
            }
        )
        .unwrap_err(),
        EditError::InvalidScoreClipboard,
    );
    assert_eq!(save(&foreign), foreign_before);

    // The nested PolyObject is a legal source, but its type is invalid on
    // this Track. No selected placement should be consumed.
    let poly = document
        .copy_score_selection(&[nested.key.to_opaque_id()])
        .unwrap();
    assert!(!document.can_replace_score_selection(&targets, &poly));
    assert_eq!(
        selection(
            &mut document,
            SelectionEdit::ReplaceWithBuffer {
                targets: targets.clone(),
                clipboard: poly,
            }
        )
        .unwrap_err(),
        EditError::TrackPolyObject,
    );
    assert_eq!(save(&document), before);

    let replace = SelectionEdit::ReplaceWithBuffer { targets, clipboard };
    let stale = document.selection_patch(replace.clone());
    let replacement = selection(&mut document, replace.clone()).unwrap().unwrap();
    assert!(matches!(
        document.submit(ProjectOperation::Selection(stale)),
        Err(EditError::StaleRevision),
    ));
    assert_eq!(
        selection(&mut document, replace).unwrap_err(),
        EditError::MissingScoreTarget,
    );
    let after = document.keyed_score_timeline();
    let root_after = &after[0].layers[0];
    let track_after = &after[1].layers[0];
    let link_on_root = &root_after.objects[1];
    let link_on_track = &track_after.objects[0];
    assert_eq!(root_after.objects[2].key, copied.key);
    assert_eq!(track_after.objects[1].key, beta.key);
    assert_eq!(track_after.audio_clip_count, track.audio_clip_count);
    for (link, old) in [(link_on_root, nested), (link_on_track, alpha)] {
        assert_eq!(link.name, copied.name);
        assert_eq!(
            (link.start_beat, link.duration_beats),
            (old.start_beat, old.duration_beats)
        );
        assert_ne!(link.key, old.key);
        assert!(link.layers.is_empty());
    }
    assert_eq!(
        document.project_sound_object_xml("shared").unwrap(),
        definition
    );
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 3);
    let replaced_xml = save(&document);
    let track_xml = replaced_xml
        .split_once(r#"uniqueId="mixed""#)
        .unwrap()
        .1
        .split_once("</track>")
        .unwrap()
        .0;
    in_order(
        track_xml,
        &[
            "opening.wav",
            "Linked buffer",
            "middle.wav",
            "Mixed Beta",
            "closing.wav",
        ],
    );
    assert!(track_xml.contains("<frameNumber>44100</frameNumber>"));
    assert!(track_xml.contains(r#"<subjectiveDuration type="SECONDS">"#));
    assert_eq!(save(&load(&replaced_xml)), replaced_xml);

    let redo = document.replay(&replacement.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(save(&document), before);
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), after);
    assert_eq!(save(&document), replaced_xml);

    let pasted = selection(&mut document, paste).unwrap().unwrap();
    assert!(matches!(
        pasted.kind,
        ChangeKind::Selection(SelectionChange::Added { .. })
    ));
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 4);
    document.replay(&pasted.inverse).unwrap();
    assert_eq!(save(&document), replaced_xml);
}
