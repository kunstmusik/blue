use super::*;
use blue_data::project::{LiveMixerCandidate, LiveMixerInput, LiveMixerLane, LiveMixerProcessor};

pub(super) fn capabilities(qualified_start: bool) -> Vec<u8> {
    let mut data: serde_json::Value = serde_json::from_str(protocol::CAPABILITIES).unwrap();
    let features = data["features"].as_array_mut().unwrap();
    features.push("live-mixer-v2".into());
    features.push("live-mixer-instr-v1".into());
    if qualified_start {
        features.push("qualified-live-mixer-start-v1".into());
    }
    serde_json::to_vec(&data).unwrap()
}

#[derive(Default)]
pub(super) struct Script {
    audible: u64,
}

impl Script {
    pub(super) fn reply(&mut self, mode: &str, kind: u8, payload: &[u8]) -> Vec<u8> {
        const GENERATION: u64 = 42;
        if kind == 0x40 {
            assert!(payload.is_empty());
            let mut status = vec![111]; // Ready, cold, resource and owner snapshots.
            status.extend_from_slice(&GENERATION.to_le_bytes());
            status.extend_from_slice(&0_u64.to_le_bytes()); // Audible revision.
            for limit in [512_u16, 2048, 128] {
                status.extend_from_slice(&limit.to_le_bytes());
            }
            status.extend_from_slice(&64_u64.to_le_bytes());
            status.extend_from_slice(&48_000_u32.to_le_bytes());
            status.extend_from_slice(&[0; 6]); // Owned, reserved, draining.
            status.extend_from_slice(&[0; 44]); // Empty owner and receipt evidence.
            status.extend_from_slice(&[1, 0, 0, 0]); // One empty chain.
            return status;
        }
        let id_len = u16::from_le_bytes(payload[..2].try_into().unwrap()) as usize;
        assert_eq!(&payload[2..2 + id_len], b"host-test");
        let fence = &payload[2 + id_len..];
        let number =
            |offset: usize| u64::from_le_bytes(fence[offset..offset + 8].try_into().unwrap());
        assert_eq!(number(0), GENERATION);
        let request = number(8);
        let base = number(16);
        let revision = number(24);
        let outcome: u8 = match kind {
            0x41 => {
                assert_eq!(base, self.audible);
                assert_eq!(u16::from_le_bytes(fence[32..34].try_into().unwrap()), 1);
                if mode == "mixer-reject" && request == 1 {
                    7
                } else {
                    1
                }
            }
            0x42 => {
                assert_eq!(base, self.audible);
                assert_eq!(fence.len(), 32);
                if mode == "mixer-stale" {
                    // A structurally valid receipt for another request.
                    return receipt(3, GENERATION, base + 1, request + 1, revision);
                }
                if mode.starts_with("mixer-lost-") {
                    thread::sleep(Duration::from_millis(325));
                }
                if mode == "mixer-adopting" {
                    self.audible += 1;
                    2
                } else if matches!(mode, "mixer-lost-fenced" | "mixer-pending") {
                    2
                } else {
                    self.audible += 1;
                    3
                }
            }
            0x43 if matches!(mode, "mixer-lost-fenced" | "mixer-undo") => 4,
            0x44 if mode == "mixer-adopting" => 3,
            0x43 if mode == "mixer-lost-applied" => 3,
            0x44 if mode == "mixer-pending" => {
                self.audible += 1;
                3
            }
            _ => panic!("Unexpected mixer command {kind:#x} in {mode}"),
        };
        let mut reply = receipt(outcome, GENERATION, self.audible, request, revision);
        if outcome == 3 && mode == "mixer-order" {
            reply[41] = 1;
        }
        if outcome == 3 && mode == "mixer-duplicate-frame" {
            reply[33..41].copy_from_slice(&64u64.to_le_bytes());
        }
        reply
    }
}

fn receipt(outcome: u8, generation: u64, audible: u64, request: u64, revision: u64) -> Vec<u8> {
    let mut bytes = vec![outcome];
    let frame = if outcome == 3 { audible * 64 } else { 0 };
    for value in [generation, audible, request, revision, frame] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 6]); // Order and empty detail.
    bytes
}

pub(super) fn gain() -> LiveMixerCandidate {
    LiveMixerCandidate {
        processors: vec![LiveMixerProcessor {
            key: "gain-test".into(),
            enabled: true,
            binding: None,
            lanes: [
                LiveMixerLane {
                    input: LiveMixerInput::Left,
                    gain: 0.5,
                },
                LiveMixerLane {
                    input: LiveMixerInput::Right,
                    gain: 0.25,
                },
            ],
        }],
    }
}

fn start(config: EngineConfig) -> Result<EngineSession, EngineError> {
    EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveMixer(
            LiveMixerPreparation::new("host-test", 1, 1, 0, None, LiveMixerCandidate::default())
                .unwrap(),
        )),
    )
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn live_mixer_recovery_uses_one_mutation_and_only_exact_proofs() {
    let private = Private::new().unwrap();
    for mode in ["mixer-order", "mixer-duplicate-frame"] {
        let (config, _) = scripted(&private, mode);
        let mut run = start(config).unwrap();
        let mut next = gain();
        if mode == "mixer-duplicate-frame" {
            run.publish_mixer(2, gain()).unwrap().unwrap();
            next.processors[0].enabled = false;
        }
        assert!(matches!(
            run.publish_mixer(3, next),
            Err(DeliveryError::Unresolved(_))
        ));
    }
    let (config, trace) = scripted(&private, "mixer-old");
    assert!(matches!(
        start(config),
        Err(EngineError::UnsupportedCapability(_))
    ));
    assert_eq!(fs::read(trace).unwrap(), [9, 0x13]);

    for (mode, recovery) in [
        ("mixer-lost-applied", 0x43),
        ("mixer-lost-fenced", 0x43),
        ("mixer-pending", 0x44),
        ("mixer-adopting", 0x44),
        ("mixer-stale", 0),
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut run = start(config).unwrap();
        let address = fs::read(trace.with_extension("control")).unwrap();
        let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
        let result = run.publish_mixer(2, gain());
        match mode {
            "mixer-lost-fenced" => {
                assert!(matches!(result, Err(DeliveryError::Fenced)));
                assert!(run.state().unwrap().running);
                run.stop().unwrap();
            }
            "mixer-stale" => {
                assert!(matches!(
                    result,
                    Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
                ));
                assert!(!socket.parent().unwrap().exists());
            }
            _ => {
                let applied = result.unwrap().unwrap();
                assert_eq!(
                    (
                        applied.revision,
                        applied.audible_revision,
                        applied.sample_frame
                    ),
                    (2, 1, 64)
                );
                run.stop().unwrap();
            }
        }
        let codes = fs::read(trace).unwrap();
        let writes = codes
            .into_iter()
            .filter(|code| (0x41..=0x44).contains(code))
            .collect::<Vec<_>>();
        let expected = if recovery == 0 {
            vec![0x41, 0x42]
        } else {
            vec![0x41, 0x42, recovery]
        };
        assert_eq!(writes, expected, "{mode}");
    }

    let (config, trace) = scripted(&private, "mixer-undo");
    let mut run = start(config).unwrap();
    let newer = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(3));
    assert!(matches!(
        run.publish_current_mixer(2, gain(), newer),
        Err(DeliveryError::Fenced)
    ));
    let writes = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| (0x41..=0x44).contains(code))
        .collect::<Vec<_>>();
    assert_eq!(writes, [0x41, 0x43]);
    run.stop().unwrap();

    let (config, _) = scripted(&private, "mixer-reject");
    let mut run = start(config).unwrap();
    assert!(matches!(
        run.publish_mixer(2, gain()),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(run.state().unwrap().running);
    assert_eq!(
        run.publish_mixer(3, gain())
            .unwrap()
            .unwrap()
            .audible_revision,
        1
    );
    let mut copy = gain();
    copy.processors[0].key = "copy".into();
    assert_eq!(
        run.publish_mixer(4, copy)
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    run.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}
