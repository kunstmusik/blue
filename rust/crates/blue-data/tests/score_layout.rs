use blue_data::project::{
    ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOperation, ScoreGroupType,
    StructureChange, StructureEdit,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const TRACK_XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-layout.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn operation(document: &ProjectDocument, edit: StructureEdit) -> ProjectOperation {
    ProjectOperation::Structure(document.structure_patch(edit))
}

fn submit(document: &mut ProjectDocument, edit: StructureEdit) -> ProjectChange {
    document.submit(operation(document, edit)).unwrap().unwrap()
}

fn kind(change: &ProjectChange) -> &StructureChange {
    let ChangeKind::Structure(change) = &change.kind else {
        panic!("Not a structure change: {change:?}");
    };
    change
}

fn group_added(change: &ProjectChange) -> String {
    let StructureChange::GroupAdded { target } = kind(change) else {
        panic!("Expected added group: {change:?}");
    };
    target.clone()
}

#[test]
fn absent_and_empty_project_sections_follow_electron_and_stay_editable() {
    let source = XML.split_once("  <arrangement>").unwrap().0.to_owned();
    let missing = load(&format!("{source}</blueData>"));
    assert!(missing.instrument_targets().is_empty());
    let groups = missing.keyed_score_timeline();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "SoundObject Layer Group");
    assert_eq!(groups[0].layers.len(), 1);
    assert_eq!(groups[0].layers[0].name, "");
    let canonical = xml(&missing);
    assert!(canonical.contains("<arrangement/>"));
    assert!(canonical.contains(r#"trackLayerMuteSoloMode="event"#));
    assert_eq!(xml(&load(&canonical)), canonical);

    let mut empty = load(&format!("{source}<arrangement/><score/></blueData>"));
    assert!(empty.instrument_targets().is_empty());
    assert!(empty.keyed_score_timeline().is_empty());
    let initial = xml(&empty);
    assert!(load(&initial).keyed_score_timeline().is_empty());

    let created = submit(
        &mut empty,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::PolyObject,
            index: 0,
        },
    );
    let new_group = group_added(&created);
    assert_eq!(
        empty.keyed_score_timeline()[0].key.to_opaque_id(),
        new_group
    );
    let undo = empty.replay(&created.inverse).unwrap();
    assert_eq!(xml(&empty), initial);
    let redo = empty.replay(&undo.inverse).unwrap();
    assert_eq!(group_added(&redo), new_group);

    submit(&mut empty, StructureEdit::RemoveGroup { group: new_group });
    assert_eq!(xml(&empty), initial);
    assert!(load(&xml(&empty)).keyed_score_timeline().is_empty());
}

#[test]
fn group_and_layer_order_and_detached_nested_keys_round_trip() {
    let mut document = load(XML);
    let initial = document.keyed_score_timeline();
    let initial_xml = xml(&document);
    let initial_csd = document.to_csd().unwrap();
    let saved = document.history_state();
    let original_group = initial[0].key.to_opaque_id();
    let original_layer = initial[0].layers[0].key.to_opaque_id();

    let add_group = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::PolyObject,
            index: 1,
        },
    );
    let new_group = group_added(&add_group);
    let move_group = submit(
        &mut document,
        StructureEdit::MoveGroup {
            group: new_group.clone(),
            index: 0,
        },
    );
    assert_eq!(
        kind(&move_group),
        &StructureChange::GroupMoved {
            target: new_group.clone()
        }
    );
    assert_eq!(document.keyed_score_timeline()[1], initial[0]);

    let add_row = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: original_group,
            index: 0,
        },
    );
    let view = document.keyed_score_timeline();
    let added = view[1].layers[0].key.to_opaque_id();
    assert_eq!(
        kind(&add_row),
        &StructureChange::LayerAdded { target: added }
    );
    assert_eq!(view[1].layers[1], initial[0].layers[0]);

    let move_row = submit(
        &mut document,
        StructureEdit::MoveLayer {
            layer: original_layer.clone(),
            index: 0,
        },
    );
    assert_eq!(
        kind(&move_row),
        &StructureChange::LayerMoved {
            target: original_layer.clone()
        }
    );
    let before_removal = document.keyed_score_timeline();
    assert_eq!(before_removal[1].layers[0], initial[0].layers[0]);
    let removal = submit(
        &mut document,
        StructureEdit::RemoveLayer {
            layer: original_layer,
        },
    );
    assert!(document.score_targets().is_empty());
    let removed = document.replay(&removal.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before_removal);

    let reordered = document.replay(&move_row.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), view);
    let added_row = document.replay(&add_row.inverse).unwrap();
    let reordered_group = document.replay(&move_group.inverse).unwrap();
    let added_group = document.replay(&add_group.inverse).unwrap();
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(xml(&document), initial_xml);
    assert_eq!(document.to_csd().unwrap(), initial_csd);

    document.replay(&added_group.inverse).unwrap();
    document.replay(&reordered_group.inverse).unwrap();
    document.replay(&added_row.inverse).unwrap();
    document.replay(&reordered.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before_removal);
    document.replay(&removed.inverse).unwrap();
    assert!(document.score_targets().is_empty());
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
}

#[test]
fn patterns_seed_a_source_and_removal_restores_its_key() {
    let mut document = load(XML);
    let addition = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Patterns,
            index: 0,
        },
    );
    let group = group_added(&addition);
    let pattern = document.keyed_score_timeline().remove(0);
    assert_eq!(pattern.kind, "patterns");
    assert_eq!(pattern.name, "Patterns Layer Group");
    let source = &pattern.layers[0].objects[0];
    assert_eq!(source.name, "GenericScore");
    assert_eq!((source.start_beat, source.duration_beats), (0., 4.));
    let canonical = xml(&document);
    assert!(canonical.contains("<patternBeatsLength>4</patternBeatsLength>"));
    assert!(canonical.contains("<patternData>0000000000000000</patternData>"));
    assert_eq!(xml(&load(&canonical)), canonical);

    let removal = submit(&mut document, StructureEdit::RemoveGroup { group });
    document.replay(&removal.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline()[0], pattern);

    let edit = StructureEdit::AddLayer {
        group: pattern.key.to_opaque_id(),
        index: 0,
    };
    let added = submit(&mut document, edit);
    let rows = &document.keyed_score_timeline()[0].layers;
    assert_ne!(rows[0].objects[0].key, rows[1].objects[0].key);
    assert_eq!(rows[1], pattern.layers[0]);
    let undo = document.replay(&added.inverse).unwrap();
    document.replay(&undo.inverse).unwrap();
    assert_eq!(&document.keyed_score_timeline()[0].layers, rows);
}

#[test]
fn track_creation_uses_fresh_persistent_ids_and_preserves_exact_redo() {
    let mut document = load(XML);
    let initial_csd = document.to_csd().unwrap();
    let add_group = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        },
    );
    let group = group_added(&add_group);
    assert_eq!(document.keyed_score_timeline()[1].kind, "tracks");
    let second = submit(&mut document, StructureEdit::AddLayer { group, index: 1 });
    let before = document.keyed_score_timeline();
    let canonical = xml(&document);
    assert!(canonical.contains(r#"uniqueId="blue-track-group-0""#));
    assert!(canonical.contains(r#"uniqueId="blue-track-0""#));
    assert!(canonical.contains(r#"uniqueId="blue-track-1""#));
    assert_eq!(xml(&load(&canonical)), canonical);
    assert_eq!(document.to_csd().unwrap(), initial_csd);

    let redo = document.replay(&second.inverse).unwrap();
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before);
    assert_eq!(xml(&document), canonical);
}

#[test]
fn linked_mixer_tracks_move_and_leave_with_their_clips_and_channels() {
    let source = TRACK_XML.replace(
        "</blueData>",
        r##"
      <clips version="1"><scene id="s" name="Scene" color="#abcdef">
        <stop groupId="track-audio" trackId="mono-track"/>
        <stop groupId="track-audio" trackId="stereo-track"/>
      </scene></clips></blueData>"##,
    );
    let mut document = load(&source);
    let original = document.keyed_score_timeline();
    let original_xml = xml(&document);
    let track = original[0].layers[0].key.to_opaque_id();
    let group = original[0].key.to_opaque_id();
    for (edit, remaining) in [
        (StructureEdit::RemoveGroup { group }, 1),
        (
            StructureEdit::RemoveLayer {
                layer: track.clone(),
            },
            2,
        ),
    ] {
        let removed = submit(&mut document, edit);
        assert_eq!(document.mixer_snapshot().channels.len(), remaining);
        let saved = xml(&document);
        assert!(!saved.contains(r#"trackId="mono-track""#));
        assert_eq!(xml(&load(&saved)), saved);
        let redo = document.replay(&removed.inverse).unwrap();
        assert_eq!(xml(&document), original_xml);
        assert_eq!(document.keyed_score_timeline(), original);
        let undo = document.replay(&redo.inverse).unwrap();
        assert_eq!(xml(&document), saved);
        document.replay(&undo.inverse).unwrap();
    }
    let moved = submit(
        &mut document,
        StructureEdit::MoveLayer {
            layer: track,
            index: 1,
        },
    );
    let reordered = document.keyed_score_timeline();
    assert_eq!(reordered[0].layers[1], original[0].layers[0]);
    assert_eq!(reordered[0].layers[0], original[0].layers[1]);
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
    assert!(
        canonical.find(r#"trackId="stereo-track""#) < canonical.find(r#"trackId="mono-track""#)
    );
    let redo = document.replay(&moved.inverse).unwrap();
    assert_eq!(xml(&document), original_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), canonical);
}

fn track_xml_without_audio_clips() -> String {
    let mut xml = TRACK_XML.to_owned();
    while let Some(start) = xml.find("<audioClip>") {
        let end = xml[start..].find("</audioClip>").unwrap() + "</audioClip>".len();
        xml.replace_range(start..start + end, "");
    }
    xml
}

#[test]
fn audio_mode_track_creation_provisions_linked_mixer_entries_and_round_trips() {
    use blue_data::project::{LayerEdit, LayerMuteSoloAuthority, MixerChannelKind, MixerEdit};

    let base = track_xml_without_audio_clips();
    for enabled in [true, false] {
        let audio = base.replacen(
            "<enabled>true</enabled>",
            &format!("<enabled>{enabled}</enabled>"),
            1,
        );
        let audio = audio.replace(r#"<channelList listName="Orchestra" list="channels"/>"#, "");
        let audio = audio.replace(
            "<channel>\n      <name>Master</name>",
            r#"<channelList listName="Orchestra" list="channels"><channel><name>FlatOrc</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel></channelList><channel>
      <name>Master</name>"#,
        );
        let mut document = load(&audio);
        assert_eq!(document.project().unwrap().mixer_enabled(), enabled);
        let initial_xml = xml(&document);
        let initial_mixer = document.mixer_snapshot();
        let existing_group = document.keyed_score_timeline()[0].key.to_opaque_id();
        let existing_flat_id = initial_mixer
            .channels
            .iter()
            .find(|c| c.name == "FlatOrc")
            .unwrap()
            .id
            .clone();

        // Add Track group at index 0 (before existing linked Track group and flat Orchestra channel).
        let add_group = submit(
            &mut document,
            StructureEdit::AddGroup {
                group_type: ScoreGroupType::Track,
                index: 0,
            },
        );
        let new_group_id = group_added(&add_group);
        let after_group_timeline = document.keyed_score_timeline();
        let new_group_row = &after_group_timeline[0];
        let new_track_key = new_group_row.layers[0].key.to_opaque_id();
        let after_group_mixer = document.mixer_snapshot();
        let after_group_xml = xml(&document);
        assert!(after_group_xml.contains(r#"uniqueId="blue-track-group-0""#));
        assert!(after_group_xml.contains(r#"uniqueId="blue-track-0""#));
        assert_eq!(
            after_group_mixer.channels[0].group_association.as_deref(),
            Some("blue-track-group-0")
        );
        assert_eq!(after_group_mixer.channels[0].name, "");
        assert_eq!(after_group_mixer.channels[0].association, "blue-track-0");
        assert_eq!(after_group_mixer.channels[0].output, "Master");
        assert_eq!(after_group_mixer.channels[0].level, 0.0);
        assert_eq!(after_group_mixer.channels[0].pan, 0.5);
        assert_eq!(after_group_mixer.channels[0].group, "Track Layer Group");
        assert_eq!(
            after_group_mixer.channels[0].pan_mode,
            blue_data::project::MixerPanMode::Balance
        );
        assert_eq!(after_group_mixer.channels[0].pan_width, 1.0);
        assert_eq!(after_group_mixer.channels[0].dual_pan_left, 0.0);
        assert_eq!(after_group_mixer.channels[0].dual_pan_right, 1.0);
        assert!(!after_group_mixer.channels[0].muted);
        assert!(!after_group_mixer.channels[0].solo);
        assert!(after_group_mixer.channels[0].pre.is_empty());
        assert!(after_group_mixer.channels[0].post.is_empty());
        let param_ids: std::collections::HashSet<_> = (0..5)
            .map(|i| format!("mixer-track-blue-track-0-parameter-{i}"))
            .collect();
        for id in &param_ids {
            assert!(
                after_group_xml.contains(&format!(r#"uniqueId="{id}""#)),
                "missing parameter id {id}"
            );
        }
        assert_eq!(param_ids.len(), 5);
        // Removing the new linked Track group or layer takes its channel.
        for edit in [
            StructureEdit::RemoveGroup {
                group: new_group_id.clone(),
            },
            StructureEdit::RemoveLayer {
                layer: new_track_key.clone(),
            },
        ] {
            let removed = submit(&mut document, edit);
            assert_eq!(
                document.mixer_snapshot().channels.len(),
                after_group_mixer.channels.len() - 1
            );
            document.replay(&removed.inverse).unwrap();
            assert_eq!(xml(&document), after_group_xml);
        }
        // Existing linked group and flat Orchestra channel preserve identities and ordering.
        assert_eq!(
            after_group_mixer.channels[1].group_association.as_deref(),
            Some("track-audio")
        );
        assert_eq!(
            after_group_mixer.channels[2].group_association.as_deref(),
            Some("track-audio")
        );
        assert_eq!(after_group_mixer.channels[3].id, existing_flat_id);
        assert_eq!(after_group_mixer.channels[3].group, "Orchestra");
        assert_eq!(after_group_mixer.channels[3].kind, MixerChannelKind::Source);
        assert_eq!(xml(&load(&after_group_xml)), after_group_xml);
        assert!(document.to_csd().is_ok());

        // Add Track layer in the middle of the existing Track group.
        let add_layer = submit(
            &mut document,
            StructureEdit::AddLayer {
                group: existing_group.clone(),
                index: 1,
            },
        );
        let after_layer_xml = xml(&document);
        let after_layer_mixer = document.mixer_snapshot();
        let after_layer_timeline = document.keyed_score_timeline();
        let inserted_layer_id = after_layer_timeline[1].layers[1].key.to_opaque_id();
        assert_eq!(after_layer_mixer.channels[2].association, "blue-track-1");
        assert_eq!(
            after_layer_mixer.channels[2].group_association.as_deref(),
            Some("track-audio")
        );
        assert_eq!(after_layer_mixer.channels[2].name, "");
        assert_eq!(after_layer_mixer.channels[3].association, "stereo-track");
        assert_eq!(after_layer_mixer.channels[4].id, existing_flat_id);
        assert_eq!(xml(&load(&after_layer_xml)), after_layer_xml);
        assert!(document.to_csd().is_ok());

        // Group rename and Track rename stay synced; Audio authority applies when mixer is enabled.
        let new_group_channel_id = after_layer_mixer.channels[0].id.clone();
        let rename_group = submit(
            &mut document,
            StructureEdit::RenameGroup {
                group: new_group_id.clone(),
                name: "Strings".into(),
            },
        );
        assert_eq!(document.mixer_snapshot().channels[0].group, "Strings");
        let rename_mixer = document
            .submit(ProjectOperation::Mixer(document.mixer_patch(
                MixerEdit::RenameGroup {
                    association: "blue-track-group-0".into(),
                    name: "Strings 2".into(),
                },
            )))
            .unwrap()
            .unwrap();
        assert_eq!(document.keyed_score_timeline()[0].name, "Strings 2");

        let rename_layer = document
            .submit(ProjectOperation::Layer(document.layer_patch(
                new_track_key.clone(),
                LayerEdit::Rename {
                    name: "Violins".into(),
                },
            )))
            .unwrap()
            .unwrap();
        assert_eq!(document.mixer_snapshot().channels[0].name, "Violins");

        let targets = document.score_layer_targets();
        let created_target = targets.iter().find(|t| t.id == new_track_key).unwrap();
        assert_eq!(
            created_target.mute_solo_authority,
            if enabled {
                LayerMuteSoloAuthority::Audio
            } else {
                LayerMuteSoloAuthority::Event
            }
        );

        let mute_layer = document
            .submit(ProjectOperation::Layer(document.layer_patch(
                new_track_key.clone(),
                LayerEdit::SetMuted { muted: true },
            )))
            .unwrap()
            .unwrap();
        assert_eq!(document.mixer_snapshot().channels[0].muted, enabled);
        let solo_layer = document
            .submit(ProjectOperation::Layer(document.layer_patch(
                new_track_key.clone(),
                LayerEdit::SetSolo { solo: true },
            )))
            .unwrap()
            .unwrap();
        assert_eq!(document.mixer_snapshot().channels[0].solo, enabled);

        // If created while mixer was bypassed, enabling the mixer exposes Audio authority on the provisioned link.
        if !enabled {
            let enable = document
                .submit(ProjectOperation::Mixer(
                    document.mixer_patch(MixerEdit::SetEnabled { enabled: true }),
                ))
                .unwrap()
                .unwrap();
            let target = document
                .score_layer_targets()
                .into_iter()
                .find(|t| t.id == new_track_key)
                .unwrap();
            assert_eq!(target.mute_solo_authority, LayerMuteSoloAuthority::Audio);
            assert!(!document.mixer_snapshot().channels[0].muted);
            assert!(!document.mixer_snapshot().channels[0].solo);
            document.replay(&enable.inverse).unwrap();
        }

        // Undo everything back to the exact original XML, then redo and verify exact IDs survive.
        let r_solo = document.replay(&solo_layer.inverse).unwrap();
        let r_mute = document.replay(&mute_layer.inverse).unwrap();
        let r_rename_layer = document.replay(&rename_layer.inverse).unwrap();
        let r_rename_mixer = document.replay(&rename_mixer.inverse).unwrap();
        let r_rename_group = document.replay(&rename_group.inverse).unwrap();
        let r_layer = document.replay(&add_layer.inverse).unwrap();
        assert_eq!(xml(&document), after_group_xml);
        let r_group = document.replay(&add_group.inverse).unwrap();
        assert_eq!(xml(&document), initial_xml);
        assert_eq!(document.mixer_snapshot(), initial_mixer);

        let u_group = document.replay(&r_group.inverse).unwrap();
        assert_eq!(xml(&document), after_group_xml);
        assert_eq!(
            document.mixer_snapshot().channels[0].id,
            new_group_channel_id
        );
        let u_layer = document.replay(&r_layer.inverse).unwrap();
        assert_eq!(xml(&document), after_layer_xml);
        assert_eq!(
            document.keyed_score_timeline()[1].layers[1]
                .key
                .to_opaque_id(),
            inserted_layer_id
        );
        assert_eq!(document.mixer_snapshot(), after_layer_mixer);

        // Redo renames/mute and verify Undo again still restores exact initial XML.
        let u_rg = document.replay(&r_rename_group.inverse).unwrap();
        let u_rm = document.replay(&r_rename_mixer.inverse).unwrap();
        let u_rl = document.replay(&r_rename_layer.inverse).unwrap();
        let u_m = document.replay(&r_mute.inverse).unwrap();
        let u_s = document.replay(&r_solo.inverse).unwrap();
        assert_eq!(document.mixer_snapshot().channels[0].name, "Violins");
        assert_eq!(document.mixer_snapshot().channels[0].muted, enabled);
        assert_eq!(document.mixer_snapshot().channels[0].solo, enabled);
        document.replay(&u_s.inverse).unwrap();
        document.replay(&u_m.inverse).unwrap();
        document.replay(&u_rl.inverse).unwrap();
        document.replay(&u_rm.inverse).unwrap();
        document.replay(&u_rg.inverse).unwrap();
        document.replay(&u_layer.inverse).unwrap();
        document.replay(&u_group.inverse).unwrap();
        assert_eq!(xml(&document), initial_xml);
    }
}

#[test]
fn audio_mode_track_layer_on_unlinked_group_provisions_and_undoes_channel_list() {
    let unlinked = track_xml_without_audio_clips().replace(
        r#"<channelListGroups>
      <channelList listName="Track audio" association="track-audio">
        <channel association="mono-track">
          <name>Mono</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
          <effectsChain bin="pre"/><effectsChain bin="post"/>
        </channel>
        <channel association="stereo-track">
          <name>Stereo</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
          <effectsChain bin="pre"/><effectsChain bin="post"/>
        </channel>
      </channelList>
    </channelListGroups>"#,
        "",
    );
    let mut document = load(&unlinked);
    let initial_xml = xml(&document);
    let group = document.keyed_score_timeline()[0].key.to_opaque_id();
    let added = submit(&mut document, StructureEdit::AddLayer { group, index: 0 });
    let mixer = document.mixer_snapshot();
    assert_eq!(mixer.channels.len(), 2);
    assert_eq!(mixer.channels[0].group, "Track audio");
    assert_eq!(
        mixer.channels[0].group_association.as_deref(),
        Some("track-audio")
    );
    assert_eq!(mixer.channels[0].association, "blue-track-0");
    assert_eq!(mixer.channels[0].name, "");
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
    assert!(document.to_csd().is_ok());

    let redo = document.replay(&added.inverse).unwrap();
    assert_eq!(xml(&document), initial_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), canonical);
}

#[test]
fn audio_mode_track_layer_rejects_ambiguous_mixer_group_association_atomically() {
    let duplicate = TRACK_XML.replace(
        "</channelListGroups>",
        r#"  <channelList listName="Duplicate" association="track-audio"/>
    </channelListGroups>"#,
    );
    let mut document = load(&duplicate);
    let before = xml(&document);
    let revision = document.revision();
    let history = document.history_state();
    let group = document.keyed_score_timeline()[0].key.to_opaque_id();
    assert_eq!(
        document
            .submit(operation(
                &document,
                StructureEdit::AddLayer { group, index: 1 }
            ))
            .unwrap_err(),
        EditError::InvalidMixerGroupAssociation
    );
    assert_eq!(xml(&document), before);
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), history);
}

#[test]
fn audio_mode_track_layer_rejects_null_unlinked_group_id_and_name() {
    let base = track_xml_without_audio_clips().replace(
        r#"<channelListGroups>
      <channelList listName="Track audio" association="track-audio">
        <channel association="mono-track">
          <name>Mono</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
          <effectsChain bin="pre"/><effectsChain bin="post"/>
        </channel>
        <channel association="stereo-track">
          <name>Stereo</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
          <effectsChain bin="pre"/><effectsChain bin="post"/>
        </channel>
      </channelList>
    </channelListGroups>"#,
        "",
    );
    let null_id = base.replace(r#"uniqueId="track-audio""#, r#"uniqueId="null""#);
    let null_name = base.replace(r#"name="Track audio""#, r#"name="null""#);
    for (source, expected) in [
        (null_id, EditError::InvalidMixerGroupAssociation),
        (null_name, EditError::InvalidScoreGroupName),
    ] {
        let mut document = load(&source);
        let before = xml(&document);
        let revision = document.revision();
        let history = document.history_state();
        let group = document.keyed_score_timeline()[0].key.to_opaque_id();
        assert_eq!(
            document
                .submit(operation(
                    &document,
                    StructureEdit::AddLayer { group, index: 0 }
                ))
                .unwrap_err(),
            expected
        );
        assert_eq!(xml(&document), before);
        assert_eq!(document.revision(), revision);
        assert_eq!(document.history_state(), history);
    }
}

#[test]
fn audio_mode_track_layer_rejects_non_group_mixer_association_collision() {
    let base = track_xml_without_audio_clips();
    let list_collision = base.replace(
        "<channel>\n      <name>Master</name>",
        r#"<channelList listName="Orchestra" list="channels" association="track-audio"/><channel>
      <name>Master</name>"#,
    );
    let channel_collision = base.replace(
        "<channel>\n      <name>Master</name>",
        r#"<channelList listName="Orchestra" list="channels"><channel association="track-audio"><name>Conflict</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel></channelList><channel>
      <name>Master</name>"#,
    );
    for source in [list_collision, channel_collision] {
        let mut document = load(&source);
        let before = xml(&document);
        let revision = document.revision();
        let history = document.history_state();
        let group = document.keyed_score_timeline()[0].key.to_opaque_id();
        assert_eq!(
            document
                .submit(operation(
                    &document,
                    StructureEdit::AddLayer { group, index: 0 }
                ))
                .unwrap_err(),
            EditError::InvalidMixerGroupAssociation
        );
        assert_eq!(xml(&document), before);
        assert_eq!(document.revision(), revision);
        assert_eq!(document.history_state(), history);
    }
}

#[test]
fn audio_mode_track_creation_preserves_empty_and_unlinked_interleaved_groups() {
    let source = track_xml_without_audio_clips()
        .replace(
            r#"<channelList listName="Track audio" association="track-audio">"#,
            r#"<channelList listName="Empty Before" association="empty-before"/>
      <channelList listName="Unlinked">
        <channel><name>Legacy</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
      </channelList>
      <channelList listName="Track audio" association="track-audio">"#,
        )
        .replace(
            r#"<trackLayerGroup name="Track audio" uniqueId="track-audio">"#,
            r#"<trackLayerGroup name="Unlinked Score" uniqueId="unlinked-score"><tracks/></trackLayerGroup>
    <trackLayerGroup name="Track audio" uniqueId="track-audio">"#,
        );
    let mut document = load(&source);
    let initial_xml = xml(&document);
    let unlinked_score = document.keyed_score_timeline()[0].key.to_opaque_id();
    let added = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: unlinked_score,
            index: 0,
        },
    );
    let mixer = document.mixer_snapshot();
    // Unlinked score group is positioned before linked "track-audio" group, keeping Legacy intact.
    let names: Vec<_> = mixer
        .channels
        .iter()
        .map(|c| (c.group.as_str(), c.association.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("Unlinked", "", "Legacy"),
            ("Unlinked Score", "blue-track-0", ""),
            ("Track audio", "mono-track", "Mono"),
            ("Track audio", "stereo-track", "Stereo"),
            ("Master", "", "Master"),
        ]
    );
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
    assert!(document.to_csd().is_ok());

    let redo = document.replay(&added.inverse).unwrap();
    assert_eq!(xml(&document), initial_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), canonical);
}

#[test]
fn event_mode_track_creation_does_not_modify_mixer_or_csd() {
    let event = track_xml_without_audio_clips().replace(
        r#"trackLayerMuteSoloMode="audio""#,
        r#"trackLayerMuteSoloMode="event""#,
    );
    let mut document = load(&event);
    assert!(document.project().unwrap().mixer_enabled());
    let initial_mixer = document.mixer_snapshot();
    let initial_csd = document.to_csd().unwrap();
    let group = group_added(&submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        },
    ));
    submit(&mut document, StructureEdit::AddLayer { group, index: 1 });
    assert_eq!(document.keyed_score_timeline()[1].layers.len(), 2);
    assert_eq!(document.mixer_snapshot(), initial_mixer);
    assert_eq!(document.to_csd().unwrap(), initial_csd);
}

#[test]
fn stale_invalid_and_protected_operations_leave_redo_available() {
    let protected_xml = XML.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Inner"><parameterId>existing-id</parameterId>"#,
    );
    let mut document = load(&protected_xml);
    let current = document.keyed_score_timeline();
    let group = current[0].key.to_opaque_id();
    let layer = current[0].layers[0].key.to_opaque_id();
    let nested = current[0].layers[0].objects[1].layers[0].key.to_opaque_id();
    let other_document = load(XML);
    let foreign = other_document.keyed_score_timeline()[0].key.to_opaque_id();
    let stale = operation(
        &document,
        StructureEdit::MoveLayer {
            layer: layer.clone(),
            index: 0,
        },
    );
    let created = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: group.clone(),
            index: 1,
        },
    );
    let removed = document.replay(&created.inverse).unwrap();
    let canonical = xml(&document);
    let state = document.history_state();
    let revision = document.revision();
    assert_eq!(
        document.submit(stale).unwrap_err(),
        EditError::StaleRevision
    );

    for (edit, expected) in [
        (
            StructureEdit::AddLayer {
                group: foreign,
                index: 0,
            },
            EditError::InvalidGroupTarget,
        ),
        (
            StructureEdit::RemoveGroup {
                group: group.clone(),
            },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::RemoveLayer {
                layer: layer.clone(),
            },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::RemoveLayer { layer: nested },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::AddLayer {
                group: group.clone(),
                index: 4,
            },
            EditError::InvalidScoreStructureIndex,
        ),
        (
            StructureEdit::MoveGroup { group, index: 1 },
            EditError::InvalidScoreStructureIndex,
        ),
    ] {
        assert_eq!(
            document.submit(operation(&document, edit)).unwrap_err(),
            expected
        );
    }
    let no_op = StructureEdit::MoveLayer { layer, index: 0 };
    assert!(
        document
            .submit(operation(&document, no_op))
            .unwrap()
            .is_none()
    );
    assert_eq!(xml(&document), canonical);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);
    let redone = document.replay(&removed.inverse).unwrap();
    let abandoned_redo = document.replay(&redone.inverse).unwrap();
    let replacement = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: current[0].key.to_opaque_id(),
            index: 1,
        },
    );
    assert_ne!(kind(&replacement), kind(&created));
    assert_eq!(
        document.replay(&abandoned_redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn rename_linked_track_groups_preserves_the_two_authored_names_in_history() {
    let source = TRACK_XML.replace(r#"listName="Track audio""#, r#"listName="Old mixer label""#);
    let mut document = load(&source);
    let old_xml = xml(&document);
    let target = document.keyed_score_timeline()[0].key.to_opaque_id();
    let rename = submit(
        &mut document,
        StructureEdit::RenameGroup {
            group: target.clone(),
            name: "  New group  ".into(),
        },
    );
    assert_eq!(
        kind(&rename),
        &StructureChange::GroupRenamed {
            target,
            mixer: true
        }
    );
    assert_eq!(document.keyed_score_timeline()[0].name, "New group");
    let renamed = xml(&document);
    assert!(renamed.contains(r#"listName="New group""#));
    let redo = document.replay(&rename.inverse).unwrap();
    assert_eq!(xml(&document), old_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), renamed);
}

mod context;
