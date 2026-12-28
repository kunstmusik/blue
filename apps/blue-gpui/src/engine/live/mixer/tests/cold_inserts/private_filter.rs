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

    let key = paste_filter(&mut doc, &mut live);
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

fn paste_filter(doc: &mut ProjectDocument, live: &mut Live) -> String {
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
    let kind = edit(doc, paste);
    assert!(!live.commit(doc, kind));
    doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone()
}

fn cutoff_edit(key: &str, cutoff: u32) -> MixerEdit {
    MixerEdit::EditEffect {
        target: key.to_owned(),
        edits: vec![EffectEdit::Definition {
            name: "Post filter".into(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code: format!("aout1 BlueLibraryFixtureFilter ain1, {cutoff}\naout2 = ain2"),
            comments: String::new(),
        }],
    }
}

fn audible_cutoff(queue: &Queue, expected: u32) {
    let state = queue.lock();
    let rack = state.audible_rack.as_ref().unwrap();
    let [processor] = rack.processors.as_slice() else {
        panic!("one confirmed processor expected")
    };
    let (kind, definition) = processor.cold_definition().unwrap();
    assert_eq!(kind, "blueRustMixerFilter");
    assert!(
        definition.contains(&format!("butterlp gaBlueMixerColdIn1, {expected}\n")),
        "{definition}"
    );
}

#[test]
fn the_previous_filter_sounds_until_a_cutoff_receipt_including_undo_and_redo() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let key = paste_filter(&mut doc, &mut live);
    let site = [(key.clone(), 3, 0)];
    installed(&queue, &site);
    let patch = doc.mixer_patch(cutoff_edit(&key, 240));
    let mut change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    for (i, (old, new)) in [(800, 240), (240, 800), (800, 240)].into_iter().enumerate() {
        if i != 0 {
            change = doc.replay(&change.inverse).unwrap();
        }
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        audible_cutoff(&queue, old);
        installed(&queue, &site);
        audible_cutoff(&queue, new);
    }
}

#[test]
fn queued_cutoff_reversals_advance_only_in_acknowledged_order() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let key = paste_filter(&mut doc, &mut live);
    let site = [(key.clone(), 3, 0)];
    installed(&queue, &site);
    let patch = doc.mixer_patch(cutoff_edit(&key, 240));
    let mut change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    for i in 0..3 {
        if i != 0 {
            change = doc.replay(&change.inverse).unwrap();
        }
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        audible_cutoff(&queue, 800);
    }
    assert_eq!(queue.lock().pending.len(), 3);
    for expected in [240, 800, 240] {
        installed(&queue, &site);
        audible_cutoff(&queue, expected);
    }
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn a_refused_cutoff_keeps_the_previous_processor_and_allows_restoration() {
    check_refusal(false);
    check_refusal(true);
}

fn check_refusal(mute: bool) {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let key = paste_filter(&mut doc, &mut live);
    let site = [(key.clone(), 3, 0)];
    installed(&queue, &site);
    let patch = doc.mixer_patch(cutoff_edit(&key, 240));
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    let mut attempted = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            attempted = true;
            assert!(!candidate.retain_effect());
            Err(DeliveryError::Rejected("No free processor slot".into()))
        })
        .unwrap();
    assert!(attempted);
    assert!(queue.take_notice().is_some());
    audible_cutoff(&queue, 800);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let gate = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    let switch = |doc: &mut ProjectDocument, live: &mut Live, closing: bool, allowed: bool| {
        let kind = edit(doc, gate(closing));
        assert!(!live.commit(doc, kind));
        let owners = queue.lock().gate_owners.clone().unwrap();
        let mut attempted = false;
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                attempted = true;
                assert!(candidate.gates_only());
                let resolved = candidate.resolve_dynamic(&owners, 256, 1024);
                if !allowed {
                    let error = resolved.unwrap_err().to_string();
                    assert!(error.contains("prevents opening"), "{error}");
                    return Err(DeliveryError::Rejected(error));
                }
                resolved.unwrap();
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert!(attempted);
        assert_eq!(queue.take_notice().is_some(), !allowed);
        audible_cutoff(&queue, 800);
    };
    if mute {
        switch(&mut doc, &mut live, true, true);
        switch(&mut doc, &mut live, false, false);
        // Put the document switch back where it is still sounding. An
        // unchanged gate while the cutoff differs cannot clear the refusal.
        let kind = edit(&mut doc, gate(true));
        assert!(!live.commit(&doc, kind));
        let owners = queue.lock().gate_owners.clone().unwrap();
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                let error = candidate.resolve_dynamic(&owners, 256, 1024).unwrap_err();
                Err(DeliveryError::Rejected(error.to_string()))
            })
            .unwrap();
        assert!(queue.take_notice().is_some());
    }
    let kind = if mute {
        edit(&mut doc, cutoff_edit(&key, 800))
    } else {
        doc.replay(&change.inverse)
            .unwrap()
            .inverse
            .live_edit()
            .unwrap()
    };
    assert!(!live.commit(&doc, kind));
    let (owners, graph, rack) = {
        let state = queue.lock();
        (
            state.gate_owners.clone().unwrap(),
            state.audible_graph.clone().unwrap(),
            state.audible_rack.clone().unwrap(),
        )
    };
    // A full match clears the host refusal with no native publication.
    let mut attempted = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
            attempted = true;
            assert!(!candidate.gates_only() && !candidate.retain_effect());
            candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(candidate.graph(), &graph);
            assert_eq!(candidate.effect(), &rack);
            Ok(None)
        })
        .unwrap();
    assert!(attempted);
    assert_eq!(queue.take_notice(), None);
    audible_cutoff(&queue, 800);
    if mute {
        switch(&mut doc, &mut live, false, true);
    }
    let kind = edit(&mut doc, cutoff_edit(&key, 240));
    assert!(!live.commit(&doc, kind));
    installed(&queue, &site);
    audible_cutoff(&queue, 240);
}

#[test]
fn a_restored_private_filter_keeps_the_confirmed_macro_until_the_next_pass() {
    use blue_data::project::ProjectCodeField;
    let xml = STUDY
        .replace("<arrangement>", "<globalOrcSco><globalOrc>#define BlueLibraryFixtureFilter #0.5#</globalOrc></globalOrcSco><arrangement>")
        .replace("ain1, 800", "ain1, 1500")
        .replace("xout aWet", "xout aWet * $BlueLibraryFixtureFilter")
        .replace("aout2 = ain2", "aout2 = ain2 * $BlueLibraryFixtureFilter");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "scaled.blue", "scaled").ok);
    let key = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let patch = doc.mixer_patch(MixerEdit::RemoveEntry {
        target: key.clone(),
    });
    let removed = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, _, state) = &startup else {
        panic!("expected ordered routing");
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let restored = doc.replay(&removed.inverse).unwrap();
    assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
    let site = [(key, 5, 0)];
    installed(&queue, &site);
    let confirmed = queue.lock().audible_rack.clone().unwrap();
    let (_, body) = confirmed.processors[0].cold_definition().unwrap();
    assert!(!body.contains("BlueLibraryFixtureFilter"));
    assert_eq!(body.matches(" * 0.5\n").count(), 2);

    let patch = doc.project_code_patch(
        ProjectCodeField::GlobalOrchestra,
        "#define BlueLibraryFixtureFilter #0.75#".into(),
    );
    let changed = doc
        .submit(ProjectOperation::ProjectCode(patch))
        .unwrap()
        .unwrap();
    assert!(live.commit(&doc, LiveEdit::Compiled));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&confirmed));
    doc.replay(&changed.inverse).unwrap();
    // Undo of Global Orchestra uses the general compiled-edit path. Its
    // replay warning is separate from the Mixer's proof that the current
    // processor matches. Do not fabricate an installation for a no-op.
    assert!(live.commit(&doc, LiveEdit::Compiled));
    assert_eq!(
        queue.take_notice().as_deref(),
        Some(crate::engine::live::DEFERRED)
    );
    let owners = queue.lock().gate_owners.clone().unwrap();
    let mut compared = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
            candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(candidate.effect(), &confirmed);
            assert!(!candidate.gates_only());
            compared = true;
            Ok(None)
        })
        .unwrap();
    assert!(compared);
    assert!(queue.lock().blocked_cold_inserts.is_none());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&confirmed));
    assert_eq!(queue.take_notice(), None);
}
