use super::*;
use blue_data::project::LayerEdit;

const VOICE: &str = r#"<instrument type="blue.orchestra.GenericInstrument" enabled="true">
  <name>Track voice</name><instrumentText>aHigh poscil p5, p4
blueMixerOut aHigh, aHigh</instrumentText></instrument>"#;
const GROUP: &str = r#"<channelListGroups><channelList association="launcher" listName="Launcher">
    <channel association="second"><name/><outChannel>Master</outChannel><level>-9</level></channel>
    </channelList></channelListGroups>"#;

pub(crate) fn track_xml(paired: bool, grouped: bool) -> String {
    let mut xml = launcher(7)
        .replacen("<score>", r#"<score trackLayerMuteSoloMode="audio">"#, 1)
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            &format!(
                r#"<track name="Second" uniqueId="second">{VOICE}
          <soundObject type="blue.soundObject.GenericScore">
            <startTime>1</startTime><subjectiveDuration>2</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>i7 0 2 440 0.12</score>
          </soundObject></track>"#
            ),
        );
    let orchestra = if paired {
        r#"<channel association="7"><name>Lead</name><outChannel>Master</outChannel><level>0</level></channel>"#
    } else {
        for (start, end) in [
            ("<instrumentAssignment", "</instrumentAssignment>"),
            ("<clip id=\"low\"", "</clip>"),
        ] {
            xml.replace_range(
                xml.find(start).unwrap()..xml.find(end).unwrap() + end.len(),
                "",
            );
        }
        ""
    };
    let (group, legacy) = if grouped {
        (GROUP, "")
    } else {
        (
            "",
            r#"<channel association="second"><name>High</name><outChannel>Master</outChannel><level>-9</level></channel>"#,
        )
    };
    let list = format!(r#"{group}<channelList list="channels">{legacy}{orchestra}</channelList>"#);
    xml.replace_range(
        xml.find("<channelList ").unwrap()
            ..xml.find("</channelList>").unwrap() + "</channelList>".len(),
        &list,
    );
    xml
}

#[test]
fn track_voice_and_saved_send_follow_the_layer_even_with_a_sparse_orchestra() {
    for (paired, grouped) in [(false, true), (true, true), (true, false), (false, false)] {
        let mut doc = load(&track_xml(paired, grouped));
        mix(&mut doc, MixerEdit::AddSubchannel {});
        let channels = doc.mixer_snapshot().channels;
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Post,
                destination: channels[channels.len() - 2].id.clone(),
            },
        );
        let saved = doc.project().unwrap().save_xml();
        let doc = load(&saved);
        let source = &doc.mixer_snapshot().channels[0];
        assert_eq!(source.association, "second");
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        if grouped {
            assert!(doc.prepare_dynamic_mixer_routing(&ordinary).is_err());
        }
        for metered in [false, true] {
            let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
            assert_eq!(
                ordinary.can_share_mixer_with_launcher(&doc, &plan),
                !metered
            );
            let number = if paired { 8 } else { 1 };
            let compiled = &score.compiled_graph.as_ref().unwrap().track_instruments["second"];
            assert_eq!((compiled.number, compiled.mark), (number, 0));
            assert_eq!(score.events[0].pfields[0], f64::from(number));
            for bin in &score.clips {
                assert_eq!(
                    bin.events[0].pfields[0],
                    if bin.clip_id == "low" {
                        7.
                    } else {
                        f64::from(number)
                    }
                );
            }
            let header = if paired {
                "\tinstr 9\t;Blue Mixer Instrument"
            } else {
                "\tinstr BlueMixer\t;Blue Mixer Instrument"
            };
            let prefix = score.startup.csd_text.split_once(header).unwrap().0;
            for lane in [0, 1] {
                let writes = |slot: usize, signal: &str| {
                    let bus = format!("ga_bluemix_{slot}_{lane}");
                    prefix
                        .lines()
                        .any(|line| line.split_whitespace().eq([bus.as_str(), "+=", signal]))
                };
                assert!(writes(0, "aHigh"));
                if paired {
                    assert!(writes(1, "aTone"));
                }
            }
            let gates = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
            let track_gates: Vec<_> = gates
                .iter()
                .map(|gate| &gate.locator)
                .filter(|gate| gate.channel_ordinal == 0)
                .map(|gate| {
                    (
                        gate.channel_identity.as_str(),
                        gate.route,
                        gate.chain_kind,
                        gate.chain_index,
                    )
                })
                .collect();
            assert_eq!(
                track_gates,
                [
                    ("association:second", "send", Some("post"), Some(0)),
                    ("association:second", "output", None, None),
                ]
            );
            for layout in [
                doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .unwrap(),
            ] {
                assert!(layout.matches_shared_startup_layout(&doc));
                assert!(layout.csd_text.starts_with(prefix));
                assert_eq!(layout.graph.strips[0].level_db, -9.);
                let entry = &source.post[0];
                assert_eq!(
                    layout.graph.chains[1],
                    [layout.send_token(&entry.id).unwrap()]
                );
                assert!(layout.live_state(&plan, &doc).unwrap().dynamic_preview(
                    &entry.id,
                    &entry.send.as_ref().unwrap().parameter_id,
                    0.5
                ));
            }
            assert_eq!(score.startup.csd_text, plan.playback.csd_text);
            assert_eq!(doc.project().unwrap().save_xml(), saved);
        }
    }
}

#[test]
fn linked_group_rename_keeps_the_track_output_and_controls_through_history_and_reload() {
    // Start with distinct Score and Mixer labels, then collide with the
    // Orchestra strip's display name. Only the associations identify writers.
    let xml = track_xml(true, true).replace(r#"listName="Launcher""#, r#"listName="Stage""#);
    let mut doc = load(&xml);
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [track, orchestra, bus, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::SetOutput {
            target: track.id.clone(),
            destination: bus.id.clone(),
        },
    );
    let original = doc.project().unwrap().checked_save_xml().unwrap();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let before = layout.installed_controls(&plan, &doc).unwrap();
    let check = |doc: &ProjectDocument, label: &str| {
        let rows = doc.mixer_snapshot().channels;
        assert_eq!(rows[0].group, label);
        assert_eq!(rows[0].id, track.id);
        assert_eq!(rows[1].id, orchestra.id);
        assert!(layout.matches_shared_startup_layout(doc));
        let update = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(update.graph(), &layout.graph);
        let parameter = doc.mixer_control_parameter_id(&track.id, None).unwrap();
        let state = layout.live_state(&plan, doc).unwrap();
        assert!(state.manual_preview(&track.id, parameter, -18.).is_ok());
        assert!(
            state
                .manual_preview(&orchestra.id, parameter, -18.)
                .is_err()
        );
        let after = layout.installed_controls(&plan, doc).unwrap();
        assert!(before.update_to(&after).unwrap().values.is_empty());
    };
    let edit = mix(
        &mut doc,
        MixerEdit::RenameGroup {
            association: "launcher".into(),
            name: orchestra.name.clone(),
        },
    );
    check(&doc, "Lead");
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    assert!(saved.contains(r#"<trackLayerGroup name="Lead" uniqueId="launcher">"#));
    let redo = doc.replay(&edit.inverse).unwrap();
    check(&doc, "Stage");
    assert_eq!(doc.project().unwrap().save_xml(), original);
    doc.replay(&redo.inverse).unwrap();
    check(&doc, "Lead");
    assert_eq!(doc.project().unwrap().save_xml(), saved);

    let mut reopened = load(&saved);
    assert_eq!(reopened.project().unwrap().save_xml(), saved);
    assert!(!layout.matches_shared_startup_layout(&reopened));
    let [track, orchestra, bus, master] = reopened.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(track.group, orchestra.name);
    assert_eq!(track.group_association.as_deref(), Some("launcher"));
    assert_eq!(track.association, "second");
    assert_eq!(orchestra.association, "7");
    assert_ne!(track.id, orchestra.id);
    assert_eq!(track.output_target.as_ref(), Some(&bus.id));
    assert_eq!(orchestra.output_target.as_ref(), Some(&master.id));

    let (score, plan) = reopened.prepare_clips(false, Default::default()).unwrap();
    let layout = reopened
        .prepare_shared_mixer_routing(&score, &plan)
        .unwrap();
    assert_eq!(layout.graph.strips[0].output, 2);
    assert_eq!(layout.graph.strips[1].output, 3);
    let ids = [&track, &orchestra].map(|channel| {
        reopened
            .mixer_control_parameter_id(&channel.id, None)
            .unwrap()
            .to_owned()
    });
    assert_ne!(ids[0], ids[1]);
    for (channel, parameter_id) in [track, orchestra].into_iter().zip(ids) {
        let before = layout.installed_controls(&plan, &reopened).unwrap();
        let edit = mix(
            &mut reopened,
            MixerEdit::SetChannelLevel {
                target: channel.id.clone(),
                level: -18.,
            },
        );
        let after = layout.installed_controls(&plan, &reopened).unwrap();
        let (delta, _) = before.advance_to(&after).unwrap();
        assert_eq!(delta.values.len(), 1);
        assert_eq!(delta.values[0].owner, channel.id);
        assert_eq!(delta.values[0].parameter_id, parameter_id);
        assert_eq!(delta.values[0].value, -18.);
        reopened.replay(&edit.inverse).unwrap();
    }
    assert_eq!(reopened.project().unwrap().save_xml(), saved);
}

#[test]
fn only_undo_restores_the_compiled_track_after_equal_replacement() {
    check_equal_replacement(&track_xml(true, true), 1, VOICE);
}

#[test]
fn either_reversed_track_can_invalidate_the_compiled_owner_set() {
    let xml = load(&reversed_tracks(true)).project().unwrap().save_xml();
    check_equal_replacement(&xml, 0, &VOICE.replace("aHigh", "aLow"));
    check_equal_replacement(&xml, 1, VOICE);
}

fn check_equal_replacement(xml: &str, row: usize, voice: &str) {
    let mut doc = load(xml);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let layer = doc.score_layer_targets()[row].id.clone();
    let edit = |doc: &mut ProjectDocument, action| {
        doc.submit(ProjectOperation::Layer(
            doc.layer_patch(layer.clone(), action),
        ))
        .unwrap()
        .unwrap()
    };
    let muted = edit(&mut doc, LayerEdit::SetMuted { muted: true });
    assert!(layout.matches_shared_startup_layout(&doc));
    let update = doc.live_mixer_routing_update(&layout).unwrap();
    assert_eq!(update.graph().strips[1 - row].gate, 0.);
    assert_eq!(update.graph().strips[row].gate, 1.);
    doc.replay(&muted.inverse).unwrap();
    let stale = |doc: &ProjectDocument| {
        assert!(layout.assignment_layout_changed(doc));
        assert!(!layout.matches_shared_startup_layout(doc));
        assert!(layout.live_state(&plan, doc).is_err());
        assert!(layout.installed_controls(&plan, doc).is_err());
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        assert!(doc.live_mixer_routing_gates(&layout).is_err());
    };
    let clear = edit(&mut doc, LayerEdit::ClearInstrument);
    stale(&doc);
    let replace = edit(&mut doc, LayerEdit::SetInstrument { xml: voice.into() });
    stale(&doc);
    let (new_score, new_plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert_eq!(new_score.startup.csd_text, score.startup.csd_text);
    assert!(
        doc.prepare_shared_mixer_routing(&new_score, &new_plan)
            .is_ok()
    );
    doc.replay(&replace.inverse).unwrap();
    let redo = doc.replay(&clear.inverse).unwrap();
    assert!(layout.matches_shared_startup_layout(&doc));
    layout.installed_controls(&plan, &doc).unwrap();
    doc.replay(&redo.inverse).unwrap();
    stale(&doc);
}

#[test]
fn no_track_authority_from_a_generated_number_name_or_wrong_group() {
    let grouped = track_xml(true, true);
    let flat = track_xml(true, false);
    for xml in [
        grouped.replace(r#"association="launcher""#, r#"association="unrelated""#),
        flat.replace(r#" association="second"><name>High"#, "><name>8"),
        flat.replace(r#"association="second""#, r#"association="first""#),
        flat.replace(r#"association="7""#, r#"association="second""#),
        flat.replace("blueMixerOut aHigh", "outs aHigh"),
    ] {
        let doc = load(&xml);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
        assert_eq!(score.startup.csd_text, plan.playback.csd_text);
    }
}

#[test]
fn only_explicit_links_disambiguate_identically_named_track_and_orchestra_strips() {
    let xml = track_xml(true, false)
        .replace("<name>High</name>", "<name>7</name>")
        .replace("<name>Lead</name>", "<name>7</name>");
    let start = xml.find(r#"<channel association="second">"#).unwrap();
    let middle = xml.find(r#"<channel association="7">"#).unwrap();
    let end = xml[middle..].find("</channelList>").unwrap() + middle;
    let mut reversed = xml.clone();
    reversed.replace_range(
        start..end,
        &format!("{}{}", &xml[middle..end], &xml[start..middle]),
    );
    for linked in [xml, reversed] {
        for explicit in [false, true] {
            let input = if explicit {
                linked.clone()
            } else {
                linked.replace(r#"<channel association="7">"#, "<channel>")
            };
            let doc = load(&input);
            let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            assert_eq!(
                doc.prepare_shared_mixer_routing(&score, &plan).is_ok(),
                explicit
            );
            assert_eq!(
                doc.prepare_shared_cold_mixer_routing(&score, &plan).is_ok(),
                explicit
            );
        }
    }
}

#[test]
fn a_single_track_needs_a_proven_link_even_for_the_shared_catalog() {
    let flat = track_xml(false, false);
    let grouped = track_xml(false, true);
    for (xml, eligible) in [
        (flat.clone(), true),
        (grouped.clone(), true),
        (
            flat.replace(r#" association="second"><name>High"#, "><name>1"),
            false,
        ),
        (
            flat.replacen("<channel>", r#"<channel association="second">"#, 1),
            false,
        ),
        (
            grouped.replace(r#"association="launcher""#, r#"association="wrong-group""#),
            false,
        ),
    ] {
        let doc = load(&xml);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert_eq!(
            ordinary.can_share_mixer_with_launcher(&doc, &plan),
            eligible
        );
        assert_eq!(
            doc.prepare_shared_mixer_routing(&score, &plan).is_ok(),
            eligible
        );
        assert_eq!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan).is_ok(),
            eligible
        );
    }
}

#[test]
fn disabled_sibling_preserves_installed_track_and_master_but_renumbering_does_not() {
    use blue_data::project::ArrangementEdit;

    let mut doc = load(&track_xml(true, true));
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let target = doc.instrument_targets()[0].id.clone();
    let arrange = |doc: &mut ProjectDocument, edit| {
        doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
            .unwrap()
            .unwrap()
    };
    let disabled = arrange(
        &mut doc,
        ArrangementEdit::SetEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    assert!(layout.assignment_layout_changed(&doc));
    assert!(!layout.matches_shared_startup_layout(&doc));
    assert!(layout.live_state(&plan, &doc).is_err());
    assert!(doc.live_mixer_routing_update(&layout).is_err());

    let channels = doc.mixer_snapshot().channels;
    for slot in [0, 2] {
        let before = layout.installed_controls(&plan, &doc).unwrap();
        let channel = &channels[slot].id;
        let level = mix(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channel.clone(),
                level: -18.,
            },
        );
        let after = layout.installed_controls(&plan, &doc).unwrap();
        let (delta, _) = before.advance_to(&after).unwrap();
        assert_eq!(delta.values.len(), 1);
        assert_eq!(&delta.values[0].owner, channel);
        assert_eq!(delta.values[0].value, -18.);
        doc.replay(&level.inverse).unwrap();
    }

    let layer = doc.score_layer_targets()[1].id.clone();
    let muted = doc
        .submit(ProjectOperation::Layer(
            doc.layer_patch(layer, LayerEdit::SetMuted { muted: true }),
        ))
        .unwrap()
        .unwrap();
    let mut gates = doc.live_mixer_routing_gates(&layout).unwrap();
    assert!(gates.gates_only());
    let owners = gates
        .resolve_dynamic(&layout.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    assert_eq!(gates.graph().strips[0].gate, 0.);
    assert_eq!(gates.graph().strips[1].gate, 1.);
    doc.replay(&muted.inverse).unwrap();
    let mut restored = doc.live_mixer_routing_gates(&layout).unwrap();
    restored.resolve_dynamic(&owners, 8, 8).unwrap();
    assert_eq!(restored.graph().strips[0].gate, 1.);
    doc.replay(&disabled.inverse).unwrap();
    layout.live_state(&plan, &doc).unwrap();

    // Renumbering moves the generated Track voice from 8 to 10.
    let moved = arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target,
            id: "9".into(),
        },
    );
    assert!(layout.installed_controls(&plan, &doc).is_err());
    assert!(doc.live_mixer_routing_gates(&layout).is_err());
    doc.replay(&moved.inverse).unwrap();
    layout.live_state(&plan, &doc).unwrap();
    doc.live_mixer_routing_gates(&layout).unwrap();
}

#[test]
fn pending_strip_overflow_preserves_installed_track_controls_and_layer_gates() {
    check_pending_overflow(&track_xml(true, true));
    check_pending_overflow(&reversed_tracks(false));
}

fn check_pending_overflow(xml: &str) {
    let mut doc = load(xml);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let channel = doc.mixer_snapshot().channels[0].id.clone();
    // Two sources, 254 pending Subchannels and Master exceed 256 strips.
    for _ in 0..254 {
        mix(&mut doc, MixerEdit::AddSubchannel {});
    }
    assert!(!layout.matches_shared_startup_layout(&doc));
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    let before = layout.installed_controls(&plan, &doc).unwrap();
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: channel.clone(),
            level: -18.,
        },
    );
    let after = layout.installed_controls(&plan, &doc).unwrap();
    let (delta, _) = before.advance_to(&after).unwrap();
    assert_eq!(delta.values.len(), 1);
    assert_eq!(delta.values[0].owner, channel);
    assert_eq!(delta.values[0].value, -18.);

    let layer = doc.score_layer_targets()[1].id.clone();
    doc.submit(ProjectOperation::Layer(
        doc.layer_patch(layer, LayerEdit::SetMuted { muted: true }),
    ))
    .unwrap()
    .unwrap();
    let mut gates = doc.live_mixer_routing_gates(&layout).unwrap();
    assert!(gates.gates_only());
    gates
        .resolve_dynamic(&layout.dynamic_owners().unwrap(), 256, 1024)
        .unwrap();
    assert_eq!(gates.graph().strips[0].gate, 0.);
    assert_eq!(gates.graph().strips[1].gate, 1.);
}

/// Both Score and Clips request i7. Track instruments override it in Score
/// order while the linked Mixer strips run in reverse order.
fn reversed_tracks(orchestra: bool) -> String {
    let low = VOICE.replace("aHigh", "aLow");
    let mut xml = track_xml(true, true)
        .replace(
            r#"<track name="First" uniqueId="first"/>"#,
            &format!(r#"<track name="First" uniqueId="first">{low}
                <soundObject type="blue.soundObject.GenericScore">
                  <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
                  <timeBehavior>2</timeBehavior><score>i7 0 2 220 0.12</score>
                </soundObject></track>"#),
        )
        .replacen(
            "</channelList>",
            r#"<channel association="first"><name/><outChannel>Master</outChannel><level>-3</level></channel></channelList>"#,
            1,
        );
    if !orchestra {
        for (start, end) in [
            ("<instrumentAssignment", "</instrumentAssignment>"),
            (r#"<channel association="7">"#, "</channel>"),
        ] {
            let from = xml.find(start).unwrap();
            let to = from + xml[from..].find(end).unwrap() + end.len();
            xml.replace_range(from..to, "");
        }
    }
    xml
}

#[test]
fn reversed_linked_tracks_keep_score_and_clip_numbers_and_independent_controls_after_reload() {
    for orchestra in [false, true] {
        let saved = load(&reversed_tracks(orchestra))
            .project()
            .unwrap()
            .save_xml();
        let mut doc = load(&saved);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(ordinary.can_share_mixer_with_launcher(&doc, &plan));
        let voices = &score.compiled_graph.as_ref().unwrap().track_instruments;
        let first = if orchestra { 8 } else { 1 };
        assert_eq!(voices.len(), 2);
        assert_eq!(voices["first"].number, first);
        assert_eq!(voices["second"].number, first + 1);
        assert_eq!(score.events.len(), 2);
        for event in &score.events {
            let number = if event.pfields[3] == 220. {
                first
            } else {
                first + 1
            };
            assert_eq!(event.pfields[0], f64::from(number));
        }
        assert_eq!(score.clips.len(), 3);
        for bin in &score.clips {
            let number = if bin.clip_id == "low" {
                first
            } else {
                first + 1
            };
            assert_eq!(bin.events[0].pfields[0], f64::from(number));
        }
        let header = if orchestra {
            "\tinstr 10\t;Blue Mixer Instrument"
        } else {
            "\tinstr BlueMixer\t;Blue Mixer Instrument"
        };
        let channels = doc.mixer_snapshot().channels;
        let layers = doc.score_layer_targets();
        for layout in [
            doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .unwrap(),
        ] {
            let prefix = layout.csd_text.split_once(header).unwrap().0;
            assert_eq!(layout.graph.strips.last().unwrap().role, 2);
            for (slot, id, signal, level) in
                [(0, "second", "aHigh", -9.), (1, "first", "aLow", -3.)]
            {
                let channel = &channels[slot];
                assert_eq!(channel.association, id);
                assert_eq!(layout.graph.strips[slot].level_db, level);
                for lane in [0, 1] {
                    let bus = format!("ga_bluemix_{slot}_{lane}");
                    assert!(prefix.lines().any(|line| line.split_whitespace().eq([
                        bus.as_str(),
                        "+=",
                        signal
                    ])));
                }
                let before = layout.installed_controls(&plan, &doc).unwrap();
                let change = mix(
                    &mut doc,
                    MixerEdit::SetChannelLevel {
                        target: channel.id.clone(),
                        level: -18.,
                    },
                );
                let after = layout.installed_controls(&plan, &doc).unwrap();
                let (delta, _) = before.advance_to(&after).unwrap();
                assert_eq!(delta.values.len(), 1);
                assert_eq!(delta.values[0].owner, channel.id);
                assert_eq!(delta.values[0].value, -18.);
                doc.replay(&change.inverse).unwrap();

                let muted = doc
                    .submit(ProjectOperation::Layer(doc.layer_patch(
                        layers[1 - slot].id.clone(),
                        LayerEdit::SetMuted { muted: true },
                    )))
                    .unwrap()
                    .unwrap();
                let update = doc.live_mixer_routing_update(&layout).unwrap();
                assert_eq!(update.graph().strips[slot].gate, 0.);
                assert_eq!(update.graph().strips[1 - slot].gate, 1.);
                doc.replay(&muted.inverse).unwrap();
                assert!(layout.matches_shared_startup_layout(&doc));
            }
        }
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn reversed_tracks_require_unique_links_and_both_actual_writers() {
    let xml = reversed_tracks(true).replace("<name/>", "<name>8</name>");
    for rejected in [
        xml.replace(r#"association="first""#, r#"association="second""#),
        xml.replace(r#"association="first""#, ""),
        xml.replace(
            r#"association="launcher""#,
            r#"association="another-group""#,
        ),
        xml.replace("blueMixerOut aLow", "outs aLow"),
        xml.replace("blueMixerOut aHigh", "outs aHigh"),
    ] {
        let doc = load(&rejected);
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
