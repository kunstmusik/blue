use blue_data::project::{
    ChangeKind, EditError, MixerChannelKind, MixerEdit, MixerEntryKind, MixerPatch, MixerTap,
    ProjectChange, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("mixer-insert-study.blue");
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
    assert_eq!(disabled_snapshot.channels, before.channels);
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
