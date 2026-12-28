use super::*;
use blue_data::project::ProjectOpcodeEdit;

#[test]
fn a_private_filter_rejects_a_changed_body_until_undo_and_reinstalls_after_removal() {
    let (doc, live, startup) = start();
    check_filter(doc, live, startup, 3);
}

const STUDY: &str = include_str!("../../../../../../../../rust/fixtures/live-private-filter.blue");

fn room_with_empty_rack() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(STUDY, "room.blue", "room").ok);
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert!(room.pre.is_empty() && room.post.is_empty());
    assert_eq!(room.output_target.as_ref(), Some(&master.id));
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: master.post[0].id.clone(),
        },
    );
    doc
}

#[test]
fn a_post_send_or_routed_source_does_not_select_the_empty_profile() {
    for post in [false, true] {
        let mut doc = room_with_empty_rack();
        let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let route = if post {
            MixerEdit::AddSend {
                channel: source.id,
                tap: MixerTap::Post,
                destination: room.id,
            }
        } else {
            MixerEdit::SetOutput {
                target: source.id,
                destination: room.id,
            }
        };
        edit(&mut doc, route);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(!matches!(startup, MixerStartup::Routing(ref layout, ..)
            if layout.dynamic_owners().is_some_and(|owners| owners.supports_cold_placements())));
    }
}

#[test]
fn one_unused_subchannel_keeps_the_ordered_master_site() {
    let doc = room_with_empty_rack();
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, Some(_), state) = &startup else {
        panic!("expected ordered routing with Room and a fixed fallback");
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let live = Live::new(plan, state.as_ref().clone());
    check_filter(doc, live, startup, 5);
}

fn check_filter(mut doc: ProjectDocument, mut live: Live, startup: MixerStartup, post_site: usize) {
    let strips = |doc: &ProjectDocument| {
        doc.mixer_snapshot()
            .channels
            .into_iter()
            .map(|channel| (channel.id, channel.output_target))
            .collect::<Vec<_>>()
    };
    let initial = strips(&doc);
    let queue = live.queue();
    queue.activate_mixer(&startup);

    let mut source = ProjectDocument::default();
    assert!(source.load_xml(STUDY, "filter.blue", "filter").ok);
    let post = source.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let copy = source.copy_effect(&post).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&copy.xml()).unwrap(),
    };
    let kind = edit(&mut doc, paste);
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let site = [(key.clone(), post_site, 0)];
    assert!(
        queue
            .lock()
            .audible_rack
            .as_ref()
            .unwrap()
            .processors
            .is_empty()
    );
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(!candidate.retain_effect());
            assert!(candidate.cold_private_gain_owner().is_none());
            assert!(candidate.cold_manual_gains().is_empty());
            assert!(candidate.effect().processors[0].stateful.is_some());
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    assert_eq!(
        queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
        &site
    );
    let original = queue.lock().audible_rack.clone().unwrap();
    let [processor] = original.processors.as_slice() else {
        panic!("expected only the Master Post filter")
    };
    assert_eq!(processor.key, key);
    assert!(processor.enabled && processor.stateful.is_some());
    assert!(processor.binding.is_none());
    {
        let state = queue.lock();
        let owners = state.gate_owners.as_ref().unwrap();
        assert!(owners.cold_manual_gains().is_empty());
        assert!(state.pending.is_empty());
    }

    let id = doc.effect_opcode_state(&key).unwrap().opcodes[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::EditEffect {
        target: key.clone(),
        edits: vec![EffectEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id,
                name: None,
                inputs: None,
                out_types: None,
                code: Some("aInput, kCutoff xin\nxout aInput * 0.25".into()),
                comments: None,
            },
        }],
    });
    let changed = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(live.commit(&doc, changed.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&original));

    let restored = doc.replay(&changed.inverse).unwrap();
    assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
    installed(&queue, &site);
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&original));

    let patch = doc.mixer_patch(MixerEdit::RemoveEntry { target: key });
    let removed = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!live.commit(&doc, removed.inverse.live_edit().unwrap()));
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&original));
    installed(&queue, &[]);
    let reinserted = doc.replay(&removed.inverse).unwrap();
    assert!(!live.commit(&doc, reinserted.inverse.live_edit().unwrap()));
    installed(&queue, &site);
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&original));
    assert_eq!(strips(&doc), initial);
}
