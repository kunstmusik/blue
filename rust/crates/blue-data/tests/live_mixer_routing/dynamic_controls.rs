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
