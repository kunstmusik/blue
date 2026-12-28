use super::*;
use blue_data::project::BsbEdit;

fn inserted() -> (ProjectDocument, Live, String) {
    let (mut doc, mut live, startup) = start();
    live.queue().activate_mixer(&startup);
    let xml = include_str!("../../../../../../../../rust/fixtures/live-selector.blue");
    let mut study = ProjectDocument::default();
    assert!(study.load_xml(xml, "selector.blue", "source").ok);
    let original = study.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let copy = study.copy_effect(&original).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Pre,
        after: None,
        effect: doc.detached_effect_transfer(&copy.xml()).unwrap(),
    };
    let kind = edit(&mut doc, paste);
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    accept(&live.queue(), &key, "old.wav", 0.25);
    (doc, live, key)
}

fn update(
    doc: &mut ProjectDocument,
    key: &str,
    label: Option<&str>,
    gain: Option<f64>,
) -> blue_data::project::ProjectChange {
    let effect = doc.effect_snapshot(key).unwrap();
    let controls = effect.interface.widgets;
    let mut edits = vec![];
    if let Some(label) = label {
        edits.push(EffectEdit::Widget {
            edit: BsbEdit::SetText {
                widget: controls[2].id.clone(),
                value: label.into(),
            },
        });
    }
    if let Some(value) = gain {
        edits.push(EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: controls[1].id.clone(),
                value,
            },
        });
    }
    // The definition editor always appends this snapshot on OK.
    edits.push(EffectEdit::Definition {
        name: effect.name,
        inputs: effect.inputs,
        outputs: effect.outputs,
        modern: effect.modern,
        code: effect.code,
        comments: effect.comments,
    });
    let patch = doc.mixer_patch(MixerEdit::EditEffect {
        target: key.into(),
        edits,
    });
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap()
}

fn accept(queue: &Queue, key: &str, label: &str, gain: f64) {
    let mut delivered = false;
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |candidate, _| {
            let (binding, value) = candidate.cold_manual_gain().unwrap();
            assert!(binding.has_selector());
            assert_eq!(value, gain);
            assert_eq!(candidate.cold_selector(), Some((key, label)));
            delivered = true;
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert!(delivered);
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    let owners = state.gate_owners.as_ref().unwrap();
    assert_eq!(owners.cold_selector(), Some((key, label)));
    assert_eq!(owners.cold_manual_gain().unwrap().1, gain);
}

#[test]
fn a_knob_only_dialog_edit_publishes_without_a_next_play_warning() {
    let (mut doc, mut live, key) = inserted();
    let change = update(&mut doc, &key, None, Some(0.875));
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    accept(&live.queue(), &key, "old.wav", 0.875);
    let redo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
    accept(&live.queue(), &key, "old.wav", 0.25);
}

#[test]
fn a_selector_only_update_is_not_coalesced_with_the_previous_gain_and_site() {
    let (mut doc, mut live, key) = inserted();
    let queue = live.queue();
    let change = update(&mut doc, &key, Some("new.wav"), None);
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    assert!(!live.commit(&doc, LiveEdit::MixerStructure));
    assert_eq!(
        queue.lock().gate_owners.as_ref().unwrap().cold_selector(),
        Some((key.as_str(), "old.wav"))
    );
    accept(&queue, &key, "new.wav", 0.25);
    let changed = update(&mut doc, &key, Some("old.wav"), Some(0.75));
    assert_eq!(changed.inverse.live_edit(), Some(LiveEdit::MixerStructure));
    assert!(!live.commit(&doc, LiveEdit::MixerStructure));
    accept(&queue, &key, "old.wav", 0.75);
    let redo = doc.replay(&changed.inverse).unwrap();
    assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
    accept(&queue, &key, "new.wav", 0.25);
    let undo = doc.replay(&redo.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    accept(&queue, &key, "old.wav", 0.75);
}

#[test]
fn a_reopened_selector_defers_the_whole_edit_and_keeps_the_compiled_gain_out_of_preview() {
    for gain in [None, Some(0.75)] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../../../../rust/fixtures/live-selector.blue");
        assert!(doc.load_xml(xml, "selector.blue", "saved").ok);
        let key = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        let mut player = crate::engine::Player::default();
        player.enable_preview_test(&doc);
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        assert!(MixerStartup::prepare(&doc, &live.plan).is_none());
        let preview = |player: &crate::engine::Player, doc: &ProjectDocument| {
            assert!(
                player
                    .preview(
                        doc.document_id(),
                        doc.revision(),
                        vec![(key.clone(), "master-pre-gain".into(), 0.5)]
                    )
                    .is_none()
            );
            assert!(queue.lock().preview.is_none());
        };
        preview(&player, &doc);

        let change = update(&mut doc, &key, Some("new.wav"), gain);
        let commit = |player: &mut crate::engine::Player, doc: &ProjectDocument, kind| {
            let waits = player.live.as_mut().unwrap().commit(doc, kind);
            assert!(queue.lock().pending.is_empty());
            preview(player, doc);
            waits
        };
        assert!(commit(
            &mut player,
            &doc,
            change.inverse.live_edit().unwrap()
        ));
        assert!(queue.take_notice().unwrap().contains("next Play"));
        let redo = doc.replay(&change.inverse).unwrap();
        assert!(!commit(
            &mut player,
            &doc,
            redo.inverse.live_edit().unwrap()
        ));
        let undo = doc.replay(&redo.inverse).unwrap();
        assert!(commit(&mut player, &doc, undo.inverse.live_edit().unwrap()));
        assert!(queue.take_notice().unwrap().contains("next Play"));

        let target = doc.mixer_snapshot().channels[0].id.clone();
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target,
                level: -6.0,
            },
        );
        player.live.as_mut().unwrap().commit(&doc, kind);
        let writes: Vec<_> = player
            .take_committed_values()
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1, -6.0);
        preview(&player, &doc);
    }
}

#[test]
fn a_rejected_private_selector_cannot_ride_a_new_subchannel_or_bypass() {
    for bypass in [false, true] {
        let (mut doc, mut live, key) = inserted();
        let queue = live.queue();
        let change = update(&mut doc, &key, Some("new.wav"), None);
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert_eq!(candidate.cold_selector(), Some((key.as_str(), "new.wav")));
                Err(DeliveryError::Rejected("declined selector".into()))
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("not applied"));
        if bypass {
            // No bypass program is qualified yet. The desktop must refuse it
            // before queuing a route, even after a rejected label change.
            let kind = edit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target: key.clone(),
                    enabled: false,
                },
            );
            assert!(live.commit(&doc, kind));
            assert!(queue.lock().pending.is_empty());
        } else {
            let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
            assert!(!live.commit(&doc, kind));
            queue
                .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                    panic!("a refused selector crossed an unrelated Subchannel addition")
                })
                .unwrap();
        }
        assert!(queue.take_notice().is_some());
        let state = queue.lock();
        let owners = state.gate_owners.as_ref().unwrap();
        assert_eq!(owners.cold_selector(), Some((key.as_str(), "old.wav")));
        assert_eq!(owners.cold_manual_gain().unwrap().1, 0.25);
    }
}
