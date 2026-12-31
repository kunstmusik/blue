//! The worker may still hold a proposal when Project Audio changes hands.
use super::*;

#[test]
fn a_queued_shared_paste_requires_the_original_active_pass() {
    for change in ["epoch", "layout", "closed"] {
        let (mut doc, mut live) = launcher();
        let queue = live.queue();
        let paste = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &paste);
        let update = pop(&queue);
        let layout = &update.layout;
        match change {
            "epoch" => {
                queue.finish_pass().unwrap();
                queue.activate_routing(layout);
            }
            "layout" => queue.activate_routing(&Arc::new(layout.as_ref().clone())),
            "closed" => {
                queue.lock().mixer.retire();
            }
            _ => unreachable!(),
        }
        queue
            .deliver_routing_with(update, &Log::default(), |_, _| {
                panic!("published a stale shared paste after {change}")
            })
            .unwrap();
        assert_eq!(queue.take_notice(), None);
    }
}

#[test]
fn a_late_shared_paste_receipt_cannot_install_a_gain_in_a_new_pass() {
    let (mut doc, mut live) = launcher();
    let queue = live.queue();
    let paste = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &paste);
    let update = pop(&queue);
    let layout = update.layout.clone();
    let mut published = false;
    queue
        .deliver_routing_with(update, &Log::default(), |candidate, _| {
            published = true;
            assert!(
                candidate
                    .inserted_gain_automation()
                    .unwrap()
                    .uses_project_beats()
            );
            queue.finish_pass().unwrap();
            queue.activate_routing(&Arc::new(layout.as_ref().clone()));
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert!(published);
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    assert_eq!(state.audible_rack.as_ref(), Some(layout.initial()));
    assert_eq!(state.audible_graph.as_ref(), Some(&layout.graph));
    assert_eq!(state.confirmed_mutes, layout.strip_mutes());
    assert!(!state.return_transferred);
    assert!(
        state
            .gate_owners
            .as_ref()
            .unwrap()
            .inserted_gain_automation()
            .is_none()
    );
}

#[test]
fn a_newer_document_in_the_same_shared_pass_keeps_the_sounding_gain() {
    let (mut doc, mut live) = launcher();
    let queue = live.queue();
    let paste = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &paste);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, desired| {
            desired.store(candidate.revision() + 1, Ordering::Release);
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    assert_eq!(state.audible_rack.as_ref().unwrap().processors.len(), 1);
    assert!(
        state
            .gate_owners
            .as_ref()
            .unwrap()
            .inserted_gain_automation()
            .is_some()
    );
}
