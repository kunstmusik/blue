//! Use the workbench Play request and real history without starting a worker.
use super::*;
use crate::history::ProjectHistory;

#[test]
fn routed_score_reports_assignment_changes_until_undo_returns_to_startup() {
    let mut history = ProjectHistory::new(load(SENDS, "routed-lifecycle"));
    let doc = history.document();
    let (mut player, request) = built(doc, false);
    // The harness builds the request but skips the real server's start
    // path. Preserve its history checkpoint for displayed-notice retraction.
    player.compiled = Some(crate::engine::compiled::Compiled::new(
        &request.plan.document,
        request.plan.source_state(),
        None,
    ));
    player.position = Some(0.5);
    assert!(request.shared.is_none());
    let startup = request.mixer.as_ref().unwrap();
    request.queue.activate_mixer(startup);
    let target = doc.instrument_targets()[0].id.clone();
    let strip = doc.mixer_snapshot().channels[0].id.clone();
    let saved = doc.project().unwrap().save_xml();
    let check = |player: &mut Player, history: &ProjectHistory, undo: bool, deferred: bool| {
        let kind = history.live_change(undo).unwrap();
        let notice = player.reconcile(Some((history.document(), kind)));
        let text = request.queue.take_notice();
        if deferred {
            assert!(notice.unwrap().contains("next Play"));
            let message = text.unwrap();
            assert!(message.lines().next().unwrap().contains("next Play"));
            assert!(
                message
                    .lines()
                    .nth(1)
                    .unwrap()
                    .starts_with("Held notes and later Score notes")
            );
            // Transfer the queued notice to Output as the worker does. Undo
            // must retract what has been displayed as well as the queued copy.
            player.log.lock().unwrap().notice(message);
            player.refresh_messages();
            assert!(player.messages().contains("original assignments"));
        } else {
            assert!(text.is_none(), "{text:?}");
            assert!(!player.messages().contains("original assignments"));
        }
        assert!(player.live.is_some() && player.position.is_some());
        assert!(!player.failed);
    };
    for action in [
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: "7".into(),
        },
        ArrangementEdit::SetEnabled {
            target: target.clone(),
            enabled: false,
        },
        ArrangementEdit::Remove {
            target: target.clone(),
        },
    ] {
        let label = action.label();
        let patch = history.document().arrangement_patch(action);
        history
            .perform(ProjectOperation::Arrangement(patch), label, &[], None)
            .unwrap()
            .unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some(label));
        check(&mut player, &history, false, true);
        for redo in [false, true, false] {
            history.travel(redo).unwrap().unwrap();
            check(&mut player, &history, !redo, redo);
            assert_eq!(history.dirty(), redo);
        }
        let restored = history.document();
        assert_eq!(restored.project().unwrap().save_xml(), saved);
        assert_eq!(restored.instrument_targets()[0].id, target);
        assert_eq!(restored.mixer_snapshot().channels[0].id, strip);
    }
    let rename = ArrangementEdit::Rename {
        target,
        name: "Lead".into(),
    };
    let label = rename.label();
    let patch = history.document().arrangement_patch(rename);
    history
        .perform(ProjectOperation::Arrangement(patch), label, &[], None)
        .unwrap()
        .unwrap();
    check(&mut player, &history, false, false);
}
