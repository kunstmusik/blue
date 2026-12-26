//! Each instrument ID keeps one mixer channel through Orchestra edits.
use blue_data::project::{
    ArrangementEdit, EditError, MixerChannel, ProjectChange, ProjectDocument, ProjectOperation,
    StructureEdit,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "channels.blue", "channels");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

/// One history step, then Undo and Redo back to it with the same identities.
fn step(doc: &mut ProjectDocument, op: ProjectOperation) -> ProjectChange {
    let before = (
        save(doc),
        doc.mixer_snapshot().channels,
        doc.history_state(),
    );
    let change = doc.submit(op).unwrap().unwrap();
    let after = (save(doc), doc.mixer_snapshot().channels);
    assert_eq!(save(&load(&after.0)), after.0);
    let undone = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(doc), before.0);
    assert_eq!(ids(&doc.mixer_snapshot().channels), ids(&before.1));
    assert_eq!(doc.history_state(), before.2);
    let redone = doc.replay(&undone.inverse).unwrap();
    assert_eq!(save(doc), after.0);
    assert_eq!(ids(&doc.mixer_snapshot().channels), ids(&after.1));
    redone
}

/// Each channel with the identities of its effects and Sends.
fn ids(channels: &[MixerChannel]) -> Vec<String> {
    channels
        .iter()
        .flat_map(|channel| {
            std::iter::once(&channel.id).chain(
                channel
                    .pre
                    .iter()
                    .chain(&channel.post)
                    .map(|entry| &entry.id),
            )
        })
        .cloned()
        .collect()
}

fn arrange(doc: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    step(doc, op)
}

fn target(doc: &ProjectDocument, id: &str) -> String {
    doc.instrument_targets()
        .into_iter()
        .find(|row| row.arrangement_id == id)
        .unwrap()
        .id
}

/// Name and association of each source, in authored order.
fn sources(doc: &ProjectDocument) -> Vec<(String, String)> {
    let mut channels = doc.mixer_snapshot().channels;
    channels.retain(|channel| channel.name != "Master" && channel.name != "Bus");
    channels
        .into_iter()
        .map(|channel| (channel.name, channel.association))
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|&(name, id)| (name.into(), id.into()))
        .collect()
}

fn instrument(id: &str, name: &str, parameter: &str) -> String {
    format!(
        r#"<instrumentAssignment arrangementId="{id}"><instrument type="blue.orchestra.BlueSynthBuilder">
        <name>{name}</name><instrumentText>aTone poscil 0.1, 440
blueMixerOut aTone, aTone</instrumentText><parameterList><parameter name="Gain" uniqueId="{parameter}"/></parameterList>
        </instrument></instrumentAssignment>"#
    )
}

fn channel(name: &str, association: &str, rest: &str) -> String {
    format!(
        r#"<channel association="{association}"><name>{name}</name><level>-6</level>{rest}</channel>"#
    )
}

fn project(instruments: &str, channels: &str, layer: &str) -> String {
    format!(
        r#"<blueData version="2.10.1"><arrangement>{instruments}</arrangement>
        <mixer><enabled>true</enabled><channelList list="channels">{channels}</channelList>
        <channelList list="subChannels"><channel><name>Bus</name></channel></channelList></mixer>
        <score><soundObject type="blue.soundObject.PolyObject"><name>Score</name>
        <soundLayer name="Layer">{layer}</soundLayer></soundObject></score></blueData>"#
    )
}

/// A channel with an effect, a Send and an automated level.
const USED: &str = r#"<effectsChain bin="pre"><effect><name>Gain</name><enabled>true</enabled>
    <numIns>2</numIns><numOuts>2</numOuts><code>aout1 = ain1
aout2 = ain2</code></effect></effectsChain>
    <effectsChain bin="post"><send><sendChannel>Bus</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain>
    <parameter uniqueId="level-id" name="Volume" label="dB" min="-96" max="12" automationEnabled="true" value="-6"/>"#;

#[test]
fn a_new_instrument_is_routed_to_master_through_its_own_channel() {
    let source = load(STUDY);
    let clipboard = source.copy_instrument(&target(&source, "1")).unwrap();
    let xml = project("", "", "");
    let mut doc = load(&xml);
    assert_eq!(save(&load(&save(&doc))), save(&doc));
    assert!(sources(&doc).is_empty(), "opening changes nothing");

    arrange(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: None,
            clipboard: clipboard.clone(),
        },
    );
    assert_eq!(sources(&doc), pairs(&[("Sine", "1")]));
    let strip = &doc.mixer_snapshot().channels[0];
    assert_eq!(strip.output, "Master");
    assert!(strip.pre.is_empty() && strip.post.is_empty());
    assert!(doc.to_csd().unwrap().contains("ga_bluemix_0_0 +=  aTone"));

    let first = target(&doc, "1");
    arrange(
        &mut doc,
        ArrangementEdit::ImportInstrument {
            insert_after: first.clone(),
            xml: clipboard.xml().into(),
        },
    );
    let duplicate = doc.copy_instrument(&first).unwrap();
    arrange(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: None,
            clipboard: duplicate,
        },
    );
    for edit in [ArrangementEdit::Add {}, ArrangementEdit::AddBlueX7 {}] {
        arrange(&mut doc, edit);
    }
    let linked: Vec<_> = sources(&doc).into_iter().map(|(_, id)| id).collect();
    assert_eq!(linked, ["1", "2", "3", "4", "5"]);
}

#[test]
fn a_new_instrument_keeps_flat_channels_in_arrangement_order() {
    let source = load(STUDY);
    let clipboard = source.copy_instrument(&target(&source, "1")).unwrap();
    let instruments = instrument("1", "A", "a") + &instrument("5", "E", "e");
    let channels = channel("A", "1", "") + &channel("E", "5", "");
    let mut doc = load(&project(&instruments, &channels, ""));
    let first = target(&doc, "1");
    arrange(
        &mut doc,
        ArrangementEdit::Paste {
            insert_after: Some(first.clone()),
            clipboard,
        },
    );
    assert_eq!(
        sources(&doc),
        pairs(&[("A", "1"), ("Sine", "2"), ("E", "5")])
    );
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: first,
            id: "9".into(),
        },
    );
    assert_eq!(
        sources(&doc),
        pairs(&[("Sine", "2"), ("E", "5"), ("A", "9")])
    );
    let last = target(&doc, "9");
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: last,
            id: "3".into(),
        },
    );
    assert_eq!(
        sources(&doc),
        pairs(&[("Sine", "2"), ("A", "3"), ("E", "5")])
    );
}

#[test]
fn older_channels_are_linked_missing_ones_are_added_and_strays_stay() {
    let instruments = instrument("1", "Lead", "a") + &instrument("2", "Pad", "b");
    let channels = channel("Lost", "", "") + &channel("1", "", "") + &channel("Old", "8", "");
    let mut doc = load(&project(&instruments, &channels, ""));
    let pad = target(&doc, "2");
    arrange(
        &mut doc,
        ArrangementEdit::Rename {
            target: pad,
            name: "Strings".into(),
        },
    );
    assert_eq!(
        sources(&doc),
        pairs(&[("Lost", ""), ("1", "1"), ("Old", "8"), ("Strings", "2")])
    );
    assert_eq!(doc.mixer_snapshot().channels[1].level, -6.);
}

#[test]
fn renumber_and_rename_keep_the_channel_and_its_settings() {
    let instruments = instrument("1", "Lead", "gain-id") + &instrument("2", "Pad", "b");
    let channels = channel("Lead", "1", USED) + &channel("My pad", "2", "");
    let mut doc = load(&project(
        &instruments,
        &channels,
        "<parameterId>level-id</parameterId>",
    ));
    let lead = target(&doc, "1");
    let pad = target(&doc, "2");
    let strip = doc.mixer_snapshot().channels[0].clone();
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: lead.clone(),
            id: "7".into(),
        },
    );
    arrange(
        &mut doc,
        ArrangementEdit::Rename {
            target: lead,
            name: "Solo".into(),
        },
    );
    arrange(
        &mut doc,
        ArrangementEdit::Rename {
            target: pad,
            name: "Choir".into(),
        },
    );
    assert_eq!(sources(&doc), pairs(&[("My pad", "2"), ("Solo", "7")]));
    let moved = &doc.mixer_snapshot().channels[1];
    assert_eq!(
        (&moved.id, &moved.pre, &moved.post),
        (&strip.id, &strip.pre, &strip.post)
    );
    assert_eq!(moved.level, strip.level);
    assert!(save(&doc).contains("<parameterId>level-id</parameterId>"));
}

#[test]
fn removal_takes_the_channel_its_chains_and_its_automation_lines() {
    let instruments = instrument("1", "Lead", "gain-id") + &instrument("2", "Pad", "kept-id");
    let channels = channel("Lead", "1", USED) + &channel("Pad", "2", "");
    let layer = "<parameterId>gain-id</parameterId><parameterId>kept-id</parameterId><parameterId>level-id</parameterId>";
    let xml = project(&instruments, &channels, layer).replace(
        r#"<soundLayer name="Layer">"#,
        r#"<soundLayer name="Layer" automationSelectedIndex="2">"#,
    );
    let mut doc = load(&xml);
    let before = doc.automation_snapshot().layers[0].clone();
    let lead = target(&doc, "1");
    let removed = arrange(&mut doc, ArrangementEdit::Remove { target: lead });
    let undone = doc.replay(&removed.inverse).unwrap();
    let restored = doc.automation_snapshot().layers[0].clone();
    assert_eq!(
        (restored.ids, restored.selected),
        (before.ids, before.selected)
    );
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(sources(&doc), pairs(&[("Pad", "2")]));
    let saved = save(&doc);
    assert!(!saved.contains("level-id") && !saved.contains("gain-id"));
    assert!(saved.contains("<parameterId>kept-id</parameterId>"));
    assert!(!saved.contains("<send>"));
    assert_eq!(doc.automation_snapshot().layers[0].ids, ["kept-id"]);
    assert_eq!(doc.automation_snapshot().layers[0].selected, 0);
    doc.to_csd().unwrap();
}

#[test]
fn a_shared_id_keeps_its_channel_until_the_last_instrument_leaves() {
    let instruments = instrument("1", "Lead", "a") + &instrument("1", "Twin", "b");
    let mut doc = load(&project(&instruments, &channel("Lead", "1", ""), ""));
    let first = doc.instrument_targets()[0].id.clone();
    arrange(&mut doc, ArrangementEdit::Remove { target: first });
    assert_eq!(sources(&doc), pairs(&[("Lead", "1")]));
    let last = doc.instrument_targets()[0].id.clone();
    arrange(&mut doc, ArrangementEdit::Remove { target: last });
    assert!(sources(&doc).is_empty());
}

#[test]
fn a_new_instrument_never_adopts_a_leftover_channel() {
    // Blue 2 names a channel after its ID without a link.
    let channels = channel("2", "", "") + &channel("Old", "3", "") + &channel("4", "", "");
    let mut doc = load(&project(&instrument("1", "Lead", "a"), &channels, ""));
    let lead = target(&doc, "1");
    arrange(&mut doc, ArrangementEdit::AddAt { id: "3".into() });
    assert_eq!(
        sources(&doc),
        pairs(&[
            ("2", ""),
            ("Old", ""),
            ("4", ""),
            ("Lead", "1"),
            ("untitled", "3")
        ])
    );
    assert_eq!(doc.mixer_snapshot().channels[4].level, 0.);
    arrange(&mut doc, ArrangementEdit::AddAt { id: "2".into() });
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: lead,
            id: "4".into(),
        },
    );
    let channels = sources(&doc);
    assert!(channels.contains(&("2".into(), String::new())));
    assert!(channels.contains(&("4".into(), String::new())));
    let linked: Vec<_> = channels.iter().filter(|c| !c.1.is_empty()).collect();
    assert_eq!(linked.len(), 3, "{channels:?}");
}

#[test]
fn renumbering_one_of_a_shared_pair_leaves_the_channel_with_the_other() {
    let instruments = instrument("1", "Lead", "a") + &instrument("1", "Twin", "b");
    let channels = channel("Lead", "1", "") + &channel("Old", "5", "");
    let mut doc = load(&project(&instruments, &channels, ""));
    let twin = doc.instrument_targets()[1].id.clone();
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: twin,
            id: "5".into(),
        },
    );
    assert_eq!(
        sources(&doc),
        pairs(&[("Lead", "1"), ("Old", ""), ("Twin", "5")])
    );
}

#[test]
fn a_submix_link_still_refuses_its_id() {
    let xml = project("", "", "").replace(
        "<channel><name>Bus</name></channel>",
        r#"<channel association="3"><name>Bus</name></channel>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let edit = ArrangementEdit::AddAt { id: "3".into() };
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    assert_eq!(
        doc.submit(op).unwrap_err(),
        EditError::ArrangementMixerReference
    );
    assert_eq!(save(&doc), before);
    // The next free number passes it over.
    for _ in 0..3 {
        arrange(&mut doc, ArrangementEdit::Add {});
    }
    let ids: Vec<_> = sources(&doc).into_iter().map(|c| c.1).collect();
    assert_eq!(ids, ["1", "2", "4"]);
}

#[test]
fn a_channel_named_for_its_instrument_follows_every_name() {
    // An empty name leaves the ID as the channel name, and `master` is reserved.
    for name in ["", "master"] {
        let mut doc = load(&project("", "", ""));
        arrange(&mut doc, ArrangementEdit::Add {});
        let added = target(&doc, "1");
        for next in [name, "Bass"] {
            arrange(
                &mut doc,
                ArrangementEdit::Rename {
                    target: added.clone(),
                    name: next.into(),
                },
            );
        }
        assert_eq!(sources(&doc), pairs(&[("Bass", "1")]), "from {name:?}");
    }
}

/// A Track instrument with a knob, a line on its own Track and one elsewhere.
fn track_voices(layer: &str) -> String {
    let voice = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Voice</name>
        <instrumentText>aTone voiceTone 440
blueMixerOut aTone, aTone</instrumentText>
        <opcodeList><udo><opcodeName>voiceTone</opcodeName><outTypes>a</outTypes><inTypes>i</inTypes>
        <codeBody>ifreq xin
xout oscili:a(0.1, ifreq)</codeBody></udo></opcodeList>
        <parameterList><parameter name="Gain" uniqueId="voice-gain"/></parameterList></instrument>"#;
    let channel = |id: &str| channel(id, id, USED).replace("level-id", &format!("{id}-level"));
    format!(
        r#"<blueData version="2.10.1"><arrangement/><mixer><enabled>true</enabled>
        <channelListGroups><channelList listName="Tracks" association="group">{}{}</channelList></channelListGroups>
        <channelList list="subChannels"><channel><name>Bus</name></channel></channelList></mixer>
        <score><soundObject type="blue.soundObject.PolyObject"><name>Score</name>
        <soundLayer name="Layer" automationSelectedIndex="1">{layer}</soundLayer></soundObject>
        <trackLayerGroup name="Tracks" uniqueId="group"><tracks>
        <track name="One" uniqueId="one" automationSelectedIndex="0">
        <parameterId>one-level</parameterId><parameterId>voice-gain</parameterId>{voice}</track>
        <track name="Two" uniqueId="two"/></tracks></trackLayerGroup></score></blueData>"#,
        channel("one"),
        channel("two"),
    )
}

#[test]
fn removing_a_track_takes_its_instrument_channel_and_lines() {
    let xml =
        track_voices("<parameterId>voice-gain</parameterId><parameterId>two-level</parameterId>");
    let group = |doc: &ProjectDocument| doc.keyed_score_timeline()[1].clone();
    for whole_group in [false, true] {
        let mut doc = load(&xml);
        assert!(doc.to_csd().unwrap().contains("opcode voiceTone"));
        let selection = |doc: &ProjectDocument| {
            doc.automation_snapshot()
                .layers
                .iter()
                .map(|layer| (layer.ids.clone(), layer.selected))
                .collect::<Vec<_>>()
        };
        let before = selection(&doc);
        let edit = if whole_group {
            StructureEdit::RemoveGroup {
                group: group(&doc).key.to_opaque_id(),
            }
        } else {
            StructureEdit::RemoveLayer {
                layer: group(&doc).layers[0].key.to_opaque_id(),
            }
        };
        let op = ProjectOperation::Structure(doc.structure_patch(edit));
        let removed = step(&mut doc, op);
        let saved = save(&doc);
        assert!(!saved.contains("voice-gain") && !saved.contains("one-level"));
        assert!(!saved.contains("voiceTone"));
        assert_eq!(saved.contains("two-level"), !whole_group);
        assert_eq!(saved.contains("<send>"), !whole_group);
        let after = selection(&doc);
        assert_eq!(
            after[0],
            if whole_group {
                (vec![], -1)
            } else {
                (vec!["two-level".into()], 0)
            }
        );
        doc.to_csd().unwrap();
        doc.replay(&removed.inverse).unwrap();
        assert_eq!(selection(&doc), before);
    }
}

const PROVIDER: &str = r#"<effectsChain bin="pre"><effect><name>Provider</name>
    <code>aout1 = ain1
aout2 = ain2</code>
    <opcodeList><udo><opcodeName>stripGain</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>
    <codeBody>aSignal xin
xout aSignal * 0.5</codeBody></udo></opcodeList></effect></effectsChain>"#;

const CALLER: &str = r#"<effectsChain bin="post"><effect><name>Caller</name>
    <code>aout1 stripGain ain1
aout2 = ain2</code></effect></effectsChain>"#;

fn protects_strip_gain(doc: &mut ProjectDocument, op: ProjectOperation) {
    let before = (save(doc), doc.revision(), doc.history_state());
    assert_eq!(
        doc.submit(op).unwrap_err(),
        EditError::RemovedOpcodeStillCalled {
            opcode: "stripGain".into(),
            caller: "effect Caller".into(),
            retyped: false,
        }
    );
    assert_eq!((save(doc), doc.revision(), doc.history_state()), before);
}

#[test]
fn removing_an_instrument_checks_its_effect_exports_only_for_surviving_callers() {
    let instruments = instrument("1", "Lead", "lead") + &instrument("2", "Pad", "pad");
    for caller_stays in [true, false] {
        let (lead, pad) = if caller_stays {
            (PROVIDER.to_string(), CALLER)
        } else {
            (format!("{PROVIDER}{CALLER}"), "")
        };
        let strips = channel("Lead", "1", &lead) + &channel("Pad", "2", pad);
        let mut doc = load(&project(&instruments, &strips, ""));
        let edit = ArrangementEdit::Remove {
            target: target(&doc, "1"),
        };
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
        if caller_stays {
            protects_strip_gain(&mut doc, op);
        } else {
            step(&mut doc, op);
            assert!(!save(&doc).contains("stripGain"));
        }
    }
}

#[test]
fn removing_tracks_checks_effect_exports_even_on_a_track_without_an_instrument() {
    let second = USED.replace("level-id", "two-level");
    let xml = track_voices("")
        .replace(&second, PROVIDER)
        .replacen("aout1 = ain1", "aout1 stripGain ain1", 1)
        .replacen("Gain</name>", "Caller</name>", 1);
    let mut doc = load(&xml);
    let group = &doc.keyed_score_timeline()[1];
    let layer = group.layers[1].key.to_opaque_id();
    let group = group.key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer { layer }));
    protects_strip_gain(&mut doc, op);
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveGroup { group }));
    step(&mut doc, op);
    assert!(!save(&doc).contains("stripGain"));
}

#[test]
fn an_effect_calling_its_own_track_instrument_leaves_with_it() {
    let xml = track_voices("").replacen("aout1 = ain1", "aout1 voiceTone 330", 1);
    let mut doc = load(&xml);
    let layer = doc.keyed_score_timeline()[1].layers[0].key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer { layer }));
    step(&mut doc, op);
    assert!(!save(&doc).contains("voiceTone"));
}

#[test]
fn a_track_whose_opcode_is_called_elsewhere_stays() {
    let xml = track_voices("").replace(
        "<arrangement/>",
        r#"<arrangement><instrumentAssignment arrangementId="1">
        <instrument type="blue.orchestra.GenericInstrument"><name>Caller</name>
        <instrumentText>aTone voiceTone 220</instrumentText></instrument></instrumentAssignment></arrangement>"#,
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let layer = doc.keyed_score_timeline()[1].layers[0].key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer { layer }));
    assert_eq!(
        doc.submit(op).unwrap_err().to_string(),
        "The UDO voiceTone would be missing, and instrument 1 (Caller) calls it"
    );
    assert_eq!(save(&doc), before);
}

const TRACKS: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

#[test]
fn flat_channels_stay_behind_track_channels_and_a_needed_track_is_refused() {
    let mut doc = load(TRACKS);
    let tracks = doc.mixer_snapshot().channels;
    arrange(&mut doc, ArrangementEdit::Add {});
    let channels = doc.mixer_snapshot().channels;
    let grouped = tracks
        .iter()
        .filter(|channel| channel.group_association.is_some())
        .count();
    assert_eq!(ids(&channels[..grouped]), ids(&tracks[..grouped]));
    assert!(
        channels[grouped..]
            .iter()
            .all(|c| c.group_association.is_none())
    );

    // An arrangement instrument that uses the Track ID still needs it.
    let needed = TRACKS.replace(
        "<arrangement/>",
        r#"<arrangement><instrumentAssignment arrangementId="mono-track">
        <instrument type="blue.orchestra.GenericInstrument"><name>Owner</name></instrument></instrumentAssignment></arrangement>"#,
    );
    let mut doc = load(&needed);
    let before = save(&doc);
    let group = &doc.keyed_score_timeline()[0];
    let edits = [
        StructureEdit::RemoveGroup {
            group: group.key.to_opaque_id(),
        },
        StructureEdit::RemoveLayer {
            layer: group.layers[0].key.to_opaque_id(),
        },
    ];
    for edit in edits {
        let op = ProjectOperation::Structure(doc.structure_patch(edit));
        assert_eq!(doc.submit(op).unwrap_err(), EditError::LinkedScoreStructure);
        assert_eq!(save(&doc), before);
    }
}

#[test]
fn removing_a_track_group_takes_its_channel_list_and_lines() {
    let chains = r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#;
    let xml = TRACKS
        .replacen(chains, USED, 1)
        .replace(
            "<channel>\n      <name>Master</name>",
            "<channelList list=\"subChannels\"><channel><name>Bus</name></channel></channelList>\n    <channel>\n      <name>Master</name>",
        )
        .replace(
            "</timeContext>",
            r#"</timeContext><soundObject type="blue.soundObject.PolyObject"><name>Score</name>
            <soundLayer name="Layer"><parameterId>level-id</parameterId></soundLayer></soundObject>"#,
        );
    let mut doc = load(&xml);
    let strip = &doc.mixer_snapshot().channels[0];
    assert_eq!((strip.pre.len(), strip.post.len()), (1, 1));
    assert_eq!(doc.automation_snapshot().layers[0].ids, ["level-id"]);
    let group = doc.keyed_score_timeline()[1].clone();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveGroup {
        group: group.key.to_opaque_id(),
    }));
    step(&mut doc, op);
    let saved = save(&doc);
    assert!(!saved.contains("mono-track") && !saved.contains(r#"association="track-audio""#));
    assert!(!saved.contains("level-id") && !saved.contains("<send>"));
}

#[test]
fn exact_routing_beats_padded_links_and_preserves_the_other_strips() {
    for association in ["1", ""] {
        // The exact historical name is also the CSD fallback without a link.
        let channels = channel("Padded", " 1 ", "")
            + &channel(" 1 ", "", "")
            + &channel("1", association, USED);
        let xml = project(
            &instrument("1", "Lead", "gain"),
            &channels,
            "<parameterId>level-id</parameterId>",
        );
        let mut doc = load(&xml);
        let routed = doc.mixer_snapshot().channels[2].id.clone();
        let before = doc.to_csd().unwrap();
        assert!(before.contains("ga_bluemix_2_0 +=  aTone"));
        let lead = target(&doc, "1");
        let renumber = arrange(
            &mut doc,
            ArrangementEdit::Renumber {
                target: lead.clone(),
                id: "7".into(),
            },
        );
        assert_eq!(
            sources(&doc),
            pairs(&[("Padded", " 1 "), (" 1 ", ""), ("7", "7")])
        );
        assert_eq!(doc.mixer_snapshot().channels[2].id, routed);
        assert!(doc.to_csd().unwrap().contains("ga_bluemix_2_0 +=  aTone"));
        doc.replay(&renumber.inverse).unwrap();
        assert_eq!(doc.to_csd().unwrap(), before);
        let removal = arrange(&mut doc, ArrangementEdit::Remove { target: lead });
        assert_eq!(sources(&doc), pairs(&[("Padded", " 1 "), (" 1 ", "")]));
        assert!(!save(&doc).contains("level-id"));
        doc.replay(&removal.inverse).unwrap();
        assert_eq!(doc.to_csd().unwrap(), before);
    }
}

fn refuses_route_loss(doc: &mut ProjectDocument, op: ProjectOperation, expected: EditError) {
    let before = (save(doc), doc.revision(), doc.history_state());
    let channels = ids(&doc.mixer_snapshot().channels);
    assert_eq!(doc.submit(op).unwrap_err(), expected);
    assert_eq!((save(doc), doc.revision(), doc.history_state()), before);
    assert_eq!(ids(&doc.mixer_snapshot().channels), channels);
}

#[test]
fn destructive_edits_refuse_duplicate_links_and_shared_name_routes() {
    for channels in [
        channel("Lead", "1", "") + &channel("Twin", "1", ""),
        channel("2", "1", ""),
        channel("1", "2", ""),
    ] {
        let instruments = instrument("1", "Lead", "a") + &instrument("2", "Pad", "b");
        let mut doc = load(&project(&instruments, &channels, ""));
        let lead = target(&doc, "1");
        for edit in [
            ArrangementEdit::Remove {
                target: lead.clone(),
            },
            ArrangementEdit::Renumber {
                target: lead.clone(),
                id: "7".into(),
            },
        ] {
            let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
            refuses_route_loss(&mut doc, op, EditError::ArrangementMixerReference);
        }
    }
}

#[test]
fn track_removal_protects_surviving_orchestra_routes_by_link_and_name() {
    let xml = track_voices("").replace(
        "<arrangement/>",
        &format!(
            "<arrangement>{}</arrangement>",
            instrument("9", "Lead", "lead-id")
        ),
    );
    let extra = xml.replace(
        "</channelList></channelListGroups>",
        &format!(
            "{}</channelList></channelListGroups>",
            channel("Lead", "9", "")
        ),
    );
    let named = xml.replace("<name>one</name>", "<name>9</name>");
    for (source, slot) in [(&extra, 2), (&named, 0)] {
        let mut doc = load(source);
        assert!(
            doc.to_csd()
                .unwrap()
                .contains(&format!("ga_bluemix_{slot}_0 +=  aTone"))
        );
        let group = doc.keyed_score_timeline()[1].clone();
        let edit = StructureEdit::RemoveGroup {
            group: group.key.to_opaque_id(),
        };
        let op = ProjectOperation::Structure(doc.structure_patch(edit));
        refuses_route_loss(&mut doc, op, EditError::LinkedScoreStructure);
        if slot == 0 {
            let edit = StructureEdit::RemoveLayer {
                layer: group.layers[0].key.to_opaque_id(),
            };
            let op = ProjectOperation::Structure(doc.structure_patch(edit));
            refuses_route_loss(&mut doc, op, EditError::LinkedScoreStructure);
        }
    }

    // The exact flat route wins over the grouped name, so the group can go.
    let mut doc = load(&named.replace(
        "</channelListGroups>",
        &format!(
            "</channelListGroups><channelList list=\"channels\">{}</channelList>",
            channel("Lead", "9", "")
        ),
    ));
    let group = doc.keyed_score_timeline()[1].key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveGroup { group }));
    step(&mut doc, op);
    assert_eq!(sources(&doc), pairs(&[("Lead", "9")]));
    assert!(doc.to_csd().unwrap().contains("ga_bluemix_0_0 +=  aTone"));
}

#[test]
fn reordering_sources_cannot_steal_a_surviving_name_route() {
    let instruments =
        instrument("2", "A", "a") + &instrument("3", "B", "b") + &instrument("5", "C", "c");
    let channels = channel("3", "2", "") + &channel("3", "5", "");
    let mut doc = load(&project(&instruments, &channels, ""));
    let edit = ArrangementEdit::Renumber {
        target: target(&doc, "5"),
        id: "1".into(),
    };
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    refuses_route_loss(&mut doc, op, EditError::ArrangementMixerReference);
}

#[test]
fn renumbering_keeps_the_export_called_by_a_third_strip() {
    let other = PROVIDER.replace("stripGain", "otherGain");
    let instruments = instrument("1", "Lead", "lead")
        + &instrument("2", "Pad", "pad")
        + &instrument("3", "Bass", "bass");
    let strips = channel("Lead", "1", PROVIDER)
        + &channel("Pad", "2", &other)
        + &channel("Bass", "3", CALLER);
    let mut doc = load(&project(&instruments, &strips, ""));
    let edit = ArrangementEdit::Renumber {
        target: target(&doc, "1"),
        id: "4".into(),
    };
    let op = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
    protects_strip_gain(&mut doc, op);
}

#[test]
fn selected_tracks_share_one_departure_set_for_opcode_and_automation_checks() {
    let xml = track_voices("")
        .replace(&USED.replace("level-id", "two-level"), PROVIDER)
        .replacen("aout1 = ain1", "aout1 stripGain ain1", 1)
        .replacen("Gain</name>", "Caller</name>", 1)
        .replace(
            r#"<track name="Two" uniqueId="two"/>"#,
            r#"<track name="Two" uniqueId="two"><parameterId>voice-gain</parameterId></track>"#,
        )
        .replace(
            "<parameterId>voice-gain</parameterId><instrument",
            "<instrument",
        );
    for reversed in [false, true] {
        let mut doc = load(&xml);
        let provider = doc.keyed_score_timeline()[1].layers[1].key.to_opaque_id();
        if reversed {
            let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::MoveLayer {
                layer: provider.clone(),
                index: 0,
            }));
            step(&mut doc, op);
        }
        let before = save(&doc);
        let initial = doc.keyed_score_timeline();
        let remove = |doc: &ProjectDocument, layers| {
            ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayers {
                layers,
                remove_empty_groups: false,
            }))
        };
        let op = remove(&doc, vec![provider.clone()]);
        protects_strip_gain(&mut doc, op);
        let op = remove(
            &doc,
            initial[1]
                .layers
                .iter()
                .map(|row| row.key.to_opaque_id())
                .collect(),
        );
        let removed = doc.submit(op).unwrap().unwrap();
        assert!(doc.keyed_score_timeline()[1].layers.is_empty());
        assert!(!save(&doc).contains("stripGain"));
        assert!(!save(&doc).contains("voice-gain"));
        let undo = doc.replay(&removed.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), initial);
        assert_eq!(save(&doc), before);
        doc.replay(&undo.inverse).unwrap();
        assert!(doc.keyed_score_timeline()[1].layers.is_empty());
    }
}

#[test]
fn track_removal_preserves_surviving_generated_voice_routes_across_groups() {
    let voice = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Voice</name>
        <instrumentText>aTone poscil 0.1, 440
blueMixerOut aTone, aTone</instrumentText></instrument>"#;
    let fixture = |first: &str, strips: String| {
        project("", &strips, "").replace("</score>", &format!(r#"
        <trackLayerGroup uniqueId="left"><tracks><track uniqueId="b">{first}</track></tracks></trackLayerGroup>
        <trackLayerGroup uniqueId="right"><tracks><track uniqueId="a">{voice}</track></tracks></trackLayerGroup>
        </score>"#))
    };
    for (first, strips) in [
        ("", channel("1", "b", "")),
        (voice, channel("2", "other", "")),
        (voice, channel("1", "other", "")),
    ] {
        let mut doc = load(&fixture(first, strips));
        let group = &doc.keyed_score_timeline()[1];
        let layer = group.layers[0].key.to_opaque_id();
        let group = group.key.to_opaque_id();
        assert!(doc.to_csd().unwrap().contains("ga_bluemix_0_0 +=  aTone"));
        for edit in [
            StructureEdit::RemoveLayers {
                layers: vec![layer.clone()],
                remove_empty_groups: false,
            },
            StructureEdit::RemoveLayers {
                layers: vec![layer.clone()],
                remove_empty_groups: true,
            },
            StructureEdit::RemoveLayer { layer },
            StructureEdit::RemoveGroup { group },
        ] {
            let op = ProjectOperation::Structure(doc.structure_patch(edit));
            refuses_route_loss(&mut doc, op, EditError::LinkedScoreStructure);
        }
    }
    // An explicit surviving association wins over the fallback name, even
    // when both the generated number and source slot shift.
    let mut doc = load(&fixture(
        voice,
        channel("2", "b", "") + &channel("Lead", "a", ""),
    ));
    let group = doc.keyed_score_timeline()[1].key.to_opaque_id();
    let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveGroup { group }));
    step(&mut doc, op);
    assert!(doc.to_csd().unwrap().contains("ga_bluemix_0_0 +=  aTone"));
}
