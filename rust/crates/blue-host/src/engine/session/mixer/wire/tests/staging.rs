//! Script the host's revision exchange without admitting a new processor.
use super::*;
use crate::engine::session::mixer::{FIXED, Request, RevisionRequests, routing::ROUTING};
use std::sync::atomic::{AtomicU32, Ordering};

const PAIR: [NumericWrite; 2] = [
    NumericWrite {
        slot: 13,
        ordinal: 1,
        value: 0.75,
    },
    NumericWrite {
        slot: 13,
        ordinal: 0,
        value: 0.25,
    },
];

#[test]
fn numeric_aliases_keep_the_native_decimal_grammar_and_do_not_overlap() {
    for (slot, ordinal, suffix) in [
        (0, 0, "0"),
        (MAX_SLOTS - 1, 0, "1023"),
        (0, 1, "1024"),
        (MAX_SLOTS - 1, MAX_NUMERIC_PORTS - 1, "131071"),
    ] {
        let name = numeric_port(slot, ordinal);
        assert_eq!(name, format!("gk_blueRustMixerGain_{suffix}"));
        assert!(crate::engine::session::mixer::reserved_control(&name));
    }
    assert!(crate::engine::session::mixer::reserved_control(
        "blue_route_send_0_1"
    ));
    assert!(!crate::engine::session::mixer::reserved_control("gain"));
}

#[test]
fn validate_the_entire_batch_before_prepare() {
    let valid = |writes: &[NumericWrite]| ScopedBatch::new(writes, &[13, 14], |_, _| true).is_ok();
    let mut writes = (0..32)
        .map(|ordinal| NumericWrite { ordinal, ..PAIR[0] })
        .collect::<Vec<_>>();
    assert!(valid(&writes));
    writes.push(NumericWrite {
        ordinal: 32,
        ..PAIR[0]
    });
    assert!(!valid(&writes));
    assert!(valid(&[
        PAIR[0],
        NumericWrite {
            slot: 14,
            ..PAIR[0]
        }
    ]));
    assert!(!valid(&[
        PAIR[0],
        NumericWrite {
            value: 0.5,
            ..PAIR[0]
        }
    ]));
    for value in [f64::NAN, f64::INFINITY, -0.1, 1.01] {
        assert!(!valid(&[PAIR[0], NumericWrite { value, ..PAIR[1] }]));
    }
    assert!(valid(&[
        NumericWrite::gain(13, 0.),
        NumericWrite {
            ordinal: 127,
            value: 1.,
            ..PAIR[0]
        }
    ]));
    assert!(!valid(&[NumericWrite {
        ordinal: 128,
        ..PAIR[0]
    }]));
    for slot in [SEND_OFFSET, BYPASS | 13] {
        assert!(ScopedBatch::new(&[NumericWrite::gain(slot, 1.)], &[slot], |_, _| true).is_err());
    }
    assert!(ScopedBatch::new(&PAIR, &[BYPASS | 13, 14], |_, _| true).is_err());
}

#[test]
fn initial_gain_is_unchanged_and_checked_before_installation() {
    let encode = |values: &[f64]| {
        candidate(
            &[],
            1,
            0,
            &[13],
            std::iter::once(Cold {
                slot: 13,
                opcode: "blueRustMixerGain",
                source: "fixture",
                initial_gains: values,
                initial_selector: None,
                recording: None,
            }),
        )
    };
    let mut initial = 1_u16.to_le_bytes().to_vec();
    name(&mut initial, "gk_blueRustMixerGain_13");
    initial.extend_from_slice(&0.75_f64.to_le_bytes());
    initial.extend_from_slice(&0_u16.to_le_bytes()); // no strings
    assert!(encode(&[0.75]).unwrap().ends_with(&initial));
    initial.truncate(initial.len() - 2);
    initial[..2].copy_from_slice(&2_u16.to_le_bytes());
    name(&mut initial, "gk_blueRustMixerGain_1037");
    initial.extend_from_slice(&0.25_f64.to_le_bytes());
    initial.extend_from_slice(&0_u16.to_le_bytes());
    assert!(encode(&[0.75, 0.25]).unwrap().ends_with(&initial));
    assert!(encode(&[0.75, f64::NAN]).is_err());
    assert!(encode(&[1.25]).is_err());
    assert!(encode(&[0.; MAX_NUMERIC_PORTS as usize + 1]).is_err());
}

#[derive(Default)]
struct Script {
    selectors: &'static [(u16, Selector)],
    writes: usize,
    published: usize,
    cancelled: usize,
    supersede_after: Option<usize>,
    lose_cancel: bool,
}

impl Script {
    fn run(
        &mut self,
        request: u64,
        last: Result<Vec<u8>, EngineError>,
    ) -> Result<Outcome, EngineError> {
        self.run_with(FIXED, request, last)
    }

    fn run_with(
        &mut self,
        requests: RevisionRequests,
        request: u64,
        last: Result<Vec<u8>, EngineError>,
    ) -> Result<Outcome, EngineError> {
        let fence = Fence {
            request,
            ..test_fence()
        };
        let bytes = fence.encode();
        let desired = AtomicU32::new(fence.desired);
        let mut last = Some(last);
        let mut prepared = false;
        let mut count = 0;
        let reply = |outcome, audible, frame| {
            let mut packet = receipt_bytes(outcome, 7, audible, frame, 0);
            packet[17..25].copy_from_slice(&request.to_le_bytes());
            packet
        };
        let tokens = if self.selectors.len() == 2 {
            &[13, 14][..]
        } else {
            &[13][..]
        };
        let candidate = candidate(&bytes, 1, 0, tokens, std::iter::empty())?;
        let write_count = if self.selectors.is_empty() {
            2
        } else {
            1 + self.selectors.len()
        };
        let batch = if !self.selectors.is_empty() {
            ScopedBatch::new(&PAIR[1..], tokens, |slot, ordinal| {
                slot == 13 && ordinal == 0
            })?
            .with_selectors(self.selectors, tokens)?
        } else {
            ScopedBatch::new(&PAIR, &[13], |slot, ordinal| slot == 13 && ordinal < 2)?
        };
        requests
            .dispatch(
                &candidate,
                batch,
                || desired.load(Ordering::Acquire) == fence.desired,
                &fence,
                &bytes,
                |kind, payload| {
                    assert!(prepared || kind == requests.prepare);
                    let packet = match kind {
                        k if k == requests.prepare => {
                            assert!(!prepared);
                            assert_eq!(payload, candidate.as_slice());
                            prepared = true;
                            reply(1, 3, 64)
                        }
                        Request::MixerNumeric | Request::MixerString => {
                            let mut expected = bytes.clone();
                            let slot = if count == 2 { 14_u16 } else { 13_u16 };
                            expected.extend_from_slice(&slot.to_le_bytes());
                            match (!self.selectors.is_empty(), count, kind) {
                                (false, 0, Request::MixerNumeric) => {
                                    name(&mut expected, "gk_blueRustMixerGain_1037");
                                    expected.extend_from_slice(&0.75_f64.to_le_bytes());
                                }
                                (false, 1, Request::MixerNumeric)
                                | (true, 0, Request::MixerNumeric) => {
                                    name(&mut expected, "gk_blueRustMixerGain_13");
                                    expected.extend_from_slice(&0.25_f64.to_le_bytes());
                                }
                                (true, 1, Request::MixerString) => {
                                    assert_eq!(
                                        crate::engine::protocol::request(kind, payload)?[0],
                                        0x45
                                    );
                                    name(&mut expected, "gS_blueRustMixerGain_13");
                                    name(&mut expected, "new.wav");
                                }
                                (true, 2, Request::MixerString) => {
                                    name(&mut expected, "gS_blueRustMixerGain_14");
                                    name(&mut expected, "old.wav");
                                }
                                _ => panic!("unexpected scoped write"),
                            }
                            assert_eq!(payload, expected.as_slice());
                            count += 1;
                            self.writes += 1;
                            if self.supersede_after == Some(count) {
                                desired.fetch_add(1, Ordering::Release);
                            }
                            if count < write_count {
                                reply(1, 3, 0)
                            } else {
                                last.take().unwrap()?
                            }
                        }
                        k if k == requests.cancel => {
                            assert_eq!(payload, bytes.as_slice());
                            self.cancelled += 1;
                            if self.lose_cancel {
                                return Err(EngineError::Timeout("cancel"));
                            }
                            reply(4, 3, 0)
                        }
                        k if k == requests.publish => {
                            assert_eq!(count, write_count);
                            assert_eq!(payload, bytes.as_slice());
                            self.published += 1;
                            reply(3, 4, 128)
                        }
                        _ => panic!("unexpected request {kind:?}"),
                    };
                    receipt(&packet, &fence)
                },
            )
            .map(|reply| reply.outcome)
    }
}

#[test]
fn a_refused_second_write_cancels_both_then_a_fresh_request_can_commit_once() {
    for (code, outcome) in [
        (6, Outcome::Unsupported),
        (7, Outcome::Failed),
        (8, Outcome::Capacity),
    ] {
        let mut script = Script::default();
        let refused = script.run(9, Ok(receipt_bytes(code, 7, 3, 0, 0))).unwrap();
        assert_eq!(refused, outcome);
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (2, 1, 0)
        );
        let mut next = receipt_bytes(1, 7, 3, 0, 0);
        next[17..25].copy_from_slice(&10_u64.to_le_bytes());
        assert_eq!(script.run(10, Ok(next)).unwrap(), Outcome::Applied);
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (4, 1, 1)
        );
    }
    let mut script = Script {
        lose_cancel: true,
        ..Script::default()
    };
    assert!(matches!(
        script.run(9, Ok(receipt_bytes(6, 7, 3, 0, 0))),
        Err(EngineError::Protocol(_))
    ));
    assert_eq!((script.cancelled, script.published), (1, 0));
}

#[test]
fn superseding_after_either_write_cancels_without_publishing() {
    for count in [1, 2] {
        let mut script = Script {
            supersede_after: Some(count),
            ..Script::default()
        };
        assert_eq!(
            script.run(9, Ok(receipt_bytes(1, 7, 3, 0, 0))).unwrap(),
            Outcome::Cancelled
        );
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (count, 1, 0)
        );
    }
}

#[test]
fn ambiguous_second_write_retires_without_retry_publish_or_cancel() {
    let mut replies = vec![
        Err(EngineError::Timeout("numeric")),
        Ok(vec![1]),
        Ok(receipt_bytes(5, 7, 3, 0, 0)),
        Ok(receipt_bytes(2, 7, 3, 0, 0)),
        Ok(receipt_bytes(3, 7, 4, 128, 0)),
    ];
    for offset in [1, 9, 17, 25, 33, 41] {
        let mut stale = receipt_bytes(1, 7, 3, 0, 0);
        stale[offset] ^= 1;
        replies.push(Ok(stale));
    }
    for reply in replies {
        let mut script = Script::default();
        assert!(matches!(
            script.run(9, reply),
            Err(EngineError::Protocol(_))
        ));
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (2, 0, 0)
        );
    }
}

#[test]
fn routed_dispatch_stages_both_controls_before_one_publication() {
    let mut script = Script::default();
    let result = script
        .run_with(ROUTING, 9, Ok(receipt_bytes(1, 7, 3, 0, 0)))
        .unwrap();
    assert_eq!(result, Outcome::Applied);
    assert_eq!(
        (script.writes, script.cancelled, script.published),
        (2, 0, 1)
    );
}

#[test]
fn selector_descriptor_and_staging_use_only_known_labels_on_an_active_logical_token() {
    assert!(crate::engine::session::mixer::reserved_control(
        "gS_blueRustMixerGain_13"
    ));
    assert!(crate::engine::session::mixer::reserved_control(
        "gS_BlueMixerRack0_0"
    ));
    for invalid in ["", "../old.wav", "new.wav\0", "NEW.WAV", "other.wav"] {
        assert!(Selector::parse(invalid).is_none());
    }
    for (value, label) in [("old.wav", Selector::Old), ("new.wav", Selector::New)] {
        assert_eq!(Selector::parse(value), Some(label));
        let candidate = candidate(
            &[],
            1,
            0,
            &[13],
            std::iter::once(Cold {
                slot: 13,
                opcode: "blueRustMixerGain",
                source: "fixture",
                initial_gains: &[0.25],
                initial_selector: Some(label),
                recording: None,
            }),
        )
        .unwrap();
        let mut tail = 1_u16.to_le_bytes().to_vec();
        name(&mut tail, "gk_blueRustMixerGain_13");
        tail.extend_from_slice(&0.25_f64.to_le_bytes());
        tail.extend_from_slice(&1_u16.to_le_bytes());
        name(&mut tail, "gS_blueRustMixerGain_13");
        name(&mut tail, value);
        assert!(candidate.ends_with(&tail));
        let empty = || ScopedBatch::new(&[], &[13], |_, _| false).unwrap();
        let writes = [(13, label)];
        assert!(empty().with_selectors(&writes, &[BYPASS | 13]).is_err());
        assert!(empty().with_selectors(&[(14, label)], &[13]).is_err());
        assert!(
            empty()
                .with_selectors(&[(SEND_OFFSET, label)], &[SEND_OFFSET])
                .is_err()
        );
        let batch = empty().with_selectors(&writes, &[13]).unwrap();
        assert!(!batch.is_empty());
        assert_eq!(batch.messages(&[]).next().unwrap().0, Request::MixerString);
    }
    let writes = (0..32)
        .map(|ordinal| NumericWrite { ordinal, ..PAIR[0] })
        .collect::<Vec<_>>();
    for count in [31, 32] {
        let batch = ScopedBatch::new(&writes[..count], &[13], |_, _| true).unwrap();
        assert_eq!(
            batch.with_selectors(&[(13, Selector::Old)], &[13]).is_ok(),
            count == 31
        );
    }
}

#[test]
fn selector_and_numeric_write_publish_together_or_cancel_both_without_retry() {
    for (code, supersede_after, expected, counts) in [
        (1, None, Some(Outcome::Applied), (2, 0, 1)),
        (6, None, Some(Outcome::Unsupported), (2, 1, 0)),
        (1, Some(1), Some(Outcome::Cancelled), (1, 1, 0)),
        (1, Some(2), Some(Outcome::Cancelled), (2, 1, 0)),
        (5, None, None, (2, 0, 0)),
    ] {
        let mut script = Script {
            selectors: &[(13, Selector::New)],
            supersede_after,
            ..Script::default()
        };
        let result = script.run_with(ROUTING, 9, Ok(receipt_bytes(code, 7, 3, 0, 0)));
        assert_eq!(result.ok(), expected);
        assert_eq!((script.writes, script.cancelled, script.published), counts);
    }
}

const SELECTORS: &[(u16, Selector)] = &[(13, Selector::New), (14, Selector::Old)];

#[test]
fn reject_duplicate_inactive_or_out_of_range_second_selector_before_prepare() {
    let empty = || ScopedBatch::new(&[], &[13, 14], |_, _| false).unwrap();
    for (slot, token) in [
        (13, 13),
        (14, BYPASS | 14),
        (15, 14),
        (SEND_OFFSET, SEND_OFFSET),
    ] {
        let writes = [SELECTORS[0], (slot, Selector::Old)];
        assert!(matches!(
            empty().with_selectors(&writes, &[13, token]),
            Err(EngineError::InvalidInput(_))
        ));
    }
}

#[test]
fn numeric_and_both_selector_writes_share_the_revision_limit() {
    let writes = (0..32)
        .map(|ordinal| NumericWrite { ordinal, ..PAIR[0] })
        .collect::<Vec<_>>();
    for count in [30, 31, 32] {
        let batch = ScopedBatch::new(&writes[..count], &[13, 14], |_, _| true).unwrap();
        assert_eq!(
            batch.with_selectors(SELECTORS, &[13, 14]).is_ok(),
            count == 30
        );
    }
}

#[test]
fn both_selectors_and_gain_share_one_fence_and_recover_after_a_second_selector_refusal() {
    let mut script = Script {
        selectors: SELECTORS,
        ..Script::default()
    };
    let refused = script
        .run_with(ROUTING, 9, Ok(receipt_bytes(7, 7, 3, 0, 0)))
        .unwrap();
    assert_eq!(refused, Outcome::Failed);
    assert_eq!(
        (script.writes, script.cancelled, script.published),
        (3, 1, 0)
    );
    let mut next = receipt_bytes(1, 7, 3, 0, 0);
    next[17..25].copy_from_slice(&10_u64.to_le_bytes());
    assert_eq!(
        script.run_with(ROUTING, 10, Ok(next)).unwrap(),
        Outcome::Applied
    );
    assert_eq!(
        (script.writes, script.cancelled, script.published),
        (6, 1, 1)
    );
}

#[test]
fn stale_or_unanswered_second_selector_never_publishes_or_retries() {
    for reply in [
        Ok(receipt_bytes(5, 7, 3, 0, 0)),
        Err(EngineError::Timeout("selector")),
    ] {
        let mut script = Script {
            selectors: SELECTORS,
            ..Script::default()
        };
        assert!(matches!(
            script.run_with(ROUTING, 9, reply),
            Err(EngineError::Protocol(_))
        ));
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (3, 0, 0)
        );
    }
    for count in [1, 2, 3] {
        let mut script = Script {
            selectors: SELECTORS,
            supersede_after: Some(count),
            ..Script::default()
        };
        assert_eq!(
            script
                .run_with(ROUTING, 9, Ok(receipt_bytes(1, 7, 3, 0, 0)))
                .unwrap(),
            Outcome::Cancelled
        );
        assert_eq!(
            (script.writes, script.cancelled, script.published),
            (count, 1, 0)
        );
    }
}
