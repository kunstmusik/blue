use blue_data::project::{
    ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOperation, SelectionChange,
    SelectionEdit, StructureEdit,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "library-transfer.blue", "library-transfer");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn apply(
    document: &mut ProjectDocument,
    edit: SelectionEdit,
) -> Result<Option<ProjectChange>, EditError> {
    let patch = document.selection_patch(edit);
    document.submit(ProjectOperation::Selection(patch))
}

fn phrase(pitch: u16) -> String {
    format!(
        r#"<soundObject type="GenericScore"><name>Study</name>
            <subjectiveDuration>2</subjectiveDuration><score>i1 0 2 {pitch} 0.2</score>
        </soundObject>"#
    )
}

fn instance(id: &str) -> String {
    format!(
        r#"<soundObject type="Instance">
           <soundObjectReference soundObjectLibraryID="{id}"/>
        </soundObject>"#
    )
}

fn definition_id(change: &ProjectChange) -> String {
    let ChangeKind::Selection(SelectionChange::SharedDefinition { id }) = &change.kind else {
        panic!("expected a shared definition change");
    };
    id.clone()
}

fn target(change: &ProjectChange) -> String {
    let ChangeKind::Selection(SelectionChange::Added { targets }) = &change.kind else {
        panic!("expected a placement addition");
    };
    assert_eq!(targets.len(), 1);
    targets[0].clone()
}

fn timed_placement(beats: u8, unit: u8, body: &str) -> ProjectDocument {
    let meter = format!(
        "<score><timeContext><meterMap><measureMeterPair><measureNumber>1</measureNumber>\
         <meter><numBeats>{beats}</numBeats><beatLength>{unit}</beatLength></meter>\
         </measureMeterPair></meterMap></timeContext>"
    );
    let mut xml = SINE.replacen("<score>", &meter, 1);
    let start = xml
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let end = xml[start..].find("</soundObject>").unwrap() + start + "</soundObject>".len();
    xml.replace_range(start..end, body);
    load(&xml)
}

#[test]
fn export_checks_root_and_nested_positions_without_changing_local_copy_or_history() {
    for (beats, unit, bar, beat, expected) in
        [(3, 4, 2, 1, 3.0), (7, 8, 2, 1, 3.5), (7, 8, 1, 6, 2.5)]
    {
        let child = format!(
            r#"<soundObject type="GenericScore"><startTime type="BBT"><bar>{bar}</bar><beat>{beat}</beat><ticks>0</ticks></startTime><score>i1 0 2</score></soundObject>"#
        );
        let group = format!(
            r#"<soundObject type="PolyObject"><soundLayer>{child}</soundLayer></soundObject>"#
        );
        for (body, nested) in [(&child, false), (&group, true)] {
            let document = timed_placement(beats, unit, body);
            let before = save(&document);
            let revision = document.revision();
            let timeline = document.keyed_score_timeline();
            let root = &timeline[0].layers[0].objects[0];
            let timed = if nested {
                &root.layers[0].objects[0]
            } else {
                root
            };
            assert_eq!(timed.start_beat, expected);
            let id = root.key.to_opaque_id();
            assert!(
                document
                    .placed_sound_object_xml(&id)
                    .unwrap()
                    .contains("BBT")
            );
            assert_eq!(
                document.check_standalone_timing(&id),
                Err(if beat == 6 {
                    EditError::TimingCoordinate
                } else {
                    EditError::StandaloneTimingMismatch
                })
            );
            assert_eq!(save(&document), before);
            assert_eq!(document.revision(), revision);
            assert_eq!(document.keyed_score_timeline(), timeline);
        }
    }
}

#[test]
fn export_checks_the_original_stored_inside_a_frozen_object() {
    let body = r#"<soundObject type="FrozenSoundObject"><frozenWaveFileName>f.wav</frozenWaveFileName>
        <soundObject type="GenericScore">
            <startTime type="BBT"><bar>2</bar><beat>1</beat><ticks>0</ticks></startTime>
            <score>i1 0 2</score>
        </soundObject></soundObject>"#;
    let document = timed_placement(3, 4, body);
    let id = document.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert!(
        document
            .placed_sound_object_xml(&id)
            .unwrap()
            .contains("BBT")
    );
    assert_eq!(
        document.check_standalone_timing(&id),
        Err(EditError::StandaloneTimingMismatch)
    );
}

#[test]
fn export_tolerates_seconds_conversion_noise_but_rejects_a_real_tempo_change() {
    for tempo in [60, 120] {
        let map = format!(
            r#"<score><timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="{tempo}"/><tempoPoint beat="0.2" tempo="{tempo}"/>
            </tempoMap></timeContext>"#
        );
        let xml = SINE.replacen("<score>", &map, 1).replacen(
            "<startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
            r#"<startTime type="SECONDS"><totalSeconds>0.9</totalSeconds></startTime>"#,
            1,
        );
        let document = load(&xml);
        let root = &document.keyed_score_timeline()[0].layers[0].objects[0];
        let id = root.key.to_opaque_id();
        assert!((root.start_beat - 0.9 * f64::from(tempo) / 60.).abs() < 1e-12);
        let xml = document.placed_sound_object_xml(&id).unwrap();
        assert!(xml.contains(r#"<startTime type="SECONDS">"#));
        assert!(xml.contains("<totalSeconds>0.9</totalSeconds>"));
        if tempo == 60 {
            document.check_standalone_timing(&id).unwrap();
        } else {
            assert_eq!(
                document.check_standalone_timing(&id),
                Err(EditError::StandaloneTimingMismatch)
            );
        }
    }
}

#[test]
fn export_rejects_a_seconds_repeat_that_would_fit_one_more_iteration() {
    for tempo in ["60.00000003", "60.00000000000003"] {
        let xml = SINE
            .replacen(
                "<score>",
                r#"<score><timeContext><tempoMap><enabled>true</enabled>
        <tempoPoint beat="0" tempo="60.00000003"/></tempoMap></timeContext>"#,
                1,
            )
            .replacen(
                "<score>i1 0 2 440 0.2</score>",
                r#"<timeBehavior>1</timeBehavior>
        <repeatPoint type="SECONDS"><totalSeconds>1</totalSeconds></repeatPoint>
        <score>i1 0 1</score>"#,
                1,
            );
        let xml = xml.replace("60.00000003", tempo);
        let document = load(&xml);
        let id = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert_eq!(
            document.check_standalone_timing(&id),
            Err(EditError::StandaloneTimingMismatch)
        );
    }
}

#[test]
fn export_checks_the_end_even_when_the_phrase_itself_defines_the_repeat() {
    let xml = SINE
        .replacen(
            "<score>",
            r#"<score><timeContext><tempoMap><enabled>true</enabled>
              <tempoPoint beat="0" tempo="59.99999999999997"/></tempoMap></timeContext>"#,
            1,
        )
        .replace(
            "<subjectiveDuration type=\"BEATS\">\n            <csoundBeats>2</csoundBeats>\n          </subjectiveDuration>",
            r#"<subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration>"#,
        )
        .replace("<score>i1 0 2 440 0.2</score>", "<timeBehavior>1</timeBehavior><score>i1 0 1</score>");
    let doc = load(&xml);
    let timeline = doc.keyed_score_timeline();
    let object = &timeline[0].layers[0].objects[0];
    assert!(object.duration_beats < 2.);
    assert_eq!(
        doc.check_standalone_timing(&object.key.to_opaque_id()),
        Err(EditError::StandaloneTimingMismatch)
    );
}

#[test]
fn export_checks_descendant_start_times_that_determine_a_group_repeat() {
    let xml = SINE
        .replacen(
            "<score>",
            r#"<score><timeContext><tempoMap><enabled>true</enabled>
              <tempoPoint beat="0" tempo="60.00000000000003"/></tempoMap></timeContext>"#,
            1,
        )
        .replace(
            r#"<soundObject type="blue.soundObject.GenericScore">"#,
            r#"<soundObject type="blue.soundObject.PolyObject">
            <subjectiveDuration>4</subjectiveDuration><timeBehavior>1</timeBehavior>
            <soundLayer name="Nested"><soundObject type="blue.soundObject.GenericScore">"#,
        )
        .replace(
            "<startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
            r#"<startTime type="SECONDS"><totalSeconds>1</totalSeconds></startTime>"#,
        )
        .replace("<score>i1 0 2 440 0.2</score>",
            "<timeBehavior>2</timeBehavior><score>i1 0 1</score></soundObject></soundLayer>");
    let doc = load(&xml);
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(
        doc.check_standalone_timing(&key),
        Err(EditError::StandaloneTimingMismatch)
    );
}

#[test]
fn export_rejects_a_frame_start_that_depends_on_the_project_sample_rate() {
    let xml = SINE
        .replace("<sampleRate>44100</sampleRate>", "<sampleRate>48000</sampleRate>")
        .replacen(
            "<startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
            r#"<startTime type="FRAME"><frameNumber>48000</frameNumber></startTime>"#,
            1,
        );
    let document = load(&xml);
    let root = &document.keyed_score_timeline()[0].layers[0].objects[0];
    assert_eq!(root.start_beat, 1.);
    assert_eq!(
        document.check_standalone_timing(&root.key.to_opaque_id()),
        Err(EditError::StandaloneTimingMismatch)
    );
}

#[test]
fn export_checks_duration_and_repeat_independently() {
    for field in ["subjectiveDuration", "repeatPoint"] {
        let body = format!(
            r#"<soundObject type="GenericScore"><startTime>1</startTime>
                <{field} type="BBT"><bars>1</bars><beats>0</beats><ticks>0</ticks></{field}>
                <score>i1 0 2</score></soundObject>"#
        );
        let document = timed_placement(3, 4, &body);
        let id = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert_eq!(
            document.check_standalone_timing(&id),
            Err(EditError::StandaloneTimingMismatch)
        );
    }
}

#[test]
fn export_preserves_authored_units_when_meters_resolve_to_equal_beats() {
    for (beats, unit, start) in [
        (7, 8, "<startTime>3.5</startTime>"),
        (
            3,
            4,
            r#"<startTime type="BBT"><bar>1</bar><beat>2</beat><ticks>0</ticks></startTime>"#,
        ),
        (
            4,
            4,
            r#"<startTime type="BBT"><bar>2</bar><beat>1</beat><ticks>0</ticks></startTime>"#,
        ),
    ] {
        let body = format!(
            r#"<soundObject type="GenericScore">{start}<score>i1 0 2</score></soundObject>"#
        );
        let document = timed_placement(beats, unit, &body);
        let id = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        document.check_standalone_timing(&id).unwrap();
        let exported = document.placed_sound_object_xml(&id).unwrap();
        let reopened = timed_placement(4, 4, &exported);
        let before = document.keyed_score_timeline();
        let after = reopened.keyed_score_timeline();
        assert_eq!(
            before[0].layers[0].objects[0].start_beat,
            after[0].layers[0].objects[0].start_beat
        );
    }
}

#[test]
fn shared_edits_propagate_only_to_links_and_history_preserves_identity() {
    let mut document = load(SINE);
    let initial_state = document.history_state();
    let initial = save(&document);
    let layer = document.editable_score_layers()[0].id.clone();
    let created = apply(&mut document, SelectionEdit::AddShared { xml: phrase(613) })
        .unwrap()
        .unwrap();
    let id = definition_id(&created);
    let definition = document.detached_project_sound_object_xml(&id).unwrap();
    assert_eq!(definition, document.project_sound_object_xml(&id).unwrap());
    assert_ne!(document.history_state(), initial_state);
    let after_add = save(&document);
    let undone = document.replay(&created.inverse).unwrap();
    assert_eq!(document.history_state(), initial_state);
    assert_eq!(save(&document), initial);
    assert!(document.project_sound_objects().is_empty());
    let recreated = document.replay(&undone.inverse).unwrap();
    assert_eq!(definition_id(&recreated), id);
    assert_eq!(save(&document), after_add);

    let linked = apply(
        &mut document,
        SelectionEdit::InsertShared {
            id: id.clone(),
            layer: layer.clone(),
            start: 5.,
            linked: true,
        },
    )
    .unwrap()
    .unwrap();
    let linked_key = target(&linked);
    assert!(linked_key.starts_with("placement:"));
    assert_eq!(
        document.placed_sound_object_xml(&linked_key),
        Err(EditError::ProjectBoundSoundObject)
    );
    let before_remove = document.keyed_score_timeline();
    let remove = document.structure_patch(StructureEdit::Delete { target: linked_key });
    let removed = document
        .submit(ProjectOperation::Structure(remove))
        .unwrap()
        .unwrap();
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 0);
    document.replay(&removed.inverse).unwrap();
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
    assert_eq!(document.keyed_score_timeline(), before_remove);

    let independent = apply(
        &mut document,
        SelectionEdit::InsertShared {
            id: id.clone(),
            layer,
            start: 8.,
            linked: false,
        },
    )
    .unwrap()
    .unwrap();
    let independent_xml = document
        .placed_sound_object_xml(&target(&independent))
        .unwrap();
    assert!(independent_xml.contains("613"));
    assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
    let before = save(&document);
    let before_csd = document.to_disk_csd().unwrap();
    assert!(before_csd.contains("613"));
    assert!(!before_csd.contains("787"));

    let edited = apply(
        &mut document,
        SelectionEdit::ReplaceShared {
            id: id.clone(),
            xml: phrase(787),
        },
    )
    .unwrap()
    .unwrap();
    let updated = save(&document);
    let updated_csd = document.to_disk_csd().unwrap();
    assert_ne!(updated_csd, before_csd);
    assert!(updated_csd.contains("787") && updated_csd.contains("613"));
    assert_eq!(
        document
            .placed_sound_object_xml(&target(&independent))
            .unwrap(),
        independent_xml
    );
    assert_eq!(
        document.project_sound_objects(),
        load(&updated).project_sound_objects()
    );
    assert_eq!(load(&updated).to_disk_csd().unwrap(), updated_csd);
    assert_eq!(
        apply(
            &mut document,
            SelectionEdit::RemoveShared { id: id.clone() }
        )
        .unwrap_err(),
        EditError::SharedSoundObjectInUse
    );
    assert_eq!(save(&document), updated);

    let edit_redo = document.replay(&edited.inverse).unwrap();
    let after_undo_revision = document.revision();
    assert_eq!(save(&document), before);
    assert_eq!(document.to_disk_csd().unwrap(), before_csd);
    let no_op = apply(
        &mut document,
        SelectionEdit::ReplaceShared {
            id,
            xml: definition,
        },
    )
    .unwrap();
    assert!(no_op.is_none());
    assert_eq!(document.revision(), after_undo_revision);
    document.replay(&edit_redo.inverse).unwrap();
    assert_eq!(save(&document), updated);
}

#[test]
fn detached_embedded_csd_can_be_copied_and_removed_after_reopen() {
    let payload = "<csdText>  &lt;CsoundSynthesizer&gt;  </csdText>";
    let xml = format!(r#"<soundObject type="CSDSoundObject">{payload}</soundObject>"#);
    for shared in [false, true] {
        let mut document = load(SINE);
        let layer = document.editable_score_layers()[0].id.clone();
        let edit = if shared {
            let added = apply(&mut document, SelectionEdit::AddShared { xml: xml.clone() })
                .unwrap()
                .unwrap();
            SelectionEdit::InsertShared {
                id: definition_id(&added),
                layer,
                start: 1.,
                linked: false,
            }
        } else {
            SelectionEdit::InsertSoundObject {
                xml: xml.clone(),
                layer,
                start: 1.,
            }
        };
        let before = save(&document);
        let inserted = apply(&mut document, edit).unwrap().unwrap();
        assert!(
            document
                .structure_placement_key(&target(&inserted))
                .is_some()
        );
        let saved = save(&document);
        let mut reopened = load(&saved);
        let timeline = reopened.keyed_score_timeline();
        let object = &timeline[0].layers[0].objects[1];
        assert!(object.can_remove_object);
        assert!(object.target.is_none());
        let id = object.key.to_opaque_id();
        assert_eq!(
            reopened.structure_placement_key(&id).as_ref(),
            Some(&object.key)
        );
        assert_eq!(
            reopened.sound_object_content(&id).unwrap_err(),
            EditError::UnsupportedSoundObjectContent
        );
        let copy = reopened
            .copy_score_selection(std::slice::from_ref(&id))
            .unwrap();
        assert!(copy.linked_document.is_none());
        assert!(copy.entries[0].xml.contains(payload));
        assert!(
            reopened
                .to_csd()
                .unwrap_err()
                .message
                .contains("CSDSoundObject")
        );

        let delete = reopened.structure_patch(StructureEdit::Delete { target: id });
        let removed = reopened
            .submit(ProjectOperation::Structure(delete))
            .unwrap()
            .unwrap();
        assert_eq!(save(&reopened), before);
        assert!(reopened.to_csd().is_ok());
        let restored = reopened.replay(&removed.inverse).unwrap();
        assert_eq!(reopened.keyed_score_timeline(), timeline);
        assert_eq!(save(&reopened), saved);
        reopened.replay(&restored.inverse).unwrap();
        assert_eq!(save(&reopened), before);
        assert!(reopened.to_disk_csd().is_ok());
    }
}

#[test]
fn undoing_a_nested_copy_restores_the_exact_placement_and_child_keys() {
    let mut document = load(SINE);
    let group = document.editable_score_layers()[0].id.clone();
    let before = save(&document);
    let object = format!(
        r#"<soundObject type="PolyObject"><soundLayer>{}</soundLayer></soundObject>"#,
        phrase(613)
    );
    let copied = apply(
        &mut document,
        SelectionEdit::InsertSoundObject {
            xml: object,
            layer: group,
            start: 4.,
        },
    )
    .unwrap()
    .unwrap();
    let placement = target(&copied);
    assert!(
        document
            .placed_sound_object_xml(&placement)
            .unwrap()
            .contains("613")
    );
    let timeline = document.keyed_score_timeline();
    let root = timeline[0].layers[0].objects.last().unwrap();
    assert_eq!(root.layers[0].objects.len(), 1);
    let with_copy = save(&document);
    let undone = document.replay(&copied.inverse).unwrap();
    assert_eq!(save(&document), before);
    assert_eq!(
        document.placed_sound_object_xml(&placement),
        Err(EditError::MissingScoreTarget)
    );
    let redone = document.replay(&undone.inverse).unwrap();
    assert_eq!(target(&redone), placement);
    assert_eq!(document.keyed_score_timeline(), timeline);
    assert_eq!(save(&document), with_copy);
    assert_eq!(save(&load(&with_copy)), with_copy);
}

#[test]
fn definition_removal_refuses_live_clips_frozen_and_library_uses() {
    let link = instance("definition");
    let definition = r#"<soundObject type="GenericScore" objRefId="definition"><name>Study</name><score>i1 0 2 600 0.2</score></soundObject>"#;
    let library = format!("<soundObjectLibrary>{definition}</soundObjectLibrary>");
    let base = SINE.replacen("\n  <score>", &format!("\n  {library}\n  <score>"), 1);
    let live = base.replacen(
        "\n  <score>",
        &format!(r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="cell">{link}</liveObject></bin></liveObjectBins></liveData><score>"#),
        1,
    );
    let clips = base.replace(
        "</score>\n</blueData>",
        &format!(r##"<trackLayerGroup uniqueId="group"><tracks><track uniqueId="track"/></tracks></trackLayerGroup></score>
            <clips version="1"><scene id="scene" name="Scene" color="#abcdef">
                <clip id="clip" groupId="group" trackId="track" mode="loop">{link}</clip>
            </scene></clips></blueData>"##),
    );
    let frozen = base.replacen(
        "</soundLayer>",
        &format!(r#"<soundObject type="FrozenSoundObject"><frozenWaveFileName>frozen.wav</frozenWaveFileName>{link}</soundObject></soundLayer>"#),
        1,
    );
    let another = base.replacen(
        "</soundObjectLibrary>",
        &format!(r#"<soundObject type="PolyObject" objRefId="container"><soundLayer>{link}</soundLayer></soundObject></soundObjectLibrary>"#),
        1,
    );

    for fixture in [&live, &clips, &frozen, &another] {
        let mut document = load(fixture);
        let original = save(&document);
        let revision = document.revision();
        assert_eq!(document.project_sound_objects()[0].linked_instance_count, 1);
        assert_eq!(
            apply(
                &mut document,
                SelectionEdit::RemoveShared {
                    id: "definition".into()
                }
            )
            .unwrap_err(),
            EditError::SharedSoundObjectInUse
        );
        assert_eq!(save(&document), original);
        assert_eq!(document.revision(), revision);
    }

    let mut document = load(&clips);
    let original = save(&document);
    let incompatible = r#"<soundObject type="PolyObject"><soundLayer/></soundObject>"#;
    assert_eq!(
        apply(
            &mut document,
            SelectionEdit::ReplaceShared {
                id: "definition".into(),
                xml: incompatible.into(),
            }
        )
        .unwrap_err(),
        EditError::TrackPolyObject
    );
    assert_eq!(save(&document), original);

    let mut unused = load(&base);
    let original = save(&unused);
    let removed = apply(
        &mut unused,
        SelectionEdit::RemoveShared {
            id: "definition".into(),
        },
    )
    .unwrap()
    .unwrap();
    assert!(unused.project_sound_objects().is_empty());
    let restored = unused.replay(&removed.inverse).unwrap();
    assert_eq!(save(&unused), original);
    assert_eq!(definition_id(&restored), "definition");
}

#[test]
fn contextual_links_cannot_escape_and_cyclic_replacements_are_atomic() {
    let mut document = load(SINE);
    let initial = save(&document);
    let layer = document.editable_score_layers()[0].id.clone();
    assert_eq!(
        apply(
            &mut document,
            SelectionEdit::InsertSoundObject {
                xml: instance("unresolved"),
                layer: layer.clone(),
                start: 0.
            }
        )
        .unwrap_err(),
        EditError::ProjectBoundSoundObject,
    );
    assert_eq!(save(&document), initial);
    let first = apply(&mut document, SelectionEdit::AddShared { xml: phrase(613) })
        .unwrap()
        .unwrap();
    let second = apply(&mut document, SelectionEdit::AddShared { xml: phrase(787) })
        .unwrap()
        .unwrap();
    let first = definition_id(&first);
    let second = definition_id(&second);
    let alias_xml = instance(&second);
    apply(
        &mut document,
        SelectionEdit::ReplaceShared {
            id: first.clone(),
            xml: alias_xml,
        },
    )
    .unwrap()
    .unwrap();
    let before = save(&document);
    let revision = document.revision();
    assert!(
        document
            .project_sound_object_xml(&first)
            .unwrap()
            .contains(&second)
    );
    assert_eq!(
        document.detached_project_sound_object_xml(&first),
        Err(EditError::ProjectBoundSoundObject)
    );
    assert_eq!(
        apply(
            &mut document,
            SelectionEdit::InsertShared {
                id: first.clone(),
                layer,
                start: 0.,
                linked: false
            }
        )
        .unwrap_err(),
        EditError::ProjectBoundSoundObject
    );
    assert_eq!(
        apply(
            &mut document,
            SelectionEdit::ReplaceShared {
                id: second,
                xml: instance(&first)
            }
        )
        .unwrap_err(),
        EditError::InvalidSharedSoundObjectReference
    );
    assert_eq!(save(&document), before);
    assert_eq!(document.revision(), revision);
}

#[test]
fn imported_definition_id_stays_reserved_after_removal() {
    let add = || SelectionEdit::AddShared { xml: phrase(613) };
    let proposed = definition_id(&apply(&mut load(SINE), add()).unwrap().unwrap());
    let imported = phrase(440).replacen(
        "<soundObject ",
        &format!(r#"<soundObject objRefId="{proposed}" "#),
        1,
    );
    let fixture = SINE.replacen(
        "\n  <score>",
        &format!("\n  <soundObjectLibrary>{imported}</soundObjectLibrary>\n  <score>"),
        1,
    );
    let mut document = load(&fixture);
    let removed = apply(
        &mut document,
        SelectionEdit::RemoveShared {
            id: proposed.clone(),
        },
    )
    .unwrap()
    .unwrap();
    let created = apply(&mut document, add()).unwrap().unwrap();
    let another = definition_id(&created);
    assert_ne!(another, proposed);
    assert!(document.project_sound_object_xml(&proposed).is_none());

    document.replay(&created.inverse).unwrap();
    document.replay(&removed.inverse).unwrap();
    assert!(
        document
            .project_sound_object_xml(&proposed)
            .unwrap()
            .contains("440")
    );
    assert!(document.project_sound_object_xml(&another).is_none());
}

#[test]
fn linked_placements_count_their_containing_poly_objects_in_reference_depth() {
    let mut definitions = (0..62)
        .map(|index| {
            instance(&format!("ref{}", index + 1)).replacen(
                "<soundObject ",
                &format!(r#"<soundObject objRefId="ref{index}" "#),
                1,
            )
        })
        .collect::<String>();
    definitions.push_str(&phrase(613).replacen(
        "<soundObject ",
        r#"<soundObject objRefId="ref62" "#,
        1,
    ));
    let fixture = SINE
        .replacen(
            "\n  <score>",
            &format!("\n  <soundObjectLibrary>{definitions}</soundObjectLibrary>\n  <score>"),
            1,
        )
        .replacen(
            "</soundLayer>",
            r#"<soundObject type="PolyObject"><name>Nested</name>
                <soundLayer name="Inner"/>
            </soundObject></soundLayer>"#,
            1,
        );
    let mut document = load(&fixture);
    let layers = document.editable_score_layers();
    let original = save(&document);
    let revision = document.revision();
    let insert = |layer: &str, id: &str| SelectionEdit::InsertShared {
        id: id.into(),
        layer: layer.into(),
        start: 5.,
        linked: true,
    };

    for (layer, id) in [(&layers[0].id, "ref0"), (&layers[1].id, "ref1")] {
        assert!(matches!(
            apply(&mut document, insert(layer, id)),
            Err(EditError::InvalidSharedSoundObjectReference)
        ));
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(save(&document), original);

    for (layer, id) in [(&layers[0].id, "ref1"), (&layers[1].id, "ref2")] {
        assert!(apply(&mut document, insert(layer, id)).unwrap().is_some());
        let serialized = save(&document);
        assert_eq!(save(&load(&serialized)), serialized);
    }
}

#[test]
fn machine_preserves_tiny_positive_fonts_and_rejects_zero_sizes() {
    let interface = r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" version="2">
          <font><size>0.25</size></font>
        </bsbObject>
        </graphicInterface>"#;
    let tiny_font = format!(
        r#"<soundObject type="blue.soundObject.Machine">
            <outputMode>AUDIO</outputMode>
            <instrument type="blue.orchestra.BlueSynthBuilder">{interface}</instrument>
            <scoreGeneration mode="SCRIPT" languageType="PYTHON">
                <code></code><noteText></noteText><commandLine></commandLine>
            </scoreGeneration>
            <comment></comment>
          </soundObject>"#
    );
    let mut document = load(SINE);
    let layer = document.editable_score_layers()[0].id.clone();
    let initial = save(&document);
    let revision = document.revision();
    for edit in [
        SelectionEdit::AddShared {
            xml: tiny_font.replace("0.25", "0.0"),
        },
        SelectionEdit::InsertSoundObject {
            xml: tiny_font.replace("0.25", "0.0"),
            layer: layer.clone(),
            start: 5.,
        },
    ] {
        assert_eq!(
            apply(&mut document, edit).unwrap_err(),
            EditError::InvalidSoundObjectXml
        );
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(save(&document), initial);

    let change = apply(
        &mut document,
        SelectionEdit::InsertSoundObject {
            xml: tiny_font.clone(),
            layer,
            start: 5.,
        },
    )
    .unwrap()
    .unwrap();
    let inserted = save(&document);
    assert!(inserted.contains("<size>0.25</size>"));
    assert_eq!(save(&load(&inserted)), inserted);
    document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), initial);

    let loaded = tiny_font.replace("<soundObject ", r#"<soundObject objRefId="historical" "#);
    let fixture = SINE.replacen(
        "\n  <score>",
        &format!("\n  <soundObjectLibrary>{loaded}</soundObjectLibrary>\n  <score>"),
        1,
    );
    let document = load(&fixture);
    let detached = document
        .detached_project_sound_object_xml("historical")
        .unwrap();
    assert!(detached.contains("<size>0.25</size>"));
    let saved = save(&document);
    assert!(saved.contains("<size>0.25</size>"));
    assert_eq!(save(&load(&saved)), saved);
}

#[test]
fn anonymous_ids_wrap_without_reassigning_explicit_ids_or_ordinal_links() {
    let library = r#"<soundObjectLibrary>
        <soundObject type="GenericScore"/>
        <soundObject type="GenericScore"/>
        <soundObject type="GenericScore" objRefId="lib_9007199254740989"/>
        <soundObject type="GenericScore" objRefId="lib_9007199254740991"/>
        <soundObject type="GenericScore" objRefId="lib_9007199254740992"/>
        <soundObject type="GenericScore" objRefId="lib_0"/>
    </soundObjectLibrary>"#;
    let xml = SINE
        .replacen("<score>", &format!("{library}<score>"), 1)
        .replacen(
            "</soundLayer>",
            &format!("{}</soundLayer>", instance("1")),
            1,
        );
    let mut doc = load(&xml);
    let rows = doc.project_sound_objects();
    assert_eq!(
        rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        [
            "lib_9007199254740990",
            "lib_1",
            "lib_9007199254740989",
            "lib_9007199254740991",
            "lib_9007199254740992",
            "lib_0",
        ]
    );
    assert_eq!(rows[1].linked_instance_count, 1);
    let before = save(&doc);
    assert!(before.contains(r#"soundObjectLibraryID="lib_1""#));
    assert_eq!(load(&before).project_sound_objects(), rows);

    // A new definition uses the document allocator, independent of migration.
    let change = apply(&mut doc, SelectionEdit::AddShared { xml: phrase(613) })
        .unwrap()
        .unwrap();
    let id = definition_id(&change);
    assert!(rows.iter().all(|row| row.id != id));
    let after = save(&doc);
    assert_eq!(
        load(&after).project_sound_objects(),
        doc.project_sound_objects()
    );
    let undone = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(save(&doc), after);
}
