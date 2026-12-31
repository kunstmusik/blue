use blue_data::project::{
    ChangeKind, EditError, MixerChannelKind, MixerEdit, MixerEntryKind, MixerPanControl,
    MixerPanMode, MixerPatch, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const SENDS: &str = r#"<effectsChain bin="pre">
  <send><sendChannel>Bus</sendChannel><level>0.4</level>
    <parameter name="Send Amount" uniqueId="test-send"/>
  </send>
  <send><sendChannel>Master</sendChannel><enabled>false</enabled><level>0.2</level></send>
</effectsChain>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "mixer.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn invalid_sends_cannot_be_activated_but_legacy_bypass_can_be_undone() {
    for bus in ["Missing", "Bus"] {
        let entry = format!(
            r#"<effectsChain bin="post"><send><sendChannel>{bus}</sendChannel><enabled>false</enabled></send></effectsChain>"#
        );
        let xml = STUDY.replace(r#"<effectsChain bin="post"/>"#, &entry);
        let mut doc = load(&xml);
        let before = save(&doc);
        let target = doc.mixer_snapshot().channels[1].post[0].id.clone();
        assert_eq!(
            submit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target,
                    enabled: true
                }
            )
            .unwrap_err(),
            EditError::InvalidMixerSend
        );
        assert_eq!(save(&doc), before);

        let mut doc = load(&xml.replace("<enabled>false</enabled>", "<enabled>true</enabled>"));
        let before = save(&doc);
        let bypass = submit(&mut doc, MixerEdit::SetEnabled { enabled: false })
            .unwrap()
            .unwrap();
        assert_eq!(
            submit(&mut doc, MixerEdit::SetEnabled { enabled: true }).unwrap_err(),
            EditError::InvalidMixerSend
        );
        doc.replay(&bypass.inverse).unwrap();
        assert_eq!(save(&doc), before);
    }
}

#[test]
fn equal_track_list_labels_do_not_merge_with_each_other_or_the_orchestra() {
    let xml = STUDY.replace(
        "<channelList list=\"channels\">",
        r#"<channelListGroups>
          <channelList listName="Orchestra" association="a"><channel association="a-1"><name>First</name></channel></channelList>
          <channelList listName="Orchestra" association="b"><channel association="b-1"><name>Second</name></channel></channelList>
        </channelListGroups><channelList list="channels">"#,
    );
    let channels = load(&xml).mixer_snapshot().channels;
    assert_eq!(channels[0].track_group_start, Some(0));
    assert_eq!(channels[1].track_group_start, Some(1));
    assert_eq!(channels[2].track_group_start, None);
}

fn with_sends() -> String {
    STUDY.replacen(r#"<effectsChain bin="pre"/>"#, SENDS, 1)
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn submit(doc: &mut ProjectDocument, edit: MixerEdit) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
}

#[test]
fn projection_keeps_groups_empty_chains_and_independent_effects() {
    let xml = STUDY.replace(
        "<channelList list=\"channels\">",
        r#"<channelListGroups>
          <channelList listName="Empty Group"/>
          <channelList listName="Tracks" association="track-bus">
            <channel association="track-1"><name>Stem</name><outChannel>Bus</outChannel>
              <level>-7.5</level><muted>true</muted><solo>true</solo>
            </channel>
          </channelList>
        </channelListGroups><channelList list="channels">"#,
    );
    let doc = load(&xml);
    let snapshot = doc.mixer_snapshot();
    assert!(snapshot.enabled);
    assert_eq!(snapshot.channels.len(), 4);
    let channels: Vec<_> = snapshot
        .channels
        .iter()
        .map(|c| (c.kind, c.group.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(
        channels,
        [
            (MixerChannelKind::Source, "Tracks", "Stem"),
            (MixerChannelKind::Source, "Orchestra", "1"),
            (MixerChannelKind::Submix, "SubChannels", "Bus"),
            (MixerChannelKind::Master, "Master", "Master"),
        ]
    );
    let stem = &snapshot.channels[0];
    assert_eq!(stem.association, "track-1");
    assert_eq!(stem.output, "Bus");
    assert_eq!(stem.level, -7.5);
    assert!(stem.muted && stem.solo);
    assert!(stem.pre.is_empty() && stem.post.is_empty());
    let master = &snapshot.channels[3];
    assert_eq!(master.pre[0].kind, MixerEntryKind::Effect);
    assert_eq!(master.pre[0].name, master.post[0].name);
    assert_ne!(master.pre[0].id, master.post[0].id);
    assert_eq!(doc.clone().mixer_snapshot(), snapshot);
    let saved = save(&doc);
    assert!(saved.contains("Empty Group"));
    assert!(!saved.contains(&master.pre[0].id));
    let reloaded = load(&saved);
    assert_ne!(
        reloaded.mixer_snapshot().channels[3].pre[0].id,
        master.pre[0].id
    );
    assert_eq!(save(&reloaded), saved);
}

#[test]
fn cross_tap_move_and_effect_bypass_follow_the_target_through_history() {
    let mut doc = load(STUDY);
    let before = doc.mixer_snapshot();
    let original = save(&doc);
    let original_csd = doc.to_csd().unwrap();
    let saved = doc.history_state();
    let a = &before.channels[2].pre[0];
    let b = &before.channels[2].post[0];
    let moved = submit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: a.id.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(moved.kind, ChangeKind::Mixer);
    let after = doc.mixer_snapshot();
    assert!(after.channels[2].pre.is_empty());
    assert_eq!(after.channels[2].post, [b.clone(), a.clone()]);
    assert_ne!(doc.history_state(), saved);
    let moved_xml = save(&doc);
    assert!(
        moved_xml.find("master-post-gain").unwrap() < moved_xml.find("master-pre-gain").unwrap()
    );
    assert_ne!(doc.to_csd().unwrap(), original_csd);

    let bypass = submit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: a.id.clone(),
            enabled: false,
        },
    )
    .unwrap()
    .unwrap();
    let bypassed = doc.mixer_snapshot();
    assert!(!bypassed.channels[2].post[1].enabled);
    assert_eq!(bypassed.channels[2].post[0], *b);
    let bypassed_xml = save(&doc);
    assert_eq!(save(&load(&bypassed_xml)), bypassed_xml);

    let redo_bypass = doc.replay(&bypass.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), after);
    let redo_move = doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.mixer_snapshot(), before);
    assert_eq!(save(&doc), original);
    assert_eq!(doc.to_csd().unwrap(), original_csd);
    doc.replay(&redo_move.inverse).unwrap();
    doc.replay(&redo_bypass.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), bypassed);
    assert_eq!(save(&doc), bypassed_xml);
}

#[test]
fn send_reorder_remove_replay_and_branch_keep_sibling_keys() {
    let mut doc = load(&with_sends());
    let before = doc.mixer_snapshot();
    let a = &before.channels[0].pre[0];
    let b = &before.channels[0].pre[1];
    assert_eq!(a.kind, MixerEntryKind::Send);
    assert_eq!(a.name, "Bus");
    assert!(!b.enabled);
    let stale = doc.mixer_patch(MixerEdit::RemoveEntry {
        target: a.id.clone(),
    });
    let moved = submit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: a.id.clone(),
            tap: MixerTap::Pre,
            index: 2,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(stale)).unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(doc.mixer_snapshot().channels[0].pre, [b.clone(), a.clone()]);
    let moved_xml = save(&doc);
    let remove = MixerEdit::RemoveEntry {
        target: a.id.clone(),
    };
    let removed = submit(&mut doc, remove.clone()).unwrap().unwrap();
    assert_eq!(
        doc.mixer_snapshot().channels[0].pre.as_slice(),
        std::slice::from_ref(b)
    );
    assert_eq!(
        submit(&mut doc, remove).unwrap_err(),
        EditError::MissingMixerEntryTarget
    );

    let redo_remove = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[0].pre, [b.clone(), a.clone()]);
    assert_eq!(save(&doc), moved_xml);
    let revision = doc.revision();
    for index in [1, 2] {
        assert!(
            submit(
                &mut doc,
                MixerEdit::MoveEntry {
                    target: a.id.clone(),
                    tap: MixerTap::Pre,
                    index
                },
            )
            .unwrap()
            .is_none()
        );
    }
    assert_eq!(
        submit(
            &mut doc,
            MixerEdit::MoveEntry {
                target: a.id.clone(),
                tap: MixerTap::Post,
                index: 1,
            }
        )
        .unwrap_err(),
        EditError::MixerEntryIndex
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), moved_xml);
    let undo_remove = doc.replay(&redo_remove.inverse).unwrap();
    assert_eq!(
        doc.mixer_snapshot().channels[0].pre.as_slice(),
        std::slice::from_ref(b)
    );
    doc.replay(&undo_remove.inverse).unwrap();
    let redo_move = doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), before);

    let undone_state = doc.history_state();
    let disabled = submit(&mut doc, MixerEdit::SetEnabled { enabled: false })
        .unwrap()
        .unwrap();
    let disabled_snapshot = doc.mixer_snapshot();
    assert!(!disabled_snapshot.enabled);
    for (disabled_ch, before_ch) in disabled_snapshot.channels.iter().zip(&before.channels) {
        assert_eq!(
            (
                &disabled_ch.id,
                disabled_ch.kind,
                &disabled_ch.name,
                disabled_ch.muted,
                disabled_ch.solo,
                &disabled_ch.pre,
                &disabled_ch.post,
            ),
            (
                &before_ch.id,
                before_ch.kind,
                &before_ch.name,
                before_ch.muted,
                before_ch.solo,
                &before_ch.pre,
                &before_ch.post,
            )
        );
        assert!(!disabled_ch.output_included);
        assert!(!disabled_ch.output_excluded_by_solo);
        assert!(!disabled_ch.has_included_send);
        assert!(!disabled_ch.has_audible_route);
        assert!(!disabled_ch.reaches_audible_output);
    }
    assert!(!load(&save(&doc)).mixer_snapshot().enabled);
    doc.replay(&disabled.inverse).unwrap();
    assert_eq!(doc.history_state(), undone_state);
    assert_eq!(
        doc.replay(&redo_move.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
    assert_eq!(doc.mixer_snapshot(), before);
}

#[test]
fn removal_rejects_enabled_recorded_and_assigned_automation_atomically() {
    let enabled = STUDY.replace(
        r#"uniqueId="master-pre-gain""#,
        r#"uniqueId="master-pre-gain" automationEnabled="true""#,
    );
    let recorded = with_sends().replace(
        r#"uniqueId="test-send"/>"#,
        r#"uniqueId="test-send" automationEnabled="false">
            <points><point time="0" value="0.4"/><point time="1" value="0.6"/></points>
          </parameter>"#,
    );
    let assigned = STUDY.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>master-pre-gain</parameterId>"#,
    );
    for (source, channel) in [(&enabled, 2), (&recorded, 0), (&assigned, 2)] {
        let mut doc = load(source);
        let snapshot = doc.mixer_snapshot();
        let target = snapshot.channels[channel].pre[0].id.clone();
        let xml = save(&doc);
        let revision = doc.revision();
        let history = doc.history_state();
        assert_eq!(
            submit(&mut doc, MixerEdit::RemoveEntry { target }).unwrap_err(),
            EditError::MixerAutomationReference
        );
        assert_eq!(doc.mixer_snapshot(), snapshot);
        assert_eq!(save(&doc), xml);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), history);
    }
}

#[test]
fn operations_require_the_current_document_and_use_strict_wire_shapes() {
    let mut doc = load(STUDY);
    let foreign = load(STUDY);
    let target = foreign.mixer_snapshot().channels[2].pre[0].id.clone();
    let removal = MixerEdit::RemoveEntry { target };
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(
            foreign.mixer_patch(removal.clone())
        ))
        .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!(
        submit(&mut doc, removal).unwrap_err(),
        EditError::InvalidMixerEntryTarget
    );
    assert_eq!(doc.revision(), 0);
    let valid = r#"{"document":"d","revision":1,"op":{"type":"moveEntry","target":"e","tap":"post","index":1}}"#;
    let patch: MixerPatch = serde_json::from_str(valid).unwrap();
    assert_eq!(serde_json::to_string(&patch).unwrap(), valid);
    for invalid in [
        r#"["d",1,{"type":"setEnabled","enabled":true}]"#,
        r#"{"document":"d","revision":1,"op":["removeEntry","e"]}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restore","target":"e"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"moveEntry","target":"e","tap":"pre","index":-1}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"moveEntry","target":"e","tap":"Pre","index":0}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"moveEntry","target":"e","tap":{"post":null},"index":0}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"moveEntry","target":"e","tap":"pre","index":0,"channel":1}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setEnabled","value":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"removeEntry","target":"e"},"extra":true}"#,
    ] {
        assert!(
            serde_json::from_str::<MixerPatch>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn nested_blue_live_assignments_also_protect_effect_parameters() {
    let xml = STUDY.replace(
        "</blueData>",
        r#"<liveData><liveObject uniqueId="cell">
        <soundObject type="blue.soundObject.PolyObject">
        <soundLayer name="Live"><parameterId>master-pre-gain</parameterId></soundLayer>
        </soundObject></liveObject></liveData></blueData>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    assert!(before.contains("<parameterId>master-pre-gain</parameterId>"));
    let target = doc.mixer_snapshot().channels[2].pre[0].id.clone();
    assert_eq!(
        submit(&mut doc, MixerEdit::RemoveEntry { target }).unwrap_err(),
        EditError::MixerAutomationReference
    );
    assert_eq!(doc.revision(), 0);
    assert_eq!(save(&doc), before);
}

#[test]
fn activating_the_mixer_reserves_its_name_but_undo_can_restore_a_legacy_conflict() {
    let xml = STUDY.replace(r#"arrangementId="1""#, r#"arrangementId="BlueMixer""#);
    let mut doc = load(&xml);
    let original = save(&doc);
    let off = submit(&mut doc, MixerEdit::SetEnabled { enabled: false })
        .unwrap()
        .unwrap();
    let before = (save(&doc), doc.revision(), doc.history_state());
    assert!(matches!(
        submit(&mut doc, MixerEdit::SetEnabled { enabled: true }),
        Err(EditError::MixerNameConflict)
    ));
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
    let redo = doc.replay(&off.inverse).unwrap();
    assert_eq!(save(&doc), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), before.0);
}

#[test]
fn channel_keys_stay_distinct_across_equal_captions_both_taps_and_history() {
    let xml = STUDY.replace(
        "<channelList list=\"channels\">",
        r#"<channelListGroups>
          <channelList listName="Drums" association="grp-a">
            <channel association="trk-a"><name>Shared</name><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
          </channelList>
          <channelList listName="Drums" association="grp-b">
            <channel association="trk-b"><name>Shared</name><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
          </channelList>
        </channelListGroups><channelList list="channels">"#,
    );
    let mut doc = load(&xml);
    let foreign = load(&xml);
    let before = doc.mixer_snapshot();
    let original_xml = save(&doc);
    let first_id = before.channels[0].id.clone();
    let second_id = before.channels[1].id.clone();
    assert_ne!(first_id, second_id);
    assert_eq!(before.channels[0].name, before.channels[1].name);
    assert_eq!(before.channels[0].group, before.channels[1].group);
    assert_eq!(before.channels[0].track_group_start, Some(0));
    assert_eq!(before.channels[1].track_group_start, Some(1));
    assert!(!original_xml.contains(&first_id));
    assert!(!original_xml.contains(&second_id));

    let master_id = before.channels[4].id.clone();
    let master_pre = before.channels[4].pre[0].id.clone();
    let master_post = before.channels[4].post[0].id.clone();
    let mute = submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: first_id.clone(),
            muted: Some(true),
            solo: None,
        },
    )
    .unwrap()
    .unwrap();
    let moved = submit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: master_pre.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    )
    .unwrap()
    .unwrap();
    let after = doc.mixer_snapshot();
    assert!(after.channels[0].muted);
    assert!(!after.channels[1].muted);
    assert_eq!(after.channels[4].id, master_id);
    assert_eq!(
        after.channels[4]
            .post
            .iter()
            .map(|e| &e.id)
            .collect::<Vec<_>>(),
        vec![&master_post, &master_pre]
    );
    let saved = save(&doc);
    assert!(!saved.contains(&first_id));
    assert!(!saved.contains(&master_id));
    let reopened = load(&saved);
    assert_ne!(reopened.mixer_snapshot().channels[0].id, first_id);

    doc.replay(&moved.inverse).unwrap();
    doc.replay(&mute.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), before);
    assert_eq!(save(&doc), original_xml);

    let foreign_id = foreign.mixer_snapshot().channels[0].id.clone();
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(foreign.mixer_patch(
            MixerEdit::SetChannelGates {
                target: foreign_id.clone(),
                muted: Some(true),
                solo: None,
            }
        )))
        .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!(
        submit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: foreign_id,
                muted: Some(true),
                solo: None,
            }
        )
        .unwrap_err(),
        EditError::InvalidMixerChannelTarget
    );
}

#[test]
fn muted_solo_return_keeps_upstream_send_gate_open_while_excluding_output() {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain><effectsChain bin="post"/>"#,
        1,
    );
    let mut doc = load(&xml);
    let snap = doc.mixer_snapshot();
    let source = snap.channels[0].id.clone();
    let bus = snap.channels[1].id.clone();
    let master = snap.channels[2].id.clone();

    // Solo Subchannel (unmuted): send open, source dry excluded, Subchannel & Master open.
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: bus.clone(),
            muted: None,
            solo: Some(true),
        },
    )
    .unwrap()
    .unwrap();
    let playback = doc.to_realtime_playback_csd().unwrap();
    let bindings = playback.mixer_gate_bindings.unwrap();
    assert_eq!(
        bindings.gates.iter().map(|g| g.initial).collect::<Vec<_>>(),
        vec![1, 0, 1, 1]
    );
    let soloed = doc.mixer_snapshot();
    assert!(!soloed.channels[0].output_included);
    assert!(soloed.channels[0].output_excluded_by_solo);
    assert!(soloed.channels[0].has_included_send);
    assert!(soloed.channels[0].reaches_audible_output);

    // Mute the soloed Subchannel: exact 4-gate vector [1, 0, 0, 0].
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: bus.clone(),
            muted: Some(true),
            solo: None,
        },
    )
    .unwrap()
    .unwrap();
    let playback = doc.to_realtime_playback_csd().unwrap();
    let bindings = playback.mixer_gate_bindings.unwrap();
    assert_eq!(
        bindings.gates.iter().map(|g| g.initial).collect::<Vec<_>>(),
        vec![1, 0, 0, 0]
    );
    let muted_solo = doc.mixer_snapshot();
    assert!(muted_solo.channels[0].output_excluded_by_solo);
    assert!(muted_solo.channels[0].has_included_send);
    assert!(!muted_solo.channels[0].reaches_audible_output);
    assert!(!muted_solo.channels[1].output_excluded_by_solo);
    assert!(muted_solo.channels[1].solo_effective);

    // Unmute Subchannel and mute Master: output gates close while solo stays intact.
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: bus.clone(),
            muted: Some(false),
            solo: None,
        },
    )
    .unwrap()
    .unwrap();
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: master.clone(),
            muted: Some(true),
            solo: None,
        },
    )
    .unwrap()
    .unwrap();
    let playback = doc.to_realtime_playback_csd().unwrap();
    assert_eq!(
        playback
            .mixer_gate_bindings
            .unwrap()
            .gates
            .iter()
            .map(|g| g.initial)
            .collect::<Vec<_>>(),
        vec![1, 0, 1, 0]
    );
    let master_muted = doc.mixer_snapshot();
    assert!(!master_muted.channels[0].reaches_audible_output);
    assert!(!master_muted.channels[1].reaches_audible_output);
    assert!(!master_muted.channels[2].output_included);
    assert!(master_muted.channels[1].solo);

    // Explicit mute on source overrides send inclusion without clearing solo on Subchannel.
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    )
    .unwrap()
    .unwrap();
    assert!(!doc.mixer_snapshot().channels[0].has_included_send);
    assert!(doc.mixer_snapshot().channels[1].solo);
}

#[test]
fn group_rename_and_extra_render_beats_validate_atomically_and_preserve_disjoint_names() {
    let xml = STUDY
        .replace(
            "<channelList list=\"channels\">",
            r#"<channelListGroups>
              <channelList listName="Shared" association="grp-1">
                <channel association="trk-1"><name>Kick</name></channel>
              </channelList>
              <channelList listName="Shared" association="grp-2">
                <channel association="trk-2"><name>Snare</name></channel>
              </channelList>
              <channelList listName="Old Mixer" association="grp-disjoint">
                <channel association="trk-3"><name>Hat</name></channel>
              </channelList>
              <channelList listName="Dup" association="grp-dup"/>
              <channelList listName="Dup" association="grp-dup"/>
            </channelListGroups><channelList list="channels">"#,
        )
        .replace(
            "  </score>",
            r#"  <trackLayerGroup name="Shared" uniqueId="grp-1"><tracks><track name="Kick" uniqueId="trk-1"/></tracks></trackLayerGroup>
  <trackLayerGroup name="Shared" uniqueId="grp-2"><tracks><track name="Snare" uniqueId="trk-2"/></tracks></trackLayerGroup>
  <trackLayerGroup name="Old Score" uniqueId="grp-disjoint"><tracks><track name="Hat" uniqueId="trk-3"/></tracks></trackLayerGroup>
  <trackLayerGroup name="Dup" uniqueId="grp-dup"><tracks/></trackLayerGroup>
  </score>"#,
        );
    let mut doc = load(&xml);
    let before = save(&doc);
    let snap = doc.mixer_snapshot();
    assert_eq!(snap.channels[0].group_association.as_deref(), Some("grp-1"));
    assert_eq!(snap.channels[1].group_association.as_deref(), Some("grp-2"));
    assert_eq!(
        snap.channels[2].group_association.as_deref(),
        Some("grp-disjoint")
    );

    for (assoc, name, err) in [
        ("grp-1", "", EditError::InvalidMixerGroupName),
        ("grp-1", "   ", EditError::InvalidMixerGroupName),
        ("grp-1", " null ", EditError::InvalidMixerGroupName),
        ("grp-1", "\u{b}New Name", EditError::InvalidMixerGroupName),
        (
            " grp-1 ",
            "Renamed",
            EditError::InvalidMixerGroupAssociation,
        ),
        (
            "missing",
            "Renamed",
            EditError::InvalidMixerGroupAssociation,
        ),
        (
            "grp-dup",
            "Renamed",
            EditError::InvalidMixerGroupAssociation,
        ),
        ("", "Renamed", EditError::InvalidMixerGroupAssociation),
        ("null", "Renamed", EditError::InvalidMixerGroupAssociation),
    ] {
        assert_eq!(
            submit(
                &mut doc,
                MixerEdit::RenameGroup {
                    association: assoc.into(),
                    name: name.into(),
                }
            )
            .unwrap_err(),
            err,
            "{assoc} -> {name:?}"
        );
    }
    assert_eq!(save(&doc), before);
    assert_eq!(doc.revision(), 0);

    // A Score ID is opaque, including its leading and trailing spaces.
    let padded_id = xml.replace(r#"uniqueId="grp-1""#, r#"uniqueId=" grp-1 ""#);
    let mut padded_doc = load(&padded_id);
    assert_eq!(
        padded_doc.mixer_snapshot().channels[0].group_association,
        None
    );
    let padded_before = save(&padded_doc);
    assert_eq!(
        submit(
            &mut padded_doc,
            MixerEdit::RenameGroup {
                association: "grp-1".into(),
                name: "Wrong Group".into(),
            },
        )
        .unwrap_err(),
        EditError::InvalidMixerGroupAssociation
    );
    assert_eq!(save(&padded_doc), padded_before);
    assert_eq!(padded_doc.revision(), 0);

    let padded_link = padded_id.replace(r#"association="grp-1""#, r#"association=" grp-1 ""#);
    let mut padded_doc = load(&padded_link);
    let padded_before = save(&padded_doc);
    assert_eq!(
        padded_doc.mixer_snapshot().channels[0]
            .group_association
            .as_deref(),
        Some(" grp-1 ")
    );
    let renamed = submit(
        &mut padded_doc,
        MixerEdit::RenameGroup {
            association: " grp-1 ".into(),
            name: "  New Group  ".into(),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(padded_doc.mixer_snapshot().channels[0].group, "New Group");
    let padded_renamed = save(&padded_doc);
    assert!(padded_renamed.contains(r#"<trackLayerGroup name="New Group" uniqueId=" grp-1 ">"#));
    let redo = padded_doc.replay(&renamed.inverse).unwrap();
    assert_eq!(save(&padded_doc), padded_before);
    padded_doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&padded_doc), padded_renamed);

    let rename_shared = submit(
        &mut doc,
        MixerEdit::RenameGroup {
            association: "grp-1".into(),
            name: "Drums A".into(),
        },
    )
    .unwrap()
    .unwrap();
    let after_shared = doc.mixer_snapshot();
    assert_eq!(after_shared.channels[0].group, "Drums A");
    assert_eq!(after_shared.channels[1].group, "Shared");
    let shared_xml = save(&doc);
    assert!(shared_xml.contains(r#"<trackLayerGroup name="Drums A" uniqueId="grp-1">"#));
    assert!(shared_xml.contains(r#"<trackLayerGroup name="Shared" uniqueId="grp-2">"#));
    doc.replay(&rename_shared.inverse).unwrap();
    assert_eq!(save(&doc), before);

    let rename_disjoint = submit(
        &mut doc,
        MixerEdit::RenameGroup {
            association: "grp-disjoint".into(),
            name: "Percussion".into(),
        },
    )
    .unwrap()
    .unwrap();
    let renamed_xml = save(&doc);
    assert!(renamed_xml.contains(r#"listName="Percussion""#));
    assert!(renamed_xml.contains(r#"<trackLayerGroup name="Percussion" uniqueId="grp-disjoint">"#));
    doc.replay(&rename_disjoint.inverse).unwrap();
    let restored_xml = save(&doc);
    assert!(restored_xml.contains(r#"listName="Old Mixer""#));
    assert!(restored_xml.contains(r#"<trackLayerGroup name="Old Score" uniqueId="grp-disjoint">"#));

    // Extra render time in score beats: 0.75 beats at constant 120 BPM == 0.375 seconds.
    let mut tempo_doc = load(STUDY);
    for invalid in [-0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            submit(
                &mut tempo_doc,
                MixerEdit::SetExtraRenderTime { beats: invalid }
            )
            .unwrap_err(),
            EditError::InvalidExtraRenderTime
        );
    }
    assert_eq!(tempo_doc.revision(), 0);
    assert!(
        submit(&mut tempo_doc, MixerEdit::SetExtraRenderTime { beats: 0.0 })
            .unwrap()
            .is_none()
    );
    assert!(
        submit(
            &mut tempo_doc,
            MixerEdit::SetExtraRenderTime { beats: -0.0 }
        )
        .unwrap()
        .is_none()
    );
    let base_csd = tempo_doc.to_csd().unwrap();
    let tail = submit(
        &mut tempo_doc,
        MixerEdit::SetExtraRenderTime { beats: 0.75 },
    )
    .unwrap()
    .unwrap();
    assert_eq!(tempo_doc.mixer_snapshot().extra_render_time, 0.75);
    let tail_xml = save(&tempo_doc);
    assert!(tail_xml.contains("<extraRenderTime>0.75</extraRenderTime>"));
    assert_eq!(load(&tail_xml).mixer_snapshot().extra_render_time, 0.75);
    let tail_csd = tempo_doc.to_csd().unwrap();
    assert_ne!(tail_csd, base_csd);
    assert!(tail_csd.contains("i\"BlueMixer\"\t0.0\t"));
    let beats_of = |csd: &str| -> f64 {
        let line = csd
            .lines()
            .find(|l| l.starts_with("i\"BlueMixer\"\t0.0\t"))
            .unwrap();
        line.split('\t').nth(2).unwrap().parse().unwrap()
    };
    assert!((beats_of(&tail_csd) - beats_of(&base_csd) - 0.75).abs() < 1e-9);
    let tempo = blue_data::time::TempoMap::new(
        true,
        vec![blue_data::time::TempoPoint {
            beat: 0.0,
            bpm: 120.0,
            curve: blue_data::time::Curve::Constant,
        }],
    )
    .unwrap();
    let start_sec = tempo.beats_to_seconds(beats_of(&base_csd));
    let end_sec = tempo.beats_to_seconds(beats_of(&tail_csd));
    assert!((end_sec - start_sec - 0.375).abs() < 1e-9);
    doc.replay(&tail.inverse).unwrap_err();
    tempo_doc.replay(&tail.inverse).unwrap();
    assert_eq!(tempo_doc.mixer_snapshot().extra_render_time, 0.0);
}

#[test]
fn empty_linked_track_names_round_trip_and_reject_invalid_roles_or_links() {
    let valid = STUDY
        .replace(
            "<channelList list=\"channels\">",
            r#"<channelListGroups>
              <channelList listName="Tracks A" association="g1">
                <channel association="t1"><name></name></channel>
                <channel><name/><association>t2</association></channel>
              </channelList>
              <channelList listName="Tracks B" association="g2">
                <channel association="t3"><name></name></channel>
              </channelList>
            </channelListGroups><channelList list="channels">"#,
        )
        .replace(
            "  </score>",
            r#"  <trackLayerGroup name="Tracks A" uniqueId="g1"><tracks>
    <track name="A1" uniqueId="t1"/><track name="A2" uniqueId="t2"/>
  </tracks></trackLayerGroup>
  <trackLayerGroup name="Tracks B" uniqueId="g2"><tracks>
    <track name="B1" uniqueId="t3"/>
  </tracks></trackLayerGroup>
  </score>"#,
        );
    let mut doc = load(&valid);
    let snap = doc.mixer_snapshot();
    assert_eq!(snap.channels[0].name, "");
    assert_eq!(snap.channels[1].name, "");
    assert_eq!(snap.channels[2].name, "");
    assert_eq!(snap.channels[0].track_group_start, Some(0));
    assert_eq!(snap.channels[2].track_group_start, Some(2));
    // Unrelated edit preserves empty names and associations.
    submit(&mut doc, MixerEdit::SetExtraRenderTime { beats: 0.25 })
        .unwrap()
        .unwrap();
    let saved = save(&doc);
    assert!(!saved.contains("Track 1"));
    let reloaded = load(&saved);
    assert_eq!(reloaded.mixer_snapshot().channels[0].name, "");
    assert_eq!(reloaded.mixer_snapshot().channels[0].association, "t1");
    assert_eq!(reloaded.mixer_snapshot().channels[2].name, "");
    assert_eq!(reloaded.mixer_snapshot().channels[2].association, "t3");

    let cases = [
        ("missing name", valid.replace("<name></name>", "")),
        (
            "unlinked empty grouped track",
            valid.replace(r#"association="t1""#, ""),
        ),
        (
            "unresolved empty grouped track",
            valid.replace(r#"association="t1""#, r#"association="missing-track""#),
        ),
        (
            "duplicate empty grouped track link",
            valid.replace(
                "<association>t2</association>",
                "<association>t1</association>",
            ),
        ),
        (
            "duplicate score track ID",
            valid.replace(r#"uniqueId="t3""#, r#"uniqueId="t1""#),
        ),
        (
            "null association sentinel",
            valid.replace(r#"association="t1""#, r#"association="null""#),
        ),
        (
            "empty orchestra channel",
            STUDY.replace("<name>1</name>", "<name></name>"),
        ),
        (
            "empty Subchannel",
            STUDY.replace("<name>Bus</name>", "<name></name>"),
        ),
        (
            "empty master",
            STUDY.replace("<name>Master</name>", "<name></name>"),
        ),
    ];
    for (label, bad_xml) in cases {
        let mut guard = load(&valid);
        let prev_xml = save(&guard);
        let prev_doc = guard.mixer_snapshot().channels[0].id.clone();
        let report = guard.load_xml(&bad_xml, "bad.blue", "bad");
        assert!(!report.ok, "expected rejection for {label}");
        assert_eq!(
            save(&guard),
            prev_xml,
            "previous document replaced on {label}"
        );
        assert_eq!(guard.mixer_snapshot().channels[0].id, prev_doc);
    }
}

#[test]
fn channel_level_history_preserves_legacy_values_keys_and_volume_curves() {
    let xml = STUDY
        .replacen(
            "<level>0</level><muted>false</muted>",
            "<level>24.125</level><muted>true</muted>",
            1,
        )
        .replacen(
            r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
            r#"<effectsChain bin="pre"/><effectsChain bin="post"/>
            <parameter name="Volume" uniqueId="source-volume" label="dB" min="-96" max="12"
                       automationEnabled="false" value="-9" curve="STEP">
              <points><point time="0" value="-9"/><point time="1" value="-5"/></points>
            </parameter>"#,
            1,
        );
    let mut doc = load(&xml);
    let original_xml = save(&doc);
    let original = doc.mixer_snapshot();
    let saved_state = doc.history_state();
    let target = &original.channels[0].id;
    assert_eq!(original.channels[0].level, 24.125);
    assert!(original.channels[0].muted);
    assert!(!original.channels[0].level_automated);

    for (level, xml_value) in [
        (-96.0, "-96.0"),
        (0.0, "0.0"),
        (12.0, "12.0"),
        (-12.3456789, "-12.3456789"),
    ] {
        let edit = MixerEdit::SetChannelLevel {
            target: target.clone(),
            level,
        };
        assert_eq!(edit.label(), "Set Channel Level");
        let committed = submit(&mut doc, edit.clone()).unwrap().unwrap();
        assert_eq!(committed.kind, ChangeKind::Mixer);
        let edited_state = doc.history_state();
        assert_ne!(edited_state, saved_state);
        let mut expected = original.clone();
        expected.channels[0].level = level;
        assert_eq!(doc.mixer_snapshot(), expected);
        let expected_xml = original_xml
            .replacen(
                "<level>24.125</level>",
                &format!("<level>{xml_value}</level>"),
                1,
            )
            .replacen(r#"value="24.125""#, &format!(r#"value="{xml_value}""#), 1);
        assert_eq!(save(&doc), expected_xml);
        assert_eq!(save(&load(&expected_xml)), expected_xml);
        let before_noop = doc.revision();
        assert!(submit(&mut doc, edit).unwrap().is_none());
        assert_eq!(doc.revision(), before_noop);

        let redo = doc.replay(&committed.inverse).unwrap();
        assert_eq!(doc.history_state(), saved_state);
        assert_eq!(doc.mixer_snapshot(), original);
        assert_eq!(save(&doc), original_xml);
        let undo = doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), edited_state);
        assert_eq!(doc.mixer_snapshot(), expected);
        assert_eq!(save(&doc), expected_xml);
        doc.replay(&undo.inverse).unwrap();
    }
}

#[test]
fn level_rejection_preserves_redo_and_automation_even_when_bypassed() {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>
        <parameter name="Volume" uniqueId="automated-volume" label="dB" min="-96" max="12"
                   automationEnabled="true" value="-12" curve="STEP">
          <points><point time="0" value="-12"/><point time="1" value="-6"/></points>
        </parameter>"#,
        1,
    );
    let mut doc = load(&xml);
    let original = doc.mixer_snapshot();
    let [automated, manual, master] = original.channels.as_slice() else {
        panic!("expected three mixer strips");
    };
    assert!(automated.level_automated);
    assert!(!manual.level_automated);
    assert!(!master.level_automated);

    let edit = |target: &str, level| MixerEdit::SetChannelLevel {
        target: target.into(),
        level,
    };
    let stale = doc.mixer_patch(edit(&manual.id, 1.0));
    assert_eq!(
        submit(&mut doc, edit(&automated.id, automated.level)).unwrap_err(),
        EditError::AutomatedMixerChannelLevel
    );
    submit(&mut doc, MixerEdit::SetEnabled { enabled: false })
        .unwrap()
        .unwrap();
    let bypassed = doc.mixer_snapshot();
    let manual_change = submit(&mut doc, edit(&manual.id, -12.0)).unwrap().unwrap();
    let redo = doc.replay(&manual_change.inverse).unwrap();
    let before = (save(&doc), doc.revision(), doc.history_state());
    assert!(doc.mixer_snapshot().channels[0].level_automated);

    for level in [-96.01, 12.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            submit(&mut doc, edit(&manual.id, level)).unwrap_err(),
            EditError::InvalidMixerChannelLevel
        );
    }
    assert_eq!(
        submit(&mut doc, edit(&automated.id, -24.0)).unwrap_err(),
        EditError::AutomatedMixerChannelLevel
    );
    assert_eq!(
        submit(&mut doc, edit(&master.pre[0].id, -12.0)).unwrap_err(),
        EditError::InvalidMixerChannelTarget
    );
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(stale)).unwrap_err(),
        EditError::StaleRevision
    );
    assert!(
        submit(&mut doc, edit(&manual.id, manual.level))
            .unwrap()
            .is_none()
    );
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
    doc.replay(&redo.inverse).unwrap();
    let mut expected = bypassed;
    expected.channels[1].level = -12.0;
    assert_eq!(doc.mixer_snapshot(), expected);
}

#[test]
fn panning_history_restores_settings_and_inactive_pan_values() {
    use MixerPanControl::{Left, Position, Right, Width};
    use MixerPanMode::{Balance, DualPan, StereoPan};

    let mut doc = load(STUDY);
    let initial = doc.mixer_snapshot();
    let initial_xml = save(&doc);
    let initial_state = doc.history_state();
    let target = initial.channels[0].id.clone();
    let mode = |mode| MixerEdit::SetPanMode {
        target: target.clone(),
        mode,
    };
    let pan = |control, value| MixerEdit::SetPanValue {
        target: target.clone(),
        control,
        value,
    };

    let mut inverses = Vec::new();
    for edit in [
        MixerEdit::SetPanningEnabled { enabled: true },
        MixerEdit::SetPanLaw { db: 0.0 },
        MixerEdit::SetPanLaw { db: -3.0 },
        MixerEdit::SetPanLaw { db: -6.0 },
        MixerEdit::SetPanLaw { db: -4.5 },
        MixerEdit::SetPanBoost { enabled: true },
        mode(StereoPan),
        pan(Position, 0.25),
        pan(Width, 0.625),
        mode(DualPan),
        pan(Left, 0.93),
        pan(Right, 0.12),
        MixerEdit::SetPanningEnabled { enabled: false },
        mode(Balance),
        mode(StereoPan),
        MixerEdit::SetPanningEnabled { enabled: true },
    ] {
        let change = submit(&mut doc, edit.clone()).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::Mixer);
        assert_eq!(doc.mixer_snapshot().channels[0].id, target);
        let revision = doc.revision();
        assert!(submit(&mut doc, edit).unwrap().is_none());
        assert_eq!(doc.revision(), revision);
        inverses.push(change.inverse);
    }

    let current = doc.mixer_snapshot();
    let current_xml = save(&doc);
    let current_state = doc.history_state();
    let mut expected = initial.clone();
    expected.panning_enabled = true;
    expected.pan_law_db = -4.5;
    expected.pan_off_center_boost = true;
    expected.channels[0].pan_mode = StereoPan;
    expected.channels[0].pan = 0.25;
    expected.channels[0].pan_width = 0.625;
    expected.channels[0].dual_pan_left = 0.93;
    expected.channels[0].dual_pan_right = 0.12;
    assert_eq!(current, expected);
    assert_eq!(save(&load(&current_xml)), current_xml);
    let pan_ids = |xml: &str| {
        let tree = roxmltree::Document::parse(xml).unwrap();
        tree.descendants()
            .filter(|node| {
                node.has_tag_name("parameter")
                    && matches!(
                        node.attribute("name"),
                        Some("Pan" | "Width" | "Dual Left" | "Dual Right")
                    )
            })
            .map(|node| node.attribute("uniqueId").unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(pan_ids(&initial_xml).len(), 4 * current.channels.len());
    assert_eq!(pan_ids(&current_xml), pan_ids(&initial_xml));

    let mut redos = Vec::new();
    for inverse in inverses.iter().rev() {
        let redo = doc.replay(inverse).unwrap();
        assert_eq!(redo.kind, ChangeKind::Mixer);
        redos.push(redo.inverse);
    }
    assert_eq!(doc.history_state(), initial_state);
    assert_eq!(doc.mixer_snapshot(), initial);
    assert_eq!(save(&doc), initial_xml);
    for redo in redos.iter().rev() {
        doc.replay(redo).unwrap();
    }
    assert_eq!(doc.history_state(), current_state);
    assert_eq!(doc.mixer_snapshot(), current);
    assert_eq!(save(&doc), current_xml);
}

#[test]
fn invalid_panning_edits_keep_redo_and_automation_while_panning_is_disabled() {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
        r#"<effectsChain bin="pre"/><effectsChain bin="post"/>
        <parameter name="Width" uniqueId="automated-width" automationEnabled="true"
                   value="0.8" curve="STEP">
          <points><point time="0" value="0.8"/><point time="1" value="0.4"/></points>
        </parameter>"#,
        1,
    );
    let mut doc = load(&xml);
    let initial = doc.mixer_snapshot();
    let source = &initial.channels[0];
    assert!(!initial.panning_enabled);
    assert_eq!(source.pan_automated, [false, true, false, false]);
    let width = |target: &str, value| MixerEdit::SetPanValue {
        target: target.into(),
        control: MixerPanControl::Width,
        value,
    };
    let change = submit(&mut doc, width(&initial.channels[1].id, 0.25))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&change.inverse).unwrap();
    let before = (save(&doc), doc.revision(), doc.history_state());
    for db in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            submit(&mut doc, MixerEdit::SetPanLaw { db }).unwrap_err(),
            EditError::InvalidMixerPanLaw,
        );
    }
    for value in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            submit(&mut doc, width(&initial.channels[1].id, value)).unwrap_err(),
            EditError::InvalidMixerPanValue,
        );
    }
    assert_eq!(
        submit(&mut doc, width(&source.id, source.pan_width)).unwrap_err(),
        EditError::AutomatedMixerPanControl,
    );
    assert_eq!(
        submit(&mut doc, width(&initial.channels[2].pre[0].id, 1.0)).unwrap_err(),
        EditError::InvalidMixerChannelTarget,
    );
    assert!(
        submit(&mut doc, MixerEdit::SetPanningEnabled { enabled: false })
            .unwrap()
            .is_none()
    );
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
    let redone = doc.replay(&redo.inverse).unwrap();
    assert_eq!(redone.kind, ChangeKind::Mixer);
    let mut expected = initial;
    expected.channels[1].pan_width = 0.25;
    assert_eq!(doc.mixer_snapshot(), expected);
}

#[test]
fn mixer_wire_shapes_reject_unknown_fields_arrays_and_inverses() {
    for valid in [
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","solo":false}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":true,"solo":false}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"renameGroup","association":"g","name":"Drums"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setExtraRenderTime","beats":0.75}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":-12.345}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanningEnabled","enabled":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanLaw","db":-4.5}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanBoost","enabled":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanMode","target":"c","mode":"stereoPan"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanValue","target":"c","control":"width","value":0.25}}"#,
    ] {
        assert!(serde_json::from_str::<MixerPatch>(valid).is_ok(), "{valid}");
    }
    let mute = r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":true}}"#;
    let mute_patch = serde_json::from_str::<MixerPatch>(mute).unwrap();
    assert_eq!(
        serde_json::to_value(&mute_patch).unwrap(),
        serde_json::from_str::<serde_json::Value>(mute).unwrap()
    );

    for invalid in [
        r#"{"document":"d","revision":1,"op":["setChannelGates","c",true,false]}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":null,"solo":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":true,"solo":null}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":null}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","solo":"true"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelGates","target":"c","muted":true,"extra":1}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restoreChannelGates","target":"c","muted":true}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restoreGroupNames","association":"g","mixerName":"a","scoreName":"b"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restoreExtraRenderTime","beats":1.0}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"renameGroup","association":"g","name":"x","extra":1}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setExtraRenderTime","beats":0.5,"value":0.5}}"#,
        r#"["d",1,{"type":"setChannelLevel","target":"c","level":-12}]"#,
        r#"{"document":"d","revision":1,"op":["setChannelLevel","c",-12]}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":null}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":"-12"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":1e400}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":-12,"level":0}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setChannelLevel","target":"c","level":-12,"extra":1}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restoreChannelLevel","key":"c","level":24.125}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanningEnabled","enabled":"true"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanMode","target":"c","mode":"monoPan"}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanMode","target":"c","mode":{"dualPan":null}}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanValue","target":"c","control":{"left":null},"value":0.25}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"setPanValue","target":"c","control":"left","value":1e400}}"#,
        r#"{"document":"d","revision":1,"op":{"type":"restorePanValue","key":"c","control":"width","value":0.25}}"#,
    ] {
        assert!(
            serde_json::from_str::<MixerPatch>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn channel_labels_survive_level_edits_without_replacing_units_or_bindings() {
    for (attribute, unit) in [
        ("", ""),
        (r#"label="""#, ""),
        (r#"label=" Gain &amp; trim ""#, " Gain & trim "),
    ] {
        let xml = STUDY.replacen(
            "</channel>",
            &format!(
                r#"
            <parameter name="Volume" uniqueId="level-id" {attribute} min="-96" max="12"/>
            <parameter name="Pan" uniqueId="pan-id" label="Stereo %"/>
            </channel>"#
            ),
            1,
        );
        let mut doc = load(&xml);
        let check = |doc: &ProjectDocument| {
            let snapshot = doc.automation_snapshot();
            let level = snapshot
                .parameters
                .iter()
                .find(|p| p.id == "level-id")
                .unwrap();
            assert_eq!(level.unit, unit);
            assert_eq!(level.label, if unit.is_empty() { "Volume" } else { unit });
            assert_eq!((level.min, level.max), (-96., 12.));
            let pan = snapshot
                .parameters
                .iter()
                .find(|p| p.id == "pan-id")
                .unwrap();
            assert_eq!(pan.unit, "Stereo %");
            assert_eq!(pan.label, "Stereo %");
            assert!(
                snapshot
                    .parameters
                    .iter()
                    .any(|p| p.name == "Volume" && p.id != "level-id" && p.unit == "dB")
            );
            assert_eq!(doc.mixer_snapshot().channels[0].output, "Master");
        };
        check(&doc);
        let before = save(&doc);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let applied = submit(&mut doc, MixerEdit::SetChannelLevel { target, level: -6. })
            .unwrap()
            .unwrap();
        check(&doc);
        let after = save(&doc);
        let reopened = load(&after);
        check(&reopened);
        assert_eq!(save(&reopened), after);
        let redo = doc.replay(&applied.inverse).unwrap();
        check(&doc);
        assert_eq!(save(&doc), before);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), after);
        let bad = xml.replace("min=\"-96\"", "min=\"-95\"");
        assert!(!doc.load_xml(&bad, "bounds.blue", "fixture").ok);
        assert_eq!(save(&doc), after);
    }
}

#[test]
fn historical_volume_stays_with_its_channel_across_fader_and_structural_history() {
    // Source and Master values from the 9a56ed36af writer, plus a Bus
    // outside the pan range. Only the dB fader should change either CSD.
    let control = STUDY.replacen("<level>0</level>", "<level>-6</level>", 1);
    let old = control
        .replace("<mixer>", r#"<mixer enabled="true">"#)
        .replace("<enabled>true</enabled>", "")
        .replace("<level>-6</level>", "<level>-6</level><volume>0.5</volume>")
        .replacen("<level>0</level>", "<level>0</level><volume>2</volume>", 1)
        .replace(
            "<level>0</level><muted>",
            "<level>0</level><volume>0.75</volume><muted>",
        );
    let mut doc = load(&old);
    let profiles = |doc: &ProjectDocument| [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()];
    let original = profiles(&load(&control));
    assert_eq!(profiles(&doc), original);
    let before = save(&doc);
    assert!(!before.contains("<volume>"));
    let assert_owners = |xml: &str, master: &str| {
        let tree = roxmltree::Document::parse(xml).unwrap();
        let metadata = tree
            .descendants()
            .filter(|n| n.has_tag_name("legacyVolume"))
            .map(|value| {
                let channel = value.parent().unwrap();
                let name = channel.children().find(|n| n.has_tag_name("name")).unwrap();
                (name.text().unwrap(), value.text().unwrap())
            })
            .collect::<Vec<_>>();
        assert_eq!(metadata, [("1", "0.5"), ("Bus", "2.0"), ("Master", master)]);
    };
    assert_owners(&before, "0.75");
    let near_unity = save(&load(
        &old.replace("<volume>0.75", "<volume>0.9999999999999999"),
    ));
    assert_owners(&save(&load(&near_unity)), "0.9999999999999999");
    assert_eq!(save(&load(&before)), before);

    let target = doc.mixer_snapshot().channels[0].id.clone();
    let edit = submit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target,
            level: -12.,
        },
    )
    .unwrap()
    .unwrap();
    let after = save(&doc);
    assert_owners(&after, "0.75");
    let edited = profiles(&doc);
    assert_ne!(edited[0], original[0]);
    assert_ne!(edited[1], original[1]);
    assert_eq!(
        edited,
        profiles(&load(
            &control.replace("<level>-6</level>", "<level>-12</level>")
        ))
    );
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), after);
    assert_eq!(save(&load(&after)), after);

    let target = doc.mixer_snapshot().channels[1].id.clone();
    let removed = submit(&mut doc, MixerEdit::RemoveSubchannel { target })
        .unwrap()
        .unwrap();
    let remaining = save(&doc);
    assert!(!remaining.contains("<legacyVolume>2.0</legacyVolume>"));
    assert_eq!(remaining.matches("<legacyVolume>").count(), 2);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn invalid_historical_volume_never_replaces_the_open_project() {
    let mut doc = load(STUDY);
    let saved = save(&doc);
    let revision = doc.revision();
    let id = doc.document_id().to_owned();
    for (header, field, other) in [
        (r#" enabled="true""#, "volume", "legacyVolume"),
        ("", "legacyVolume", "volume"),
    ] {
        let scalar = format!("<{field}>0.5</{field}>");
        for children in [
            scalar.clone(),
            format!("<level>0</level>{scalar}{scalar}"),
            "<level>0</level><volume>0.5</volume><legacyVolume>0.5</legacyVolume>".into(),
            format!("<level>0</level><{field}>NaN</{field}>"),
            format!("<level>0</level><{field}>1e999</{field}>"),
            format!("<level>0</level><{field}>0.5x</{field}>"),
            format!("<level>0</level><{field} extra=\"1\">0.5</{field}>"),
            format!("<level>0</level><{field}>0.5<extra/></{field}>"),
            "<level>0</level><legacyVolume>1.0</legacyVolume>".into(),
            format!("<level>0</level><{other}>0.5</{other}>"),
        ] {
            let xml = format!(
                "<blueData><mixer{header}><channel><name>Master</name>{children}</channel></mixer></blueData>"
            );
            let report = doc.load_xml(&xml, "bad.blue", "bad");
            assert!(!report.ok, "{xml}");
            assert_eq!(doc.document_id(), id);
            assert_eq!(doc.revision(), revision);
            assert_eq!(save(&doc), saved);
        }
    }
}
