use super::*;

#[test]
fn sample_paste_requires_audio_authority_and_undo_fences_the_worker() {
    exercise(false);
}

#[test]
fn changing_the_file_while_preparing_retires_the_old_sample() {
    exercise(true);
}

#[test]
fn undo_before_sample_dequeue_skips_the_superseded_paste() {
    let (mut doc, mut live, change) = pasted();
    let queue = live.queue();
    let undo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("superseded reader reached publication")
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
}

fn pasted() -> (ProjectDocument, Live, blue_data::project::ProjectChange) {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let xml = include_str!("../../../../../../../../rust/fixtures/live-mixer-sample.blue");
    let effect = &xml[xml.find("<effect>").unwrap()..xml.find("</effect>").unwrap() + 9];
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Pre,
        after: None,
        effect: doc.detached_effect_transfer(effect).unwrap(),
    };
    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(paste)))
        .unwrap()
        .unwrap();
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    (doc, live, change)
}

fn exercise(change_file: bool) {
    let (mut doc, mut live, change) = pasted();
    let queue = live.queue();
    let update = pop(&queue);
    let epoch = update.epoch;
    let layout = update.layout.clone();
    let mut entered = false;
    queue
        .deliver_routing_with(update, &Log::default(), |candidate, desired| {
            entered = true;
            let prepare = |audio| queue.prepare_reader(&candidate, audio, &desired, epoch, &layout);
            assert!(matches!(
                prepare(None),
                Err(DeliveryError::InvalidInput(message)) if message.contains("folder access")
            ));
            let audio = blue_host::Options::default();
            audio.cancelled.store(true, Ordering::Release);
            assert!(matches!(prepare(Some(&audio)), Err(DeliveryError::Fenced)));
            audio.cancelled.store(false, Ordering::Release);

            if change_file {
                let key = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
                    .id
                    .clone();
                let effect = doc.effect_snapshot(&key).unwrap();
                let patch = doc.mixer_patch(MixerEdit::EditEffect {
                    target: key,
                    edits: vec![EffectEdit::Widget {
                        edit: blue_data::project::BsbEdit::SetText {
                            widget: effect.interface.widgets.last().unwrap().id.clone(),
                            value: "other.wav".into(),
                        },
                    }],
                });
                let update = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                let kind = update.inverse.live_edit().unwrap();
                live.commit(&doc, kind);
            } else {
                let undo = doc.replay(&change.inverse).unwrap();
                assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
            }
            assert_ne!(desired.load(Ordering::Acquire), candidate.revision());
            assert!(matches!(prepare(Some(&audio)), Err(DeliveryError::Fenced)));
            Err(DeliveryError::Fenced)
        })
        .unwrap();
    assert!(entered);
    if !change_file {
        assert_eq!(queue.take_notice(), None);
    }
}
