//! A real Clips companion and its admitted controls, with simulated route receipts.
use super::*;

fn launcher() -> (ProjectDocument, Live) {
    configured_launcher(false)
}

fn configured_launcher(with_send: bool) -> (ProjectDocument, Live) {
    let mixer = include_str!("../../../../../../../../../rust/fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let xml = include_str!(
        "../../../../../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue"
    )
    .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
    .replace(
        "</arrangement>",
        &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "shared.blue", "shared").ok);
    if with_send {
        let op = MixerEdit::AddSubchannel {};
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
            .unwrap()
            .unwrap();
        let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let op = MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: sub.id,
        };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
            .unwrap()
            .unwrap();
        let xml = doc.project().unwrap().save_xml();
        doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "shared.blue", "shared").ok);
    }
    let (clips, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let layout = Arc::new(
        doc.prepare_shared_cold_mixer_routing(&clips, &plan)
            .unwrap(),
    );
    let state = plan.live_state(&doc).unwrap();
    let routed = layout.live_state(&plan, &doc).unwrap();
    let mut live = Live::new_live_input(Arc::new(plan), state, Queue::default());
    live.queue().activate_routing(&layout);
    live.routed = Some((layout, Arc::new(routed)));
    (doc, live)
}

#[test]
fn shared_master_post_tracks_beats_across_paste_undo_and_redo() {
    let (mut doc, mut live) = launcher();
    let queue = live.queue();
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    let lane = receive(&queue, true).unwrap();
    assert!(lane.uses_project_beats());
    assert_eq!(lane.automation.points, [(0., 0.75), (4., 0.25)]);
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(receive(&queue, false), None);
    let redo = doc.replay(&undo.inverse).unwrap();
    commit(&doc, &mut live, &redo);
    assert_eq!(receive(&queue, true), Some(lane));
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn shared_insert_requires_the_exact_tap_gesture_and_session() {
    for case in ["source", "pre", "feedback", "clock"] {
        let (mut doc, mut live) = launcher();
        let queue = live.queue();
        if case == "feedback" {
            queue.lock().shared_routes = None;
        }
        let tap = if case == "pre" {
            MixerTap::Pre
        } else {
            MixerTap::Post
        };
        let change = paste_at(&mut doc, usize::from(case != "source"), tap);
        if case == "clock" {
            commit(&doc, &mut live, &change);
            queue.lock().shared_routes = None;
            queue
                .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                    panic!("an ordinary clock cannot adopt this lane")
                })
                .unwrap();
            assert!(queue.take_notice().is_some());
            assert!(
                queue
                    .lock()
                    .gate_owners
                    .as_ref()
                    .unwrap()
                    .inserted_gain_automation()
                    .is_none()
            );
        } else {
            assert!(
                live.commit(&doc, change.inverse.live_edit().unwrap()),
                "{case}"
            );
        }
        assert!(queue.lock().pending.is_empty(), "{case}");
    }
}

#[test]
fn shared_redo_cannot_invent_a_paste_missed_at_startup() {
    let (mut doc, mut live) = launcher();
    let queue = live.queue();
    let first = paste(&mut doc, MixerTap::Post);
    let undo = doc.replay(&first.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(receive(&queue, false), None);
    let redo = doc.replay(&undo.inverse).unwrap();
    assert!(live.commit(&doc, redo.inverse.live_edit().unwrap()));
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn shared_refusal_leaves_the_dry_receipt_and_only_exact_redo_can_retry() {
    let (mut doc, mut live) = launcher();
    let queue = live.queue();
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(
                candidate
                    .inserted_gain_automation()
                    .unwrap()
                    .uses_project_beats()
            );
            Err(DeliveryError::Rejected("definition refused".into()))
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("definition refused"));
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .inserted_gain_automation()
            .is_none()
    );
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    // Returning to the confirmed dry graph clears the deferred notice.
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(candidate.inserted_gain_automation().is_none());
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("No restart is needed")
    );
    assert!(queue.lock().blocked_cold_inserts.is_none());
    let redo = doc.replay(&undo.inverse).unwrap();
    commit(&doc, &mut live, &redo);
    assert!(receive(&queue, true).unwrap().uses_project_beats());
}

#[test]
fn shared_restoration_cannot_retry_a_pending_paste() {
    check_pending_restore(launcher);
}

#[test]
fn shared_switch_only_reopens_a_confirmed_gain() {
    check_queued_switch(launcher);
}

#[test]
fn shared_undo_of_a_deferred_edit_restores_the_gain_without_reinstallation() {
    for kind in ["strip", "bypass", "panning", "output"] {
        let (mut doc, mut live) = configured_launcher(kind == "output");
        let queue = live.queue();
        let master = doc.mixer_snapshot().channels.len() - 1;
        let change = paste_at(&mut doc, master, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let lane = receive(&queue, true).unwrap();
        let edit = if kind == "bypass" {
            MixerEdit::SetEntryEnabled {
                target: lane.owner.clone(),
                enabled: false,
            }
        } else if kind == "output" {
            let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
            MixerEdit::SetOutput {
                target: source.id,
                destination: sub.id,
            }
        } else if kind == "panning" {
            MixerEdit::SetPanningEnabled { enabled: true }
        } else {
            MixerEdit::AddSubchannel {}
        };
        let extra = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().blocked_cold_inserts.is_some());
        let restore = doc.replay(&extra.inverse).unwrap();
        if kind == "panning" {
            live.commit(&doc, restore.inverse.live_edit().unwrap());
            assert!(queue.take_notice().is_some());
        } else {
            commit(&doc, &mut live, &restore);
        }
        let check = pop(&queue);
        assert!(!check.gain_paste);
        queue
            .deliver_routing_with(check, &Log::default(), |_, _| {
                panic!("restoring the same shared writer must not reinstall it")
            })
            .unwrap();
        assert!(queue.lock().blocked_cold_inserts.is_none());
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(receive(&queue, false), None);
        let redo = doc.replay(&undo.inverse).unwrap();
        commit(&doc, &mut live, &redo);
        assert_eq!(receive(&queue, true), Some(lane));
    }
}

mod ownership;
