//! Script the host's revision exchange without admitting a new processor.
use super::*;
use crate::engine::unix::mixer::{FIXED, Request, RevisionRequests, routing::ROUTING};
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
        assert!(crate::engine::unix::mixer::reserved_control(&name));
    }
    assert!(crate::engine::unix::mixer::reserved_control(
        "blue_route_send_0_1"
    ));
    assert!(!crate::engine::unix::mixer::reserved_control("gain"));
}

#[test]
fn validate_the_entire_batch_before_prepare() {
    let valid = |writes: &[NumericWrite]| NumericBatch::new(writes, &[13, 14], |_, _| true).is_ok();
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
        assert!(NumericBatch::new(&[NumericWrite::gain(slot, 1.)], &[slot], |_, _| true).is_err());
    }
    assert!(NumericBatch::new(&PAIR, &[BYPASS | 13, 14], |_, _| true).is_err());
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
        second: Result<Vec<u8>, EngineError>,
    ) -> Result<Outcome, EngineError> {
        self.run_with(FIXED, request, second)
    }

    fn run_with(
        &mut self,
        requests: RevisionRequests,
        request: u64,
        second: Result<Vec<u8>, EngineError>,
    ) -> Result<Outcome, EngineError> {
        let fence = Fence {
            request,
            ..test_fence()
        };
        let bytes = fence.encode();
        let desired = AtomicU32::new(fence.desired);
        let mut second = Some(second);
        let mut prepared = false;
        let mut count = 0;
        let reply = |outcome, audible, frame| {
            let mut packet = receipt_bytes(outcome, 7, audible, frame, 0);
            packet[17..25].copy_from_slice(&request.to_le_bytes());
            packet
        };
        let candidate = candidate(&bytes, 1, 0, &[13], std::iter::empty())?;
        requests
            .dispatch(
                &candidate,
                NumericBatch::new(&PAIR, &[13], |slot, ordinal| slot == 13 && ordinal < 2)?,
                &desired,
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
                        Request::MixerNumeric => {
                            let (port, value) = match count {
                                0 => ("gk_blueRustMixerGain_1037", 0.75_f64),
                                1 => ("gk_blueRustMixerGain_13", 0.25_f64),
                                _ => panic!("unexpected extra write"),
                            };
                            let mut expected = bytes.clone();
                            expected.extend_from_slice(&13_u16.to_le_bytes());
                            expected.extend_from_slice(
                                &u16::try_from(port.len()).unwrap().to_le_bytes(),
                            );
                            expected.extend_from_slice(port.as_bytes());
                            expected.extend_from_slice(&value.to_le_bytes());
                            assert_eq!(payload, expected.as_slice());
                            count += 1;
                            self.writes += 1;
                            if self.supersede_after == Some(count) {
                                desired.fetch_add(1, Ordering::Release);
                            }
                            if count == 1 {
                                reply(1, 3, 0)
                            } else {
                                second.take().unwrap()?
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
                            assert_eq!(count, 2);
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
