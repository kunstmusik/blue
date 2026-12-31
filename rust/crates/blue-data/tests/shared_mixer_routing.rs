use blue_data::project::{
    ClipHost, MixerEdit, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};

pub(super) fn launcher(number: u32) -> String {
    let study = include_str!("../../../fixtures/automation-gain.blue");
    let mixer = study
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let xml = include_str!("../../blue-host/tests/fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
        )
        .replace(
            r#"arrangementId="1""#,
            &format!(r#"arrangementId="{number}""#),
        )
        .replace("<name>1</name>", &format!("<name>{number}</name>"));
    xml.replace("i1 0 ", &format!("i{number} 0 "))
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "launcher.blue", "shared-mixer");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn only_the_shared_mixer_changes_and_it_follows_the_writing_instrument() {
    for (source, mixer, event) in [(1, "BlueMixer", "i\"BlueMixer\""), (7, "8", "i8")] {
        let doc = load(&launcher(source));
        for metering in [true, false] {
            let (score, plan) = doc.prepare_clips(metering, ClipHost::default()).unwrap();
            let stock = &score.startup.csd_text;
            assert_eq!(score.startup.meter_binding_map.is_some(), metering);
            let routed = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
            assert!(routed.matches_shared_plan(&score, &plan));
            assert!(!routed.matches_plan(&plan));
            assert!(routed.is_dynamic());
            assert!(doc.dynamic_route_keys().is_empty());
            assert_eq!(routed.dynamic_route_keys(), Some(Vec::new()));
            routed.live_state(&plan, &doc).unwrap();
            let header = format!("\tinstr {mixer}\t;Blue Mixer Instrument");
            let prefix = stock.split_once(&header).unwrap().0;
            assert!(prefix.contains("ga_bluemix_0_0 +="));
            assert!(routed.csd_text.starts_with(prefix));
            let (_, body) = routed.csd_text.split_once(&header).unwrap();
            assert!(body.contains("blueMixerRouteBegin"));
            let (_, notes) = stock.split_once("<CsScore>").unwrap();
            assert!(notes.contains(&format!("{event}\t0.0\t-1")));
            assert!(routed.csd_text.ends_with(notes));
            assert_eq!(&plan.playback.csd_text, stock);
            assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
            assert!(doc.prepare_live_mixer_startup(&plan).is_err());
        }
    }
}

#[test]
fn shared_routing_rejects_rebound_graphs_and_changed_writers() {
    let doc = load(&launcher(1));
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let mut routed = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let (_, foreign) = doc.prepare_clips(true, Default::default()).unwrap();
    assert!(!routed.matches_shared_plan(&score, &foreign));
    let mut changed = score.clone();
    changed.clips[0].events[0].pfields[0] = 3.;
    assert!(!routed.matches_shared_plan(&changed, &plan));
    assert!(doc.prepare_shared_mixer_routing(&changed, &plan).is_err());
    let mut changed = score.clone();
    changed.startup.csd_text.push_str("\n; different graph");
    let rebound = doc.bind_launcher_plan(&changed.startup).unwrap();
    assert!(
        doc.prepare_shared_mixer_routing(&changed, &rebound)
            .is_err()
    );
    let mut altered = plan.clone();
    altered
        .playback
        .csd_text
        .clone_from(&changed.startup.csd_text);
    assert!(
        doc.prepare_shared_mixer_routing(&changed, &altered)
            .is_err()
    );
    altered = plan.clone();
    altered.controls[0].channel.push_str("Changed");
    assert!(!routed.matches_shared_plan(&score, &altered));
    routed.csd_text.push_str("\n; stale companion");
    assert!(!routed.matches_shared_plan(&score, &plan));
}

#[test]
fn unsupported_launcher_remains_playable_without_dynamic_routing() {
    for xml in [
        launcher(1).replace("blueMixerOut", "outs"),
        launcher(1).replace("blueMixerOut", "chnset 0, \"gain\"\nblueMixerOut"),
        launcher(1).replace("automationEnabled=\"false\"", "automationEnabled=\"true\""),
    ] {
        let doc = load(&xml);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert_eq!(plan.playback.csd_text, score.startup.csd_text);
    }
}

#[test]
fn shared_projections_reject_another_layout_gate_history_or_writer_before_preview() {
    let doc = load(&launcher(1));
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let (other_score, other) = doc.prepare_clips(true, Default::default()).unwrap();
    let routed = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    assert!(!routed.matches_shared_plan(&other_score, &plan));
    assert!(
        doc.prepare_shared_mixer_routing(&other_score, &plan)
            .is_err()
    );
    assert!(doc.prepare_shared_mixer_routing(&score, &other).is_err());
    let mut foreign = other_score;
    foreign.startup.mixer_gate_bindings = score.startup.mixer_gate_bindings.clone();
    assert!(!routed.matches_shared_plan(&foreign, &plan));
    let mut changed = score.clone();
    changed.startup.mixer_gate_bindings = other.playback.mixer_gate_bindings.clone();
    assert!(!routed.matches_shared_plan(&changed, &plan));

    let refuse = |changed: &blue_data::project::EnginePlan| {
        assert!(!routed.matches_shared_plan(&score, changed));
        assert!(routed.live_state(changed, &doc).is_err());
        assert!(routed.installed_controls(changed, &doc).is_err());
        assert!(routed.shared_state_with_automation(changed, &doc).is_err());
        assert!(
            doc.shared_live_mixer_routing_with_automation(&routed, changed)
                .is_err()
        );
        let first = &plan.controls[0];
        assert!(
            changed
                .manual_preview(&doc, &first.owner, &first.parameter_id, first.value)
                .is_err()
        );
    };
    assert!(routed.shared_state_with_automation(&other, &doc).is_err());
    assert!(
        doc.shared_live_mixer_routing_with_automation(&routed, &other)
            .is_err()
    );
    let mut changed = plan.clone();
    changed.render_start += 1.;
    refuse(&changed);
    let mut changed = plan.clone();
    changed.controls[0].channel = plan.controls[1].channel.clone();
    refuse(&changed);
    let mut changed = plan.clone();
    changed.playback = other.playback.clone();
    refuse(&changed);
    changed.playback.mixer_gate_bindings = plan.playback.mixer_gate_bindings.clone();
    refuse(&changed);
    let mut changed = plan.clone();
    changed.playback.mixer_gate_bindings = other.playback.mixer_gate_bindings.clone();
    refuse(&changed);
    let mut changed = plan.clone();
    changed.playback.mixer_gate_bindings.as_mut().unwrap().gates[0].initial ^= 1;
    refuse(&changed);
    assert!(routed.matches_shared_plan(&score.clone(), &plan.clone()));
    let current = routed.installed_controls(&plan, &doc).unwrap();
    let first = &plan.controls[0];
    assert_eq!(
        current
            .manual_preview(&first.owner, &first.parameter_id, first.value)
            .unwrap()
            .channel,
        first.channel
    );
}

#[test]
fn direct_stereo_filter_needs_ordinary_score_and_cold_preparation() {
    for shared in [false, true] {
        let mut doc = load(&launcher(7));
        let startup = if shared {
            let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .unwrap()
        } else {
            doc.prepare_dynamic_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
                .unwrap()
        };
        let channel = doc.mixer_snapshot().channels.pop().unwrap().id;
        let before = doc.live_mixer_routing_update(&startup).unwrap();
        let added = mix(
            &mut doc,
            MixerEdit::AddEffect {
                channel,
                tap: MixerTap::Pre,
                edits: vec![blue_data::project::EffectEdit::Definition {
                    name: "Stock filter".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 butterlp ain1, 800\naout2 butterlp ain2, 800".into(),
                    comments: String::new(),
                }],
            },
        );
        assert!(
            doc.live_mixer_routing_update(&startup).is_err(),
            "shared={shared}"
        );
        doc.replay(&added.inverse).unwrap();
        let restored = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(restored.effect(), before.effect());
        assert_eq!(restored.graph(), before.graph());
    }
}

#[test]
fn the_private_score_filter_cannot_be_pasted_into_a_running_shared_launcher() {
    let mut doc = load(&launcher(7));
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let shared = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let study = load(include_str!("../../../fixtures/live-private-filter.blue"));
    let post = study
        .mixer_snapshot()
        .channels
        .pop()
        .unwrap()
        .post
        .remove(0);
    let copy = study.copy_effect(&post.id).unwrap();
    let channel = doc.mixer_snapshot().channels.pop().unwrap().id;
    let effect = doc.detached_effect_transfer(&copy.xml()).unwrap();
    let pasted = mix(
        &mut doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    assert!(doc.live_mixer_routing_update(&shared).is_err());
    doc.replay(&pasted.inverse).unwrap();
    assert!(
        doc.live_mixer_routing_update(&shared)
            .unwrap()
            .effect()
            .processors
            .is_empty()
    );
}

#[test]
fn shared_insert_dispatch_uses_the_original_dry_launcher_and_its_exact_catalog() {
    let doc = load(&launcher(7));
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let plain = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let insert = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    assert!(!plain.dynamic_owners().unwrap().supports_cold_placements());
    let owners = insert.dynamic_owners().unwrap();
    assert!(owners.supports_cold_placements());
    assert!(owners.cold_placements().is_empty());
    assert!(insert.matches_shared_plan(&score, &plan));
    assert!(!insert.matches_plan(&plan));
    assert_eq!(insert.graph, plain.graph);
    assert!(insert.csd_text.contains("opcode blueMixerColdApply,"));
    assert!(!plain.csd_text.contains("opcode blueMixerColdApply,"));
    let header = "\tinstr 8\t;Blue Mixer Instrument";
    let (voices, body) = insert.csd_text.split_once(header).unwrap();
    assert!(voices.contains("ga_bluemix_0_0 +="));
    assert!(body.contains("blueMixerColdApply"));
    assert_eq!(
        body.split_once("<CsScore>").unwrap().1,
        score.startup.csd_text.split_once("<CsScore>").unwrap().1
    );
    insert.live_state(&plan, &doc).unwrap();
    let (_, foreign) = doc.prepare_clips(true, Default::default()).unwrap();
    assert!(
        doc.prepare_shared_cold_mixer_routing(&score, &foreign)
            .is_err()
    );
    assert!(insert.installed_controls(&foreign, &doc).is_err());
}

fn score_and_clips() -> String {
    launcher(1).replace(
        r#"<track name="First" uniqueId="first"/>"#,
        r#"<track name="First" uniqueId="first">
          <soundObject type="blue.soundObject.GenericScore">
            <startTime>1</startTime><subjectiveDuration>2</subjectiveDuration>
            <timeBehavior>2</timeBehavior><score>i1 0 2 440 0.12</score>
          </soundObject>
        </track>"#,
    )
}

#[test]
fn score_first_requires_unchanged_score_coordinates_but_clips_keep_the_launcher_clock() {
    let beats = score_and_clips();
    let seconds = beats.replace(
        "<startTime>1</startTime>",
        r#"<startTime type="SECONDS"><totalSeconds>1</totalSeconds></startTime>"#,
    );
    let bin_seconds = beats.replacen(
        "<subjectiveDuration>4</subjectiveDuration>",
        r#"<subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration>"#,
        1,
    );
    for (xml, eligible, onset, clip_length) in [
        (beats, true, 1., 4.),
        (seconds.replace("t 0 240", "t 0 60"), true, 1., 4.),
        (seconds, false, 4., 4.),
        (bin_seconds, true, 1., 8.),
    ] {
        let doc = load(&xml);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert_eq!(score.events[0].start_beat, onset);
        assert_eq!(score.clips[0].length_beats, clip_length);
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
        assert_eq!(
            ordinary.can_share_mixer_with_launcher(&doc, &plan),
            eligible
        );
    }
}

#[test]
fn score_first_preserves_duration_substitutions_in_both_global_scores() {
    let table = "f 1 0 1024 -2 &lt;TOTAL_DUR&gt;";
    for xml in [
        score_and_clips().replace("t 0 240", table),
        score_and_clips().replace(
            "</instrument>",
            &format!("<globalSco>{table}</globalSco></instrument>"),
        ),
    ] {
        let doc = load(&xml);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(ordinary.playback.csd_text.contains("f 1 0 1024 -2 3.0"));
        assert!(score.startup.csd_text.contains("f 1 0 1024 -2 0.0"));
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
        assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
    }
}

fn mix(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn saved_send(tap: MixerTap) -> ProjectDocument {
    let mut doc = load(&score_and_clips());
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: sub.id.clone(),
            level: -12.,
        },
    );
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap,
            destination: sub.id,
        },
    );
    let source = &doc.mixer_snapshot().channels[0];
    let entry = source.pre.iter().chain(&source.post).next().unwrap();
    let parameter = entry.send.as_ref().unwrap().parameter_id.clone();
    let target = entry.id.clone();
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.375,
        },
    );
    let reopened = load(&doc.project().unwrap().save_xml());
    let source = &reopened.mixer_snapshot().channels[0];
    let entry = source.pre.iter().chain(&source.post).next().unwrap();
    assert_eq!(entry.send.as_ref().unwrap().parameter_id, parameter);
    reopened
}

#[test]
fn startup_route_keys_follow_authored_strip_and_tap_order_through_undo() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let mut doc = saved_send(tap);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let fixed = doc.prepare_live_mixer_routing(&ordinary).unwrap();
        assert_eq!(fixed.dynamic_route_keys(), None);
        let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let send = source.pre.iter().chain(&source.post).next().unwrap();
        let saved = vec![send.id.clone(), sub.id.clone()];
        assert_eq!(doc.dynamic_route_keys(), saved);
        assert_eq!(startup.dynamic_route_keys().unwrap(), saved);
        let addition = mix(&mut doc, MixerEdit::AddSubchannel {});
        let second = doc.mixer_snapshot().channels[2].id.clone();
        let source_send = mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: source.id,
                tap: if tap == MixerTap::Post {
                    MixerTap::Pre
                } else {
                    MixerTap::Post
                },
                destination: second.clone(),
            },
        );
        let sub_send = mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: sub.id.clone(),
                tap: MixerTap::Post,
                destination: master.id,
            },
        );
        let [source, sub, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        assert_eq!(
            doc.dynamic_route_keys(),
            [
                source.pre[0].id.clone(),
                source.post[0].id.clone(),
                sub.id,
                sub.post[0].id.clone(),
                second
            ]
        );
        assert_eq!(startup.dynamic_route_keys().unwrap(), saved);
        for change in [sub_send, source_send, addition] {
            doc.replay(&change.inverse).unwrap();
        }
        assert_eq!(
            doc.dynamic_route_keys(),
            startup.dynamic_route_keys().unwrap()
        );
    }
}

#[test]
fn saved_source_send_keeps_its_compiled_slot_alongside_a_new_path() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let doc = saved_send(tap);
        let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let entry = source.pre.iter().chain(&source.post).next().unwrap();
        let parameter = &entry.send.as_ref().unwrap().parameter_id;
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        for metering in [true, false] {
            let (score, plan) = doc.prepare_clips(metering, Default::default()).unwrap();
            assert_eq!(
                ordinary.can_share_mixer_with_launcher(&doc, &plan),
                !metering
            );
            let stock = &score.startup.csd_text;
            let (prefix, _) = stock.split_once("\tinstr BlueMixer").unwrap();
            assert!(prefix.contains("ga_bluemix_0_0 +="));
            let plain = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
            let cold = doc
                .prepare_shared_cold_mixer_routing(&score, &plan)
                .unwrap();
            for startup in [plain, cold] {
                assert!(startup.matches_shared_plan(&score, &plan));
                assert!(startup.matches_shared_startup_layout(&doc));
                assert!(startup.csd_text.starts_with(prefix));
                assert!(
                    startup
                        .csd_text
                        .ends_with(stock.split_once("<CsScore>").unwrap().1)
                );
                assert_eq!(startup.graph.strips[1].level_db, -12.);
                assert_eq!(startup.graph.sends[0].destination, 1);
                assert_eq!(startup.graph.sends[0].amount, 0.375);
                assert_eq!(startup.send_token(&entry.id), Some(1024));
                let owners = startup.dynamic_owners().unwrap();
                let [saved] = owners.controls() else {
                    panic!("expected one compiled Send")
                };
                assert_eq!((&saved.owner, &saved.parameter_id), (&entry.id, parameter));
                assert_eq!(
                    (saved.token, saved.incarnation, saved.amount),
                    (1024, 1, 0.375)
                );
                let state = startup.live_state(&plan, &doc).unwrap();
                assert!(state.dynamic_preview(&entry.id, parameter, 0.5));
                let level = doc.mixer_control_parameter_id(&sub.id, None).unwrap();
                assert!(state.manual_preview(&sub.id, level, -3.).is_ok());
                assert!(!state.dynamic_preview(&sub.id, level, -3.));
                let mut changed = doc.clone();
                mix(&mut changed, MixerEdit::AddSubchannel {});
                let destination = changed.mixer_snapshot().channels[2].id.clone();
                mix(
                    &mut changed,
                    MixerEdit::AddSend {
                        channel: source.id.clone(),
                        tap: MixerTap::Pre,
                        destination,
                    },
                );
                let next = changed
                    .live_mixer_routing_update(&startup)
                    .unwrap()
                    .resolve_dynamic(&owners, 8, 8)
                    .unwrap();
                assert_eq!(next.controls().len(), 3);
                assert!(next.controls().contains(saved));
                assert!(
                    next.controls()
                        .iter()
                        .filter(|t| *t != saved)
                        .all(|t| t.incarnation > 1)
                );
            }
            assert_eq!(&plan.playback.csd_text, stock);
            assert_eq!(
                plan.playback.mixer_gate_bindings.as_ref().unwrap().gates,
                score.startup.mixer_gate_bindings.as_ref().unwrap().gates
            );
            if metering {
                let mut wrong = plan.clone();
                wrong.playback.meter_binding_map = None;
                assert!(doc.prepare_shared_mixer_routing(&score, &wrong).is_err());
            }
            assert_eq!(plan.playback.meter_binding_map.is_some(), metering);
            let mut changed = plan.clone();
            changed
                .controls
                .iter_mut()
                .find(|c| c.parameter_id == *parameter)
                .unwrap()
                .value = 0.625;
            assert!(doc.prepare_shared_mixer_routing(&score, &changed).is_err());
        }
    }
}

#[test]
fn saved_pre_and_post_send_companions_match_stock_gates_by_identity() {
    for (tap, name) in [(MixerTap::Pre, "pre"), (MixerTap::Post, "post")] {
        let saved = saved_send(tap);
        let [source, sub, _] = saved.mixer_snapshot().channels.try_into().unwrap();
        let entry = source.pre.iter().chain(&source.post).next().unwrap();
        let send_key = format!("send:{}", entry.send.as_ref().unwrap().parameter_id);
        // Send, source output, Subchannel output, Master output.
        for (case, edit, expected) in [
            (
                "source muted",
                MixerEdit::SetChannelGates {
                    target: source.id.clone(),
                    muted: Some(true),
                    solo: None,
                },
                [0, 0, 1, 1],
            ),
            (
                "Subchannel solo",
                MixerEdit::SetChannelGates {
                    target: sub.id.clone(),
                    muted: None,
                    solo: Some(true),
                },
                [1, 0, 1, 1],
            ),
            (
                "disabled Send",
                MixerEdit::SetEntryEnabled {
                    target: entry.id.clone(),
                    enabled: false,
                },
                [0, 1, 1, 1],
            ),
        ] {
            let enabled = !matches!(edit, MixerEdit::SetEntryEnabled { enabled: false, .. });
            let mut doc = saved.clone();
            mix(&mut doc, edit);
            let doc = load(&doc.project().unwrap().save_xml());
            let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
            let stock = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
            assert_eq!(stock.len(), 4);
            let initial = |key: &str| {
                stock
                    .iter()
                    .find(|gate| gate.locator.entry_identity == key)
                    .unwrap()
            };
            let send = initial(&send_key);
            assert_eq!(send.locator.chain_kind, Some(name));
            assert_eq!(send.locator.target_name.as_deref(), Some(sub.name.as_str()));
            let channels = doc.mixer_snapshot().channels;
            let output = |index: usize| {
                let id = doc
                    .mixer_control_parameter_id(&channels[index].id, None)
                    .unwrap();
                initial(&format!("output:{id}")).initial
            };
            let gates = [send.initial, output(0), output(1), output(2)];
            assert_eq!(gates, expected, "{name} {case}");
            for startup in [
                doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .unwrap(),
            ] {
                let graph = startup.graph;
                assert_eq!(graph.sends[0].enabled, enabled);
                assert_eq!(
                    [
                        graph.sends[0].gate,
                        graph.strips[0].gate,
                        graph.strips[1].gate,
                        graph.strips[2].gate
                    ],
                    gates.map(f64::from),
                    "{name} {case}"
                );
            }
        }
    }
}

#[test]
fn pending_shared_startup_matches_the_exact_send_layout_but_not_manual_amounts() {
    let mut doc = saved_send(MixerTap::Post);
    let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = source.post[0].id.clone();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: send.clone(),
            amount: 0.25,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: sub.id.clone(),
            level: -6.,
        },
    );
    assert!(startup.matches_shared_startup_layout(&doc));
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
    for edit in [
        MixerEdit::MoveEntry {
            target: send.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::SetEntryEnabled {
            target: send.clone(),
            enabled: false,
        },
        MixerEdit::SetSendDestination {
            target: send.clone(),
            destination: master.id,
        },
        MixerEdit::SetOutput {
            target: source.id.clone(),
            destination: sub.id.clone(),
        },
        MixerEdit::AddSubchannel {},
        MixerEdit::SetPanningEnabled { enabled: true },
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            destination: sub.id.clone(),
        },
    ] {
        let supported = matches!(
            edit,
            MixerEdit::MoveEntry { .. }
                | MixerEdit::SetEntryEnabled { .. }
                | MixerEdit::AddSend { .. }
                | MixerEdit::AddSubchannel {}
                | MixerEdit::SetOutput { .. }
        );
        let change = mix(&mut doc, edit);
        assert!(!startup.matches_shared_startup_layout(&doc));
        let (other, fresh) = doc.prepare_clips(false, Default::default()).unwrap();
        for prepared in [
            doc.prepare_shared_mixer_routing(&other, &fresh),
            doc.prepare_shared_cold_mixer_routing(&other, &fresh),
        ] {
            assert_eq!(prepared.is_ok(), supported);
        }
        doc.replay(&change.inverse).unwrap();
        assert!(startup.matches_shared_startup_layout(&doc));
    }
    mix(&mut doc, MixerEdit::RemoveEntry { target: send });
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: sub.id,
        },
    );
    assert!(!startup.matches_shared_startup_layout(&doc));
}

mod delay;
mod multi;
mod nested;
mod orchestra;
mod ordered;
mod outputs;
mod paired;
mod source;
mod track;

pub(super) use track::track_xml;

mod route_curves {
    mod attached;
    mod bootstrap;
    mod duplicate;

    use super::*;
    use blue_data::project::{
        AutomationEdit, DynamicMixerKind, DynamicMixerTarget, LiveControlError,
        LiveMixerRoutingOwners, LiveMixerRoutingStartup,
    };

    fn study() -> ProjectDocument {
        let xml = score_and_clips()
            .replacen(
                "<score>",
                r#"<score>
            <soundObject type="blue.soundObject.PolyObject">
                <startTime>0</startTime><subjectiveDuration>6</subjectiveDuration>
                <name>Automation</name><timeBehavior>2</timeBehavior>
                <soundLayer name="Lines"/>
            </soundObject>"#,
                1,
            )
            .replace(
                "</blueData>",
                "<renderStartTime>1</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
            );
        load(&xml)
    }

    fn edit(doc: &mut ProjectDocument, edit: AutomationEdit) -> ProjectChange {
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|layer| !layer.track)
            .unwrap()
            .id;
        doc.submit(ProjectOperation::Automation(
            doc.automation_patch(layer, edit),
        ))
        .unwrap()
        .unwrap()
    }

    fn expand(
        doc: &mut ProjectDocument,
        startup: &LiveMixerRoutingStartup,
    ) -> (DynamicMixerTarget, DynamicMixerTarget) {
        mix(doc, MixerEdit::AddSubchannel {});
        let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        mix(
            doc,
            MixerEdit::SetChannelLevel {
                target: room.id.clone(),
                level: -12.,
            },
        );
        mix(
            doc,
            MixerEdit::AddSend {
                channel: source.id,
                tap: MixerTap::Post,
                destination: room.id,
            },
        );
        let owners = doc
            .live_mixer_routing_update(startup)
            .unwrap()
            .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        let get = |kind| {
            owners
                .controls()
                .iter()
                .find(|t| t.kind == kind)
                .unwrap()
                .clone()
        };
        assert_eq!(owners.controls().len(), 2);
        (get(DynamicMixerKind::Send), get(DynamicMixerKind::Level))
    }

    fn assign(doc: &mut ProjectDocument, target: &DynamicMixerTarget) -> ProjectChange {
        edit(
            doc,
            AutomationEdit::Assign {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
                enable: true,
            },
        )
    }

    #[test]
    fn shared_project_beats_are_not_trimmed_or_converted_to_seconds() {
        let mut doc = study();
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let pass = doc.to_realtime_engine_plan().unwrap();
        let ordinary = doc.prepare_dynamic_mixer_routing(&pass).unwrap();
        let (send, level) = expand(&mut doc, &shared);
        let ordinary_owners = doc
            .live_mixer_routing_update(&ordinary)
            .unwrap()
            .resolve_dynamic(&ordinary.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        assert_eq!(score.start_beat, 1.);
        for (target, end) in [(&send, 0.), (&level, 0.)] {
            assert!(ordinary_owners.controls().contains(target));
            let before = shared.installed_controls(&plan, &doc).unwrap();
            assign(&mut doc, target);
            let hold = shared.installed_controls(&plan, &doc).unwrap();
            let constant = before
                .dynamic_automation_to(&hold, target)
                .unwrap()
                .unwrap();
            assert_eq!(constant.points, [(0., target.amount), (1., target.amount)]);
            assert!(!hold.dynamic_preview(&target.owner, &target.parameter_id, target.amount));
            let prior = ordinary.installed_controls(&pass, &doc).unwrap();
            let change = edit(
                &mut doc,
                AutomationEdit::InsertPoint {
                    owner: target.owner.clone(),
                    id: target.parameter_id.clone(),
                    index: 1,
                    time: 4.,
                    value: end,
                },
            );
            let moving = shared.installed_controls(&plan, &doc).unwrap();
            let curve = hold
                .dynamic_automation_to(&moving, target)
                .unwrap()
                .unwrap();
            assert_eq!(curve.points, [(0., target.amount), (4., end)]);
            assert_eq!(moving.enabled_dynamic_automation(target).unwrap(), curve);
            let elapsed = ordinary.installed_controls(&pass, &doc).unwrap();
            assert_eq!(
                prior
                    .dynamic_automation_to(&elapsed, target)
                    .unwrap()
                    .unwrap()
                    .points,
                [(0., target.amount * 0.75), (0.75, end)]
            );
            assert!(doc.live_mixer_routing_update(&shared).is_err());
            assert!(
                doc.live_mixer_routing_with_automation(&shared, &plan)
                    .is_err()
            );
            assert!(shared.live_state(&plan, &doc).is_err());
            let redo = doc.replay(&change.inverse).unwrap();
            let undone = shared.installed_controls(&plan, &doc).unwrap();
            assert_eq!(
                moving.dynamic_automation_to(&undone, target).unwrap(),
                Some(constant)
            );
            doc.replay(&redo.inverse).unwrap();
            let restored = shared.installed_controls(&plan, &doc).unwrap();
            assert_eq!(
                undone.dynamic_automation_to(&restored, target).unwrap(),
                Some(curve)
            );
        }
        let both = shared.installed_controls(&plan, &doc).unwrap();
        edit(
            &mut doc,
            AutomationEdit::Remove {
                owner: send.owner.clone(),
                id: send.parameter_id.clone(),
            },
        );
        let released = shared.installed_controls(&plan, &doc).unwrap();
        assert_eq!(both.dynamic_automation_to(&released, &send).unwrap(), None);
        assert!(released.dynamic_preview(&send.owner, &send.parameter_id, 0.5));
        assert!(released.enabled_dynamic_automation(&level).is_ok());
    }

    #[test]
    fn shared_parallel_send_preserves_both_automation_sites_and_project_beats_through_history() {
        let mut doc = study();
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let pass = doc.to_realtime_engine_plan().unwrap();
        let ordinary = doc.prepare_dynamic_mixer_routing(&pass).unwrap();
        let (send, level) = expand(&mut doc, &shared);
        let installed = doc
            .live_mixer_routing_update(&shared)
            .unwrap()
            .resolve_dynamic(&shared.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        let targets = [&send, &level];
        for target in targets {
            assign(&mut doc, target);
            edit(
                &mut doc,
                AutomationEdit::InsertPoint {
                    owner: target.owner.clone(),
                    id: target.parameter_id.clone(),
                    index: 1,
                    time: 4.,
                    value: 0.,
                },
            );
        }
        assert!(shared.state_with_automation(&plan, &doc).is_err());
        assert!(ordinary.shared_state_with_automation(&pass, &doc).is_err());
        assert!(
            doc.shared_live_mixer_routing_with_automation(&ordinary, &pass)
                .is_err()
        );
        let project = |doc: &ProjectDocument, previous: &LiveMixerRoutingOwners| {
            let mut proposal = doc
                .shared_live_mixer_routing_with_automation(&shared, &plan)
                .unwrap();
            let owners = proposal.resolve_dynamic(previous, 8, 8).unwrap();
            let state = shared.shared_state_with_automation(&plan, doc).unwrap();
            assert_eq!(owners.required_automation().len(), 2);
            for target in targets {
                assert!(owners.required_automation().contains(target));
                assert_eq!(
                    state.enabled_dynamic_automation(target).unwrap().points,
                    [(0., target.amount), (4., 0.)]
                );
                assert!(!state.dynamic_preview(&target.owner, &target.parameter_id, target.amount));
            }
            owners
        };
        mix(&mut doc, MixerEdit::AddSubchannel {});
        let channels = doc.mixer_snapshot().channels;
        let parallel = channels[2].id.clone();
        let addition = mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Pre,
                destination: parallel.clone(),
            },
        );
        let active = project(&doc, &installed);
        assert!(doc.live_mixer_routing_update(&shared).is_err());
        assert!(
            doc.live_mixer_routing_with_automation(&shared, &plan)
                .is_err()
        );
        assert!(shared.live_state(&plan, &doc).is_err());
        let redo = doc.replay(&addition.inverse).unwrap();
        let undone = project(&doc, &active);
        doc.replay(&redo.inverse).unwrap();
        let restored = project(&doc, &undone);
        for target in targets {
            assert!(active.retains_automation_site(&installed, target));
            assert!(undone.retains_automation_site(&active, target));
            assert!(restored.retains_automation_site(&undone, target));
        }
        let moved = mix(
            &mut doc,
            MixerEdit::SetSendDestination {
                target: send.owner.clone(),
                destination: parallel.clone(),
            },
        );
        let changed = project(&doc, &restored);
        assert!(!changed.retains_automation_site(&restored, &send));
        assert!(changed.retains_automation_site(&restored, &level));
        doc.replay(&moved.inverse).unwrap();
        mix(
            &mut doc,
            MixerEdit::SetOutput {
                target: level.owner.clone(),
                destination: parallel,
            },
        );
        let changed = project(&doc, &restored);
        assert!(!changed.retains_automation_site(&restored, &level));
        assert!(changed.retains_automation_site(&restored, &send));
    }

    #[test]
    fn shared_controls_require_a_live_eligible_owner_on_the_same_launcher_binding() {
        let mut doc = study();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let other = doc
            .prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap();
        let (send, _) = expand(&mut doc, &shared);
        let before = shared.installed_controls(&plan, &doc).unwrap();
        let unbound = plan.running_state(&doc).unwrap();
        assign(&mut doc, &send);
        let after = shared.installed_controls(&plan, &doc).unwrap();
        let foreign = other.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            before.dynamic_automation_to(&foreign, &send),
            Err(LiveControlError::StaleDocument)
        );
        assert!(unbound.dynamic_automation_to(&after, &send).is_err());
        for wrong in [
            DynamicMixerTarget {
                kind: DynamicMixerKind::Pan,
                ..send.clone()
            },
            DynamicMixerTarget {
                incarnation: 1,
                ..send.clone()
            },
            DynamicMixerTarget {
                amount: 0.375,
                ..send.clone()
            },
            DynamicMixerTarget {
                owner: "other".into(),
                ..send.clone()
            },
        ] {
            assert!(before.dynamic_automation_to(&after, &wrong).is_err());
        }
        let mut incompatible = doc.clone();
        mix(
            &mut incompatible,
            MixerEdit::SetPanningEnabled { enabled: true },
        );
        mix(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: send.owner.clone(),
                enabled: false,
            },
        );
        for changed in [&incompatible, &doc] {
            let rejected = shared.installed_controls(&plan, changed).unwrap();
            assert!(before.dynamic_automation_to(&rejected, &send).is_err());
        }
    }
}

#[test]
fn held_compiled_strip_keeps_values_without_lending_a_writer_to_an_absent_owner() {
    let mut doc = saved_send(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let start = layout.live_state(&plan, &doc).unwrap();
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let id = doc
        .mixer_control_parameter_id(&room, None)
        .unwrap()
        .to_owned();
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -18.,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: room.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let removed = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    let absent = layout.installed_controls(&plan, &doc).unwrap();
    let (_, held) = start.advance_held_mixer_to(&absent, &plan).unwrap();
    assert!(held.manual_preview(&room, &id, -3.).is_err());
    let mut cut = start.manual_preview(&room, &id, -18.).unwrap();
    assert!(start.is_mixer_attenuation(&cut));
    assert!(held.is_mixer_attenuation(&cut));
    assert!(!absent.is_mixer_attenuation(&cut));
    assert!(!start.is_mixer_attenuation(&start.manual_preview(&room, &id, -3.).unwrap()));
    cut.owner.push_str("-other");
    assert!(!start.is_mixer_attenuation(&cut));
    let (_, other) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(start.advance_held_mixer_to(&absent, &other).is_err());
    doc.replay(&removed.inverse).unwrap();
    let restored = layout.installed_controls(&plan, &doc).unwrap();
    assert!(held.mixer_switches_changed(&restored));
    let (delta, advanced) = held.advance_to(&restored).unwrap();
    assert_eq!(delta.values.len(), 1);
    assert_eq!(delta.values[0].owner, room);
    assert_eq!(delta.values[0].parameter_id, id);
    assert_eq!(delta.values[0].value, -18.);
    assert!(advanced.update_to(&restored).unwrap().values.is_empty());
}

#[test]
fn shared_panning_requires_the_compiled_switch_and_empty_manual_rack() {
    for enabled in [false, true] {
        let mut doc = load(&launcher(1).replace(
            r#"panningEnabled="false""#,
            &format!(r#"panningEnabled="{enabled}""#),
        ));
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        assert_eq!(plan.playback.panner_bindings.is_some(), enabled);
        assert_eq!(plan.ordinary_pan_channels().count(), 0);
        let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        assert!(startup.matches_shared_startup_layout(&doc));
        startup.live_state(&plan, &doc).unwrap();
        if enabled {
            let mut changed = plan.clone();
            changed
                .playback
                .panner_bindings
                .as_mut()
                .unwrap()
                .channels
                .swap(0, 1);
            assert!(startup.installed_controls(&changed, &doc).is_err());
            changed.playback.panner_bindings = None;
            assert!(startup.live_state(&changed, &doc).is_err());
        }
        let toggle = mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: !enabled });
        assert!(!startup.matches_shared_startup_layout(&doc));
        assert!(startup.live_state(&plan, &doc).is_err());
        doc.replay(&toggle.inverse).unwrap();
        assert!(startup.matches_shared_startup_layout(&doc));
        mix(&mut doc, MixerEdit::AddSubchannel {});
        startup.live_state(&plan, &doc).unwrap();
        // A new pass starting with a saved Subchannel cannot borrow the
        // single native Balance writer allocated on the previous pass.
        let (next, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert_eq!(
            doc.prepare_shared_mixer_routing(&next, &plan).is_ok(),
            !enabled
        );
    }
}
