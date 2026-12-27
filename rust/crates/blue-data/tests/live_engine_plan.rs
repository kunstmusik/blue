use blue_data::project::{
    ArrangementEdit, BsbEdit, CsdOptions, EffectEdit, EnginePlan, HostReply, HostRequest,
    LayerEdit, LiveControlError, LiveEdit, MixerChannelKind, MixerEdit, MixerPanControl, MixerTap,
    ProjectChange, ProjectDocument, ProjectOperation,
};
use std::collections::HashMap;

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let result = document.load_xml(xml, "live.blue", id);
    assert!(result.ok, "{result:?}");
    document
}

fn mixer(document: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    document
        .submit(ProjectOperation::Mixer(document.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn score(plan: &EnginePlan) -> &str {
    plan.playback.csd_text.split_once("<CsScore>\n").unwrap().1
}

#[test]
fn resolves_channel_volume_pan_and_send_and_undo_against_the_same_bindings() {
    let mut document = load(STUDY, "project");
    let source = document
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let bus = document
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    mixer(
        &mut document,
        MixerEdit::SetPanningEnabled { enabled: true },
    );
    mixer(
        &mut document,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Pre,
            destination: bus,
        },
    );
    let send = document.mixer_snapshot().channels[0].pre[0].clone();
    let send_id = send.send.unwrap().parameter_id;
    let plan = document.to_realtime_engine_plan().unwrap();
    for (edit, name, owner, value) in [
        (
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -9.0,
            },
            "Volume",
            source.clone(),
            -9.0,
        ),
        (
            MixerEdit::SetPanValue {
                target: source.clone(),
                control: MixerPanControl::Position,
                value: 0.75,
            },
            "Pan",
            source,
            0.75,
        ),
        (
            MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount: 0.3,
            },
            "Send: Bus",
            send.id,
            0.3,
        ),
    ] {
        let p = document
            .automation_snapshot()
            .parameters
            .into_iter()
            .find(|p| p.owner == owner && (p.name == name || p.id == send_id))
            .unwrap();
        let before = plan.live_state(&document).unwrap();
        let preview = before.manual_preview(&p.owner, &p.id, value).unwrap();
        let kind = if matches!(edit, MixerEdit::SetSendAmount { .. }) {
            LiveEdit::MixerSendAmount
        } else {
            LiveEdit::Manual
        };
        let change = mixer(&mut document, edit);
        assert_eq!(change.inverse.live_edit(), Some(kind));
        let after = plan.live_state(&document).unwrap();
        let changes = before.update_to(&after).unwrap();
        assert!(changes.gates.is_none());
        assert_eq!(changes.values.len(), 1);
        let changed = &changes.values[0];
        assert_eq!(changed.parameter_id, p.id);
        assert_eq!(changed.channel, preview.channel);
        assert_eq!(changed.value, value);
        let undo = document.replay(&change.inverse).unwrap();
        assert_eq!(undo.inverse.live_edit(), Some(kind));
        let restored = plan.live_state(&document).unwrap();
        assert_eq!(
            after.update_to(&restored).unwrap().values[0].value,
            p.manual.unwrap_or(p.fixed)
        );
        let redo = document.replay(&undo.inverse).unwrap();
        assert_eq!(redo.inverse.live_edit(), Some(kind));
        assert_eq!(
            restored
                .update_to(&plan.live_state(&document).unwrap())
                .unwrap()
                .values[0]
                .value,
            value
        );
    }
}

#[test]
fn same_name_effects_resolve_independent_owner_and_parameter_ids() {
    let mut document = load(STUDY, "project");
    let mixer_state = document.mixer_snapshot();
    let master = mixer_state.channels.last().unwrap();
    assert_eq!(master.pre[0].name, master.post[0].name);
    let pre = master.pre[0].id.clone();
    let post = master.post[0].id.clone();
    let plan = document.to_realtime_engine_plan().unwrap();
    let edit = BsbEdit::SetValue {
        widget: "pre-knob".into(),
        value: 0.5,
    };
    assert_eq!(
        document
            .effect_snapshot(&pre)
            .unwrap()
            .interface
            .numeric_parameter_ids(&edit),
        Some(vec!["master-pre-gain"])
    );
    let before = plan.live_state(&document).unwrap();
    assert_eq!(
        before
            .manual_preview(&post, "master-pre-gain", 0.5)
            .unwrap_err(),
        LiveControlError::Unsupported
    );
    assert_eq!(
        before
            .manual_preview(&pre, "master-pre-gain", 2.0)
            .unwrap_err(),
        LiveControlError::InvalidValue
    );
    let change = mixer(
        &mut document,
        MixerEdit::EditEffect {
            target: pre.clone(),
            edits: vec![EffectEdit::Widget { edit }],
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    let update = before
        .update_to(&plan.live_state(&document).unwrap())
        .unwrap();
    assert_eq!(update.values.len(), 1);
    assert_eq!(update.values[0].owner, pre);
    assert_eq!(update.values[0].parameter_id, "master-pre-gain");
    assert_eq!(update.values[0].value, 0.5);
    let untouched = plan.controls.iter().find(|p| p.owner == post).unwrap();
    assert_ne!(untouched.channel, update.values[0].channel);
    let repeat = plan.restage(&update.values, None).unwrap();
    assert_eq!(
        repeat
            .controls
            .iter()
            .find(|p| p.owner == post)
            .unwrap()
            .value,
        untouched.value
    );
    assert_eq!(
        repeat.playback.csd_text,
        document
            .to_realtime_engine_plan()
            .unwrap()
            .playback
            .csd_text
    );
    assert_eq!(score(&repeat), score(&plan));

    let before = plan.live_state(&document).unwrap();
    let snapshot = document.effect_snapshot(&pre).unwrap();
    let mixed = mixer(
        &mut document,
        MixerEdit::EditEffect {
            target: pre.clone(),
            edits: vec![
                EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "pre-knob".into(),
                        value: 0.6,
                    },
                },
                EffectEdit::Definition {
                    name: snapshot.name,
                    inputs: snapshot.inputs,
                    outputs: snapshot.outputs,
                    modern: snapshot.modern,
                    code: snapshot.code,
                    comments: "edited".into(),
                },
            ],
        },
    );
    assert_eq!(mixed.inverse.live_edit(), Some(LiveEdit::Compiled));
    assert_eq!(
        document.replay(&mixed.inverse).unwrap().inverse.live_edit(),
        Some(LiveEdit::Compiled)
    );
    assert_eq!(
        before
            .manual_preview(&pre, "master-pre-gain", 0.6)
            .unwrap()
            .value,
        0.6
    );
}

#[test]
fn refuses_bypassed_automated_and_retired_bindings() {
    let locked = GAIN
        .replace("automationEnabled=\"false\"", "automationEnabled=\"true\"")
        .replace(
            "<linePoint x=\"2\" y=\"-6\"/>\n          <linePoint x=\"4\" y=\"-18\"/><linePoint x=\"6\" y=\"-18\"/>",
            "",
        );
    let mut document = load(&locked, "locked");
    let plan = document.to_realtime_engine_plan().unwrap();
    let binding = plan
        .controls
        .iter()
        .find(|p| p.parameter_id == "study-gain")
        .unwrap();
    assert!(binding.manual_locked);
    assert!(binding.automation.is_none());
    assert_eq!(
        plan.manual_preview(&document, &binding.owner, &binding.parameter_id, -18.0)
            .unwrap_err(),
        LiveControlError::Automated
    );
    assert!(!document.load_xml("<", "broken", "replacement").ok);
    assert_eq!(
        plan.live_state(&document).unwrap_err(),
        LiveControlError::StaleDocument
    );
    assert_eq!(
        plan.live_state(&load(&locked, "new")).unwrap_err(),
        LiveControlError::StaleDocument
    );

    let bypassed = STUDY.replacen(
        "<enabled>true</enabled>\n          <numIns>",
        "<enabled>false</enabled>\n          <numIns>",
        1,
    );
    let doc = load(&bypassed, "effects");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let binding = plan
        .controls
        .iter()
        .find(|p| p.parameter_id == "master-pre-gain")
        .unwrap();
    assert_eq!(
        plan.manual_preview(&doc, &binding.owner, &binding.parameter_id, 0.5)
            .unwrap_err(),
        LiveControlError::Unsupported
    );
}

#[test]
fn reseeds_both_gate_banks_and_smoothed_state_with_the_host_prepared_score() {
    let authored = GAIN
        .replace("GenericScore\"", "PythonObject\"")
        .replace("<score>i1 0 6</score>", "<pythonCode>run</pythonCode>");
    let mut document = load(&authored, "host");
    let mut requests = 0;
    let plan = document
        .compile_playback_with_host(
            true,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut |request| {
                assert!(matches!(request, HostRequest::Script { .. }));
                requests += 1;
                Ok(HostReply::Text {
                    text: "i1 0 6".into(),
                })
            },
        )
        .unwrap();
    let target = document
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let before = plan.live_state(&document).unwrap();
    mixer(
        &mut document,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -15.0,
        },
    );
    let after = plan.live_state(&document).unwrap();
    let confirmed = before.update_to(&after).unwrap();
    mixer(
        &mut document,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -30.0,
        },
    );
    let deferred = plan.live_state(&document).unwrap();
    let change = mixer(
        &mut document,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Gates));
    let muted = plan.live_state(&document).unwrap();
    let update = deferred.update_to(&muted).unwrap();
    assert!(update.values.is_empty());
    assert_eq!(update.gates.as_deref(), Some([1, 0].as_slice()));
    let next = plan
        .restage(&confirmed.values, update.gates.as_deref())
        .unwrap();
    assert_eq!(requests, 1);
    assert_eq!(next.revision, plan.revision);
    assert_eq!(
        next.playback.meter_binding_map,
        plan.playback.meter_binding_map
    );
    assert_eq!(score(&next), score(&plan));
    assert_eq!(
        next.controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap()
            .value,
        -15.0
    );
    assert!(
        next.playback
            .csd_text
            .contains("gk_blue_mixgate_1_0 init 0\n")
    );
    assert!(
        next.playback
            .csd_text
            .contains("gk_blue_mixgate_1_1 init 0\n")
    );
    assert!(next.playback.csd_text.contains("kMixGateState_1 init 0\n"));
    assert_eq!(
        next.playback.mixer_gate_bindings.as_ref().unwrap().gates[1].initial,
        0
    );

    let undo = document.replay(&change.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Gates));
    let restored = muted
        .update_to(&plan.live_state(&document).unwrap())
        .unwrap();
    assert_eq!(restored.gates, Some(vec![1, 1]));
}

#[test]
fn distinguishes_linked_audio_gate_changes_from_event_and_routing_changes() {
    let audio = include_str!("../../../fixtures/mixer-track-audio.blue");
    let mut document = load(audio, "project");
    let layer = document
        .score_layer_targets()
        .into_iter()
        .find(|l| l.mute_solo_authority == blue_data::project::LayerMuteSoloAuthority::Audio)
        .unwrap();
    let patch = document.layer_patch(
        layer.id,
        LayerEdit::SetMuted {
            muted: !layer.muted,
        },
    );
    let change = document
        .submit(ProjectOperation::Layer(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Gates));
    assert_eq!(
        document
            .replay(&change.inverse)
            .unwrap()
            .inverse
            .live_edit(),
        Some(LiveEdit::Gates)
    );

    let mut document = load(STUDY, "event");
    let plan = document.to_realtime_engine_plan().unwrap();
    let layer = document.score_layer_targets().remove(0);
    let patch = document.layer_patch(layer.id, LayerEdit::SetMuted { muted: true });
    let change = document
        .submit(ProjectOperation::Layer(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    let change = mixer(&mut document, MixerEdit::AddSubchannel {});
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    assert_eq!(
        plan.live_state(&document).unwrap_err(),
        LiveControlError::BindingChanged
    );
}

#[test]
fn instrument_binding_and_preset_recall_require_every_changed_value_to_be_bound() {
    let xml = include_str!("../../../fixtures/bsb-controls.blue");
    let numeric_only = xml.replace(
        "<setting name=\"wave\">id:square</setting>
              <setting name=\"pad\">ver2:0.75:0.25</setting>
              <setting name=\"partials\">0.75:0.25</setting>",
        "",
    );
    for (xml, compatible) in [(numeric_only.as_str(), true), (xml, false)] {
        let mut document = load(xml, "instrument");
        let plan = document.to_realtime_engine_plan().unwrap();
        let gain = plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "gain-id")
            .unwrap();
        let edit = BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.4,
        };
        let interface = document.bsb_interface(&gain.owner).unwrap();
        assert_eq!(
            interface.numeric_parameter_ids(&edit),
            Some(vec!["gain-id"])
        );
        let before = plan.live_state(&document).unwrap();
        let patch = document.arrangement_patch(ArrangementEdit::Bsb {
            target: gain.owner.clone(),
            edit: BsbEdit::Recall {
                preset: "loud".into(),
            },
        });
        let change = document
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        let classification = Some(if compatible {
            LiveEdit::Manual
        } else {
            LiveEdit::Compiled
        });
        assert_eq!(change.inverse.live_edit(), classification);
        if compatible {
            let after = plan.live_state(&document).unwrap();
            let update = before.update_to(&after).unwrap();
            assert_eq!(update.values.len(), 1);
            assert_eq!(update.values[0].channel, gain.channel);
            assert_eq!(update.values[0].value, 0.5);
            let another_compile = load(xml, "instrument").to_realtime_engine_plan().unwrap();
            assert_eq!(
                another_compile.restage(&update.values, None).unwrap_err(),
                LiveControlError::BindingChanged
            );
        }
        assert_eq!(
            document
                .replay(&change.inverse)
                .unwrap()
                .inverse
                .live_edit(),
            classification
        );
    }
}

#[test]
fn disabling_an_instrument_retires_its_bindings() {
    let xml = include_str!("../../../fixtures/bsb-controls.blue");
    let document = load(xml, "instrument");
    let plan = document.to_realtime_engine_plan().unwrap();
    let binding = plan
        .controls
        .iter()
        .find(|p| p.policy == blue_data::project::EngineControlPolicy::Continuous)
        .unwrap();
    let mut changed = document.clone();
    let patch = changed.arrangement_patch(ArrangementEdit::SetEnabled {
        target: binding.owner.clone(),
        enabled: false,
    });
    let result = changed
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert_eq!(result.inverse.live_edit(), Some(LiveEdit::Compiled));
    assert_eq!(
        plan.live_state(&changed).unwrap_err(),
        LiveControlError::BindingChanged
    );
}

#[test]
fn every_compiled_channel_takes_writes_whatever_reads_it() {
    let original = "aout1 = ain1 * &lt;gain&gt;
aout2 = ain2 * &lt;gain&gt;";
    for code in [
        "kCached init 0
if timeinstk() == 1 then
kCached = &lt;gain&gt;
endif
aout1 = ain1 * kCached
aout2 = ain2",
        "#ifdef NEVER
aout1 = ain1 * &lt;gain&gt;
#else
aout1 = ain1
#end
aout2 = ain2",
        "&lt;gain&gt; = 0.5
aout1 = ain1
aout2 = ain2",
        "iGain = i(&lt;gain&gt;)
aout1 = ain1 * iGain
aout2 = ain2",
        "kGain init &lt;gain&gt;
aout1 = ain1 * kGain
aout2 = ain2",
        "aout1 = ain1 * &lt;gain&gt;
aout1 = ain1
aout2 = ain2",
        "; aout1 = ain1 * &lt;gain&gt;
aout1 = ain1
aout2 = ain2",
    ] {
        let xml = STUDY.replacen(original, code, 1);
        assert_ne!(xml, STUDY);
        let mut document = load(&xml, "effect-shape");
        let plan = document.to_realtime_engine_plan().unwrap();
        let before = plan.live_state(&document).unwrap();
        let pre = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "master-pre-gain")
            .unwrap();
        let post = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "master-post-gain")
            .unwrap();
        assert!(
            before
                .manual_preview(&pre.owner, &pre.parameter_id, 0.5)
                .is_ok(),
            "{code}"
        );
        assert!(
            before
                .manual_preview(&post.owner, &post.parameter_id, 0.5)
                .is_ok()
        );
        mixer(
            &mut document,
            MixerEdit::EditEffect {
                target: pre.owner.clone(),
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "pre-knob".into(),
                        value: 0.5,
                    },
                }],
            },
        );
        let update = before
            .update_to(&plan.live_state(&document).unwrap())
            .unwrap();
        assert_eq!(update.values.len(), 1, "{code}");
        assert_eq!(update.values[0].channel, pre.channel, "{code}");
        assert_eq!(update.deferred, None, "{code}");
    }

    let instrument = include_str!("../../../fixtures/bsb-controls.blue");
    let original = "aTone poscil 0.16 * &lt;gain&gt;, 440
outs aTone, aTone";
    for code in [
        "aTone poscil 0.16 * i(&lt;gain&gt;), 440
outs aTone, aTone",
        "aTone poscil 0.16 * &lt;gain&gt;, 440
aOther poscil 0.16, 440
outs aOther, aOther",
        "if timeinstk() == 1 then
aTone poscil 0.16 * &lt;gain&gt;, 440
endif
outs aTone, aTone",
        "#ifdef NEVER
aTone poscil 0.16 * &lt;gain&gt;, 440
outs aTone, aTone
#end",
        "kCut = 200 + 4000 * &lt;gain&gt;
kSmooth port kCut, 0.01
aSaw vco2 0.2, 220
aTone moogladder aSaw, kSmooth, 0.2
outs aTone, aTone",
        "aTone poscil 0.16, 440
outs aTone, aTone",
    ] {
        let xml = instrument.replacen(original, code, 1);
        assert_ne!(xml, instrument);
        let document = load(&xml, "instrument-shape");
        let plan = document.to_realtime_engine_plan().unwrap();
        let gain = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "gain-id")
            .unwrap();
        assert!(
            plan.manual_preview(&document, &gain.owner, &gain.parameter_id, 0.5)
                .is_ok(),
            "{code}"
        );
    }

    // Project-wide code and always-on code do not narrow the rule either.
    for added in [
        "<globalOrc>giShared init 1</globalOrc>",
        "<globalSco>f 99 0 16 10 1</globalSco>",
        "<alwaysOnInstrumentText>kSeen = 1</alwaysOnInstrumentText>",
    ] {
        let xml = instrument.replacen("</instrumentText>", &format!("</instrumentText>{added}"), 1);
        assert_ne!(xml, instrument);
        let document = load(&xml, "instrument-globals");
        let plan = document.to_realtime_engine_plan().unwrap();
        let gain = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "gain-id")
            .unwrap();
        assert!(
            plan.manual_preview(&document, &gain.owner, &gain.parameter_id, 0.5)
                .is_ok(),
            "{added}"
        );
    }
}
