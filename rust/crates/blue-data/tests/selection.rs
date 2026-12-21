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
