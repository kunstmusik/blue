use super::*;
use crate::project::{LiveEdit, MixerEdit, ProjectOperation};

fn study() -> (
    ProjectDocument,
    LiveMixerRoutingStartup,
    LiveMixerRoutingOwners,
) {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../../../fixtures/live-send-study.blue");
    assert!(doc.load_xml(xml, "study.blue", "study").ok);
    let startup = doc
        .prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    let owners = startup.dynamic_owners().unwrap();
    (doc, startup, owners)
}

fn edit(doc: &mut ProjectDocument, op: MixerEdit) {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
        .unwrap()
        .unwrap();
}

fn decline_and_disable(doc: &mut ProjectDocument, target: &str) {
    let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    edit(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![],
        },
    );
    switch(doc, target, false);
}

fn switch(doc: &mut ProjectDocument, target: &str, enabled: bool) -> crate::project::UndoRecord {
    let patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
        target: target.into(),
        enabled,
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerSendEnabled));
    change.inverse
}

#[test]
fn only_the_confirmed_manual_send_closes_across_a_declined_insert() {
    let (mut doc, startup, owners) = study();
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    decline_and_disable(&mut doc, &target);
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    let mut candidate = doc.live_mixer_send_closure(&startup, &owners).unwrap();
    assert!(candidate.send_closure() && candidate.gates_only() && candidate.retain_effect());
    candidate.restrict_gate_openings();
    let mut expected = startup.graph.clone();
    expected.sends[0].enabled = false;
    expected.sends[0].gate = 0.;
    assert_eq!(candidate.graph(), &expected);
    let mut stale = candidate.clone();
    let closed = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
    assert_eq!(candidate.graph(), &expected);
    assert_eq!(closed.confirmed.graph, expected);
    assert_eq!(closed.cold_sites, owners.cold_sites);
    assert!(stale.resolve_dynamic(&closed, 256, 1024).is_err());
    assert!(candidate.resolve_dynamic(&owners, 256, 1024).is_err());
    let mut locked = owners.clone();
    locked.required = locked.controls.clone();
    assert!(doc.live_mixer_send_closure(&startup, &locked).is_err());
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: true,
        },
    );
    assert!(doc.live_mixer_send_closure(&startup, &closed).is_err());
}

#[test]
fn added_send_closes_on_its_confirmed_token() {
    let (mut doc, startup, initial) = study();
    let [source, _, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: master.id,
        },
    );
    let mut routes = doc.live_mixer_routing_update(&startup).unwrap();
    let owners = routes.resolve_dynamic(&initial, 256, 1024).unwrap();
    let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    decline_and_disable(&mut doc, &target);
    assert!(doc.live_mixer_send_closure(&startup, &initial).is_err());
    let mut candidate = doc.live_mixer_send_closure(&startup, &owners).unwrap();
    let mut expected = routes.graph().clone();
    assert_ne!(expected.sends[0].token, startup.graph.sends[0].token);
    expected.sends[0].enabled = false;
    expected.sends[0].gate = 0.;
    candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
    assert_eq!(candidate.graph(), &expected);
}

#[test]
fn closure_refuses_moved_retargeted_or_changed_sends_and_other_switches() {
    for index in 0..4 {
        let (mut doc, startup, owners) = study();
        let [source, _, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let target = source.post[0].id.clone();
        let change = [
            MixerEdit::MoveEntry {
                target: target.clone(),
                tap: MixerTap::Pre,
                index: 0,
            },
            MixerEdit::SetSendDestination {
                target: target.clone(),
                destination: master.id,
            },
            MixerEdit::SetSendAmount {
                target: target.clone(),
                amount: 0.7,
            },
            MixerEdit::SetChannelGates {
                target: source.id,
                muted: Some(true),
                solo: None,
            },
        ]
        .into_iter()
        .nth(index)
        .unwrap();
        edit(&mut doc, change);
        decline_and_disable(&mut doc, &target);
        assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());
    }
}

#[test]
fn enabling_another_send_cannot_retry_an_earlier_declined_closure() {
    let (mut doc, startup, initial) = study();
    let [source, _, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: master.id,
        },
    );
    let owners = doc
        .live_mixer_routing_update(&startup)
        .unwrap()
        .resolve_dynamic(&initial, 256, 1024)
        .unwrap();
    let [a, b] = doc.mixer_snapshot().channels[0]
        .post
        .clone()
        .try_into()
        .unwrap();
    decline_and_disable(&mut doc, &a.id);
    let mut locked = owners.clone();
    locked.required = locked.controls.clone();
    assert!(doc.live_mixer_send_closure(&startup, &locked).is_err());
    switch(&mut doc, &b.id, false);
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());
    switch(&mut doc, &b.id, true);
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());

    // With B back on, the graph is eligible only for a deliberate edit to A.
    switch(&mut doc, &a.id, true);
    switch(&mut doc, &a.id, false);
    let mut candidate = doc.live_mixer_send_closure(&startup, &owners).unwrap();
    candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
    assert!(!candidate.graph().sends[0].enabled);
    assert!(candidate.graph().sends[1].enabled);
}

#[test]
fn only_a_single_published_send_off_can_close_including_on_history_replay() {
    let (mut doc, startup, owners) = study();
    let id = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let base = doc.revision();
    decline_and_disable(&mut doc, &id);
    let mut compound = doc.clone();
    compound.publish_as_one(base);
    assert!(compound.live_mixer_send_closure(&startup, &owners).is_err());
    doc.publish_as_one(base + 1);
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_ok());

    let undo = switch(&mut doc, &id, true);
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());
    let redo = doc.replay(&undo).unwrap().inverse;
    assert_eq!(redo.live_edit(), Some(LiveEdit::MixerSendEnabled));
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_ok());
    doc.replay(&redo).unwrap();
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());

    let undo = switch(&mut doc, &id, false);
    let redo = doc.replay(&undo).unwrap().inverse;
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());
    doc.replay(&redo).unwrap();
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_ok());

    let patch = doc.transport().unwrap().patch;
    doc.apply_transport(patch).unwrap();
    assert!(doc.live_mixer_send_closure(&startup, &owners).is_err());
    switch(&mut doc, &id, true);
    switch(&mut doc, &id, false);
    assert!(doc.last_send_off.is_some());
    assert!(
        doc.load_xml(
            include_str!("../../../../../../../../../fixtures/live-send-study.blue"),
            "other.blue",
            "other"
        )
        .ok
    );
    assert!(doc.last_send_off.is_none());
}
