use super::*;
use crate::engine::{MixerApplied, RoutedMixerEdit};
use blue_data::project::{LiveMixerCandidate, LiveMixerRouteStrip, LiveMixerRoutingGraph};
use std::sync::atomic::AtomicU32;

const GENERATION: u64 = 42;

pub(super) fn capabilities(mode: &str) -> Vec<u8> {
    let mut data: serde_json::Value = serde_json::from_str(protocol::CAPABILITIES).unwrap();
    let features = data["features"].as_array_mut().unwrap();
    features.push("live-mixer-v2".into());
    features.push("qualified-live-mixer-start-v1".into());
    if mode != "routing-old" {
        features.push("live-mixer-routing-v1".into());
    }
    if mode != "routing-no-instr" {
        features.push("live-mixer-instr-v1".into());
    }
    serde_json::to_vec(&data).unwrap()
}

fn graph(output: u16) -> LiveMixerRoutingGraph {
    let strips = (0..3)
        .map(|index| LiveMixerRouteStrip {
            slot: index as u16,
            role: index as u8,
            output: [output, 2, u16::MAX][index],
            incarnation: 1,
            level_db: [0.0, -12.0, -6.0][index],
            pan: 0.0,
            gate: 1.0,
        })
        .collect();
    LiveMixerRoutingGraph {
        ingress_epoch: 1,
        strips,
        sends: Vec::new(),
        chains: vec![vec![]; 512],
    }
}

#[derive(Default)]
pub(super) struct Script {
    audible: u64,
    effect: bool,
}

impl Script {
    pub(super) fn reply(&mut self, mode: &str, kind: u8, payload: &[u8]) -> Vec<u8> {
        if kind == 0x47 {
            assert!(payload.is_empty());
            return self.status(mode);
        }
        let (fence, proposed) = if kind == 0x48 {
            assert_eq!(payload[0], 1);
            assert_eq!(u64::from_le_bytes(payload[1..9].try_into().unwrap()), 1);
            let length = u32::from_le_bytes(payload[9..13].try_into().unwrap()) as usize;
            let (fence, proposed_graph) = payload[13..].split_at(length);
            let output = if self.audible == 0 { 1 } else { 2 };
            assert_eq!(proposed_graph, graph_bytes(graph(output)));
            (fence, true)
        } else {
            (payload, false)
        };
        let id_len = u16::from_le_bytes(fence[..2].try_into().unwrap()) as usize;
        assert_eq!(&fence[2..2 + id_len], b"host-test");
        let fence = &fence[2 + id_len..];
        let number =
            |offset: usize| u64::from_le_bytes(fence[offset..offset + 8].try_into().unwrap());
        assert_eq!(number(0), GENERATION);
        let request = number(8);
        let base = number(16);
        let revision = number(24);
        if proposed {
            assert_eq!(&fence[32..34], &512_u16.to_le_bytes());
            if mode.starts_with("routing-snapshot")
                || mode == "routing-keeps-effect"
                || mode == "routing-cold-reject"
            {
                let chains = &fence[34..1060];
                assert_eq!(&chains[..10], &[0; 10]);
                assert_eq!(&chains[10..14], &[1, 0, 0, 0]);
                assert_eq!(&chains[14..], &[0; 1012]);
                let cold = &fence[1060..];
                if self.audible == 0 {
                    assert_eq!(&cold[..4], &[1, 0, 0, 1]);
                    assert!(
                        cold.windows(b";@blue-live-mixer-instr-".len())
                            .any(|v| v == b";@blue-live-mixer-instr-")
                    );
                } else {
                    assert!(cold.is_empty(), "retained owner must not compile again");
                }
                self.effect = true;
            } else {
                assert_eq!(&fence[34..], &[0; 1024]);
            }
        } else {
            assert_eq!(fence.len(), 32);
        }
        let outcome = match kind {
            0x48 if mode == "routing-reject" && request == 1 => 7,
            0x48 if mode == "routing-cold-reject" => {
                let mut body = receipt(7, base, request, revision);
                body[41] = 1; // Native failed cold slot plus one.
                return body;
            }
            0x48 => {
                assert_eq!(self.audible, base);
                if mode == "routing-superseded" {
                    thread::sleep(Duration::from_millis(100));
                }
                1
            }
            0x49 if mode == "routing-mismatch" => {
                return receipt(3, base + 1, request + 1, revision);
            }
            0x49 if mode == "routing-lost" => {
                thread::sleep(Duration::from_millis(325));
                self.audible += 1;
                2
            }
            0x49 if mode.starts_with("routing-snapshot") => {
                self.audible += 1;
                0
            }
            0x49 => {
                self.audible += 1;
                3
            }
            0x4a if mode == "routing-superseded" => 4,
            0x4a if mode == "routing-lost" => 3,
            _ => panic!("unexpected routing request {kind:#x} in {mode}"),
        };
        let mut body = receipt(outcome, self.audible, request, revision);
        if mode == "routing-zero-frame" && kind == 0x49 {
            body[33..41].fill(0);
        }
        if mode == "routing-same-frame" && kind == 0x49 {
            body[33..41].copy_from_slice(&64_u64.to_le_bytes());
        }
        body
    }

    fn status(&self, mode: &str) -> Vec<u8> {
        let mut mixer = vec![111]; // Configured + ready + cold + resources + snapshot.
        if self.audible != 0 && mode == "routing-snapshot-not-ready" {
            mixer[0] &= !2;
        }
        mixer.extend_from_slice(&GENERATION.to_le_bytes());
        mixer.extend_from_slice(&self.audible.to_le_bytes());
        for limit in [512_u16, 2048, 128] {
            mixer.extend_from_slice(&limit.to_le_bytes());
        }
        mixer.extend_from_slice(&64_u64.to_le_bytes());
        let rate: u32 = if self.audible != 0 && mode == "routing-snapshot-rate" {
            44_100
        } else {
            48_000
        };
        mixer.extend_from_slice(&rate.to_le_bytes());
        mixer.extend_from_slice(&[0; 6]); // Owned, reserved, draining.
        let installed = self.audible != 0 && self.effect && mode != "routing-snapshot-chain";
        let owners = u16::from(installed);
        for _ in 0..3 {
            mixer.extend_from_slice(&owners.to_le_bytes());
        }
        mixer.extend_from_slice(&[0; 8]); // Released.
        if self.audible == 0 {
            mixer.extend_from_slice(&[0; 30]); // Empty document and no applied receipt.
        } else {
            mixer.extend_from_slice(&9_u16.to_le_bytes());
            mixer.extend_from_slice(b"host-test");
            for field in [1_u64, 2, 64] {
                mixer.extend_from_slice(&field.to_le_bytes());
            }
            mixer.extend_from_slice(&0_u32.to_le_bytes());
        }
        mixer.extend_from_slice(&512_u16.to_le_bytes());
        mixer.extend_from_slice(&[0; 10]);
        if installed {
            mixer.extend_from_slice(&[1, 0, 0, 0]);
        } else {
            mixer.extend_from_slice(&[0; 2]);
        }
        mixer.extend_from_slice(&[0; 1012]);

        let mut bytes = vec![1];
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        bytes.extend_from_slice(&256_u16.to_le_bytes());
        bytes.extend_from_slice(&1024_u16.to_le_bytes());
        bytes.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&mixer);
        let output = if self.audible == 0 || mode == "routing-snapshot-mismatch" {
            2
        } else {
            1
        };
        let mut report = graph(output);
        if mode == "routing-startup-mismatch" {
            report.strips[0].incarnation += 1;
        }
        bytes.extend_from_slice(&graph_bytes(report));
        bytes
    }
}

fn graph_bytes(graph: LiveMixerRoutingGraph) -> Vec<u8> {
    let mut bytes = 3_u16.to_le_bytes().to_vec();
    for strip in graph.strips {
        bytes.extend_from_slice(&strip.slot.to_le_bytes());
        bytes.push(strip.role);
        bytes.extend_from_slice(&strip.output.to_le_bytes());
        bytes.extend_from_slice(&strip.incarnation.to_le_bytes());
        for value in [strip.level_db, strip.pan, strip.gate] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&[0, 0]); // No sends.
    bytes
}

fn receipt(outcome: u8, audible: u64, request: u64, revision: u64) -> Vec<u8> {
    let mut bytes = vec![outcome];
    let frame = if outcome == 3 { audible * 64 } else { 0 };
    for value in [GENERATION, audible, request, revision, frame] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 6]); // Order and empty detail.
    bytes
}

fn start(config: EngineConfig) -> Result<EngineSession, EngineError> {
    EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(
            LiveRoutingPreparation::new("host-test", 1, graph(2), 5, Default::default()).unwrap(),
        )),
    )
}

fn publish(
    run: &mut EngineSession,
    revision: u32,
    output: u16,
    effect: bool,
    desired: Arc<AtomicU32>,
) -> Result<Option<MixerApplied>, DeliveryError> {
    let effect = if effect {
        super::mixer::gain()
    } else {
        LiveMixerCandidate::default()
    };
    run.deliver_routing(
        revision,
        RoutedMixerEdit {
            graph: graph(output),
            effect,
        },
        desired,
    )
}

fn apply(
    run: &mut EngineSession,
    revision: u32,
    output: u16,
    effect: bool,
) -> Result<Option<MixerApplied>, DeliveryError> {
    publish(
        run,
        revision,
        output,
        effect,
        Arc::new(AtomicU32::new(revision)),
    )
}

fn assert_reaped(trace: &std::path::Path) {
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    assert!(!socket.parent().unwrap().exists());
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn routing_recovery_authenticates_adoption_and_retires_uncertain_performance() {
    let private = Private::new().unwrap();
    for mode in ["routing-old", "routing-no-instr"] {
        let (config, trace) = scripted(&private, mode);
        assert!(matches!(
            start(config),
            Err(EngineError::UnsupportedCapability(_))
        ));
        assert_eq!(fs::read(trace).unwrap(), [9, 0x13]);
    }

    let (config, trace) = scripted(&private, "routing-startup-mismatch");
    assert!(matches!(start(config), Err(EngineError::Protocol(_))));
    assert_reaped(&trace);

    for (mode, recovery) in [
        ("routing-lost", Some(0x4a)),
        ("routing-snapshot", Some(0x47)),
        ("routing-mismatch", None),
        ("routing-snapshot-mismatch", Some(0x47)),
        ("routing-snapshot-not-ready", Some(0x47)),
        ("routing-snapshot-rate", Some(0x47)),
        ("routing-snapshot-chain", Some(0x47)),
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut run = start(config).unwrap();
        let result = apply(&mut run, 2, 1, mode.starts_with("routing-snapshot"));
        if !matches!(mode, "routing-lost" | "routing-snapshot") {
            assert!(matches!(
                result,
                Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
            ));
        } else {
            let proof = result.unwrap().unwrap();
            assert_eq!(
                (proof.revision, proof.audible_revision, proof.sample_frame),
                (2, 1, 64)
            );
            run.stop().unwrap();
        }
        assert_reaped(&trace);
        let codes = fs::read(trace).unwrap();
        let mutation_start = codes.iter().position(|&byte| byte == 0x48).unwrap();
        let routing = codes[mutation_start..]
            .iter()
            .copied()
            .filter(|code| (0x47..=0x4b).contains(code))
            .collect::<Vec<_>>();
        let expected = [Some(0x48), Some(0x49), recovery]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(routing, expected, "{mode}");
    }

    let (config, _) = scripted(&private, "routing-reject");
    let mut run = start(config).unwrap();
    assert!(matches!(
        apply(&mut run, 2, 1, false),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(run.state().unwrap().running);
    assert_eq!(
        apply(&mut run, 3, 1, false)
            .unwrap()
            .unwrap()
            .audible_revision,
        1
    );
    run.stop().unwrap();

    let (config, trace) = scripted(&private, "routing-zero-frame");
    let mut run = start(config).unwrap();
    assert!(matches!(
        apply(&mut run, 2, 1, false),
        Err(DeliveryError::Unresolved(_))
    ));
    assert_reaped(&trace);

    let (config, trace) = scripted(&private, "routing-same-frame");
    let mut run = start(config).unwrap();
    assert!(apply(&mut run, 2, 1, false).is_ok());
    assert!(matches!(
        apply(&mut run, 3, 2, false),
        Err(DeliveryError::Unresolved(_))
    ));
    assert_reaped(&trace);

    let (config, _) = scripted(&private, "routing-keeps-effect");
    let mut run = start(config).unwrap();
    assert!(apply(&mut run, 2, 1, true).is_ok());
    assert_eq!(
        apply(&mut run, 3, 2, true)
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    run.stop().unwrap();

    let (config, _) = scripted(&private, "routing-cold-reject");
    let mut run = start(config).unwrap();
    assert!(matches!(
        apply(&mut run, 2, 1, true),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(run.state().unwrap().running);
    run.stop().unwrap();

    let (config, trace) = scripted(&private, "routing-superseded");
    let mut run = start(config).unwrap();
    let desired = Arc::new(AtomicU32::new(2));
    let newer = desired.clone();
    let commands = trace.clone();
    let edit = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !fs::read(&commands).unwrap().contains(&0x48) {
            assert!(Instant::now() < deadline);
            thread::sleep(TICK);
        }
        newer.store(3, Ordering::Release);
    });
    assert!(matches!(
        publish(&mut run, 2, 1, false, desired),
        Err(DeliveryError::Fenced)
    ));
    edit.join().unwrap();
    assert!(run.state().unwrap().running);
    run.stop().unwrap();
    let codes = fs::read(trace).unwrap();
    assert!(!codes.contains(&0x49) && codes.contains(&0x4a));
    fs::remove_dir_all(&private.dir).unwrap();
}
