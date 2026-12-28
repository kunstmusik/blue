use super::*;
use blue_data::project::ArrangementEdit;

pub(super) fn reversed() -> String {
    score_and_clips().replace("</arrangement>", r#"
    <instrumentAssignment arrangementId="7" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>High</name>
        <instrumentText>aHigh poscil p5, p4
blueMixerOut aHigh, aHigh</instrumentText>
      </instrument>
    </instrumentAssignment>
    </arrangement>"#).replace("i1 0 3.9 440", "i7 0 3.9 440")
        .replacen("<channel><name>1</name>", r#"<channel association="7"><name>High</name><outChannel>Master</outChannel><level>-9</level><muted>true</muted><solo>false</solo>
        <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="1"><name>Low</name>"#, 1)
}

fn saved_pair() -> ProjectDocument {
    let mut doc = load(&reversed());
    mix(&mut doc, MixerEdit::AddSubchannel {});
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let channels = doc.mixer_snapshot().channels;
    for source in [1, 0] {
        for (tap, destination) in [(MixerTap::Post, 2), (MixerTap::Pre, 3)] {
            mix(
                &mut doc,
                MixerEdit::AddSend {
                    channel: channels[source].id.clone(),
                    tap,
                    destination: channels[destination].id.clone(),
                },
            );
        }
    }
    let xml = doc.project().unwrap().save_xml();
    let reopened = load(&xml);
    assert_eq!(reopened.project().unwrap().save_xml(), xml);
    reopened
}

#[test]
fn sparse_numbers_keep_their_reversed_buses_gates_controls_and_terminal_mixer() {
    for doc in [load(&reversed()), saved_pair()] {
        let channels = doc.mixer_snapshot().channels;
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let header = "\tinstr 8\t;Blue Mixer Instrument";
        for metered in [false, true] {
            let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
            assert_eq!(
                ordinary.can_share_mixer_with_launcher(&doc, &plan),
                !metered
            );
            let stock = &score.startup.csd_text;
            let prefix = stock.split_once(header).unwrap().0;
            for csd in [
                prefix,
                ordinary.playback.csd_text.split_once(header).unwrap().0,
            ] {
                for lane in [0, 1] {
                    for (slot, voice) in [(0, "aHigh"), (1, "aTone")] {
                        let bus = format!("ga_bluemix_{slot}_{lane}");
                        assert!(csd.lines().any(|line| line.split_whitespace().eq([
                            bus.as_str(),
                            "+=",
                            voice
                        ])));
                    }
                }
            }
            let notes = stock.split_once("<CsScore>").unwrap().1;
            assert!(notes.contains("i8\t0.0\t-1"));
            let gates = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
            for startup in [
                doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .unwrap(),
            ] {
                assert!(startup.matches_shared_plan(&score, &plan));
                assert!(startup.matches_shared_startup_layout(&doc));
                assert!(startup.csd_text.starts_with(prefix));
                assert!(startup.csd_text.ends_with(notes));
                assert_eq!(
                    startup.dynamic_route_keys().unwrap(),
                    doc.dynamic_route_keys()
                );
                assert_eq!(startup.cold_delay_layout(), Some((48_000, 64)));
                let owners = startup.dynamic_owners().unwrap();
                assert_eq!(
                    owners.controls().len(),
                    if channels.len() == 3 { 0 } else { 4 }
                );
                let state = startup.live_state(&plan, &doc).unwrap();
                for (slot, id, name, level, gate) in
                    [(0, "7", "High", -9., 0), (1, "1", "Low", 0., 1)]
                {
                    let channel = &channels[slot];
                    let parameter = doc.mixer_control_parameter_id(&channel.id, None).unwrap();
                    assert!(
                        plan.controls
                            .iter()
                            .any(|control| control.parameter_id == parameter
                                && control.owner == channel.id
                                && control.value == level)
                    );
                    let output = gates
                        .iter()
                        .find(|g| g.locator.route == "output" && g.locator.channel_ordinal == slot)
                        .unwrap();
                    assert_eq!(output.locator.channel_identity, format!("association:{id}"));
                    assert_eq!(output.initial, gate);
                    let strip = &startup.graph.strips[slot];
                    assert_eq!((strip.level_db, strip.gate), (level, f64::from(gate)));
                    if metered {
                        let meter =
                            &score.startup.meter_binding_map.as_ref().unwrap().entries[slot];
                        assert_eq!(meter.display_name, name);
                        assert_eq!(meter.csd_key, slot.to_string());
                    }
                    for (tap, entry) in channel.pre.iter().chain(&channel.post).enumerate() {
                        let site = slot * 2 + tap;
                        let token = startup.send_token(&entry.id).unwrap();
                        assert_eq!(startup.graph.chains[site], [token]);
                        let send = &startup.graph.sends[site];
                        assert_eq!(
                            (send.token, send.destination, send.gate),
                            (token, if tap == 0 { 3 } else { 2 }, f64::from(gate))
                        );
                        let owner = &owners.controls()[site];
                        assert_eq!(owner.owner, entry.id);
                        assert!(state.dynamic_preview(
                            &entry.id,
                            &entry.send.as_ref().unwrap().parameter_id,
                            0.5
                        ));
                    }
                }
            }
            assert_eq!(&plan.playback.csd_text, stock);
            assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
        }
    }
}

#[test]
fn second_source_attachment_and_assignment_must_return_before_catch_up() {
    let mut doc = saved_pair();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let channels = doc.mixer_snapshot().channels;
    let changed = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: channels[1].post[0].id.clone(),
            enabled: false,
        },
    );
    assert!(!startup.matches_shared_startup_layout(&doc));
    let redo = doc.replay(&changed.inverse).unwrap();
    assert!(startup.matches_shared_startup_layout(&doc));
    let undo = doc.replay(&redo.inverse).unwrap();
    assert!(!startup.matches_shared_startup_layout(&doc));
    doc.replay(&undo.inverse).unwrap();
    let edit = ArrangementEdit::Renumber {
        target: doc
            .instrument_targets()
            .into_iter()
            .find(|row| row.arrangement_id == "7")
            .unwrap()
            .id,
        id: "9".into(),
    };
    let change = doc
        .submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
        .unwrap()
        .unwrap();
    assert!(startup.assignment_layout_changed(&doc));
    assert!(!startup.matches_shared_startup_layout(&doc));
    doc.replay(&change.inverse).unwrap();
    assert!(startup.matches_shared_startup_layout(&doc));
}

#[test]
fn one_writer_with_an_unclaimed_second_strip_has_no_shared_mixer_catalog() {
    let xml = score_and_clips().replacen(
        "<channel><name>1</name>",
        r#"<channel association="7"><name>Unclaimed</name><outChannel>Master</outChannel><level>-9</level></channel>
        <channel><name>1</name>"#,
        1,
    );
    let doc = load(&xml);
    assert_eq!(doc.mixer_snapshot().channels.len(), 3);
    let ordinary = doc.to_realtime_engine_plan().unwrap();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
    assert!(
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .is_err()
    );
}

#[test]
fn legacy_names_require_an_independent_stock_destination_for_each_writer() {
    let xml = reversed();
    let legacy = xml.replace(r#" association="1"><name>Low"#, "><name>1");
    for input in [
        legacy.clone(),
        xml.replace("<name>Low</name>", "<name>High</name>"),
        legacy.replace(r#" association="7"><name>High"#, "><name>7"),
    ] {
        let doc = load(&input);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
    }
    for input in [
        // The legacy strip wins a first-name search even though another
        // strip has that name. Neither order authorizes live changes.
        xml.replace(r#" association="7"><name>High"#, "><name>7")
            .replace("<name>Low</name>", "<name>7</name>"),
        xml.replace(r#"association="7""#, r#"association="1""#),
        xml.replace(r#"association="1"><name>Low"#, r#"association="2"><name>1"#),
        legacy.replace("<name>High</name>", "<name>1</name>"),
        legacy.replace("<name>1</name>", "<name>Missing</name>"),
        xml.replace("blueMixerOut aHigh", "outs aHigh"),
        xml.replace("blueMixerOut aTone", "outs aTone"),
        xml.replace(
            "blueMixerOut aHigh",
            "chnset 0, \"gain\"\nblueMixerOut aHigh",
        ),
        xml.replace(
            "blueMixerOut aHigh, aHigh",
            "blueMixerOut aHigh, aHigh\nblueMixerOut aHigh, aHigh",
        ),
    ] {
        let doc = load(&input);
        let before = doc.project().unwrap().save_xml();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
        assert_eq!(score.startup.csd_text, plan.playback.csd_text);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

fn with_source(xml: &str, number: u32) -> String {
    xml.replace(
        "</arrangement>",
        &format!(
            r#"<instrumentAssignment arrangementId="{number}" isEnabled="true">
              <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                <name>Voice {number}</name>
                <instrumentText>aVoice{number} poscil p5, p4
blueMixerOut aVoice{number}, aVoice{number}</instrumentText>
              </instrument>
            </instrumentAssignment>
            </arrangement>"#
        ),
    )
    .replacen(
        r#"<channel association="1">"#,
        &format!(
            r#"<channel association="{number}"><name>Voice {number}</name><outChannel>Master</outChannel>
            <level>-6</level><muted>false</muted><solo>false</solo>
            <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            <channel association="1">"#
        ),
        1,
    )
}

#[test]
fn reopened_three_writer_graph_binds_sparse_assignments_by_strip_not_ordinal() {
    let xml = with_source(&reversed(), 41);
    for input in [
        xml.clone(),
        xml.replace(r#" association="41"><name>Voice 41"#, "><name>41"),
    ] {
        let saved = load(&input).project().unwrap().save_xml();
        let doc = load(&saved);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        let channels = doc.mixer_snapshot().channels;
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(ordinary.can_share_mixer_with_launcher(&doc, &plan));
        let gates = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
        for startup in [
            doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .unwrap(),
        ] {
            assert!(startup.matches_shared_startup_layout(&doc));
            assert!(startup.matches_shared_plan(&score, &plan));
            let prefix = startup
                .csd_text
                .split_once("\tinstr 42\t;Blue Mixer Instrument")
                .unwrap()
                .0;
            assert_eq!(startup.graph.strips.len(), 4);
            assert_eq!(startup.graph.strips[3].role, 2);
            for (slot, voice, level, gate) in [
                (0, "aHigh", -9., 0),
                (1, "aVoice41", -6., 1),
                (2, "aTone", 0., 1),
            ] {
                for lane in [0, 1] {
                    let bus = format!("ga_bluemix_{slot}_{lane}");
                    assert!(prefix.lines().any(|line| line.split_whitespace().eq([
                        bus.as_str(),
                        "+=",
                        voice
                    ])));
                }
                let channel = &channels[slot];
                let parameter = doc.mixer_control_parameter_id(&channel.id, None).unwrap();
                assert!(
                    plan.controls
                        .iter()
                        .any(|control| control.parameter_id == parameter
                            && control.owner == channel.id
                            && control.value == level)
                );
                let output = gates
                    .iter()
                    .find(|g| g.locator.route == "output" && g.locator.channel_ordinal == slot)
                    .unwrap();
                assert_eq!(output.initial, gate);
                let strip = &startup.graph.strips[slot];
                assert_eq!((strip.level_db, strip.gate), (level, f64::from(gate)));
            }
        }
    }
}

#[test]
fn three_writers_refuse_ambiguous_unclaimed_and_missing_ingress_before_play() {
    let xml = with_source(&reversed(), 41);
    let legacy = xml.replace(r#" association="41"><name>Voice 41"#, "><name>41");
    for input in [
        legacy.replace("<name>Low</name>", "<name>41</name>"),
        legacy.replace("<name>High</name>", "<name>41</name>"),
        xml.replace(r#"association="41""#, r#"association="7""#),
        xml.replace("blueMixerOut aVoice41", "outs aVoice41"),
        xml.replace(
            "<channel association=\"1\">",
            "<channel><name>Unused</name></channel><channel association=\"1\">",
        ),
    ] {
        let doc = load(&input);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
    }
}

#[test]
fn reserve_both_master_sites_before_admitting_a_full_source_bank() {
    let mut xml = reversed();
    for number in 2..=255 {
        if number != 7 {
            xml = with_source(&xml, number);
        }
    }
    let doc = load(&xml);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    assert_eq!(startup.graph.strips.len(), 256);
    assert_eq!(startup.graph.strips[255].role, 2);

    let doc = load(&with_source(&xml, 256));
    assert_eq!(doc.mixer_snapshot().channels.len(), 257);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
    assert!(
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .is_err()
    );
}

#[test]
fn expanded_subchannel_writer_cannot_advertise_a_shared_source_after_reload() {
    let mut doc = load(&with_source(&reversed(), 41));
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let channels = doc.mixer_snapshot().channels;
    mix(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: channels[3].id.clone(),
            name: "Room".into(),
        },
    );
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Post,
            destination: channels[3].id.clone(),
        },
    );
    let xml = doc.project().unwrap().save_xml();
    let (before, after) = xml.split_once(r#"arrangementId="41""#).unwrap();
    let expanded = after.replacen("GenericInstrument", "BlueSynthBuilder", 1)
        .replace("blueMixerOut aVoice41, aVoice41", "blueMixerOut &lt;dest&gt;, aVoice41")
        .replacen("</instrument>", r#"
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="destination">
              <objectName>dest</objectName><textFieldWidth>96</textFieldWidth><value>"Room", aVoice41</value>
            </bsbObject>
          </bsbObject></graphicInterface></instrument>"#, 1);
    let saved = load(&format!(r#"{before}arrangementId="41"{expanded}"#))
        .project()
        .unwrap()
        .save_xml();
    let reopened = load(&saved);
    assert_eq!(reopened.project().unwrap().save_xml(), saved);
    let ordinary = reopened.to_realtime_engine_plan().unwrap();
    let (score, plan) = reopened.prepare_clips(false, Default::default()).unwrap();
    let voice = score
        .startup
        .csd_text
        .lines()
        .filter(|line| line.contains("aVoice41"))
        .collect::<Vec<_>>();
    for lane in ["ga_bluesub_Room_0", "ga_bluesub_Room_1"] {
        assert!(
            voice
                .iter()
                .any(|line| line.split_whitespace().eq([lane, "+=", "aVoice41"])),
            "expanded voice missing {lane}: {voice:?}"
        );
    }
    assert!(!ordinary.can_share_mixer_with_launcher(&reopened, &plan));
    assert!(
        reopened
            .prepare_shared_mixer_routing(&score, &plan)
            .is_err()
    );
    assert!(
        reopened
            .prepare_shared_cold_mixer_routing(&score, &plan)
            .is_err()
    );
}

#[test]
fn fractional_labels_follow_the_last_address_of_each_private_bank() {
    let mut xml = reversed();
    for number in [2, 3, 4] {
        xml = with_source(&xml, number);
    }
    let doc = load(&xml);
    let (mut score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    assert!(
        bank.startup_csd()
            .contains(";@blue-live-orchestra-source 7 128 129 143\n")
    );
    let step = 79_f64.next_up() - 79.;
    for (label, accepted) in [
        (1. + step, true),
        (7. + step, false),
        (7. + 2. * step, true),
    ] {
        score.events[0].pfields[0] = label;
        assert_eq!(bank.accepts_events(&score), accepted);
    }
}
