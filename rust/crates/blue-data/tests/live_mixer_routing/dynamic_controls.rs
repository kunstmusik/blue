//! Dynamic topology and the ordinary controls of one Score pass.
use super::*;
use blue_data::project::{AutomationEdit, LiveControlError};

fn study() -> ProjectDocument {
    load(
        include_str!("../../../../fixtures/live-send-study.blue"),
        "dynamic-score",
    )
}

fn dry() -> ProjectDocument {
    let mut doc = study();
    let [source, room, delay, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: source.post[0].id.clone(),
        },
    );
    for target in [delay.id, room.id] {
        mix(&mut doc, MixerEdit::RemoveSubchannel { target });
    }
    doc
}

#[test]
fn dynamic_gates_send_and_return_levels_do_not_claim_compiled_writers() {
    let mut doc = dry();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    assert!(startup.is_dynamic());
    let before = startup.live_state(&plan, &doc).unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            destination: room.id.clone(),
        },
    );
    let send = &doc.mixer_snapshot().channels[0].post[0];
    let amount = &send.send.as_ref().unwrap().parameter_id;
    let level = doc.mixer_control_parameter_id(&room.id, None).unwrap();
    let added = startup.live_state(&plan, &doc).unwrap();
    let update = before.update_to(&added).unwrap();
    assert!(update.deferred.is_none() && update.values.is_empty() && update.gates.is_none());
    assert!(added.manual_preview(&room.id, level, -7.).is_err());
    assert!(added.manual_preview(&send.id, amount, 0.4).is_err());
    assert!(added.send_preview(&send.id, amount, 0.4).is_err());
    assert!(added.dynamic_preview(&send.id, amount, 0.4));
    assert!(
        !added
            .clone()
            .told(&added)
            .dynamic_preview(&send.id, amount, 0.4)
    );
    assert!(added.dynamic_preview(&room.id, level, -7.));
    assert!(!before.dynamic_preview(&room.id, level, -7.));
    assert!(!added.dynamic_preview(&room.id, amount, 0.4));
    assert!(!added.dynamic_preview(&source.id, level, -7.));
    assert!(!added.dynamic_preview(&send.id, amount, 1.1));
    assert!(!added.dynamic_preview(&send.id, amount, f64::NAN));
    assert!(!added.dynamic_preview(&room.id, level, -97.));
    for edit in [
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -7.,
        },
        MixerEdit::SetSendAmount {
            target: send.id.clone(),
            amount: 0.4,
        },
        MixerEdit::SetEntryEnabled {
            target: send.id.clone(),
            enabled: false,
        },
        MixerEdit::SetChannelGates {
            target: room.id.clone(),
            muted: Some(true),
            solo: None,
        },
    ] {
        let mut changed = doc.clone();
        mix(&mut changed, edit);
        for state in [
            startup.live_state(&plan, &changed).unwrap(),
            startup.installed_controls(&plan, &changed).unwrap(),
        ] {
            let update = added.update_to(&state).unwrap();
            assert!(
                update.deferred.is_none() && update.values.is_empty() && update.gates.is_none(),
                "{update:?}"
            );
        }
    }
    mix(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -11.,
        },
    );
    let ordinary = startup.installed_controls(&plan, &doc).unwrap();
    let update = added.update_to(&ordinary).unwrap();
    assert!(update.deferred.is_none());
    assert_eq!(update.values.len(), 1);
    assert_eq!(update.values[0].owner, source.id);
    assert_eq!(update.values[0].value, -11.);
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: master.id,
            id: "study-gain".into(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert_eq!(
        startup.live_state(&plan, &doc).unwrap_err(),
        LiveControlError::BindingChanged
    );
    let controlled = startup.installed_controls(&plan, &doc).unwrap();
    let automation = ordinary.automation_updates_to(&controlled).unwrap();
    assert_eq!(automation.len(), 1);
    assert_eq!(automation[0].parameter_id, "study-gain");
    assert!(automation[0].owned);
}

#[test]
fn unsupported_dynamic_and_fixed_additions_still_report_waiting_controls() {
    for dynamic in [true, false] {
        let mut doc = if dynamic { dry() } else { study() };
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = if dynamic {
            doc.prepare_dynamic_mixer_routing(&plan)
        } else {
            doc.prepare_live_mixer_routing(&plan)
        }
        .unwrap();
        assert_eq!(startup.is_dynamic(), dynamic);
        let before = startup.live_state(&plan, &doc).unwrap();
        if dynamic {
            mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
        }
        let channel = source(&doc, 0);
        let destination = doc
            .mixer_channel_id_at(MixerChannelKind::Master, None)
            .unwrap();
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel,
                tap: MixerTap::Pre,
                destination,
            },
        );
        let state = startup.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            before.update_to(&state).unwrap().deferred,
            Some(LiveControlError::Unsupported)
        );
    }
}

#[test]
fn panned_dynamic_companions_keep_the_compiled_dsp_and_manual_writers() {
    use blue_data::project::{MixerPanControl, MixerPanMode};
    let mut doc = load(PROJECT, "pan");
    mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    let mut host = |_| panic!("no hosts");
    let plan = doc
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut host,
        )
        .unwrap();
    let original = &plan.playback.csd_text;
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    let fallback = doc.prepare_dynamic_mixer_fallback(&plan).unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    for text in [&startup.csd_text, &fallback.csd_text] {
        let (prelude, body) = text.split_once("\tinstr BlueMixer\t").unwrap();
        assert_eq!(
            prelude.matches("#define BLUE_MIXER_CALC_PAN_GAINS").count(),
            1
        );
        assert_eq!(body.matches("k_pan_boost_amount = pow(").count(), 1);
        for strip in 0..2 {
            for (branch, threshold) in [("if", "0.5"), ("elseif", "1.5")] {
                let condition = format!("{branch} gk_blue_pan_mode_{strip} < {threshold} then");
                assert_eq!(
                    body.lines().filter(|line| line.trim() == condition).count(),
                    1,
                    "{condition}"
                );
            }
        }
        for line in original
            .lines()
            .filter(|line| line.contains("k_pan_") || line.contains("a_pan_in_"))
        {
            assert_eq!(
                text.matches(line).count(),
                original.matches(line).count(),
                "{line}"
            );
        }
        assert_eq!(
            text.split_once("<CsScore>").unwrap().1,
            original.split_once("<CsScore>").unwrap().1
        );
    }
    let before = startup.live_state(&plan, &doc).unwrap();
    let target = source(&doc, 0);
    mix(
        &mut doc,
        MixerEdit::SetPanMode {
            target: target.clone(),
            mode: MixerPanMode::DualPan,
        },
    );
    mix(&mut doc, MixerEdit::SetPanLaw { db: -6. });
    mix(&mut doc, MixerEdit::SetPanBoost { enabled: true });
    mix(
        &mut doc,
        MixerEdit::SetPanValue {
            target: target.clone(),
            control: MixerPanControl::Left,
            value: 0.25,
        },
    );
    let state = startup.installed_controls(&plan, &doc).unwrap();
    let update = before.update_to(&state).unwrap();
    assert!(update.deferred.is_none(), "{update:?}");
    assert_eq!(update.values.len(), 4);
    for (symbol, value) in [
        ("gk_blue_pan_mode_0", 2.),
        ("gk_blue_score_pan_law", -6.),
        ("gk_blue_score_pan_boost", 1.),
    ] {
        assert!(
            update
                .values
                .iter()
                .any(|v| v.channel == symbol && v.value == value)
        );
    }
    assert!(
        update
            .values
            .iter()
            .any(|v| v.owner == target && v.value == 0.25)
    );
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().graph(),
        &startup.graph
    );
    mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: false });
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(doc.live_mixer_routing_gates(&startup).is_ok());
}

#[test]
fn panned_dynamic_new_returns_refuse_uncompiled_modes() {
    use blue_data::project::MixerPanMode;
    let mut doc = load(PROJECT, "pan");
    mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let channel = source(&doc, 0);
    for tap in [MixerTap::Pre, MixerTap::Post] {
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: channel.clone(),
                tap,
                destination: room.clone(),
            },
        );
    }
    let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
    candidate
        .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
        .unwrap();
    assert_eq!(candidate.graph().sends.len(), 2);
    let expanded = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_dynamic_mixer_fallback(&expanded).is_err());
    assert!(doc.prepare_dynamic_mixer_routing(&expanded).is_err());
    for edit in [
        MixerEdit::SetPanMode {
            target: room.clone(),
            mode: MixerPanMode::StereoPan,
        },
        MixerEdit::SetPanMode {
            target: room.clone(),
            mode: MixerPanMode::DualPan,
        },
    ] {
        let change = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        assert!(startup.installed_controls(&plan, &doc).is_ok());
        doc.replay(&change.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&startup).is_ok());
    }
}

#[test]
fn fresh_balance_and_level_share_a_slot_but_not_a_writer() {
    use blue_data::project::{DynamicMixerKind, MixerPanControl};
    let mut doc = load(PROJECT, "balance");
    mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let fresh = startup
        .csd_text
        .split_once("aBlueReturn_0 blueMixerRouteRead")
        .unwrap()
        .1;
    let (taps, panned) = fresh
        .split_once("aBlueReturn_0 *= min(1, 2 * (1 - kBlueRoutePan))")
        .unwrap();
    assert_eq!(taps.matches("blueMixerRouteSend").count(), 2);
    assert!(
        panned
            .find("aBlueReturn_1 *= min(1, 2 * kBlueRoutePan)")
            .unwrap()
            < panned.find("aBlueReturn_0 *= kBlueRouteGate").unwrap()
    );
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let pan = doc
        .mixer_control_parameter_id(&room, Some(MixerPanControl::Position))
        .unwrap()
        .to_owned();
    let level = doc
        .mixer_control_parameter_id(&room, None)
        .unwrap()
        .to_owned();
    let width = doc
        .mixer_control_parameter_id(&room, Some(MixerPanControl::Width))
        .unwrap();
    assert_ne!(pan, level);
    let initial = startup.live_state(&plan, &doc).unwrap();
    assert!(initial.dynamic_preview(&room, &level, -7.));
    assert!(!initial.dynamic_preview(&room, width, 0.5));
    assert!(!initial.dynamic_preview(&source(&doc, 0), &pan, 0.5));
    for value in [-7., -0.001, 1.001, f64::INFINITY, f64::NAN] {
        assert!(!initial.dynamic_preview(&room, &pan, value));
    }
    let mut owners = startup.dynamic_owners().unwrap();
    assert!(owners.controls().is_empty());
    for value in [0.5, 0., 1., 0.25] {
        if value != 0.5 {
            mix(
                &mut doc,
                MixerEdit::SetPanValue {
                    target: room.clone(),
                    control: MixerPanControl::Position,
                    value,
                },
            );
        }
        let state = startup.installed_controls(&plan, &doc).unwrap();
        assert!(state.dynamic_preview(&room, &pan, value));
        assert!(state.manual_preview(&room, &pan, value).is_err());
        let update = initial.update_to(&state).unwrap();
        assert!(
            update.deferred.is_none() && update.values.is_empty(),
            "{update:?}"
        );
        let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
        owners = candidate.resolve_dynamic(&owners, 8, 8).unwrap();
        let graph = candidate.graph();
        assert!(graph.valid_dynamic_layout());
        assert_eq!(graph.strips[1].pan, value);
        assert_eq!(owners.controls().len(), 2);
        for target in owners.controls() {
            assert_eq!(target.owner, room);
            assert_eq!(target.token, graph.strips[1].slot);
            assert_eq!(target.incarnation, graph.strips[1].incarnation);
            let (id, expected) = match target.kind {
                DynamicMixerKind::Pan => (&pan, value),
                DynamicMixerKind::Level => (&level, graph.strips[1].level_db),
                DynamicMixerKind::Send => unreachable!(),
            };
            assert_eq!(&target.parameter_id, id);
            assert_eq!(target.amount, expected);
        }
        assert_ne!(owners.controls()[0].kind, owners.controls()[1].kind);
    }
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    let retired = doc
        .live_mixer_routing_update(&startup)
        .unwrap()
        .resolve_dynamic(&owners, 8, 8)
        .unwrap();
    assert!(retired.controls().is_empty());
    doc.replay(&removal.inverse).unwrap();
    let restored = doc
        .live_mixer_routing_update(&startup)
        .unwrap()
        .resolve_dynamic(&retired, 8, 8)
        .unwrap();
    let revived = restored
        .controls()
        .iter()
        .find(|t| t.kind == DynamicMixerKind::Pan)
        .unwrap();
    assert_eq!(revived.parameter_id, pan);
    assert_eq!(revived.amount, 0.25);
    assert_ne!(revived.incarnation, owners.controls()[0].incarnation);
}

#[test]
fn switching_back_to_a_routed_balance_is_not_deferred() {
    use blue_data::project::{MixerPanControl, MixerPanMode};
    for mode in [MixerPanMode::StereoPan, MixerPanMode::DualPan] {
        let mut doc = load(PROJECT, "restore balance");
        mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
        mix(&mut doc, MixerEdit::AddSubchannel {});
        let room = doc.mixer_snapshot().channels[1].id.clone();
        let installed = startup.installed_controls(&plan, &doc).unwrap();
        mix(
            &mut doc,
            MixerEdit::SetPanMode {
                target: room.clone(),
                mode,
            },
        );
        for (control, value) in [
            (MixerPanControl::Width, 0.4),
            (MixerPanControl::Left, 0.2),
            (MixerPanControl::Right, 0.8),
        ] {
            mix(
                &mut doc,
                MixerEdit::SetPanValue {
                    target: room.clone(),
                    control,
                    value,
                },
            );
        }
        mix(
            &mut doc,
            MixerEdit::SetPanValue {
                target: room.clone(),
                control: MixerPanControl::Position,
                value: 0.25,
            },
        );
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        let waiting = startup.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            installed.update_to(&waiting).unwrap().deferred,
            Some(LiveControlError::Unsupported)
        );
        let balance = mix(
            &mut doc,
            MixerEdit::SetPanMode {
                target: room.clone(),
                mode: MixerPanMode::Balance,
            },
        );
        let qualified = startup.installed_controls(&plan, &doc).unwrap();
        let update = waiting.update_to(&qualified).unwrap();
        assert_eq!(update.deferred, None);
        assert!(update.values.is_empty());
        let next = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(next.graph().strips[1].pan, 0.25);
        let undo = doc.replay(&balance.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(
            doc.live_mixer_routing_update(&startup).unwrap().graph(),
            next.graph()
        );
        let saved = load(&doc.project().unwrap().checked_save_xml().unwrap(), "saved");
        for project in [&doc, &saved] {
            let strip = &project.mixer_snapshot().channels[1];
            assert_eq!(strip.pan_mode, MixerPanMode::Balance);
            assert_eq!(
                [
                    strip.pan,
                    strip.pan_width,
                    strip.dual_pan_left,
                    strip.dual_pan_right
                ],
                [0.25, 0.4, 0.2, 0.8]
            );
        }
        let channel = source(&doc, 0);
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel,
                tap: MixerTap::Post,
                destination: room.clone(),
            },
        );
        let mut proposal = doc.live_mixer_routing_update(&startup).unwrap();
        let owners = proposal
            .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        assert_eq!(proposal.graph().sends.len(), 1);
        assert_eq!(
            owners
                .controls()
                .iter()
                .filter(|target| target.owner == room)
                .count(),
            2
        );
    }
}

#[test]
fn dormant_return_pan_values_have_no_route_write_preview_or_automation_exception() {
    use blue_data::project::MixerPanControl;
    let mut doc = load(PROJECT, "inactive pan controls");
    mix(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let first = startup.live_state(&plan, &doc).unwrap();
    let original = doc.live_mixer_routing_update(&startup).unwrap();
    let position = doc
        .mixer_control_parameter_id(&room, Some(MixerPanControl::Position))
        .unwrap()
        .to_owned();
    for (control, value) in [
        (MixerPanControl::Width, 0.25),
        (MixerPanControl::Left, 0.3),
        (MixerPanControl::Right, 0.7),
    ] {
        mix(
            &mut doc,
            MixerEdit::SetPanValue {
                target: room.clone(),
                control,
                value,
            },
        );
        let id = doc
            .mixer_control_parameter_id(&room, Some(control))
            .unwrap();
        let active = startup.live_state(&plan, &doc).unwrap();
        let update = first.update_to(&active).unwrap();
        assert!(
            update.values.is_empty() && update.deferred.is_none() && update.gates.is_none(),
            "{update:?}"
        );
        assert!(active.dynamic_preview(&room, &position, 0.4));
        assert!(!active.dynamic_preview(&room, id, value));
        assert!(active.manual_preview(&room, id, value).is_err());
        let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(candidate.graph(), original.graph());
        let owners = candidate
            .resolve_dynamic(&startup.dynamic_owners().unwrap(), 8, 8)
            .unwrap();
        assert!(
            owners
                .controls()
                .iter()
                .all(|binding| binding.parameter_id != id)
        );
    }
    let id = doc
        .mixer_control_parameter_id(&room, Some(MixerPanControl::Width))
        .unwrap()
        .to_owned();
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: room.clone(),
            id,
            enable: true,
        },
    );
    let assigned = doc
        .submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(
        !startup
            .installed_controls(&plan, &doc)
            .unwrap()
            .dynamic_preview(&room, &position, 0.4)
    );
    doc.replay(&assigned.inverse).unwrap();
    assert!(
        startup
            .live_state(&plan, &doc)
            .unwrap()
            .dynamic_preview(&room, &position, 0.4)
    );
}

mod edges;
