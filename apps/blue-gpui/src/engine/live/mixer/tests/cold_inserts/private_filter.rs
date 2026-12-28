use super::*;
use blue_data::project::ProjectOpcodeEdit;

#[test]
fn a_private_filter_rejects_a_changed_body_until_undo_and_reinstalls_after_removal() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);

    let xml = include_str!("../../../../../../../../rust/fixtures/live-private-filter.blue");
    let mut source = ProjectDocument::default();
    assert!(source.load_xml(xml, "filter.blue", "filter").ok);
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
    let site = [(key.clone(), 3, 0)];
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
}
