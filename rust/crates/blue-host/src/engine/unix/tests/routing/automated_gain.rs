//! Ordinary Score automation has to own the new port before the first
//! processor read. Script the native peer without starting an audio device.
use super::*;
use crate::engine::{Curve, CurveKind};
use blue_data::project::{EnginePlan, LiveMixerRoutingStartup, ProjectChange, ProjectDocument};

pub(super) const CANCEL: &str = "routing-gain-automated-cancel";
pub(super) const UNCERTAIN: &str = "routing-gain-automated-uncertain";
pub(super) const EQUAL: &str = "routing-gain-automated-equal-frame";
pub(super) const RESERVED: &str = "routing-gain-automated-reserved";
pub(super) const PENDING: &str = "routing-gain-automated-pending";
const DRAIN: &str = "routing-gain-automated-drain";
const ACCEPT: &str = "routing-gain-automated-adopt";
const RETRY: &str = "routing-gain-automated-refuse";
const BAD_ID: &str = "routing-gain-automated-truncated";
const BAD_DELETE: &str = "routing-gain-automated-withdrawal";
pub(super) const MISSING: &str = "routing-gain-automated-legacy";

pub(super) fn recover(mode: &str) -> bool {
    matches!(mode, DRAIN | PENDING | RESERVED)
}

pub(super) fn refuse(mode: &str, request: u64) -> bool {
    matches!(mode, RETRY | BAD_DELETE) && request == 1
}

#[derive(Default)]
pub(super) struct Stage {
    next: u16,
    installed: Option<u16>,
}

fn alias(slot: u16) -> String {
    format!("gk_blueRustMixerGain_{slot}")
}

impl Script {
    pub(in super::super) fn gain_automation_reply(
        &mut self,
        mode: &str,
        code: u8,
        payload: &[u8],
    ) -> (u8, Vec<u8>) {
        let stage = &mut self.gain_curve;
        if code == 0x22 {
            let slot = stage.installed.take().unwrap();
            assert_eq!(payload, format!("{}\0", alias(slot)).as_bytes());
            assert_eq!(
                self.audible,
                if matches!(mode, ACCEPT | DRAIN) { 2 } else { 0 }
            );
            if mode == BAD_DELETE {
                return (
                    1,
                    b"[AUTOMATION_BUSY] injected withdrawal rejection".to_vec(),
                );
            }
            return (0, vec![]);
        }
        let slot = stage.next;
        assert!(stage.installed.replace(slot).is_none());
        stage.next += 1;
        let curve = Curve {
            kind: CurveKind::Linear,
            resolution: "-1".into(),
            points: vec![(0., 0.75), (4., 0.25)],
        };
        assert_eq!(payload, protocol::automations(&[(&alias(slot), &curve)]));
        if mode == BAD_ID {
            // Installed but a truncated receipt leaves the owner uncertain.
            return (0, vec![1, 0, 1]);
        }
        let mut reply = vec![1, 0];
        reply.extend_from_slice(&u32::from(stage.next).to_le_bytes());
        (0, reply)
    }
}

impl Stage {
    pub(super) fn check_prepare(&self, payload: &[u8]) {
        let slot = self.installed.expect("curve must precede prepare");
        if payload.len() == 1024 {
            assert_eq!(payload, [0; 1024]); // Undo with the definition still installed.
            return;
        }
        let (rows, cold) = payload.split_at(1026);
        let mut expected = warm_rows(3);
        expected[8..10].copy_from_slice(&slot.to_le_bytes());
        assert_eq!(rows, expected);
        assert_eq!(cold[..4], [1, slot as u8, 0, 1]);

        let name = alias(slot);
        for side in [1, 2] {
            let line = format!("gaBlueMixerColdOut{side} = gaBlueMixerColdIn{side} * {name}");
            assert!(cold.windows(line.len()).any(|s| s == line.as_bytes()));
        }
        assert!(!cold.windows(5).any(|s| s == b"kAge0"));
    }
}

fn insert(doc: &mut ProjectDocument) -> ProjectChange {
    paste_study_gain(doc, |xml| {
        xml.replace(
            r#"bdresolution="-1"/>"#,
            r#"bdresolution="-1" automationEnabled="true">
               <line version="2" min="0" max="1">
               <linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>
               </line></parameter>"#,
        )
    })
}

fn publish(
    run: &mut EngineSession,
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    plan: &EnginePlan,
) -> Result<Option<MixerApplied>, DeliveryError> {
    run.publish_current_routing_and_effect(
        doc.live_mixer_routing_with_inserted_gain(startup, plan)
            .unwrap(),
        Arc::new(AtomicU32::new(doc.revision())),
    )
}

fn mutations(trace: &std::path::Path) -> Vec<u8> {
    fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| matches!(code, 0x20..=0x28 | 0x46 | 0x48..=0x4c))
        .collect()
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn insertion_stages_one_curve_and_undo_withdraws_only_after_adoption() {
    let private = Private::new().unwrap();
    for mode in [ACCEPT, DRAIN] {
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        let change = insert(&mut doc);
        let applied = publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        assert_eq!(applied.audible_revision, 1);
        assert!(run.confirmed_manual_gains().is_empty());
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49]);

        doc.replay(&change.inverse).unwrap();
        let removed = capacity::publish(&mut run, &doc, &startup)
            .unwrap()
            .unwrap();
        assert_eq!(removed.audible_revision, 2);
        run.stop().unwrap();
        assert_reaped(&trace);
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x48, 0x49, 0x22]);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_prepare_withdraws_the_curve_and_reserves_a_fresh_alias_after_undo() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, RETRY);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let change = insert(&mut doc);
    assert!(matches!(
        publish(&mut run, &doc, &startup, &plan),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x22]);
    assert!(run.confirmed_manual_gains().is_empty());
    doc.replay(&change.inverse).unwrap();
    assert!(
        capacity::publish(&mut run, &doc, &startup)
            .unwrap()
            .is_none()
    );
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x22]);

    insert(&mut doc);
    let applied = publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    assert_eq!(applied.audible_revision, 1);
    assert!(run.confirmed_manual_gains().is_empty());
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x22, 0x27, 0x48, 0x49]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn ambiguous_create_or_failed_withdrawal_retires_the_pass_without_retry() {
    for mode in [BAD_ID, BAD_DELETE] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        for _ in 0..2 {
            let result = publish(&mut run, &doc, &startup, &plan);
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{mode}: {result:?}"
            );
        }
        assert_reaped(&trace);
        let expected: &[u8] = if mode == BAD_ID {
            &[0x27]
        } else {
            &[0x27, 0x48, 0x22]
        };
        assert_eq!(mutations(&trace), expected, "{mode}");
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn missing_automation_support_refuses_before_staging() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, MISSING);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    assert!(matches!(
        publish(&mut run, &doc, &startup, &plan),
        Err(DeliveryError::Unsupported)
    ));
    run.stop().unwrap();
    assert!(mutations(&trace).is_empty());
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn only_proven_cancellation_can_withdraw_a_published_curve() {
    for mode in [CANCEL, UNCERTAIN] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        let edit = insert(&mut doc);
        let result = publish(&mut run, &doc, &startup, &plan);
        if mode == CANCEL {
            assert!(matches!(result, Err(DeliveryError::Fenced)), "{result:?}");
            doc.replay(&edit.inverse).unwrap();
            assert!(
                capacity::publish(&mut run, &doc, &startup)
                    .unwrap()
                    .is_none()
            );
            run.stop().unwrap();
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x22]);
        } else {
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{result:?}"
            );
            // A blind delete could take the writer away from a sounding gain.
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49]);
        }
        assert_reaped(&trace);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn the_startup_frame_cannot_prove_curve_ownership() {
    reject_snapshot(EQUAL);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_reservation_cannot_prove_curve_ownership() {
    reject_snapshot(RESERVED);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_pending_reservation_cannot_prove_curve_removal() {
    reject_snapshot(PENDING);
}

fn reject_snapshot(mode: &str) {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, mode);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let edit = insert(&mut doc);
    let result = publish(&mut run, &doc, &startup, &plan);
    let result = if mode == PENDING {
        assert_eq!(result.unwrap().unwrap().audible_revision, 1);
        doc.replay(&edit.inverse).unwrap();
        capacity::publish(&mut run, &doc, &startup)
    } else {
        result
    };
    assert!(
        matches!(result, Err(DeliveryError::Unresolved(_))),
        "{mode}: {result:?}"
    );
    assert_reaped(&trace);
    let expected: &[u8] = if mode == PENDING {
        &[0x27, 0x48, 0x49, 0x48, 0x49]
    } else {
        &[0x27, 0x48, 0x49]
    };
    assert_eq!(mutations(&trace), expected, "{mode}");
}
