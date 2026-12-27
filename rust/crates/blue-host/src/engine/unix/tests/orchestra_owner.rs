//! Scripted structural Orchestra negotiation and publication.
use super::*;
use crate::engine::OrchestraApplied;
use blue_data::project::{ArrangementEdit, ProjectOperation};
use std::sync::{Arc, atomic::AtomicU32};

pub(super) fn capabilities(mode: &str) -> Vec<u8> {
    let mut capabilities: serde_json::Value = serde_json::from_str(protocol::CAPABILITIES).unwrap();
    let features = capabilities["features"].as_array_mut().unwrap();
    features.push("runtime-score-shared-v1".into());
    features.push("live-orchestra-v1".into());
    if mode != "meters-orchestra" {
        features.push("live-orchestra-structural-v1".into());
    }
    serde_json::to_vec(&capabilities).unwrap()
}

#[derive(Default)]
pub(super) struct Script {
    applied: u64,
}

impl Script {
    pub(super) fn reply(&mut self, mode: &str, code: u8, payload: &[u8], score: u64) -> Vec<u8> {
        let mut status = payload[..17].to_vec();
        status[0] = 2;
        let mut out = meters::orchestra_status(&status, score);
        if code != 0x50 {
            out.pop(); // only Status carries the initialization cursor
            out[0] = 1;
            out[17..25].copy_from_slice(&payload[17..25]);
            assert_eq!(payload[33..41], self.applied.to_le_bytes());
            match code {
                0x51 => {
                    assert_eq!(payload[0], 2);
                    assert_eq!(payload[57..59], [1, u8::from(self.applied == 0)]);
                    if mode == "meters-orchestra-refused" {
                        out[81] = 9; // Unsupported
                    }
                }
                0x52 => {
                    assert_eq!(payload[0], 1);
                    self.applied += 1;
                    out[81] = 3; // Applied
                    if mode == "meters-orchestra-foreign" {
                        out[17] ^= 1;
                    }
                }
                _ => panic!("unexpected Orchestra command {code}"),
            }
        }
        out[25..33].copy_from_slice(&self.applied.to_le_bytes());
        out
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn ownership_requires_structural_support_and_a_confirmed_single_publication() {
    for mode in [
        "meters-orchestra",
        "meters-orchestra-refused",
        "meters-orchestra-foreign",
        "meters-orchestra-accepted",
    ] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, _) = pause_audition::scheduled_score();
        let plan = doc.prepare_live_orchestra().unwrap();
        let mut session = EngineSession::start_live_orchestra(config, &plan, 1).unwrap();
        let edit = ArrangementEdit::SetEnabled {
            target: plan.owner().to_opaque_id(),
            enabled: false,
        };
        let off = doc
            .submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
            .unwrap()
            .unwrap();
        let change = plan.prepare_owner_change(&doc).unwrap();
        let desired = Arc::new(AtomicU32::new(change.revision()));
        assert!(matches!(
            session.set_current_orchestra_owner(
                change.clone(),
                Arc::new(AtomicU32::new(change.revision() + 1))
            ),
            Err(DeliveryError::Fenced)
        ));
        let result = session.set_current_orchestra_owner(change.clone(), desired.clone());
        let expected: &[u8] = match mode {
            "meters-orchestra" => {
                assert!(matches!(result, Err(DeliveryError::Unsupported)));
                &[]
            }
            "meters-orchestra-refused" => {
                assert!(matches!(result, Err(DeliveryError::Rejected(_))));
                assert!(matches!(
                    session.set_current_orchestra_owner(change, desired),
                    Err(DeliveryError::InvalidInput(_))
                ));
                &[0x51]
            }
            "meters-orchestra-foreign" => {
                assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
                &[0x51, 0x52]
            }
            _ => {
                assert!(matches!(
                    result,
                    Ok((OrchestraApplied::Applied { request: 1, .. }, 0))
                ));
                let state = session.scheduled_state().unwrap().orchestra.unwrap();
                assert!(!state.active);
                assert_eq!((state.owner_request, state.sounding_request), (1, 0));
                doc.replay(&off.inverse).unwrap();
                let restored = plan.prepare_owner_change(&doc).unwrap();
                let revision = Arc::new(AtomicU32::new(restored.revision()));
                assert!(matches!(
                    session.set_current_orchestra_owner(restored, revision),
                    Ok((OrchestraApplied::Applied { request: 2, .. }, 0))
                ));
                assert!(matches!(
                    session.set_current_orchestra_owner(change, desired),
                    Err(DeliveryError::InvalidInput(_))
                ));
                &[0x51, 0x52, 0x51, 0x52]
            }
        };
        if mode != "meters-orchestra-foreign" {
            let state = session.scheduled_state().unwrap().orchestra.unwrap();
            assert!(state.active);
            assert_eq!(state.sounding_request, 0);
            assert_eq!(
                state.owner_request,
                if mode == "meters-orchestra-accepted" {
                    2
                } else {
                    0
                }
            );
            session.stop().unwrap();
        }
        let commands = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|code| (0x51..=0x54).contains(code))
            .collect::<Vec<_>>();
        assert_eq!(commands, expected, "{mode}");
        fs::remove_dir_all(&private.dir).unwrap();
    }
}
