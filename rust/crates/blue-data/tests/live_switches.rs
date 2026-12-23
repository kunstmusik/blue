//! Effect and Send switches on a running pass.
use blue_data::project::{
    AutomationEdit, EffectEdit, LiveEdit, MixerEdit, MixerTap, ProjectDocument, ProjectOperation,
};

fn load() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../fixtures/live-send-study.blue");
    assert!(doc.load_xml(xml, "sends.blue", "switches").ok);
    doc
}

fn channel(doc: &ProjectDocument, name: &str) -> String {
    let channels = doc.mixer_snapshot().channels;
    channels.into_iter().find(|c| c.name == name).unwrap().id
}

fn submit(doc: &mut ProjectDocument, edit: MixerEdit) -> Option<LiveEdit> {
    let patch = doc.mixer_patch(edit);
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    change.inverse.live_edit()
}

/// An effect on the Delay return, on or off.
fn add_effect(doc: &mut ProjectDocument, code: &str, inputs: i64, enabled: bool) -> String {
    let delay = channel(doc, "Delay");
    submit(
        doc,
        MixerEdit::AddEffect {
            channel: delay.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Switched".into(),
                inputs,
                outputs: inputs,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    );
    let channels = doc.mixer_snapshot().channels;
    let target = channels.into_iter().find(|c| c.id == delay).unwrap().pre[0]
        .id
        .clone();
    if !enabled {
        switch(doc, &target, false);
    }
    target
}

fn switch(doc: &mut ProjectDocument, target: &str, enabled: bool) -> Option<LiveEdit> {
    submit(
        doc,
        MixerEdit::SetEntryEnabled {
            target: target.into(),
            enabled,
        },
    )
}

const HALF: &str = "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5";

#[test]
fn effects_and_sends_that_are_off_are_compiled_for_playback_only() {
    let mut doc = load();
    add_effect(&mut doc, HALF, 2, false);
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(plan.playback.csd_text.contains("ain1 * 0.5"));
    let gates = &plan.playback.mixer_gate_bindings.as_ref().unwrap().gates;
    let routes: Vec<_> = gates.iter().map(|g| g.locator.route).collect();
    // Both Sends of the study, one of them off, and the effect.
    assert_eq!(routes.iter().filter(|r| **r == "send").count(), 2);
    assert_eq!(routes.last(), Some(&"effect"));
    assert_eq!(gates.last().unwrap().initial, 0);

    for plain in [
        doc.to_csd().unwrap(),
        doc.to_disk_csd().unwrap(),
        doc.to_realtime_playback_csd().unwrap().csd_text,
    ] {
        assert!(!plain.contains("ain1 * 0.5"));
    }
}

#[test]
fn switching_writes_one_gate_both_ways_with_undo() {
    for start in [true, false] {
        let mut doc = load();
        let effect = add_effect(&mut doc, HALF, 2, start);
        let room = channel(&doc, "Room");
        let channels = doc.mixer_snapshot().channels;
        let send = channels.into_iter().find(|c| c.id == room).unwrap().post[0]
            .id
            .clone();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let mut state = plan.live_state(&doc).unwrap();
        for (target, initial) in [(effect, start), (send, false)] {
            for enabled in [!initial, initial] {
                let edit = switch(&mut doc, &target, enabled).unwrap();
                assert!(matches!(
                    edit,
                    LiveEdit::Bypass | LiveEdit::MixerSendEnabled
                ));
                let next = plan.running_state(&doc).unwrap();
                let update = state.update_to(&next).unwrap();
                assert_eq!(update.deferred, None);
                assert!(update.gates.is_some(), "{edit:?} {enabled}");
                state = next;
            }
        }
    }
}

#[test]
fn an_effect_that_is_off_and_cannot_compile_waits_for_the_next_play() {
    let mut doc = load();
    let effect = add_effect(&mut doc, "aout1 = ain1", 1, false);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    switch(&mut doc, &effect, true);
    let update = state.update_to(&plan.running_state(&doc).unwrap()).unwrap();
    assert!(update.deferred.is_some());
    // The same effect switched on is still an error at Play.
    assert!(doc.to_realtime_engine_plan().is_err());
}

#[test]
fn a_failed_start_can_leave_out_the_code_of_effects_that_are_off() {
    let mut doc = load();
    let effect = add_effect(
        &mut doc,
        "aout1 = nosuchopcode(ain1)\naout2 = ain2",
        2,
        false,
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    let retry = plan.without_closed_effects().unwrap();
    assert!(!retry.playback.csd_text.contains("nosuchopcode"));
    assert!(retry.without_closed_effects().is_none());
    switch(&mut doc, &effect, true);
    let next = retry.running_state(&doc).unwrap();
    assert!(retry.switches_on_left_out(&state, &next));
    assert!(!plan.switches_on_left_out(&state, &plan.running_state(&doc).unwrap()));
}

#[test]
fn an_effect_that_is_off_is_not_initialized_at_play() {
    let mut doc = load();
    add_effect(&mut doc, HALF, 2, false);
    let csd = doc.to_realtime_engine_plan().unwrap().playback.csd_text;
    assert!(
        csd.contains("BlueFxProbe") && csd.contains("reinit BLUEOPEN"),
        "{csd}"
    );

    let mut doc = load();
    add_effect(&mut doc, HALF, 2, true);
    let csd = doc.to_realtime_engine_plan().unwrap().playback.csd_text;
    assert!(
        !csd.contains("BlueFxProbe") && !csd.contains("reinit"),
        "{csd}"
    );
}

#[test]
fn an_effect_that_must_not_run_twice_waits_for_the_next_play() {
    for (code, project) in [
        ("system_i 1, \"true\"\naout1 = ain1\naout2 = ain2", ""),
        // Csound 7.1 names, call syntax and a type suffix.
        ("systemi 1, \"true\"\naout1 = ain1\naout2 = ain2", ""),
        (
            "i1 = systemi:i(1, \"true\")\naout1 = ain1\naout2 = ain2",
            "",
        ),
        (
            "eventi \"i\", \"Hit\", 0, 1\naout1 = ain1\naout2 = ain2",
            "",
        ),
        ("turnoff2i 1, 0, 0\naout1 = ain1\naout2 = ain2", ""),
        (
            "OSCinitM \"224.0.0.1\", 7000\naout1 = ain1\naout2 = ain2",
            "",
        ),
        ("i1 oscinit 7000\naout1 = ain1\naout2 = ain2", ""),
        ("iq nstance \"Hit\", 0, 1\naout1 = ain1\naout2 = ain2", ""),
        ("ftfree 778, 0\naout1 = ain1\naout2 = ain2", ""),
        ("kx pycall1 \"f\", 1\naout1 = ain1\naout2 = ain2", ""),
        ("pylruni \"x = 1\"\naout1 = ain1\naout2 = ain2", ""),
        (
            "aout1 = Run(ain1)\naout2 = ain2",
            "opcode Run, a, a\naIn xin\nsystem_i 1, \"true\"\nxout aIn\nendop",
        ),
    ] {
        let xml = include_str!("../../../fixtures/live-send-study.blue").replace(
            "<arrangement>",
            &format!("<globalOrcSco><globalOrc>{project}</globalOrc></globalOrcSco><arrangement>"),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "sends.blue", "switches").ok);
        let effect = add_effect(&mut doc, code, 2, false);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let state = plan.live_state(&doc).unwrap();
        assert!(!plan.playback.csd_text.contains("BlueFxProbe"), "{code}");
        switch(&mut doc, &effect, true);
        let update = state.update_to(&plan.running_state(&doc).unwrap()).unwrap();
        assert!(update.deferred.is_some(), "{code}");
    }
}

#[test]
fn automating_a_fader_or_send_keeps_routing_updates() {
    for lane in ["fader", "send"] {
        let mut doc = load();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let source = channels[0].clone();
        let snapshot = doc.automation_snapshot();
        let parameter = snapshot
            .parameters
            .iter()
            .find(|p| match lane {
                "fader" => p.id == "study-gain",
                _ => p.owner == source.post[0].id,
            })
            .unwrap_or_else(|| panic!("no {lane} lane"));
        let edit = AutomationEdit::Assign {
            owner: parameter.owner.clone(),
            id: parameter.id.clone(),
            enable: true,
        };
        let patch = doc.automation_patch(snapshot.layers[0].id.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        submit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: source.id.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        let update = doc.live_mixer_routing_update(&startup);
        assert_eq!(update.unwrap().revision(), doc.revision(), "{lane}");
    }
}

#[test]
fn a_level_edit_does_not_fence_later_routing_updates() {
    let mut doc = load();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    submit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -3.,
        },
    );
    submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let update = doc.live_mixer_routing_update(&startup).unwrap();
    assert_eq!(update.revision(), doc.revision());
}
