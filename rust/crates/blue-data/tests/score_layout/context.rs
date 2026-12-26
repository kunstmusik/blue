use super::*;
use blue_data::project::{LayerEdit, LiveEdit};

fn removal(layers: Vec<String>, remove_empty_groups: bool) -> StructureEdit {
    StructureEdit::RemoveLayers {
        layers,
        remove_empty_groups,
    }
}

#[test]
fn nested_rows_preserve_same_name_owners_order_and_empty_container() {
    let start = XML
        .find("        <soundObject type=\"blue.soundObject.PolyObject\">")
        .unwrap();
    let end = XML.rfind("      </soundLayer>").unwrap();
    let mut doc = load(&format!("{}{}", &XML[..end], &XML[start..]));
    let original = doc.keyed_score_timeline();
    let objects = &original[0].layers[0].objects;
    let owner = objects[2].key.to_opaque_id();
    let row = objects[2].layers[0].key.to_opaque_id();
    for invalid in [
        StructureEdit::RemoveGroup {
            group: owner.clone(),
        },
        StructureEdit::AddLayer {
            group: objects[0].key.to_opaque_id(),
            index: 0,
        },
        removal(vec![row.clone()], true),
        removal(
            vec![row.clone(), objects[1].layers[0].key.to_opaque_id()],
            false,
        ),
        removal(
            vec![row.clone(), original[0].layers[0].key.to_opaque_id()],
            false,
        ),
        removal(vec![row.clone(), row.clone()], false),
        removal(vec![], false),
    ] {
        let error = doc.submit(operation(&doc, invalid)).unwrap_err();
        assert!(matches!(
            error,
            EditError::InvalidGroupTarget | EditError::InvalidLayerTarget
        ));
        assert_eq!(doc.revision(), 0);
    }
    let insert = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: owner.clone(),
            index: 0,
        },
    );
    let append = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: owner.clone(),
            index: 2,
        },
    );
    let before = doc.keyed_score_timeline();
    let rows = &before[0].layers[0].objects[2].layers;
    let push = submit(
        &mut doc,
        StructureEdit::MoveLayer {
            layer: rows[2].key.to_opaque_id(),
            index: 0,
        },
    );
    let pushed = doc.keyed_score_timeline();
    let after = &pushed[0].layers[0].objects;
    assert_eq!(after[1], objects[1]);
    assert_eq!(
        after[2].layers,
        [rows[2].clone(), rows[0].clone(), rows[1].clone()]
    );
    let undo = doc.replay(&push.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), before);
    let redo = doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), pushed);
    let remove = submit(
        &mut doc,
        removal(rows.iter().map(|r| r.key.to_opaque_id()).collect(), false),
    );
    let empty = doc.keyed_score_timeline();
    assert_eq!(empty[0].layers[0].objects[2].key, objects[2].key);
    assert!(empty[0].layers[0].objects[2].layers.is_empty());
    assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
    let again = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: owner,
            index: 0,
        },
    );
    doc.replay(&again.inverse).unwrap();
    doc.replay(&remove.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), pushed);
    doc.replay(&redo.inverse).unwrap();
    doc.replay(&append.inverse).unwrap();
    doc.replay(&insert.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
}

#[test]
fn explicit_empty_group_choice_restores_track_channels_cells_and_pattern_source() {
    let source = TRACK_XML.replace(
        "</blueData>",
        r##"<clips version="1"><scene id="s" name="Scene" color="#abcdef">
        <stop groupId="track-audio" trackId="mono-track"/>
        <stop groupId="track-audio" trackId="stereo-track"/>
      </scene></clips></blueData>"##,
    );
    for delete in [false, true] {
        let mut doc = load(&source);
        for (index, group_type) in [
            (1, ScoreGroupType::PolyObject),
            (2, ScoreGroupType::Patterns),
        ] {
            submit(&mut doc, StructureEdit::AddGroup { group_type, index });
        }
        let empty = doc.keyed_score_timeline()[1].layers[0].key.to_opaque_id();
        submit(&mut doc, StructureEdit::RemoveLayer { layer: empty });
        let original = doc.keyed_score_timeline();
        let state = doc.history_state();
        let saved = xml(&doc);
        let mixer = doc.mixer_snapshot();
        let edit = removal(
            original
                .iter()
                .flat_map(|g| &g.layers)
                .map(|l| l.key.to_opaque_id())
                .collect(),
            delete,
        );
        assert_eq!(edit.label(), "Remove Layers");
        let removed = submit(&mut doc, edit);
        assert_eq!(kind(&removed), &StructureChange::LayersRemoved);
        assert_eq!(removed.inverse.live_edit(), Some(LiveEdit::Compiled));
        let after = doc.keyed_score_timeline();
        assert!(after.iter().all(|g| g.layers.is_empty()));
        assert_eq!(after.len(), if delete { 1 } else { 3 });
        assert!(after.contains(&original[1]));
        assert_eq!(doc.mixer_snapshot().channels.len(), 1);
        assert!(!xml(&doc).contains("trackId=\"mono-track\""));
        assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
        let undo = doc.replay(&removed.inverse).unwrap();
        assert_eq!(kind(&undo), &StructureChange::LayersRestored);
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), saved);
        assert_eq!(doc.keyed_score_timeline(), original);
        assert_eq!(doc.mixer_snapshot().channels, mixer.channels);
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), after);
    }
}

#[test]
fn protected_descendant_refuses_entire_range_and_preserves_redo() {
    let mut doc = load(&XML.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Inner"><parameterId>protected</parameterId>"#,
    ));
    submit(
        &mut doc,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        },
    );
    let original = doc.keyed_score_timeline();
    let saved = xml(&doc);
    let mixer = doc.mixer_snapshot();
    let added = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: original[1].key.to_opaque_id(),
            index: 0,
        },
    );
    let undone = doc.replay(&added.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    for delete in [true, false] {
        let edit = removal(
            original
                .iter()
                .rev()
                .map(|group| group.layers[0].key.to_opaque_id())
                .collect(),
            delete,
        );
        assert_eq!(
            doc.submit(operation(&doc, edit)).unwrap_err(),
            EditError::LinkedScoreStructure
        );
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.keyed_score_timeline(), original);
        assert_eq!(doc.mixer_snapshot(), mixer);
        assert_eq!(xml(&doc), saved);
    }
    let redo = doc.replay(&undone.inverse).unwrap();
    assert_eq!(kind(&redo), kind(&added));
}

fn apply_color(
    doc: &mut ProjectDocument,
    target: &str,
) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Layer(
        doc.layer_patch(target.into(), LayerEdit::ApplyColorToAllClips),
    ))
}

#[test]
fn immediate_colors_restore_distinct_values_and_leave_descendants_and_neighbors_alone() {
    let mut doc = load(&XML
        .replace("<name>Nested</name>", "<name>Nested</name><backgroundColor>-5</backgroundColor>")
        .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Adjacent"><soundObject type="GenericScore"/></soundLayer><soundLayer name="Layer 1"><backgroundColor>-42</backgroundColor>"#));
    let original = doc.keyed_score_timeline();
    let before = xml(&doc);
    let csd = doc.to_csd().unwrap();
    let state = doc.history_state();
    let target = original[0].layers[1].key.to_opaque_id();
    let color = apply_color(&mut doc, &target).unwrap().unwrap();
    assert_eq!(color.inverse.live_edit(), Some(LiveEdit::Stored));
    let changed = doc.keyed_score_timeline();
    assert_eq!(changed[0].layers[0], original[0].layers[0]);
    assert!(
        changed[0].layers[1]
            .objects
            .iter()
            .all(|object| object.color == -42)
    );
    assert_eq!(
        changed[0].layers[1].objects[1].layers,
        original[0].layers[1].objects[1].layers
    );
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
    let undo = doc.replay(&color.inverse).unwrap();
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.keyed_score_timeline(), original);
    assert_eq!(xml(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    let add = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: original[0].key.to_opaque_id(),
            index: 1,
        },
    );
    let undo = doc.replay(&add.inverse).unwrap();
    let revision = doc.revision();
    assert!(apply_color(&mut doc, &target).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    doc.replay(&undo.inverse).unwrap();
}

#[test]
fn unsupported_final_item_rejects_all_colors_and_keeps_redo() {
    let mut doc = load(&XML.replace("      </soundLayer>\n    </soundObject>",r#"
      <soundObject type="FrozenSoundObject"><numChannels>2</numChannels><backgroundColor>-8</backgroundColor>
        <frozenWaveFileName>freeze.wav</frozenWaveFileName><soundObject type="GenericScore"/></soundObject>
      <soundObject type="Instance"><backgroundColor>-9</backgroundColor>
        <soundObjectReference soundObjectLibraryID="null"/></soundObject>
      </soundLayer>
    </soundObject>"#));
    let original = doc.keyed_score_timeline();
    let target = original[0].layers[0].key.to_opaque_id();
    let add = submit(
        &mut doc,
        StructureEdit::AddLayer {
            group: original[0].key.to_opaque_id(),
            index: 1,
        },
    );
    let undo = doc.replay(&add.inverse).unwrap();
    let revision = doc.revision();
    assert_eq!(
        apply_color(&mut doc, &target).unwrap_err(),
        EditError::UnsupportedObjectProperties
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.keyed_score_timeline(), original);
    doc.replay(&undo.inverse).unwrap();
}

#[test]
fn recolor_pattern_source_and_mixed_track_items() {
    let mut doc = load(TRACK_XML);
    submit(
        &mut doc,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Patterns,
            index: 1,
        },
    );
    for index in [0, 1] {
        let target = doc.keyed_score_timeline()[index].layers[0]
            .key
            .to_opaque_id();
        doc.submit(ProjectOperation::Layer(doc.layer_patch(
            target.clone(),
            LayerEdit::SetColor { color: -12345 },
        )))
        .unwrap();
        let before = xml(&doc);
        let color = apply_color(&mut doc, &target).unwrap().unwrap();
        let after = doc.keyed_score_timeline();
        let row = &after[index].layers[0];
        assert!(!row.objects.is_empty());
        assert!(row.objects.iter().all(|o| o.color == -12345));
        assert!(row.clips.iter().all(|c| c.color == -12345));
        assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
        let undo = doc.replay(&color.inverse).unwrap();
        assert_eq!(xml(&doc), before);
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), after);
    }
}

#[test]
fn removing_linked_strip_first_cannot_unprotect_a_later_selected_row() {
    let poly = XML
        .split_once("<score>")
        .unwrap()
        .1
        .rsplit_once("</score>")
        .unwrap()
        .0
        .replace(
            r#"<soundLayer name="Inner">"#,
            r#"<soundLayer name="Inner"><parameterId>study-gain</parameterId>"#,
        );
    let source = TRACK_XML.replace("<trackLayerGroup ", &format!("{poly}<trackLayerGroup ")).replace(
        "<name>Mono</name>",r#"<name>Mono</name><parameter name="Volume" label="dB" uniqueId="study-gain" min="-96" max="12" value="0" bdresolution="-1" curve="LINEAR" automationEnabled="true"><line version="2" min="-96" max="12" bdresolution="-1"><points>0,0 1,1</points></line></parameter>"#);
    let mut doc = load(&source);
    let groups = doc.keyed_score_timeline();
    let saved = xml(&doc);
    let track = groups[1].layers[0].key.to_opaque_id();
    let edit = removal(
        vec![track.clone(), groups[0].layers[0].key.to_opaque_id()],
        false,
    );
    assert_eq!(
        doc.submit(operation(&doc, edit)).unwrap_err(),
        EditError::LinkedScoreStructure
    );
    assert_eq!(xml(&doc), saved);
    let single = submit(&mut doc, StructureEdit::RemoveLayer { layer: track });
    assert!(!xml(&doc).contains("<parameterId>study-gain</parameterId>"));
    doc.replay(&single.inverse).unwrap();
    assert_eq!(xml(&doc), saved);
}
