use super::*;
use crate::project::{ArrangementEdit, EffectEdit, MixerChannelKind, MixerEdit, ProjectOperation};

fn fixture() -> (ProjectDocument, EnginePlan, LiveMixerRoutingStartup) {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/automation-gain.blue");
    let xml = xml.replace("<channel>\n      <name>Master</name>",
        r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel></channel></channelList><channel><name>Master</name>"#);
    assert!(doc.load_xml(&xml, "test.blue", "projection").ok);
    let add = doc.arrangement_patch(ArrangementEdit::Add {});
    doc.submit(ProjectOperation::Arrangement(add))
        .unwrap()
        .unwrap();
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let bus = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source,
            tap: MixerTap::Post,
            destination: bus,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    (doc, plan, startup)
}

fn edit(doc: &mut ProjectDocument, edit: MixerEdit) {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap();
}

fn mute_and_disable(doc: &mut ProjectDocument, muted: bool) {
    let target = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    edit(
        doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(muted),
            solo: None,
        },
    );
    let send = doc.mixer_snapshot().channels[0].post[0].id.clone();
    edit(
        doc,
        MixerEdit::SetEntryEnabled {
            target: send,
            enabled: !muted,
        },
    );
}

fn poison<T>(lock: &Mutex<T>) {
    assert!(
        std::panic::catch_unwind(|| {
            let _guard = lock.lock().unwrap();
            panic!("simulated interrupted projection");
        })
        .is_err()
    );
}

#[test]
fn an_unavailable_owner_shape_rack_or_gate_retires_only_that_plan() {
    for fault in ["owner", "shape", "rack", "gate"] {
        let (mut doc, plan, startup) = fixture();
        let clone = plan.clone();
        let original = doc.clone();
        mute_and_disable(&mut doc, true);
        let before = (
            doc.project().unwrap().save_xml(),
            doc.revision,
            doc.history_state.clone(),
        );
        match fault {
            "owner" => poison(&plan.routed),
            "shape" => poison(&startup.strips.shape),
            "rack" => poison(&startup.strips.rack),
            _ => poison(startup.gates.as_ref().unwrap()),
        }
        assert_eq!(
            clone.running_state(&doc).unwrap_err(),
            LiveControlError::StateUnavailable
        );
        assert_eq!(
            startup.installed_controls(&clone, &doc).unwrap_err(),
            LiveControlError::StateUnavailable
        );
        assert!(
            doc.live_mixer_routing_update(&startup)
                .unwrap_err()
                .is_live_state_unavailable()
        );
        assert!(
            original
                .prepare_live_mixer_routing(&clone)
                .unwrap_err()
                .is_live_state_unavailable()
        );
        if fault != "shape" {
            assert_eq!(startup.strips.shape.lock().unwrap().0, plan.revision);
        }
        if fault != "gate" {
            assert!(
                startup
                    .gates
                    .as_ref()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .values
                    .is_empty()
            );
        }
        assert_eq!(
            before,
            (
                doc.project().unwrap().save_xml(),
                doc.revision,
                doc.history_state.clone()
            )
        );
        let fresh = doc.to_realtime_engine_plan().unwrap();
        let next = doc.prepare_live_mixer_routing(&fresh).unwrap();
        next.installed_controls(&fresh, &doc).unwrap();
        assert_eq!(
            doc.live_mixer_routing_candidate(&next).unwrap().strips[0].gate,
            0.0
        );
    }
}

#[test]
fn late_or_rejected_projection_cannot_release_a_departed_strip() {
    let (mut doc, plan, startup) = fixture();
    let old = doc.clone();
    mute_and_disable(&mut doc, true);
    plan.running_state(&doc).unwrap();
    let revision = doc.revision;
    plan.clone().running_state(&old).unwrap();
    mute_and_disable(&mut doc, false);
    // Corrupt the Send locator in a clone. The detached candidate
    // has already processed the changed mute and Send when validation fails.
    let mut broken = plan.clone();
    let bindings = broken.playback.mixer_gate_bindings.as_mut().unwrap();
    bindings
        .gates
        .iter_mut()
        .find(|g| g.locator.route == "send")
        .unwrap()
        .locator
        .entry_identity = "missing".into();
    assert_eq!(
        broken.running_state(&doc).unwrap_err(),
        LiveControlError::StateUnavailable
    );
    assert_eq!(startup.strips.shape.lock().unwrap().0, revision);
    let target = doc.instrument_targets()[0].id.clone();
    let remove = doc.arrangement_patch(ArrangementEdit::Remove { target });
    doc.submit(ProjectOperation::Arrangement(remove))
        .unwrap()
        .unwrap();
    plan.running_state(&doc).unwrap();
    let graph = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(graph.strips[0].gate, 0.0);
    assert!(!graph.sends[0].enabled);
    let memory = startup.gates.as_ref().unwrap().lock().unwrap();
    assert_eq!(graph.strips.len(), startup.graph.strips.len());
    assert!(
        memory
            .values
            .iter()
            .any(|(key, value)| key.starts_with("mute:") && *value)
    );
    assert!(
        memory
            .values
            .iter()
            .any(|(key, value)| key.starts_with("send:") && !value)
    );
}

#[test]
fn late_rack_candidate_cannot_replace_a_newer_chain_or_another_binding() {
    let (mut doc, plan, startup) = fixture();
    let other = doc.prepare_live_mixer_routing(&plan).unwrap();
    let old = doc.clone();
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let gain = |code: &str| MixerEdit::AddEffect {
        channel: channel.clone(),
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    };
    edit(&mut doc, gain("aout1 = 0.25 * ain1\naout2 = 0.5 * ain2"));
    let chain = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert_eq!(chain.processors.len(), 1);
    assert!(
        old.live_mixer_routing_effect_candidate(&startup)
            .unwrap()
            .processors
            .is_empty()
    );
    edit(&mut doc, gain("aout1 = sin(ain1)\naout2 = sin(ain2)"));
    assert_eq!(
        startup.live_state(&plan, &doc).unwrap_err(),
        LiveControlError::BindingChanged
    );
    startup.installed_controls(&plan, &doc).unwrap();
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&startup).unwrap(),
        chain
    );
    assert!(
        doc.live_mixer_routing_effect_candidate(&other)
            .unwrap()
            .processors
            .is_empty()
    );
}

#[test]
fn routed_preview_cannot_reopen_an_ordinary_disabled_send_after_removal() {
    let (mut doc, plan, startup) = fixture();
    let before = plan.running_state(&doc).unwrap();
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let disabled = plan.running_state(&doc).unwrap();
    let gates = before.update_to(&disabled).unwrap().gates.unwrap();
    startup.live_state(&plan, &doc).unwrap();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    let after = plan.running_state(&doc).unwrap();
    assert_eq!(before.update_to(&after).unwrap().gates, Some(gates));
}

#[test]
fn running_gate_cannot_borrow_a_sibling_output_identity() {
    let (doc, mut plan, _) = fixture();
    let bindings = plan.playback.mixer_gate_bindings.as_mut().unwrap();
    let mut outputs = bindings
        .gates
        .iter_mut()
        .filter(|gate| gate.locator.route == "output");
    let first = outputs.next().unwrap().locator.entry_identity.clone();
    outputs.next().unwrap().locator.entry_identity = first;
    assert_eq!(
        plan.running_state(&doc).unwrap_err(),
        LiveControlError::StateUnavailable
    );
}

#[test]
fn cold_dispatch_uses_the_current_bus_in_chain_order_only_on_opt_in() {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/automation-gain.blue");
    assert!(doc.load_xml(xml, "cold.blue", "cold").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let ordinary = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let csd = &cold.csd_text;
    for unchanged in [
        &ordinary.csd_text,
        &plan.playback.csd_text,
        &doc.to_disk_csd().unwrap(),
    ] {
        assert!(!unchanged.contains("blueMixerColdApply"));
    }
    assert!(super::super::uses_reserved_names(
        "opcode blueMixerColdApply, aak, aakkkk"
    ));
    assert_eq!(csd.matches(";@blue-live-mixer-site\n").count(), 4);
    assert_eq!(csd.matches("opcode blueMixerColdApply,").count(), 1);
    // One shared dispatcher and the independent Master Post rack.
    assert_eq!(
        csd.matches("perf blueMixerColdInstr").count(),
        2 * super::super::COLD_SLOTS
    );
    assert!(csd.contains("kMixCount blueMixerCount 3"));
    assert!(csd.contains("kMixEntry <= -18 && kMixEntry >= -33 then"));
    assert!(csd.contains("aMixBus_1 += (aMixWet2 - aMixBus_1) * aMixGain"));
    assert!(csd.contains("if kMixColdOk == 1 then\nkMixComplete blueMixerEnd"));
    for (bus, sites) in [
        ("ga_bluemix_0", 2),
        ("ga_bluesub_Master", 1),
        ("aBlueReturn", 2),
    ] {
        assert_eq!(
            csd.matches(&format!("blueMixerColdApply {bus}_0, {bus}_1,"))
                .count(),
            sites
        );
    }
    let taps: Vec<_> = csd
        .split("while kBlueIndex < kBlueCount do\n")
        .skip(1)
        .collect();
    assert_eq!(taps.len(), 5);
    for tap in taps {
        let (body, _) = tap.split_once("kBlueIndex += 1\nod").unwrap();
        assert!(body.contains("if kBlueToken >= 1024 then"));
        assert!(body.contains("blueMixerRouteSend kBlueToken"));
        assert!(body.contains("elseif kBlueToken != -1 then\naBlueColdL"));
        assert!(body.contains("if kBlueColdOk == 0 then\nkMixColdOk = 0"));
    }
}
