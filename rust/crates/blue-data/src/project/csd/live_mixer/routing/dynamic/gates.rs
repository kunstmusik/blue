use super::*;
use crate::project::{MixerEdit, ProjectOperation};

fn load() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../../fixtures/live-send-study.blue");
    assert!(doc.load_xml(xml, "gate.blue", "gates").ok);
    doc
}

fn edit(doc: &mut ProjectDocument, op: MixerEdit) {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
        .unwrap()
        .unwrap();
}

fn gate(doc: &mut ProjectDocument, target: &str, muted: bool, solo: bool) {
    edit(
        doc,
        MixerEdit::SetChannelGates {
            target: target.into(),
            muted: Some(muted),
            solo: Some(solo),
        },
    );
}

#[test]
fn unsupported_topology_changes_only_confirmed_gates() {
    let mut doc = load();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let initial = startup.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: source.post[0].id.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.7,
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            edits: vec![],
        },
    );
    gate(&mut doc, &source.id, true, false);
    edit(&mut doc, MixerEdit::SetEnabled { enabled: false });
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    let mut candidate = doc.live_mixer_routing_gates(&startup).unwrap();
    assert!(candidate.gates_only() && candidate.retain_effect());
    candidate.restrict_gate_openings();
    let mut expected = startup.graph.clone();
    expected.strips[0].gate = 0.;
    expected.sends[0].gate = 0.;
    let closed = candidate.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert_eq!(candidate.graph(), &expected);
    assert!(candidate.strip_mutes()[0]);
    edit(&mut doc, MixerEdit::SetEnabled { enabled: true });
    gate(&mut doc, &source.id, false, false);
    let mut open = doc.live_mixer_routing_gates(&startup).unwrap();
    let mut fenced = open.clone();
    fenced.restrict_gate_openings();
    assert!(fenced.resolve_dynamic(&closed, 256, 1024).is_err());
    open.resolve_dynamic(&closed, 256, 1024).unwrap();
    assert_eq!(open.graph(), &startup.graph);
}

#[test]
fn solo_cannot_reopen_only_a_send_across_a_barrier() {
    let mut doc = load();
    let [source, room, delay, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.id,
            destination: delay.id.clone(),
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: delay.id.clone(),
            destination: master.id,
        },
    );
    gate(&mut doc, &room.id, true, false);
    gate(&mut doc, &delay.id, false, true);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let owners = startup.dynamic_owners().unwrap();
    assert_eq!(startup.graph.sends[0].gate, 0.);
    gate(&mut doc, &room.id, true, true);
    let mut open = doc.live_mixer_routing_gates(&startup).unwrap();
    let mut fenced = open.clone();
    fenced.restrict_gate_openings();
    assert!(fenced.resolve_dynamic(&owners, 256, 1024).is_err());
    open.resolve_dynamic(&owners, 256, 1024).unwrap();
    assert_eq!(open.graph().strips, startup.graph.strips);
    assert_eq!(open.graph().sends[0].gate, 1.);
}

#[test]
fn retained_runtime_return_never_borrows_a_replacement_switch() {
    let mut doc = load();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let owners = startup.dynamic_owners().unwrap();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let fresh = doc.mixer_snapshot().channels[3].id.clone();
    let mut add = doc.live_mixer_routing_update(&startup).unwrap();
    let added = add.resolve_dynamic(&owners, 256, 1024).unwrap();
    gate(&mut doc, &fresh, true, false);
    let mut muted = doc.live_mixer_routing_gates(&startup).unwrap();
    let confirmed = muted.resolve_dynamic(&added, 256, 1024).unwrap();
    assert_eq!(muted.graph().strips[3].gate, 0.);
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: fresh });
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let mut retained = doc.live_mixer_routing_gates(&startup).unwrap();
    assert!(retained.resolve_dynamic(&confirmed, 4, 1024).is_err());
    retained.resolve_dynamic(&confirmed, 256, 1024).unwrap();
    assert_eq!(retained.graph(), muted.graph());
}

#[test]
fn gate_order_refuses_short_or_surplus_confirmed_updates_atomically() {
    let doc = load();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let owners = startup.dynamic_owners().unwrap();
    let before = owners.confirmed.as_ref();
    let channels: Vec<_> = doc
        .project()
        .unwrap()
        .mixer
        .channels()
        .map(|(_, c)| c)
        .collect();
    // One active Post Send followed by four strip outputs. Use a different
    // gate image to make partial updates to the confirmed mix observable.
    let apply = |count| {
        before.clone().apply_gates(
            resolve_routes(&channels),
            vec![0],
            vec![0; count],
            false,
            GatePolicy::Only,
        )
    };
    for count in [0, 1, 4, 6] {
        let failure = apply(count).unwrap_err();
        assert_eq!(failure.path, "/blueData/mixer");
        assert_eq!(failure.message, gate_mismatch().message);
        assert_eq!(before.graph, startup.graph);
    }
    let next = apply(5).unwrap();
    assert!(next.graph.strips.iter().all(|s| s.gate == 0.));
    assert!(next.graph.sends.iter().all(|s| s.gate == 0.));
    assert_eq!(before.graph, startup.graph);
}
