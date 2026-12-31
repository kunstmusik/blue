//! Inserted gain automation has to own both new ports before the first
//! processor read. Script the native peer without starting an audio device.
mod preview;
use super::*;
use crate::engine::{Curve, CurveKind};
use blue_data::project::{EnginePlan, LiveMixerRoutingStartup, ProjectChange, ProjectDocument};

pub(super) const CANCEL: &str = "routing-gain-automated-cancel";
pub(super) const UNCERTAIN: &str = "routing-gain-automated-uncertain";
pub(super) const EQUAL: &str = "routing-gain-automated-equal-frame";
pub(super) const RESERVED: &str = "routing-gain-automated-reserved";
pub(super) const PENDING: &str = "routing-gain-automated-pending";
pub(super) const GATES: &str = "routing-gain-automated-gates";
pub(super) const MUTED_REFUSAL: &str = "routing-gain-automated-muted-refused";
const REGRESSED: &str = "routing-gain-automated-regressed";
const FOREIGN_PASS: &str = "routing-gain-automated-foreign-pass";
const FOREIGN_RATE: &str = "routing-gain-automated-foreign-rate";
const FOREIGN_QUANTUM: &str = "routing-gain-automated-foreign-quantum";
const DISAPPEARED_PASS: &str = "routing-gain-automated-disappeared-pass";
const NO_PASS: &str = "routing-gain-automated-no-pass";
const RENEW_FOREIGN: &str = "routing-gain-automated-renew-foreign";
const AMOUNT: &str = "routing-gain-automated-amount";
const AMOUNT_REFUSED: &str = "routing-gain-automated-amount-refused";
const AMOUNT_BAD_ACK: &str = "routing-gain-automated-amount-bad-ack";
const RELEASE_REFUSED: &str = "routing-gain-automated-release-refused";
const RESTORE_REFUSED: &str = "routing-gain-automated-restore-refused";
const UPDATE_REFUSED: &str = "routing-gain-automated-update-refused";
const UPDATE_MISSING: &str = "routing-gain-automated-update-missing";
const UPDATE_LOST: &str = "routing-gain-automated-update-lost";
const UPDATE_BAD_ACK: &str = "routing-gain-automated-update-bad-ack";
const DRAIN: &str = "routing-gain-automated-drain";
const DECIMAL: &str = "routing-gain-automated-preview-decimal";
const ACCEPT: &str = "routing-gain-automated-adopt";
const RETRY: &str = "routing-gain-automated-refuse";
const BAD_ID: &str = "routing-gain-automated-truncated";
const MISSING_MODE: &str = "routing-gain-automated-missing-mode";
const PARTIAL_UNDO: &str = "routing-gain-automated-partial-undo";
const PARTIAL_DELETE: &str = "routing-gain-automated-partial-withdrawal";
const BAD_DELETE: &str = "routing-gain-automated-withdrawal";
pub(super) const MISSING: &str = "routing-gain-automated-legacy";

const EARLY: &str = "routing-gain-automated-shared-early";
const EARLY_UNKNOWN: &str = "routing-gain-automated-shared-early-unknown";
const BEFORE_REMOVAL: &str = "routing-gain-automated-shared-before-removal";
const BETWEEN: &str = "routing-gain-automated-shared-between";
pub(super) const LOST_NUMERIC: &str = "routing-gain-automated-shared-lost-numeric";
pub(super) const LOST_SCOPE: &str = "routing-gain-automated-shared-lost-scope";
const EQUALITY: &str = "routing-gain-automated-shared-equality";

pub(super) fn shared(mode: &str) -> bool {
    mode.starts_with("routing-gain-automated-shared-")
}

pub(super) fn shared_frame(audible: u64) -> u64 {
    match audible {
        0 => 64,
        1 => 128,
        2 => 640,
        _ => panic!("unexpected shared revision"),
    }
}

pub(super) fn recover(mode: &str) -> bool {
    matches!(
        mode,
        DRAIN | PENDING | RESERVED | EARLY_UNKNOWN | LOST_NUMERIC | LOST_SCOPE | EQUALITY
    )
}

pub(super) fn refuse(mode: &str, request: u64) -> bool {
    matches!(mode, RETRY | BAD_DELETE | PARTIAL_DELETE | MISSING_MODE) && request == 1
}

#[derive(Default)]
pub(super) struct Stage {
    pub(super) has_snapshot: bool,
    next: u16,
    initial: f64,
    installed: Option<u16>,
    updates: usize,
    gain_withdrawn: bool,
    released: bool,
}

fn alias(slot: u16) -> String {
    format!("gk_blueRustMixerGain_{slot}")
}

fn mode_alias(slot: u16) -> String {
    format!("gk_blueRustMixerGain_{}", 1024 + slot)
}

fn authored_curve(mode: &str) -> Curve {
    let (resolution, points) = if mode == DECIMAL {
        ("0.10", vec![(0., 0.8), (4., 0.2)])
    } else {
        ("-1", vec![(0., 0.75), (4., 0.25)])
    };
    Curve {
        kind: CurveKind::Linear,
        resolution: resolution.into(),
        points,
    }
}

impl Script {
    pub(in super::super) fn gain_state(&self, mode: &str) -> Vec<u8> {
        let mut state = serde_json::json!({
            "state":"running","stopReason":"none","engineCreated":true,"running":true,
            "sampleFrames":self.audible * 64 + 24,"sampleRate":48000,"ksmps":32,"sequence":4,"lastError":"",
            "passId":37
        });
        if shared(mode) {
            state["ksmps"] = 64.into();
            let frame = match (self.gain_curve.has_snapshot, self.audible) {
                (false, _) => 64,
                (true, 0) if matches!(mode, EARLY | EARLY_UNKNOWN) => 640,
                (true, 0 | 1) => 128,
                (true, 2) if mode == BEFORE_REMOVAL => 128,
                (true, 2) if mode == BETWEEN && !self.gain_curve.gain_withdrawn => 768,
                _ => 640,
            };
            state["sampleFrames"] = frame.into();
        }
        if mode == NO_PASS || (self.audible != 0 && mode == DISAPPEARED_PASS) {
            state.as_object_mut().unwrap().remove("passId");
        } else if self.audible != 0 {
            match mode {
                REGRESSED => state["sampleFrames"] = 32.into(),
                RENEW_FOREIGN if self.gain_curve.updates > 0 => state["passId"] = 38.into(),
                FOREIGN_PASS => state["passId"] = 38.into(),
                FOREIGN_RATE => state["sampleRate"] = 44100.into(),
                FOREIGN_QUANTUM => state["ksmps"] = 64.into(),
                _ => {}
            }
        }
        serde_json::to_vec(&state).unwrap()
    }

    pub(in super::super) fn gain_automation_reply(
        &mut self,
        mode: &str,
        code: u8,
        payload: &[u8],
    ) -> (u8, Vec<u8>) {
        let stage = &mut self.gain_curve;
        if code == 0x28 {
            assert!(!stage.gain_withdrawn);
            let slot = stage.installed.unwrap();
            // A refusal leaves the same transition pending until a later edit.
            let restoring = match mode {
                AMOUNT => stage.updates == 4,
                preview::COMMIT => stage.released,
                RELEASE_REFUSED => false,
                RESTORE_REFUSED => stage.updates > 0,
                _ => stage.updates % 2 == 1,
            };
            let flat = |value| vec![(0., value), (1., value)];
            let gain = if restoring {
                authored_curve(mode)
            } else {
                Curve {
                    kind: CurveKind::Linear,
                    resolution: "-1".into(),
                    points: flat(0.75),
                }
            };
            let switch = Curve {
                kind: CurveKind::Linear,
                resolution: "-1".into(),
                points: flat(if restoring { 1. } else { 0. }),
            };
            assert_eq!(
                payload,
                protocol::automations(&[(&alias(slot), &gain), (&mode_alias(slot), &switch)])
            );
            stage.released = !restoring;
            stage.updates += 1;
            return match (mode, stage.updates) {
                (RELEASE_REFUSED, 1) | (RESTORE_REFUSED, 2) => {
                    (1, b"[AUTOMATION_BUSY] refused".to_vec())
                }
                (UPDATE_MISSING, _) => (1, b"[AUTOMATION_NOT_FOUND] missing".to_vec()),
                (UPDATE_BAD_ACK, _) => (0, vec![1]),
                (UPDATE_LOST, _) => {
                    thread::sleep(Duration::from_secs(2));
                    (0, vec![])
                }
                _ => (0, vec![]),
            };
        }
        if code == 0x21 {
            assert!(!stage.gain_withdrawn);
            let slot = stage.installed.unwrap();
            if stage.released
                && (mode == GATES || mode.starts_with("routing-gain-automated-preview-"))
            {
                return preview::reply(mode, stage, slot, payload);
            }
            if matches!(mode, AMOUNT | AMOUNT_REFUSED | AMOUNT_BAD_ACK) {
                // Release was the paired update. Fixed edits must never
                // rewrite the mode port or restart the retained curve.
                let value = if mode == AMOUNT && stage.updates == 2 {
                    0.75
                } else {
                    0.25
                };
                let curve = Curve {
                    kind: CurveKind::Linear,
                    resolution: "-1".into(),
                    points: vec![(0., value), (1., value)],
                };
                assert_eq!(payload, protocol::automate(&alias(slot), &curve));
                stage.updates += 1;
                return match mode {
                    AMOUNT_REFUSED if stage.updates == 2 => {
                        (1, b"[AUTOMATION_BUSY] refused".to_vec())
                    }
                    AMOUNT_BAD_ACK => (0, vec![1]),
                    _ => (0, vec![]),
                };
            }
            let mut curve = authored_curve(mode);
            if mode == UPDATE_REFUSED || stage.updates.is_multiple_of(2) {
                let value = if mode == DECIMAL { 0.5 } else { 0.125 };
                curve.points.insert(1, (2., value));
            }
            assert_eq!(payload, protocol::automate(&alias(slot), &curve));
            stage.updates += 1;
            return match mode {
                UPDATE_REFUSED | MUTED_REFUSAL if stage.updates == 1 => {
                    (1, b"[AUTOMATION_BUSY] refused".to_vec())
                }
                UPDATE_MISSING => (1, b"[AUTOMATION_NOT_FOUND] missing".to_vec()),
                UPDATE_BAD_ACK => (0, vec![1]),
                UPDATE_LOST => {
                    thread::sleep(Duration::from_secs(2));
                    (0, vec![])
                }
                _ => (0, vec![]),
            };
        }
        if code == 0x22 {
            let slot = stage.installed.unwrap();
            let name = if stage.gain_withdrawn {
                mode_alias(slot)
            } else {
                alias(slot)
            };
            assert_eq!(payload, format!("{name}\0").as_bytes());
            assert_eq!(
                self.audible,
                match mode {
                    ACCEPT | DRAIN | PARTIAL_UNDO | EQUALITY | BETWEEN => 2,
                    GATES => 4,
                    _ => 0,
                }
            );
            if stage.gain_withdrawn && mode == MISSING_MODE {
                return (1, b"[AUTOMATION_NOT_FOUND] missing mode".to_vec());
            }
            if mode == BAD_DELETE
                || (stage.gain_withdrawn && matches!(mode, PARTIAL_DELETE | PARTIAL_UNDO))
            {
                return (
                    1,
                    b"[AUTOMATION_BUSY] injected withdrawal rejection".to_vec(),
                );
            }
            if stage.gain_withdrawn {
                stage.installed = None;
            }
            stage.gain_withdrawn = !stage.gain_withdrawn;
            return (0, vec![]);
        }
        assert_eq!(code, 0x27);
        let slot = stage.next;
        assert!(stage.installed.replace(slot).is_none());
        stage.next += 1;
        let curve = authored_curve(mode);
        stage.initial = curve.points[0].1;
        let automatic = Curve {
            kind: CurveKind::Linear,
            resolution: "-1".into(),
            points: vec![(0., 1.), (1., 1.)],
        };
        assert_eq!(
            payload,
            protocol::automations(&[(&alias(slot), &curve), (&mode_alias(slot), &automatic)])
        );
        if mode == BAD_ID {
            // Installed but a truncated receipt leaves the owner uncertain.
            return (0, vec![1, 0, 1]);
        }
        let mut reply = vec![2, 0];
        let id = u32::from(slot) * 2 + 1;
        reply.extend_from_slice(&id.to_le_bytes());
        reply.extend_from_slice(&(id + 1).to_le_bytes());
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

        let gain = alias(slot);
        let mode = mode_alias(slot);
        let source = String::from_utf8_lossy(cold);
        assert!(source.contains(&format!(
            "if {mode} == 1 then\n  kFrom0 = {gain}\n  kTarget0 = {gain}\n  kAge0 = iLast\nendif"
        )));
        for side in [1, 2] {
            assert!(source.contains(&format!(
                "gaBlueMixerColdOut{side} = gaBlueMixerColdIn{side} * aGain0"
            )));
        }
        let mut ports = vec![2, 0];
        for (name, value) in [(gain, self.initial), (mode, 1.)] {
            ports.extend_from_slice(&(name.len() as u16).to_le_bytes());
            ports.extend_from_slice(name.as_bytes());
            ports.extend_from_slice(&value.to_le_bytes());
        }
        ports.extend_from_slice(&[0, 0]); // No string ports.
        assert!(cold.ends_with(&ports));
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

fn insert_decimal(doc: &mut ProjectDocument, resolution: &str, start: &str, end: &str) {
    paste_study_gain(doc, |xml| {
        xml.replace(
            r#"bdresolution="-1"/>"#,
            &format!(
                r#"bdresolution="{resolution}" automationEnabled="true">
                   <line version="2" min="0" max="1" bdresolution="{resolution}">
                   <linePoint x="0" y="{start}"/><linePoint x="4" y="{end}"/>
                   </line></parameter>"#,
            ),
        )
    });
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
fn insertion_stages_a_pair_and_undo_withdraws_only_after_adoption() {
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
        assert_eq!(
            mutations(&trace),
            [0x27, 0x48, 0x49, 0x48, 0x49, 0x22, 0x22]
        );
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_prepare_withdraws_both_ports_and_reserves_fresh_aliases_after_undo() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, RETRY);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let change = insert(&mut doc);
    assert!(matches!(
        publish(&mut run, &doc, &startup, &plan),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x22, 0x22]);
    assert!(run.confirmed_manual_gains().is_empty());
    doc.replay(&change.inverse).unwrap();
    assert!(
        capacity::publish(&mut run, &doc, &startup)
            .unwrap()
            .is_none()
    );
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x22, 0x22]);

    insert(&mut doc);
    let applied = publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    assert_eq!(applied.audible_revision, 1);
    assert!(run.confirmed_manual_gains().is_empty());
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(
        mutations(&trace),
        [0x27, 0x48, 0x22, 0x22, 0x27, 0x48, 0x49]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn ambiguous_create_or_failed_withdrawal_retires_the_pass_without_retry() {
    for mode in [BAD_ID, BAD_DELETE, PARTIAL_DELETE, MISSING_MODE] {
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
        let expected: &[u8] = match mode {
            BAD_ID => &[0x27],
            BAD_DELETE => &[0x27, 0x48, 0x22],
            _ => &[0x27, 0x48, 0x22, 0x22],
        };
        assert_eq!(mutations(&trace), expected, "{mode}");
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn failed_mode_withdrawal_after_confirmed_undo_prevents_reinstallation() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, PARTIAL_UNDO);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let edit = insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let redo = doc.replay(&edit.inverse).unwrap();
    assert!(matches!(
        capacity::publish(&mut run, &doc, &startup),
        Err(DeliveryError::Unresolved(_))
    ));
    assert!(run.confirmed_inserted_gain().is_none());
    doc.replay(&redo.inverse).unwrap();
    assert!(matches!(
        publish(&mut run, &doc, &startup, &plan),
        Err(DeliveryError::Unresolved(_))
    ));
    assert_reaped(&trace);
    assert_eq!(
        mutations(&trace),
        [0x27, 0x48, 0x49, 0x48, 0x49, 0x22, 0x22]
    );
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
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x22, 0x22]);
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

fn assert_private_writers(run: &mut EngineSession) {
    let handle = run.confirmed_inserted_gain().unwrap().clone();
    for channel in [alias(0), mode_alias(0)] {
        assert!(run.write_controls(vec![(channel.clone(), 0.5)]).is_err());
        assert!(run.delete_automation(channel.clone()).is_err());
        let raw = || AutomationUpdate {
            channel: channel.clone(),
            curve: Curve::projected(&handle.lane().automation, "-1"),
        };
        assert!(run.create_automations(vec![raw()]).is_err());
        assert!(run.update_automations(vec![raw()]).is_err());
    }
}

fn assign_then_edit(
    doc: &mut ProjectDocument,
    run: &EngineSession,
    remove: bool,
) -> (ProjectChange, ProjectChange) {
    assign_then_edit_at(doc, run, remove, 0.125)
}

fn assign_then_edit_at(
    doc: &mut ProjectDocument,
    run: &EngineSession,
    remove: bool,
    value: f64,
) -> (ProjectChange, ProjectChange) {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    let lane = run.confirmed_inserted_gain().unwrap().lane();
    let id = lane.binding.parameter_id().to_owned();
    let owner = lane.owner.clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let mut submit = |edit| {
        let patch = doc.automation_patch(layer.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    };
    let assigned = submit(AutomationEdit::Assign {
        owner: owner.clone(),
        id: id.clone(),
        enable: true,
    });
    let edit = if remove {
        AutomationEdit::Remove { owner, id }
    } else {
        AutomationEdit::InsertPoint {
            owner,
            id,
            index: 1,
            time: 2.,
            value,
        }
    };
    (assigned, submit(edit))
}

fn edit_curve(doc: &mut ProjectDocument, run: &EngineSession) -> (ProjectChange, ProjectChange) {
    assign_then_edit(doc, run, false)
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn decimal_resolution_follows_the_automated_writer_only() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, DECIMAL);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let mut unsafe_grid = doc.clone();
    insert_decimal(&mut unsafe_grid, "0.30", "0.9", "0.3");
    assert!(
        unsafe_grid
            .live_mixer_routing_with_inserted_gain(&startup, &plan)
            .is_err()
    );
    assert!(run.confirmed_inserted_gain().is_none());
    assert!(mutations(&trace).is_empty());

    insert_decimal(&mut doc, "0.10", "0.8", "0.2");
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let (_, edit) = assign_then_edit_at(&mut doc, &run, false, 0.5);
    let curve =
        |doc: &ProjectDocument| doc.live_mixer_inserted_gain_curve(&startup, &plan).unwrap();
    run.replace_inserted_gain_curve(&original, curve(&doc))
        .unwrap();
    let edited = run.confirmed_inserted_gain().unwrap().clone();
    doc.replay(&edit.inverse).unwrap();
    run.replace_inserted_gain_curve(&edited, curve(&doc))
        .unwrap();
    let automatic = run.confirmed_inserted_gain().unwrap().clone();

    let lane = automatic.lane();
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        blue_data::project::AutomationEdit::Remove {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().to_owned(),
        },
    );
    let removed = doc
        .submit(blue_data::project::ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    let mode = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    run.replace_inserted_gain_mode(&automatic, mode(&doc))
        .unwrap();
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    run.preview_inserted_gain_amount(&fixed, Some(0.375))
        .unwrap();
    run.preview_inserted_gain_amount(&fixed, None).unwrap();
    doc.replay(&removed.inverse).unwrap();
    run.replace_inserted_gain_mode(&fixed, mode(&doc)).unwrap();
    assert_eq!(
        run.confirmed_inserted_gain().unwrap().lane(),
        original.lane()
    );
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(
        mutations(&trace),
        [0x27, 0x48, 0x49, 0x21, 0x21, 0x28, 0x21, 0x21, 0x28]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn undo_before_delivery_fences_the_superseded_curve_without_a_wire_write() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, ACCEPT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let first = run.confirmed_inserted_gain().unwrap().clone();
    let (_, edit) = edit_curve(&mut doc, &run);
    let pending = doc
        .live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    doc.replay(&edit.inverse).unwrap();
    let restore = doc
        .live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    run.replace_inserted_gain_curve(&first, restore).unwrap();
    let refreshed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(refreshed.lane(), first.lane());
    assert!(
        run.replace_inserted_gain_curve(&first, pending.clone())
            .is_err()
    );
    assert!(
        run.replace_inserted_gain_curve(&refreshed, pending)
            .is_err()
    );
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn replacement_and_undo_use_one_private_writer_and_retire_the_old_receipt() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, ACCEPT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let project = |doc: &ProjectDocument| {
        doc.live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap()
    };
    let (_, edit) = edit_curve(&mut doc, &run);
    let update = project(&doc);
    run.replace_inserted_gain_curve(&original, update.clone())
        .unwrap();
    let changed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(Some(changed.lane()), update.inserted_gain_automation());
    assert!(run.confirmed_manual_gains().is_empty());
    assert_private_writers(&mut run);

    let redo = doc.replay(&edit.inverse).unwrap();
    run.replace_inserted_gain_curve(&changed, project(&doc))
        .unwrap();
    let restored = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(restored.lane(), original.lane());
    doc.replay(&redo.inverse).unwrap();
    assert!(
        run.replace_inserted_gain_curve(&original, project(&doc))
            .is_err()
    );
    assert!(run.replace_inserted_gain_curve(&restored, update).is_err());
    run.replace_inserted_gain_curve(&restored, project(&doc))
        .unwrap();
    assert_eq!(
        run.confirmed_inserted_gain().unwrap().lane(),
        changed.lane()
    );
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x21, 0x21, 0x21]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn reinstall_and_a_new_launch_of_the_same_plan_cannot_reuse_a_curve_receipt() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, ACCEPT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let pasted = insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let first = run.confirmed_inserted_gain().unwrap().clone();
    let redo = doc.replay(&pasted.inverse).unwrap();
    capacity::publish(&mut run, &doc, &startup)
        .unwrap()
        .unwrap();
    assert!(run.confirmed_inserted_gain().is_none());
    doc.replay(&redo.inverse).unwrap();
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let second = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(first.lane(), second.lane());

    let (config, other_trace) = scripted(&private, "routing-gain-automated-replay");
    let preparation = LiveRoutingPreparation::new("host-test", plan.revision, &startup).unwrap();
    let mut replay = EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(preparation)),
    )
    .unwrap();
    replay.routing_binding = Some(startup.binding());
    publish(&mut replay, &doc, &startup, &plan)
        .unwrap()
        .unwrap();
    assert_eq!(
        replay.confirmed_inserted_gain().unwrap().lane(),
        first.lane()
    );
    edit_curve(&mut doc, &run);
    let next = doc
        .live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    assert!(
        run.replace_inserted_gain_curve(&first, next.clone())
            .is_err()
    );
    assert!(
        replay
            .replace_inserted_gain_curve(&first, next.clone())
            .is_err()
    );
    run.replace_inserted_gain_curve(&second, next).unwrap();
    replay.stop().unwrap();
    run.stop().unwrap();
    assert_eq!(mutations(&other_trace), [0x27, 0x48, 0x49]);
    assert_eq!(
        mutations(&trace),
        [
            0x27, 0x48, 0x49, 0x48, 0x49, 0x22, 0x22, 0x27, 0x48, 0x49, 0x21
        ]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn rejected_curve_keeps_the_writer_but_ambiguous_delivery_retires_it() {
    for mode in [UPDATE_REFUSED, UPDATE_MISSING, UPDATE_BAD_ACK, UPDATE_LOST] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let first = run.confirmed_inserted_gain().unwrap().clone();
        let (_, edit) = edit_curve(&mut doc, &run);
        let project = |doc: &ProjectDocument| {
            doc.live_mixer_routing_with_inserted_gain(&startup, &plan)
                .unwrap()
        };
        let result = run.replace_inserted_gain_curve(&first, project(&doc));
        if mode == UPDATE_REFUSED {
            assert!(
                matches!(result, Err(DeliveryError::Rejected(_))),
                "{result:?}"
            );
            assert_eq!(run.confirmed_inserted_gain().unwrap().lane(), first.lane());
            assert!(
                run.replace_inserted_gain_curve(&first, project(&doc))
                    .is_err()
            );
            let redo = doc.replay(&edit.inverse).unwrap();
            assert_eq!(project(&doc).inserted_gain_automation(), Some(first.lane()));
            run.replace_inserted_gain_curve(&first, project(&doc))
                .unwrap();
            let refreshed = run.confirmed_inserted_gain().unwrap().clone();
            doc.replay(&redo.inverse).unwrap();
            assert!(
                run.replace_inserted_gain_curve(&first, project(&doc))
                    .is_err()
            );
            run.replace_inserted_gain_curve(&refreshed, project(&doc))
                .unwrap();
            run.stop().unwrap();
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x21, 0x21]);
        } else {
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{mode}: {result:?}"
            );
            assert!(run.confirmed_inserted_gain().is_none());
            assert!(
                run.replace_inserted_gain_curve(&first, project(&doc))
                    .is_err()
            );
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x21]);
        }
        assert_reaped(&trace);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_running_foreign_pass_or_changed_clock_cannot_receive_the_curve() {
    for mode in [
        FOREIGN_PASS,
        FOREIGN_RATE,
        FOREIGN_QUANTUM,
        DISAPPEARED_PASS,
        NO_PASS,
    ] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let first = run.confirmed_inserted_gain().unwrap().clone();
        edit_curve(&mut doc, &run);
        let candidate = doc
            .live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap();
        let result = run.replace_inserted_gain_curve(&first, candidate);
        if mode == NO_PASS {
            assert!(
                matches!(result, Err(DeliveryError::Unsupported)),
                "{result:?}"
            );
            run.stop().unwrap();
        } else {
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{mode}: {result:?}"
            );
            assert!(run.confirmed_inserted_gain().is_none());
        }
        assert_reaped(&trace);
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49], "{mode}");
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn gate_receipts_preserve_the_replacement_until_another_edit_and_retirement() {
    use blue_data::project::MixerEdit;
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, GATES);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    let pasted = insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let (assigned, edit) = edit_curve(&mut doc, &run);
    let project = |doc: &ProjectDocument| {
        doc.live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap()
    };
    run.replace_inserted_gain_curve(&original, project(&doc))
        .unwrap();
    let updated = run.confirmed_inserted_gain().unwrap().clone();
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let mute = capacity::edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    for expected in [2, 3] {
        if expected == 3 {
            doc.replay(&mute.inverse).unwrap();
        }
        let proposal = doc
            .live_mixer_gates_with_inserted_gain(&startup, &plan)
            .unwrap();
        let applied = run
            .publish_current_routing_and_effect(proposal, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap()
            .unwrap();
        assert_eq!(applied.audible_revision, expected);
        assert_eq!(
            run.confirmed_inserted_gain().unwrap().lane(),
            updated.lane()
        );
    }
    doc.replay(&edit.inverse).unwrap();
    assert!(
        run.replace_inserted_gain_curve(&updated, project(&doc))
            .is_err()
    );
    let fresh = run.confirmed_inserted_gain().unwrap().clone();
    run.replace_inserted_gain_curve(&fresh, project(&doc))
        .unwrap();
    assert_eq!(
        run.confirmed_inserted_gain().unwrap().lane(),
        original.lane()
    );
    doc.replay(&assigned.inverse).unwrap();
    doc.replay(&pasted.inverse).unwrap();
    capacity::publish(&mut run, &doc, &startup)
        .unwrap()
        .unwrap();
    assert!(run.confirmed_inserted_gain().is_none());
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(
        mutations(&trace),
        [
            0x27, 0x48, 0x49, 0x21, 0x48, 0x49, 0x48, 0x49, 0x21, 0x48, 0x49, 0x22, 0x22
        ]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn muted_curve_updates_never_publish_routing_or_claim_a_refused_writer() {
    use blue_data::project::MixerEdit;
    for mode in [GATES, MUTED_REFUSAL] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        let curve =
            |doc: &ProjectDocument| doc.live_mixer_inserted_gain_curve(&startup, &plan).unwrap();
        let desired = |doc: &ProjectDocument| Arc::new(AtomicU32::new(doc.revision()));
        // Even a startup-identical curve cannot install or consume the
        // revision. The explicit paste must still work at this revision.
        assert!(matches!(
            run.publish_current_routing_and_effect(curve(&doc), desired(&doc)),
            Err(DeliveryError::InvalidInput(_))
        ));
        assert!(mutations(&trace).is_empty());
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mute = |muted| MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(muted),
            solo: None,
        };
        let gate = |run: &mut EngineSession, doc: &ProjectDocument| {
            let proposal = doc
                .live_mixer_gates_with_inserted_gain(&startup, &plan)
                .unwrap();
            run.publish_current_routing_and_effect(proposal, desired(doc))
        };
        capacity::edit(&mut doc, mute(true));
        assert_eq!(gate(&mut run, &doc).unwrap().unwrap().audible_revision, 2);
        let current = run.confirmed_inserted_gain().unwrap().clone();
        capacity::edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: target.clone(),
                level: -6.,
            },
        );
        let (_, edit) = edit_curve(&mut doc, &run);
        let proposal = curve(&doc);
        assert!(matches!(
            run.publish_current_routing_and_effect(proposal.clone(), desired(&doc)),
            Err(DeliveryError::InvalidInput(_))
        ));
        let result = run.replace_inserted_gain_curve(&current, proposal.clone());
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x48, 0x49, 0x21]);
        let updated = run.confirmed_inserted_gain().unwrap().clone();
        if mode == MUTED_REFUSAL {
            assert!(matches!(result, Err(DeliveryError::Rejected(_))));
            assert_eq!(updated.lane(), current.lane());
            capacity::edit(&mut doc, mute(false));
            assert!(gate(&mut run, &doc).is_err());
            assert_eq!(
                run.confirmed_inserted_gain().unwrap().lane(),
                current.lane()
            );
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x48, 0x49, 0x21]);
        } else {
            result.unwrap();
            assert_eq!(Some(updated.lane()), proposal.inserted_gain_automation());
            doc.replay(&edit.inverse).unwrap();
            run.replace_inserted_gain_curve(&updated, curve(&doc))
                .unwrap();
            capacity::edit(&mut doc, mute(false));
            assert_eq!(gate(&mut run, &doc).unwrap().unwrap().audible_revision, 3);
            assert_eq!(
                run.confirmed_inserted_gain().unwrap().lane(),
                current.lane()
            );
            assert_eq!(
                mutations(&trace),
                [0x27, 0x48, 0x49, 0x48, 0x49, 0x21, 0x21, 0x48, 0x49]
            );
        }
        run.stop().unwrap();
        assert_reaped(&trace);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn release_and_restore_swap_both_writers_together_and_fence_old_receipts() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, ACCEPT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let (_, removed) = assign_then_edit(&mut doc, &run, true);
    let project =
        |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    let release = project(&doc);
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    assert!(
        run.publish_current_routing_and_effect(release.clone(), desired)
            .is_err()
    );
    assert!(
        run.replace_inserted_gain_curve(&original, release.clone())
            .is_err()
    );
    run.replace_inserted_gain_mode(&original, release).unwrap();
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(fixed.lane().manual_value, Some(0.75));
    assert!(run.confirmed_manual_gains().is_empty());
    assert_private_writers(&mut run);

    let redo = doc.replay(&removed.inverse).unwrap();
    assert!(
        run.replace_inserted_gain_mode(&original, project(&doc))
            .is_err()
    );
    run.replace_inserted_gain_mode(&fixed, project(&doc))
        .unwrap();
    let restored = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(restored.lane(), original.lane());
    doc.replay(&redo.inverse).unwrap();
    // Equal automation data does not revive the initial receipt.
    for old in [&original, &fixed] {
        assert!(run.replace_inserted_gain_mode(old, project(&doc)).is_err());
    }
    run.replace_inserted_gain_mode(&restored, project(&doc))
        .unwrap();
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28, 0x28, 0x28]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_release_or_restoration_preserves_the_writer_for_a_later_edit() {
    for mode in [RELEASE_REFUSED, RESTORE_REFUSED] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let (_, removed) = assign_then_edit(&mut doc, &run, true);
        let project =
            |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
        let edit = if mode == RESTORE_REFUSED {
            let original = run.confirmed_inserted_gain().unwrap().clone();
            run.replace_inserted_gain_mode(&original, project(&doc))
                .unwrap();
            doc.replay(&removed.inverse).unwrap()
        } else {
            removed
        };
        let owner = run.confirmed_inserted_gain().unwrap().clone();
        let request = project(&doc);
        let result = run.replace_inserted_gain_mode(&owner, request.clone());
        assert!(
            matches!(result, Err(DeliveryError::Rejected(_))),
            "{mode}: {result:?}"
        );
        assert_eq!(run.confirmed_inserted_gain().unwrap().lane(), owner.lane());
        assert!(run.confirmed_manual_gains().is_empty());
        assert_private_writers(&mut run);
        assert!(run.replace_inserted_gain_mode(&owner, request).is_err());

        let opposite = doc.replay(&edit.inverse).unwrap();
        doc.replay(&opposite.inverse).unwrap();
        let next = project(&doc);
        run.replace_inserted_gain_mode(&owner, next.clone())
            .unwrap();
        assert_eq!(
            Some(run.confirmed_inserted_gain().unwrap().lane()),
            next.inserted_gain_automation()
        );
        run.stop().unwrap();
        assert_reaped(&trace);
        let expected: &[u8] = if mode == RESTORE_REFUSED {
            &[0x27, 0x48, 0x49, 0x28, 0x28, 0x28]
        } else {
            &[0x27, 0x48, 0x49, 0x28, 0x28]
        };
        assert_eq!(mutations(&trace), expected);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn uncertain_mode_delivery_retires_the_pass_without_retry_or_private_writes() {
    for mode in [UPDATE_BAD_ACK, UPDATE_LOST, UPDATE_MISSING] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let owner = run.confirmed_inserted_gain().unwrap().clone();
        assign_then_edit(&mut doc, &run, true);
        let request = doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
        let result = run.replace_inserted_gain_mode(&owner, request.clone());
        assert!(
            matches!(result, Err(DeliveryError::Unresolved(_))),
            "{mode}: {result:?}"
        );
        assert!(run.confirmed_inserted_gain().is_none());
        assert!(run.replace_inserted_gain_mode(&owner, request).is_err());
        assert_reaped(&trace);
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28]);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn no_wire_confirmation_fences_superseded_release_and_restoration() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, ACCEPT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let project =
        |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let (_, removed) = assign_then_edit(&mut doc, &run, true);
    let release = project(&doc);
    let redo = doc.replay(&removed.inverse).unwrap();
    run.replace_inserted_gain_mode(&original, project(&doc))
        .unwrap();
    let automatic = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(automatic.lane(), original.lane());
    for stale in [&original, &automatic] {
        assert!(
            run.replace_inserted_gain_mode(stale, release.clone())
                .is_err()
        );
    }
    let undo = doc.replay(&redo.inverse).unwrap();
    assert!(
        run.replace_inserted_gain_mode(&original, project(&doc))
            .is_err()
    );
    run.replace_inserted_gain_mode(&automatic, project(&doc))
        .unwrap();
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    let redo = doc.replay(&undo.inverse).unwrap();
    let restore = project(&doc);
    doc.replay(&redo.inverse).unwrap();
    run.replace_inserted_gain_mode(&fixed, project(&doc))
        .unwrap();
    let confirmed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(confirmed.lane(), fixed.lane());
    for stale in [&fixed, &confirmed] {
        assert!(
            run.replace_inserted_gain_mode(stale, restore.clone())
                .is_err()
        );
    }
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn state_before_the_confirmed_processor_frame_cannot_change_its_mode() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, REGRESSED);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let owner = run.confirmed_inserted_gain().unwrap().clone();
    assign_then_edit(&mut doc, &run, true);
    let request = doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    assert!(matches!(
        run.replace_inserted_gain_mode(&owner, request),
        Err(DeliveryError::Unresolved(_))
    ));
    assert!(run.confirmed_inserted_gain().is_none());
    assert_reaped(&trace);
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49]);
}

fn edit_released_amount(doc: &mut ProjectDocument) -> ProjectChange {
    use blue_data::project::{BsbEdit, EffectEdit, MixerEdit};
    let target = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let widget = doc.effect_snapshot(&target).unwrap().interface.widgets[1]
        .id
        .clone();
    capacity::edit(
        doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget,
                    value: 0.25,
                },
            }],
        },
    )
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn committed_knob_history_only_writes_the_released_amount_and_fences_stale_receipts() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, AMOUNT);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    let (_, removed) = assign_then_edit(&mut doc, &run, true);
    let mode = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    let amount = |doc: &ProjectDocument| {
        doc.live_mixer_inserted_gain_amount(&startup, &plan)
            .unwrap()
    };
    run.replace_inserted_gain_mode(&original, mode(&doc))
        .unwrap();
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    let change = edit_released_amount(&mut doc);
    let proposal = amount(&doc);
    assert!(
        run.replace_inserted_gain_curve(&fixed, proposal.clone())
            .is_err()
    );
    assert!(
        run.replace_inserted_gain_mode(&fixed, proposal.clone())
            .is_err()
    );
    assert!(
        run.replace_inserted_gain_amount(&original, proposal.clone())
            .is_err()
    );
    run.replace_inserted_gain_amount(&fixed, proposal).unwrap();
    let changed = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(changed.lane().manual_value, Some(0.25));
    let redo = doc.replay(&change.inverse).unwrap();
    run.replace_inserted_gain_amount(&changed, amount(&doc))
        .unwrap();
    let undone = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(undone.lane(), fixed.lane());
    let undo = doc.replay(&redo.inverse).unwrap();
    assert!(
        run.replace_inserted_gain_amount(&fixed, amount(&doc))
            .is_err()
    );
    run.replace_inserted_gain_amount(&undone, amount(&doc))
        .unwrap();
    let redone = run.confirmed_inserted_gain().unwrap().clone();
    assert_eq!(redone.lane(), changed.lane());

    // Coalesce the last Undo and reassignment into one mode change.
    doc.replay(&undo.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    let restore = mode(&doc);
    assert!(
        run.replace_inserted_gain_amount(&redone, restore.clone())
            .is_err()
    );
    run.replace_inserted_gain_mode(&redone, restore).unwrap();
    assert_eq!(
        run.confirmed_inserted_gain().unwrap().lane(),
        original.lane()
    );
    assert_private_writers(&mut run);
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(
        mutations(&trace),
        [0x27, 0x48, 0x49, 0x28, 0x21, 0x21, 0x21, 0x28]
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_fixed_amount_can_be_revisited_but_uncertain_delivery_retires_authority() {
    for mode in [AMOUNT_REFUSED, AMOUNT_BAD_ACK] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, plan, mut run) = cold_score(config);
        insert(&mut doc);
        publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
        let original = run.confirmed_inserted_gain().unwrap().clone();
        assign_then_edit(&mut doc, &run, true);
        let release = doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
        run.replace_inserted_gain_mode(&original, release).unwrap();
        let fixed = run.confirmed_inserted_gain().unwrap().clone();
        let amount = |doc: &ProjectDocument| {
            doc.live_mixer_inserted_gain_amount(&startup, &plan)
                .unwrap()
        };
        let edit = edit_released_amount(&mut doc);
        let result = run.replace_inserted_gain_amount(&fixed, amount(&doc));
        assert!(
            run.replace_inserted_gain_amount(&fixed, amount(&doc))
                .is_err()
        );
        assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28, 0x21]);
        if mode == AMOUNT_REFUSED {
            assert!(
                matches!(result, Err(DeliveryError::Rejected(_))),
                "{result:?}"
            );
            assert_eq!(run.confirmed_inserted_gain().unwrap().lane(), fixed.lane());
            let redo = doc.replay(&edit.inverse).unwrap();
            run.replace_inserted_gain_amount(&fixed, amount(&doc))
                .unwrap();
            let renewed = run.confirmed_inserted_gain().unwrap().clone();
            assert_eq!(renewed.lane(), fixed.lane());
            doc.replay(&redo.inverse).unwrap();
            assert!(
                run.replace_inserted_gain_amount(&fixed, amount(&doc))
                    .is_err()
            );
            run.replace_inserted_gain_amount(&renewed, amount(&doc))
                .unwrap();
            assert_eq!(
                run.confirmed_inserted_gain().unwrap().lane().manual_value,
                Some(0.25)
            );
            run.stop().unwrap();
            assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28, 0x21, 0x21]);
        } else {
            assert!(
                matches!(result, Err(DeliveryError::Unresolved(_))),
                "{result:?}"
            );
            assert!(run.confirmed_inserted_gain().is_none());
        }
        assert_reaped(&trace);
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_matching_amount_cannot_renew_a_receipt_on_a_different_pass() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, RENEW_FOREIGN);
    let (mut doc, startup, plan, mut run) = cold_score(config);
    insert(&mut doc);
    publish(&mut run, &doc, &startup, &plan).unwrap().unwrap();
    let original = run.confirmed_inserted_gain().unwrap().clone();
    assign_then_edit(&mut doc, &run, true);
    let release = doc.live_mixer_inserted_gain_mode(&startup, &plan).unwrap();
    run.replace_inserted_gain_mode(&original, release).unwrap();
    let fixed = run.confirmed_inserted_gain().unwrap().clone();
    // Undo supersedes the edit before delivery. The fixed amount still
    // matches, but the peer changed passes just after the paired release.
    let edit = edit_released_amount(&mut doc);
    doc.replay(&edit.inverse).unwrap();
    let renewed = doc
        .live_mixer_inserted_gain_amount(&startup, &plan)
        .unwrap();
    let result = run.replace_inserted_gain_amount(&fixed, renewed);
    assert!(
        matches!(result, Err(DeliveryError::Unresolved(_))),
        "{result:?}"
    );
    assert!(run.confirmed_inserted_gain().is_none());
    assert_eq!(mutations(&trace), [0x27, 0x48, 0x49, 0x28]);
    assert_reaped(&trace);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn shared_gain_receipts_and_both_withdrawals_require_a_monotone_scoped_performer() {
    let private = Private::new().unwrap();
    let mixer = include_str!("../../../../../../../fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0
        .replace("-6", "0");
    let xml = include_str!("../../../../../tests/fixtures/clips-launcher.blue")
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
        );
    for mode in [
        EQUALITY,
        EARLY,
        EARLY_UNKNOWN,
        BEFORE_REMOVAL,
        BETWEEN,
        LOST_NUMERIC,
        LOST_SCOPE,
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "shared.blue", "host-test").ok);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let startup = doc
            .prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap();
        assert_eq!(startup.graph.strips, warm_graph().strips);
        let mut run =
            EngineSession::prepare_clips_with_routing(config, &score, &plan, &startup, 1, None)
                .unwrap();
        let change = insert(&mut doc);
        let install = run.publish_current_routing_and_effect(
            doc.shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
                .unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        );
        let mut expected = vec![0x27, 0x48, 0x49];
        let result = if matches!(mode, EARLY | EARLY_UNKNOWN | LOST_NUMERIC) {
            install
        } else {
            assert_eq!(install.unwrap().unwrap().sample_frame, 128);
            assert!(
                run.confirmed_inserted_gain()
                    .unwrap()
                    .lane()
                    .uses_project_beats()
            );
            doc.replay(&change.inverse).unwrap();
            expected.extend([0x48, 0x49]);
            capacity::publish(&mut run, &doc, &startup)
        };
        if mode == EQUALITY {
            assert_eq!(result.unwrap().unwrap().sample_frame, 640);
            expected.extend([0x22, 0x22]);
            assert!(run.confirmed_inserted_gain().is_none());
            run.stop().unwrap();
        } else {
            assert!(
                matches!(
                    result,
                    Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
                ),
                "{mode}: {result:?}"
            );
            assert!(run.confirmed_inserted_gain().is_none());
            if mode == BETWEEN {
                expected.push(0x22);
            }
        }
        assert_reaped(&trace);
        assert_eq!(mutations(&trace), expected, "{mode}");
    }
}
