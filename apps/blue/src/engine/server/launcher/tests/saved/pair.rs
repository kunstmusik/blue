//! A reopened manual Pre/Post pair retains one ordered startup image.
use super::*;
use crate::engine::live::{Delivery, Queue};

fn reopen_pair(separate: bool) -> ProjectDocument {
    let mut doc = reopen(MixerTap::Pre);
    if separate {
        change(&mut doc, MixerEdit::AddSubchannel {});
    }
    let channels = doc.mixer_snapshot().channels;
    change(
        &mut doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Post,
            destination: channels[1 + usize::from(separate)].id.clone(),
        },
    );
    let post = doc.mixer_snapshot().channels[0].post[0].id.clone();
    change(&mut doc, amount(&post, 0.125));
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut reopened = ProjectDocument::default();
    assert!(reopened.load_xml(&xml, "pair.blue", "pair").ok);
    reopened
}

fn amount(id: &str, amount: f64) -> MixerEdit {
    MixerEdit::SetSendAmount {
        target: id.into(),
        amount,
    }
}

fn image(separate: bool, pre: f64, post: f64) -> Vec<String> {
    vec![
        "gate 1".into(),
        format!("send 1024 amount {pre} to slot 1"),
        format!(
            "send 1025 amount {post} to slot {}",
            if separate { 2 } else { 1 }
        ),
    ]
}

fn prepare(doc: &ProjectDocument) -> (Player, Performer, Queue, impl FnOnce() + use<>) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let state = plan.live_state(doc).unwrap();
    let route = shared_routing(doc, &score, &plan).unwrap().unwrap();
    let channels = doc.mixer_snapshot().channels;
    let source = &channels[0];
    assert_eq!(route.0.send_token(&source.pre[0].id), Some(1024));
    assert_eq!(route.0.send_token(&source.post[0].id), Some(1025));
    let (player, ready, performer) = starting(doc);
    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    let hand_over = HandOver {
        ready,
        unheard: handle.unheard.clone(),
    };
    let queue = Queue::default();
    (player, performer, queue.clone(), move || {
        hand_over
            .publish(Arc::new(plan), state, queue, Some(route))
            .unwrap()
    })
}

fn drain(player: &Player, delivery: &mut Delivery) -> Vec<String> {
    player
        .live
        .as_ref()
        .unwrap()
        .drain_saved(delivery, false, false)
}

#[test]
fn post_only_or_grouped_changes_cross_publication_once_and_cancel_returns_to_preparation() {
    for separate in [false, true] {
        for grouped in [false, true] {
            let mut doc = reopen_pair(separate);
            let (mut player, _performer, queue, publish) = prepare(&doc);
            let channels = doc.mixer_snapshot().channels;
            let source = &channels[0];
            let post = &source.post[0].id;
            if grouped {
                change(&mut doc, amount(&source.pre[0].id, 0.25));
            }
            change(&mut doc, amount(post, 0.625));
            player.advance_live_input_revision(&doc, StartupEdit::Controls);
            publish();
            // A cancelled change before adoption leaves the first image intact.
            let later = change(&mut doc, amount(post, 0.75));
            doc.replay(&later.inverse).unwrap();
            player.advance_live_input_revision(&doc, StartupEdit::Controls);
            player.adopt_live_input();
            let mut delivery = Delivery::default();
            let pre = if grouped { 0.25 } else { 0.375 };
            assert_eq!(drain(&player, &mut delivery), image(separate, pre, 0.625));
            assert!(!queue.has_pending());
            assert!(queue.take_notice().is_none());

            let edit = change(&mut doc, amount(post, 0.5));
            player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
            assert_eq!(drain(&player, &mut delivery), image(separate, pre, 0.5));
            let undo = doc.replay(&edit.inverse).unwrap();
            player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            assert_eq!(drain(&player, &mut delivery), image(separate, pre, 0.625));
            let redo = doc.replay(&undo.inverse).unwrap();
            player.reconcile(Some((&doc, redo.inverse.live_edit().unwrap())));
            assert_eq!(drain(&player, &mut delivery), image(separate, pre, 0.5));
        }
    }
}

#[test]
fn second_attachment_blocks_both_amounts_until_exact_restore() {
    for (after_adoption, other) in [(false, false), (true, false), (true, true)] {
        for disable in [false, true] {
            let mut doc = reopen_pair(true);
            let (mut player, _performer, queue, publish) = prepare(&doc);
            player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
            if other {
                player.mark_waiting();
            }
            let channels = doc.mixer_snapshot().channels;
            let source = &channels[0];
            let post = &source.post[0].id;
            let amount_edit = change(&mut doc, amount(post, 0.625));
            player.reconcile(Some((&doc, amount_edit.inverse.live_edit().unwrap())));
            let mismatch = change(
                &mut doc,
                if disable {
                    MixerEdit::SetEntryEnabled {
                        target: post.clone(),
                        enabled: false,
                    }
                } else {
                    MixerEdit::SetSendDestination {
                        target: post.clone(),
                        destination: channels[1].id.clone(),
                    }
                },
            );
            player.reconcile(Some((&doc, mismatch.inverse.live_edit().unwrap())));
            publish();
            assert!(!queue.has_pending());
            if after_adoption {
                player.adopt_live_input();
                assert!(queue.take_notice().is_some());
                assert!(player.compiled_waits());
                assert!(player.out_of_date(None));
            }
            let undo = doc.replay(&mismatch.inverse).unwrap();
            if after_adoption {
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            } else {
                player.advance_live_input_revision(&doc, StartupEdit::Controls);
                player.adopt_live_input();
            }
            assert_eq!(
                drain(&player, &mut Delivery::default()),
                image(true, 0.375, 0.625)
            );
            assert!(queue.take_notice().is_none());
            assert_eq!(player.compiled_waits(), other);
            assert_eq!(player.out_of_date(None), other);
        }
    }
}

#[test]
fn pending_gate_orders_second_send_after_attenuation_and_refusal_keeps_the_pair_closed() {
    for reject in [false, true] {
        let mut doc = reopen_pair(true);
        let (mut player, _performer, _, publish) = prepare(&doc);
        let channels = doc.mixer_snapshot().channels;
        let source = &channels[0];
        let mute = change(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: source.id.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        publish();
        doc.replay(&mute.inverse).unwrap();
        change(&mut doc, amount(&source.post[0].id, 0.625));
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels.last().unwrap().id.clone(),
                level: -18.,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        player.adopt_live_input();
        let writes =
            player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut Delivery::default(), reject, false);
        let mut expected = image(true, 0.375, 0.125);
        expected[0] = "gate 0".into();
        expected.push("level -18".into());
        if !reject {
            expected.extend(image(true, 0.375, 0.625));
        }
        assert_eq!(writes, expected);
    }
}

#[test]
fn refusal_of_the_post_amount_cannot_leak_into_an_unrelated_edit() {
    let mut doc = reopen_pair(false);
    let (mut player, _performer, _, publish) = prepare(&doc);
    let channels = doc.mixer_snapshot().channels;
    let source = &channels[0];
    let post = &source.post[0].id;
    change(&mut doc, amount(post, 0.625));
    player.advance_live_input_revision(&doc, StartupEdit::Controls);
    publish();
    player.adopt_live_input();
    let mut delivery = Delivery::default();
    assert_eq!(
        player
            .live
            .as_ref()
            .unwrap()
            .drain_saved(&mut delivery, false, true),
        image(false, 0.375, 0.625)
    );
    let extra = change(&mut doc, MixerEdit::AddSubchannel {});
    player.reconcile(Some((&doc, extra.inverse.live_edit().unwrap())));
    assert!(drain(&player, &mut delivery).is_empty());
    let undo = doc.replay(&extra.inverse).unwrap();
    player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
    assert!(drain(&player, &mut delivery).is_empty());
    let restore = change(&mut doc, amount(post, 0.125));
    player.reconcile(Some((&doc, restore.inverse.live_edit().unwrap())));
    assert_eq!(drain(&player, &mut delivery), image(false, 0.375, 0.125));
    let corrected = change(&mut doc, amount(post, 0.25));
    player.reconcile(Some((&doc, corrected.inverse.live_edit().unwrap())));
    assert_eq!(drain(&player, &mut delivery), image(false, 0.375, 0.25));
}

#[test]
fn a_folded_master_cut_precedes_a_post_increase_even_without_switches() {
    for reject in [false, true] {
        let mut doc = reopen_pair(false);
        let channels = doc.mixer_snapshot().channels;
        let post = &channels[0].post[0].id;
        change(&mut doc, amount(post, 0.));
        let (mut player, _performer, _, publish) = prepare(&doc);
        change(&mut doc, amount(post, 0.625));
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels.last().unwrap().id.clone(),
                level: -18.,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        publish();
        player.adopt_live_input();
        let writes =
            player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut Delivery::default(), reject, false);
        let mut expected = vec!["level -18".to_owned()];
        if !reject {
            expected.extend(image(false, 0.375, 0.625));
        }
        assert_eq!(writes, expected);
    }
}

#[test]
fn an_atomic_subchannel_swap_follows_cuts_and_must_succeed_before_boosts() {
    for (reject_level, reject_graph) in [(false, false), (true, false), (false, true)] {
        let mut doc = reopen_pair(true);
        let channels = doc.mixer_snapshot().channels;
        let gate = |index: usize, muted| MixerEdit::SetChannelGates {
            target: channels[index].id.clone(),
            muted: Some(muted),
            solo: None,
        };
        change(&mut doc, gate(1, true));
        let (mut player, _performer, _, publish) = prepare(&doc);
        change(&mut doc, gate(1, false));
        change(&mut doc, gate(2, true));
        change(&mut doc, amount(&channels[0].pre[0].id, 0.5));
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels.last().unwrap().id.clone(),
                level: -18.,
            },
        );
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels[1].id.clone(),
                level: -3.,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        publish();
        player.adopt_live_input();
        let writes = player.live.as_ref().unwrap().drain_saved(
            &mut Delivery::default(),
            reject_level,
            reject_graph,
        );
        let mut expected = vec!["level -18".to_owned()];
        if !reject_level {
            let mut swap = image(true, 0.5, 0.125);
            swap.insert(2, "slot 2 muted".to_owned());
            expected.extend(swap);
            if !reject_graph {
                expected.push("level -3".to_owned());
            }
        }
        assert_eq!(writes, expected);
    }
}

#[test]
fn a_rejected_post_cut_does_not_block_the_folded_master_cut_or_later_faders() {
    let mut doc = reopen_pair(false);
    let channels = doc.mixer_snapshot().channels;
    let master = |level| MixerEdit::SetChannelLevel {
        target: channels.last().unwrap().id.clone(),
        level,
    };
    if channels.last().unwrap().level != -6. {
        change(&mut doc, master(-6.));
    }
    let (mut player, _performer, _, publish) = prepare(&doc);
    change(&mut doc, amount(&channels[0].post[0].id, 0.));
    change(&mut doc, master(-18.));
    player.advance_live_input_revision(&doc, StartupEdit::Controls);
    publish();
    player.adopt_live_input();
    let mut delivery = Delivery::default();
    let writes = player
        .live
        .as_ref()
        .unwrap()
        .drain_saved(&mut delivery, false, true);
    let mut expected = image(false, 0.375, 0.);
    expected.push("level -18".to_owned());
    assert_eq!(writes, expected);
    let edit = change(&mut doc, master(-12.));
    player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
    assert_eq!(drain(&player, &mut delivery), ["level -12"]);
}
