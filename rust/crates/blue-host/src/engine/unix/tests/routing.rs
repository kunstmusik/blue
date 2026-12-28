mod automated_gain;
mod capacity;
mod indexed;
mod ordered;
mod paste;
mod sample;
mod selector;

use super::*;
use crate::engine::{MixerApplied, MixerRouteControlKind, RoutedMixerEdit};
use blue_data::project::{
    LiveMixerCandidate, LiveMixerRouteSend, LiveMixerRouteStrip, LiveMixerRoutingGraph,
};
use std::sync::atomic::AtomicU32;

const GENERATION: u64 = 42;

pub(super) fn capabilities(mode: &str) -> Vec<u8> {
    let mut data: serde_json::Value = serde_json::from_str(protocol::CAPABILITIES).unwrap();
    let features = data["features"].as_array_mut().unwrap();
    features.push("live-mixer-v2".into());
    features.push("qualified-live-mixer-start-v1".into());
    if matches!(
        mode,
        "routing-dynamic-preview" | "routing-dynamic-automation"
    ) {
        features.push("live-mixer-route-automation-v1".into());
    }
    if mode == "routing-dynamic-automation" {
        features.push("live-mixer-route-automation-handoff-v1".into());
    }
    if automated_gain::shared(mode) {
        features.push("runtime-score-shared-v1".into());
        features.push("runtime-score-shared-clip-phase-v1".into());
        features.push("batch-gate-writes-v1".into());
        features.push("batch-channels-v1".into());
    }
    if mode.starts_with("routing-gain-automated-") {
        features.push("live-mixer-route-automation-v1".into());
        features.push("live-mixer-route-automation-handoff-v1".into());
        if mode != automated_gain::MISSING {
            features.push("automation-v1".into());
        }
        features.push("ordered-mixer-preview-v1".into());
    }
    if selector::active(mode)
        || sample::active(mode)
        || mode == "routing-gain-decline-manual"
        || (mode.starts_with("routing-gain-preview") && mode != "routing-gain-preview-legacy")
    {
        features.push("ordered-mixer-preview-v1".into());
    }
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

fn graph_with_send(output: u16, send: bool) -> LiveMixerRoutingGraph {
    let mut graph = graph(output);
    if send {
        graph.chains[1].push(1024);
        graph.sends.push(LiveMixerRouteSend {
            token: 1024,
            destination: 1,
            incarnation: 3,
            enabled: true,
            amount: 0.25,
            gate: 1.0,
        });
    }
    graph
}

fn warm_graph() -> LiveMixerRoutingGraph {
    let mut image = graph(1);
    image.strips.remove(1);
    image.strips[1].slot = 1;
    image.strips[1].level_db = 0.;
    image
}

// The delay is the only processor, with no new definitions or Sends.
fn warm_rows(site: usize) -> Vec<u8> {
    let mut rows = vec![0; 512 * 2 + 2];
    rows[site * 2] = 1;
    rows
}

#[derive(Default)]
pub(super) struct Script {
    audible: u64,
    effect: bool,
    controls: usize,
    restored: capacity::status::Restored,
    gain_revision: u64,
    ordered: ordered::Recovery,
    sample: sample::Reader,
    gain_curve: automated_gain::Stage,
    gain_receipt: (u64, u64),
    shared_document: Option<Vec<u8>>,
}

impl Script {
    pub(super) fn reply(&mut self, mode: &str, kind: u8, payload: &[u8]) -> Vec<u8> {
        if kind == 0x47 {
            assert!(payload.is_empty());
            if mode.starts_with("routing-rack-move-") && self.audible != 0 {
                return self.restored.snapshot(mode, self.audible);
            }
            if mode.starts_with("routing-ordered-") {
                return self.ordered.status(mode, self.audible);
            }
            self.gain_curve.has_snapshot = true;
            return self.status(mode);
        }
        if kind == 0x4c {
            return self.control_reply(mode, payload);
        }
        let (fence, proposed) = if kind == 0x48 {
            assert_eq!(payload[0], 1);
            assert_eq!(u64::from_le_bytes(payload[1..9].try_into().unwrap()), 1);
            let length = u32::from_le_bytes(payload[9..13].try_into().unwrap()) as usize;
            let (fence, proposed_graph) = payload[13..].split_at(length);
            let output = if self.audible == 0 { 1 } else { 2 };
            if mode.starts_with("routing-paste-") {
                assert_eq!(
                    proposed_graph,
                    graph_bytes(paste::image(mode, self.audible + 1))
                );
            } else if mode.starts_with("routing-ordered-") {
                assert_eq!(
                    proposed_graph,
                    graph_bytes(ordered::image(self.audible + 1))
                );
            } else if mode.starts_with("routing-indexed") {
                assert_eq!(proposed_graph, graph_bytes(indexed::graph()));
            } else if mode.starts_with("routing-rack-") {
                assert_eq!(proposed_graph, graph_bytes(capacity::startup_graph()));
            } else if matches!(mode, "routing-cold-transfer")
                || sample::active(mode)
                || mode.starts_with("routing-gain-")
            {
                let mut graph = warm_graph();
                if matches!(mode, automated_gain::GATES | automated_gain::MUTED_REFUSAL)
                    && self.audible == 1
                {
                    graph.strips[0].gate = 0.;
                }
                assert_eq!(proposed_graph, graph_bytes(graph));
            } else if mode == "routing-warm" {
                let mut image = warm_graph();
                let header = 2 + usize::from(u16::from_le_bytes(fence[..2].try_into().unwrap()));
                let request =
                    u64::from_le_bytes(fence[header + 8..header + 16].try_into().unwrap());
                if request > 1 {
                    image.strips[0].gate = 0.;
                }
                if request >= 6 {
                    image.strips[1].gate = 0.;
                }
                assert_eq!(proposed_graph, graph_bytes(image));
            } else if mode == "routing-dynamic-gates" {
                let mut expected = graph(2);
                if self.audible == 0 {
                    expected.strips[0].gate = 0.0;
                }
                assert_eq!(proposed_graph, graph_bytes(expected));
            } else if matches!(
                mode,
                "routing-dynamic" | "routing-dynamic-preview" | "routing-dynamic-automation"
            ) {
                // The new return is third in authored order but occupies
                // the fourth physical slot. Master must remain at slot 2.
                assert_eq!(proposed_graph.len(), 2 + 4 * 37 + 2);
                assert_eq!(&proposed_graph[..2], &4_u16.to_le_bytes());
                let added = &proposed_graph[2 + 2 * 37..][..37];
                assert_eq!(&added[..5], &[3, 0, 1, 2, 0]);
                assert!(u64::from_le_bytes(added[5..13].try_into().unwrap()) > 1);
                if mode == "routing-dynamic-automation" {
                    let gate = [1.0_f64, 0., 1.][self.audible as usize];
                    assert_eq!(&added[13..21], &0.0_f64.to_le_bytes());
                    assert_eq!(&added[29..37], &gate.to_le_bytes());
                } else if self.audible == 1 {
                    assert_eq!(&added[13..21], &(-7.0_f64).to_le_bytes());
                }
                assert_eq!(&proposed_graph[2 + 3 * 37..][..5], &[2, 0, 2, 255, 255]);
            } else if mode.starts_with("routing-control-moved-") {
                assert_eq!(proposed_graph, graph_bytes(pre_graph()));
            } else if mode == "routing-pre-retry" {
                let mut expected = pre_graph();
                expected.sends[0].amount = 0.75;
                assert_eq!(proposed_graph, graph_bytes(expected));
            } else {
                assert_eq!(proposed_graph, graph_bytes(graph(output)));
            }
            (fence, true)
        } else {
            (payload, false)
        };
        let id_len = u16::from_le_bytes(fence[..2].try_into().unwrap()) as usize;
        let document = &fence[2..2 + id_len];
        if automated_gain::shared(mode) {
            // The launcher prefixes the document name with its runtime identity.
            let id = document.strip_suffix(b":host-test").unwrap();
            assert!(!id.is_empty() && id.iter().all(u8::is_ascii_digit));
            let original = self
                .shared_document
                .get_or_insert_with(|| document.to_vec());
            assert_eq!(original.as_slice(), document);
        } else {
            assert_eq!(document, b"host-test");
        }
        let fence = &fence[2 + id_len..];
        let number =
            |offset: usize| u64::from_le_bytes(fence[offset..offset + 8].try_into().unwrap());
        assert_eq!(number(0), GENERATION);
        let request = number(8);
        let base = number(16);
        let revision = number(24);
        if sample::active(mode) {
            assert_eq!(base, self.audible);
            return self.sample.reply(
                mode,
                kind,
                request,
                revision,
                &fence[32..],
                &mut self.audible,
            );
        }
        if proposed {
            assert_eq!(&fence[32..34], &512_u16.to_le_bytes());
            if mode.starts_with("routing-paste-") {
                paste::check_request(mode, request, &fence[34..]);
            } else if mode.starts_with("routing-ordered-") {
                assert_eq!(request, self.audible + 1);
                ordered::check_request(request, &fence[34..]);
            } else if mode.starts_with("routing-indexed") {
                indexed::check_request(request, &fence[34..]);
            } else if mode.starts_with("routing-rack-move-") {
                capacity::status::check_move(mode, request, &fence[34..]);
            } else if mode == "routing-rack-capacity" {
                capacity::check_request(request, &fence[34..]);
            } else if selector::active(mode) {
                selector::prepare(request, &fence[34..]);
                self.gain_receipt = (request, revision);
            } else if mode.starts_with("routing-gain-automated-") {
                if matches!(mode, automated_gain::GATES | automated_gain::MUTED_REFUSAL)
                    && matches!(request, 2 | 3)
                {
                    assert_eq!(&fence[34..], warm_rows(3)); // Same token, no definition.
                } else {
                    self.gain_curve.check_prepare(&fence[34..]);
                }
            } else if mode.starts_with("routing-gain-") {
                let (rows, definitions) = fence[34..].split_at(1026);
                let manual = mode == "routing-gain-decline-manual"
                    || mode.starts_with("routing-gain-preview");
                assert_eq!(rows, warm_rows(if manual { 3 } else { 0 }));
                assert_eq!(definitions.is_empty(), request != 1);
                if manual && request == 1 {
                    // Initial numeric value, then zero string ports.
                    assert_eq!(
                        &definitions[definitions.len() - 10..][..8],
                        &0.75_f64.to_le_bytes()
                    );
                }
            } else if mode == "routing-cold-transfer" {
                // The declined move and its retry use the acknowledged
                // processor. Restoration needs a new private definition.
                let (site, token, cold) = match request {
                    1 => (0, 0_u16, true),
                    2 | 3 => (1, 0, false),
                    4 => (0, 0, false),
                    5 => (1, 1, true),
                    6 => (1, 0x8001, false),
                    _ => panic!("unexpected cold transfer request {request}"),
                };
                let mut rows = vec![0; 1024];
                if request != 4 {
                    rows[site * 2] = 1;
                    rows.splice(site * 2 + 2..site * 2 + 2, token.to_le_bytes());
                }
                let (actual, definitions) = fence[34..].split_at(rows.len());
                assert_eq!(actual, rows);
                if cold {
                    assert_eq!(&definitions[..4], &[1, token as u8, 0, 1]);
                } else {
                    assert!(definitions.is_empty());
                }
            } else if mode == "routing-warm" {
                // First proposal is declined. The subsequent mute may
                // close a gate, but may not move the delay off Master.
                let site = match request {
                    1 | 3 | 9..=12 => 0,
                    2 | 4..=8 => 3,
                    _ => panic!("unexpected warm request {request}"),
                };
                let mut expected = warm_rows(site);
                if matches!(request, 5 | 7 | 10 | 11) {
                    expected[site * 2 + 3] = 0x80;
                }
                assert_eq!(&fence[34..], expected);
            } else if mode == "routing-pre-retry" || mode.starts_with("routing-control-moved-") {
                assert_eq!(&fence[34..38], &[1, 0, 0, 4]);
                assert_eq!(&fence[38..], &[0; 1022]);
            } else if mode.starts_with("routing-snapshot")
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
        } else if selector::active(mode) && matches!(kind, 0x45 | 0x46) {
            assert_eq!(base, self.audible);
            if self.audible == 2 {
                assert_eq!(kind, 0x46);
                assert_eq!(
                    (request, revision),
                    (self.gain_receipt.0 + 1, self.gain_receipt.1)
                );
                selector::check_write(kind, &fence[32..], 0.5);
                return control_receipt(2, base, request, revision);
            }
            assert_eq!(base, 1);
            assert_eq!((request, revision), self.gain_receipt);
            selector::check_write(kind, &fence[32..], 0.75);
        } else if kind == 0x46 {
            assert_eq!((base, self.audible), (1, 1));
            let port = b"gk_blueRustMixerGain_0";
            assert_eq!(&fence[32..36], &[0, 0, port.len() as u8, 0]);
            assert_eq!(&fence[36..36 + port.len()], port);
            if mode.starts_with("routing-gain-preview") {
                assert_eq!(&fence[36 + port.len()..], &0.5_f64.to_le_bytes());
                assert_eq!(revision, self.gain_revision);
                let outcome = match request {
                    2 => 2, // Pending, queued for the callback.
                    3 => 8, // Capacity. Explicit refusal.
                    4 if mode.ends_with("-stale") => {
                        return control_receipt(5, base + 1, request, revision);
                    }
                    4 if mode.ends_with("-ended") => {
                        let mut body = control_receipt(9, base, request, revision);
                        body[1..9].copy_from_slice(&(GENERATION + 1).to_le_bytes());
                        return body;
                    }
                    4 => 1, // Prepared belongs to staging only. Retire this pass.
                    _ => panic!("unexpected gain request {request}"),
                };
                return control_receipt(outcome, self.audible, request, revision);
            }
            assert_eq!(&fence[36 + port.len()..], &0.25_f64.to_le_bytes());
        } else {
            assert_eq!(fence.len(), 32);
        }
        if selector::active(mode) && matches!(kind, 0x49 | 0x4a) {
            assert_eq!(base, self.audible);
            assert_eq!((request, revision), self.gain_receipt);
        }
        let outcome = match kind {
            0x45 if mode == selector::DECLINE && request == 2 => 6,
            0x45 | 0x46 if selector::active(mode) => 1,
            0x4a if mode == selector::DECLINE && request == 2 => 4,
            0x49 if selector::active(mode) && request > 1 => {
                self.audible += 1;
                0 // Unknown publication. Require a snapshot of this exact pair.
            }
            0x46 if mode == "routing-gain-echo" => 1,
            0x46 if mode.starts_with("routing-gain-decline") && request == 2 => 6,
            0x46 if mode.starts_with("routing-gain-decline") && request == 3 => 1,
            0x4a if mode.starts_with("routing-gain-decline") && request == 2 => 4,
            0x48 if paste::single_refusal(mode) && request == 1 => {
                let outcome = if mode == paste::UNSUPPORTED { 6 } else { 7 };
                let mut body = receipt(outcome, base, request, revision);
                body[41] = 3; // New processor token 2 plus one.
                return body;
            }
            0x48 if mode == paste::FAILED && request == 1 => {
                let mut body = receipt(7, base, request, revision);
                body[41] = 4; // Second descriptor failed, slot 3 plus one.
                return body;
            }
            0x49 if mode == paste::CANCELLED && request == 1 => 4,
            0x49 if mode == automated_gain::CANCEL => 4,
            0x49 if mode == automated_gain::UNCERTAIN => {
                // Adoption may have happened, but the request echo is wrong.
                self.audible += 1;
                return receipt(3, self.audible, request + 1, revision);
            }
            0x48 if request == 4 && matches!(mode, ordered::CAPACITY | ordered::FAILED) => {
                assert_eq!((base, self.audible), (3, 3));
                let (outcome, reason) = if mode == ordered::CAPACITY {
                    (8, 2_u32)
                } else {
                    (7, 0)
                };
                let mut body = receipt(outcome, base, request, revision);
                // CompilerBudget (capacity only), failed delay slot 4 plus one.
                body[41..45].copy_from_slice(&((reason << 16) | 5).to_le_bytes());
                return body;
            }
            0x49 if request == 4 && mode == ordered::CANCELLED => 4,
            0x48 if mode == "routing-rack-capacity" && request == 2 => {
                assert_eq!((base, self.audible), (1, 1));
                let mut body = receipt(8, base, request, revision);
                // ProcessorSlots is reason 1. Exhaustion has no failed descriptor.
                body[41..45].copy_from_slice(&(1_u32 << 16).to_le_bytes());
                let detail = b"No processor capacity.";
                body[45..].copy_from_slice(&(detail.len() as u16).to_le_bytes());
                body.extend_from_slice(detail);
                return body;
            }
            0x48 if mode == "routing-cold-transfer" && request == 2 => 7,
            0x48 if mode == "routing-warm" && matches!(request, 1 | 5 | 10) => 7,
            0x48 if mode == "routing-dynamic-gates" && request == 2 => 7,
            0x48 if matches!(
                mode,
                "routing-reject" | "routing-pre-retry" | "routing-dynamic"
            ) && request == 1 =>
            {
                7
            }
            0x48 if automated_gain::refuse(mode, request) => {
                let mut body = receipt(7, base, request, revision);
                body[41] = 1;
                return body;
            }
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
            0x49 if mode.starts_with("routing-gain-preview") => {
                self.gain_revision = revision;
                self.audible += 1;
                3
            }
            0x49 if mode.starts_with("routing-ordered-") => {
                self.audible += 1;
                return self.ordered.commit(mode, self.audible, request, revision);
            }
            0x49 if automated_gain::recover(mode) => {
                self.audible += 1;
                self.gain_receipt = (request, revision);
                0 // Unknown publication. Resolve only through native status.
            }
            0x49 if mode == "routing-mismatch" => {
                return receipt(3, base + 1, request + 1, revision);
            }
            0x49 if mode == "routing-lost" => {
                thread::sleep(Duration::from_millis(325));
                self.audible += 1;
                2
            }
            0x49 if mode.starts_with("routing-snapshot")
                || (mode.starts_with("routing-indexed") || mode.starts_with("routing-paste-"))
                    && request == 1 =>
            {
                self.audible += 1;
                0
            }
            0x49 => {
                if mode.starts_with("routing-rack-move-") {
                    assert_eq!(request, self.audible + 1);
                    self.restored.revision = revision;
                }
                self.audible += 1;
                3
            }
            0x4a if mode == "routing-superseded" => 4,
            0x4a if mode == "routing-lost" => 3,
            _ => panic!("unexpected routing request {kind:#x} in {mode}"),
        };
        let mut body = receipt(outcome, self.audible, request, revision);
        if mode == "routing-gain-echo" && request == 2 && matches!(kind, 0x48 | 0x46) {
            // Same generation, request, revision and Prepared outcome.
            body[33..41].copy_from_slice(&64_u64.to_le_bytes());
        }
        if automated_gain::shared(mode) && outcome == 3 {
            body[33..41].copy_from_slice(&automated_gain::shared_frame(self.audible).to_le_bytes());
        }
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
        if sample::active(mode) || mode.starts_with("routing-gain-") {
            mixer[0] |= match mode {
                "routing-gain-no-numeric" => 128,
                "routing-gain-no-scoping" => 16,
                _ => 16 | 128,
            };
        }
        if (mode == automated_gain::LOST_NUMERIC && self.audible == 1)
            || (matches!(mode, automated_gain::LOST_SCOPE | selector::LOST_SCOPE)
                && self.audible == 2)
        {
            mixer[0] &= if self.audible == 1 { !16 } else { !128 };
        }
        if self.audible != 0 && mode == "routing-snapshot-not-ready" {
            mixer[0] &= !2;
        }
        mixer.extend_from_slice(&GENERATION.to_le_bytes());
        mixer.extend_from_slice(&self.audible.to_le_bytes());
        for limit in [512_u16, 2048, 128] {
            mixer.extend_from_slice(&limit.to_le_bytes());
        }
        let gain = self.audible != 0 && automated_gain::recover(mode);
        let frame = if automated_gain::shared(mode) {
            automated_gain::shared_frame(self.audible)
        } else if gain || selector::active(mode) {
            self.audible * 64
        } else if self.audible != 0 || mode == automated_gain::EQUAL {
            64
        } else {
            0
        };
        mixer.extend_from_slice(&frame.to_le_bytes());
        let rate: u32 = if self.audible != 0 && mode == "routing-snapshot-rate" {
            44_100
        } else {
            48_000
        };
        mixer.extend_from_slice(&rate.to_le_bytes());
        // Only the newly installed gain occupies a cold position. The
        // missing-chain snapshot omits that owner as well as its row.
        let selector = self.audible != 0 && selector::active(mode);
        let cold =
            selector || (self.audible != 0 && self.effect && mode != "routing-snapshot-chain");
        let paste = mode.starts_with("routing-paste-");
        let reserved = gain
            && (mode == automated_gain::RESERVED
                || (self.audible == 2 && mode == automated_gain::PENDING));
        let draining = gain && self.audible == 2 && !reserved;
        let owned = if gain {
            u16::from(!reserved)
        } else if paste && self.audible != 0 {
            2
        } else {
            u16::from(cold)
        };
        mixer.extend_from_slice(&owned.to_le_bytes());
        mixer.extend_from_slice(&u16::from(reserved).to_le_bytes());
        mixer.extend_from_slice(&u16::from(draining).to_le_bytes());
        let installed = mode == "routing-warm" || mode.starts_with("routing-rack-") || cold;
        let owners = if gain {
            u16::from(self.audible == 1)
        } else if paste {
            2 + owned
        } else if mode.starts_with("routing-indexed") {
            2
        } else {
            u16::from(installed)
        };
        // A removed gain can still reside in the rack while its tail drains.
        for count in [
            owners,
            owners.max(u16::from(gain)),
            owners + u16::from(draining),
        ] {
            mixer.extend_from_slice(&count.to_le_bytes());
        }
        mixer.extend_from_slice(&[0; 8]); // Released.
        if self.audible == 0 {
            mixer.extend_from_slice(&[0; 30]); // Empty document and no applied receipt.
        } else {
            let document: &[u8] = if mode == "routing-control-other-doc" {
                b"else-test"
            } else if automated_gain::shared(mode) {
                self.shared_document.as_deref().unwrap()
            } else {
                b"host-test"
            };
            mixer.extend_from_slice(&(document.len() as u16).to_le_bytes());
            mixer.extend_from_slice(document);
            let revision = if mode == paste::STALE {
                0
            } else if paste || mode.starts_with("routing-indexed") {
                1
            } else {
                2
            };
            let (request, desired) = if gain || selector {
                self.gain_receipt
            } else {
                (1, revision)
            };
            for field in [request, desired, frame] {
                mixer.extend_from_slice(&field.to_le_bytes());
            }
            mixer.extend_from_slice(&0_u32.to_le_bytes());
        }
        mixer.extend_from_slice(&512_u16.to_le_bytes());
        if selector {
            mixer.extend(warm_rows(2));
        } else if gain && self.audible == 1 {
            mixer.extend(warm_rows(3));
        } else if paste {
            mixer.extend(paste::snapshot_rows(mode, self.audible));
        } else if mode.starts_with("routing-indexed") {
            mixer.extend_from_slice(&indexed::status_rows(mode, self.audible));
        } else if mode.starts_with("routing-rack-") {
            mixer.extend_from_slice(&capacity::rows(Some(0)));
        } else if mode == "routing-warm" {
            mixer.extend_from_slice(&warm_rows(3));
        } else {
            if mode == "routing-pre-retry"
                || (self.audible != 0
                    && matches!(mode, "routing-control-site" | "routing-control-moved-pre"))
            {
                mixer.extend_from_slice(&[1, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
            } else if mode.starts_with("routing-control-") {
                // Site 0 empty, site 1 carries Send token 1024 (0x0400), sites 2..5 empty.
                mixer.extend_from_slice(&[0, 0, 1, 0, 0, 4, 0, 0, 0, 0, 0, 0]);
            } else {
                mixer.extend_from_slice(&[0; 10]);
            }
            if installed {
                mixer.extend_from_slice(&[1, 0, 0, 0]);
            } else {
                mixer.extend_from_slice(&[0; 2]);
            }
            mixer.extend_from_slice(&[0; 1012]);
        }
        let mut bytes = vec![1];
        bytes.extend_from_slice(&1_u64.to_le_bytes());
        let slots = match mode {
            "routing-dynamic" => 4_u16,
            "routing-snapshot-limits" if self.audible != 0 => 255,
            _ => 256,
        };
        bytes.extend_from_slice(&slots.to_le_bytes());
        bytes.extend_from_slice(&1024_u16.to_le_bytes());
        bytes.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&mixer);
        let output = if self.audible == 0
            || mode == "routing-snapshot-mismatch"
            || mode.starts_with("routing-control-moved-")
        {
            2
        } else {
            1
        };
        let mut report = graph_with_send(output, mode.starts_with("routing-control-"));
        if mode == "routing-pre-retry" {
            report = pre_graph();
        }
        if self.audible != 0 && mode == "routing-control-incarnation" {
            report.sends[0].incarnation += 1;
        }
        if self.audible != 0 && mode == "routing-control-amount" {
            report.sends[0].amount = 0.375;
        }
        if mode == "routing-startup-mismatch"
            || (self.audible != 0 && mode == "routing-control-strip")
        {
            report.strips[0].incarnation += 1;
        }
        if matches!(mode, "routing-warm" | "routing-cold-transfer")
            || sample::active(mode)
            || mode.starts_with("routing-gain-")
        {
            report = warm_graph();
        }
        if paste {
            report = paste::image(mode, self.audible);
        } else if mode.starts_with("routing-indexed") {
            report = indexed::graph();
        } else if mode.starts_with("routing-rack-") {
            report = capacity::startup_graph();
        }
        bytes.extend_from_slice(&graph_bytes(report));
        bytes
    }

    fn control_reply(&mut self, mode: &str, payload: &[u8]) -> Vec<u8> {
        self.controls += 1;
        let id_len = u16::from_le_bytes(payload[..2].try_into().unwrap()) as usize;
        assert_eq!(&payload[2..2 + id_len], b"host-test");
        let rest = &payload[2 + id_len..];
        let u64_at =
            |offset: usize| u64::from_le_bytes(rest[offset..offset + 8].try_into().unwrap());
        assert_eq!(u64_at(0), GENERATION);
        let request = u64_at(8);
        let base = u64_at(16);
        let desired = u64_at(24);
        if matches!(
            mode,
            "routing-dynamic-preview" | "routing-dynamic-automation"
        ) {
            let fields = &rest[32..];
            // Only the automation retry follows a successful safety mute.
            let expected = if mode == "routing-dynamic-automation" && self.controls == 2 {
                2
            } else {
                1
            };
            assert_eq!(
                (base, self.audible, desired),
                (expected, expected, expected)
            );
            assert_eq!(fields.len(), 27);
            assert_eq!(u16::from_le_bytes(fields[..2].try_into().unwrap()), 3);
            assert!(u64::from_le_bytes(fields[2..10].try_into().unwrap()) > 1);
            assert_eq!(
                u64::from_le_bytes(fields[10..18].try_into().unwrap()),
                request
            );
            assert_eq!(fields[18], MixerRouteControlKind::Level as u8);
            let amount = f64::from_le_bytes(fields[19..27].try_into().unwrap());
            if mode == "routing-dynamic-automation" {
                assert_eq!(amount, 0.);
                return control_receipt([8, 3][self.controls - 1], base, request, desired);
            }
            assert_eq!(amount, [-3., -9., 0., -6.][self.controls - 1]);
            let outcome = [3, 8, 3, 5][self.controls - 1];
            return control_receipt(outcome, if outcome == 5 { 2 } else { 1 }, request, desired);
        }
        // The tap move has already committed revision 2. Its preview
        // must use that revision even when refreshing a stale base.
        let expected_revision = if mode.starts_with("routing-control-moved-") {
            2
        } else {
            1
        };
        assert_eq!(desired, expected_revision);
        let fields = &rest[32..];
        assert_eq!(fields.len(), 27);
        assert_eq!(u16::from_le_bytes(fields[..2].try_into().unwrap()), 1024);
        assert_eq!(u64::from_le_bytes(fields[2..10].try_into().unwrap()), 3);
        assert_eq!(
            u64::from_le_bytes(fields[10..18].try_into().unwrap()),
            request
        );
        assert_eq!(fields[18], MixerRouteControlKind::Send as u8);
        assert_eq!(
            f64::from_bits(u64::from_le_bytes(fields[19..27].try_into().unwrap())),
            0.75
        );
        match mode {
            m if m.starts_with("routing-control-moved-") && self.controls == 1 => {
                assert_eq!((base, self.audible), (1, 1));
                self.audible = 2;
                control_receipt(5, self.audible, request, desired)
            }
            "routing-control-moved-pre" => {
                assert_eq!((base, self.controls), (2, 2));
                control_receipt(2, self.audible, request, desired)
            }
            "routing-control-pending" => control_receipt(2, self.audible, request, desired),
            "routing-control-applied" => control_receipt(3, self.audible, request, desired),
            "routing-control-stale-once"
            | "routing-control-site"
            | "routing-control-incarnation"
            | "routing-control-amount"
            | "routing-control-strip"
            | "routing-control-other-doc"
                if self.controls == 1 =>
            {
                assert_eq!(base, 0);
                self.audible = 1;
                control_receipt(5, self.audible, request, desired)
            }
            "routing-control-stale-once" => {
                assert_eq!(base, 1);
                control_receipt(2, self.audible, request, desired)
            }
            "routing-control-stale-twice" => {
                self.audible += 1;
                control_receipt(5, self.audible, request, desired)
            }
            "routing-control-unsupported" => control_receipt(6, self.audible, request, desired),
            "routing-control-capacity" => control_receipt(8, self.audible, request, desired),
            "routing-control-malformed" => {
                let mut body = control_receipt(2, self.audible, request, desired);
                body[33] = 64; // Illegal non-zero sample frame for a control receipt.
                body
            }
            _ => panic!("unexpected control mode {mode}"),
        }
    }
}

fn control_receipt(outcome: u8, audible: u64, request: u64, revision: u64) -> Vec<u8> {
    let mut bytes = vec![outcome];
    for value in [GENERATION, audible, request, revision, 0_u64] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 6]);
    bytes
}

fn graph_bytes(graph: LiveMixerRoutingGraph) -> Vec<u8> {
    let mut bytes = (graph.strips.len() as u16).to_le_bytes().to_vec();
    for strip in graph.strips {
        bytes.extend_from_slice(&strip.slot.to_le_bytes());
        bytes.push(strip.role);
        bytes.extend_from_slice(&strip.output.to_le_bytes());
        bytes.extend_from_slice(&strip.incarnation.to_le_bytes());
        for value in [strip.level_db, strip.pan, strip.gate] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&(graph.sends.len() as u16).to_le_bytes());
    for send in graph.sends {
        bytes.extend_from_slice(&send.token.to_le_bytes());
        bytes.extend_from_slice(&send.incarnation.to_le_bytes());
        bytes.extend_from_slice(&send.destination.to_le_bytes());
        bytes.push(u8::from(send.enabled));
        bytes.extend_from_slice(&send.amount.to_le_bytes());
        bytes.extend_from_slice(&send.gate.to_le_bytes());
    }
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
        Some(Preparation::LiveRouting(LiveRoutingPreparation::fixture(
            graph(2),
        ))),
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
        RoutedMixerEdit::Fixture {
            graph: graph(output),
            effect: Some(effect),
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
        ("routing-snapshot-limits", Some(0x47)),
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
    // The refused insertion must not be resurrected by an independent
    // fallback publication. The initial graph and empty rack are unchanged.
    assert!(
        run.deliver_routing(
            3,
            RoutedMixerEdit::Fixture {
                graph: graph(2),
                effect: None
            },
            Arc::new(AtomicU32::new(3)),
        )
        .unwrap()
        .is_none()
    );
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

fn start_with_send(config: EngineConfig) -> Result<EngineSession, EngineError> {
    start_with_graph(config, graph_with_send(2, true))
}

fn pre_graph() -> LiveMixerRoutingGraph {
    let mut graph = graph_with_send(2, true);
    graph.chains.swap(0, 1);
    graph
}

fn start_with_graph(
    config: EngineConfig,
    graph: LiveMixerRoutingGraph,
) -> Result<EngineSession, EngineError> {
    EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(LiveRoutingPreparation::fixture(
            graph,
        ))),
    )
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn routing_control_handles_every_outcome_and_retries_stale_once() {
    let private = Private::new().unwrap();

    // Unknown token is refused locally without sending any 0x4c request.
    let (config, trace) = scripted(&private, "routing-control-pending");
    let mut run = start_with_send(config).unwrap();
    assert!(matches!(
        run.write_mixer_routing_control(1025, MixerRouteControlKind::Send, 0.75),
        Err(DeliveryError::Unsupported)
    ));
    assert!(!fs::read(&trace).unwrap().contains(&0x4c));
    assert!(
        run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75)
            .is_ok()
    );
    assert!(fs::read(&trace).unwrap().contains(&0x4c));
    run.stop().unwrap();

    let (config, _) = scripted(&private, "routing-control-applied");
    let mut run = start_with_send(config).unwrap();
    assert!(
        run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75)
            .is_ok()
    );
    run.stop().unwrap();

    let (config, trace) = scripted(&private, "routing-control-stale-once");
    let mut run = start_with_send(config).unwrap();
    assert!(
        run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75)
            .is_ok()
    );
    let codes = fs::read(&trace).unwrap();
    let start = codes.iter().position(|&code| code == 0x4c).unwrap();
    let ops: Vec<_> = codes[start..]
        .iter()
        .copied()
        .filter(|&code| matches!(code, 0x47 | 0x4c))
        .collect();
    assert_eq!(ops, [0x4c, 0x47, 0x4c]);
    run.stop().unwrap();

    let (config, trace) = scripted(&private, "routing-control-stale-twice");
    let mut run = start_with_send(config).unwrap();
    assert!(matches!(
        run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75),
        Err(DeliveryError::Fenced)
    ));
    let codes = fs::read(&trace).unwrap();
    let start = codes.iter().position(|&code| code == 0x4c).unwrap();
    let ops: Vec<_> = codes[start..]
        .iter()
        .copied()
        .filter(|&code| matches!(code, 0x47 | 0x4c))
        .collect();
    assert_eq!(ops, [0x4c, 0x47, 0x4c]);
    run.stop().unwrap();

    for mode in ["routing-control-unsupported", "routing-control-capacity"] {
        let (config, _) = scripted(&private, mode);
        let mut run = start_with_send(config).unwrap();
        assert!(matches!(
            run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75),
            Err(DeliveryError::Rejected(_))
        ));
        assert!(run.state().unwrap().running);
        run.stop().unwrap();
    }

    let (config, trace) = scripted(&private, "routing-control-malformed");
    let mut run = start_with_send(config).unwrap();
    assert!(matches!(
        run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75),
        Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
    ));
    assert_reaped(&trace);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn changed_control_ownership_fences_the_retry_even_in_the_same_generation() {
    let private = Private::new().unwrap();
    for mode in [
        "routing-control-site",
        "routing-control-incarnation",
        "routing-control-amount",
        "routing-control-strip",
        "routing-control-other-doc",
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut run = start_with_send(config).unwrap();
        assert!(
            matches!(
                run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75),
                Err(DeliveryError::Fenced)
            ),
            "{mode}"
        );
        run.stop().unwrap();
        let codes = fs::read(trace).unwrap();
        let ops: Vec<_> = codes
            .into_iter()
            .skip_while(|code| *code != 0x4c)
            .filter(|code| matches!(code, 0x47 | 0x4c))
            .collect();
        assert_eq!(ops, [0x4c, 0x47], "{mode}");
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_pre_amount_keeps_the_base_for_an_explicit_retry() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "routing-pre-retry");
    let mut run = start_with_graph(config, pre_graph()).unwrap();
    let publish = |run: &mut EngineSession, revision| {
        let mut graph = pre_graph();
        graph.sends[0].amount = 0.75;
        run.deliver_routing(
            revision,
            RoutedMixerEdit::Fixture {
                graph,
                effect: Some(LiveMixerCandidate::default()),
            },
            Arc::new(AtomicU32::new(revision)),
        )
    };
    assert!(matches!(
        publish(&mut run, 2),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(run.state().unwrap().running);
    assert_eq!(publish(&mut run, 3).unwrap().unwrap().audible_revision, 1);
    run.stop().unwrap();
    let ops: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| matches!(code, 0x48 | 0x49))
        .collect();
    assert_eq!(ops, [0x48, 0x48, 0x49]);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn stale_send_preview_checks_the_acknowledged_tap_after_a_move() {
    let private = Private::new().unwrap();
    for mode in ["routing-control-moved-pre", "routing-control-moved-former"] {
        let (config, trace) = scripted(&private, mode);
        let mut run = start_with_send(config).unwrap();
        let applied = run
            .deliver_routing(
                2,
                RoutedMixerEdit::Fixture {
                    graph: pre_graph(),
                    effect: Some(LiveMixerCandidate::default()),
                },
                Arc::new(AtomicU32::new(2)),
            )
            .unwrap()
            .unwrap();
        assert_eq!(applied.audible_revision, 1);
        let outcome = run.write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.75);
        let mut expected = vec![0x48, 0x49, 0x4c, 0x47];
        if mode.ends_with("-pre") {
            outcome.unwrap();
            expected.push(0x4c);
        } else {
            assert!(matches!(outcome, Err(DeliveryError::Fenced)));
        }
        assert!(run.state().unwrap().running);
        run.stop().unwrap();
        let ops: Vec<_> = fs::read(trace)
            .unwrap()
            .into_iter()
            .skip_while(|code| *code != 0x48)
            .filter(|code| matches!(code, 0x47..=0x49 | 0x4c))
            .collect();
        assert_eq!(ops, expected, "{mode}");
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

fn dynamic_session(
    private: &Private,
    mode: &str,
) -> (
    EngineSession,
    blue_data::project::ProjectDocument,
    blue_data::project::LiveMixerRoutingStartup,
    std::path::PathBuf,
) {
    use blue_data::project::ProjectDocument;
    let (config, trace) = scripted(private, mode);
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../fixtures/automation-gain.blue").replace(
        "<channel>\n      <name>Master</name>",
        "<channelList list=\"subChannels\"><channel><name>Room</name>\
         <outChannel>Master</outChannel><level>-12</level></channel></channelList>\
         <channel><name>Master</name>",
    );
    assert!(doc.load_xml(&xml, "study.blue", "host-test").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let preparation = LiveRoutingPreparation::new("host-test", doc.revision(), &startup).unwrap();
    let controls = preparation.controls.clone();
    let mut run = EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(preparation)),
    )
    .unwrap();
    run.routing_binding = Some(startup.binding());
    run.dynamic_controls = controls;
    (run, doc, startup, trace)
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn restoring_the_confirmed_mute_allows_a_fresh_unmute_after_native_decline() {
    use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};

    let private = Private::new().unwrap();
    let (mut run, mut doc, startup, trace) = dynamic_session(&private, "routing-dynamic-gates");
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let set_mute = |doc: &mut ProjectDocument, muted| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(muted),
                solo: None,
            },
        )))
        .unwrap()
        .unwrap()
    };
    let mut publish = |doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_gates(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    set_mute(&mut doc, true);
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 1);
    let declined = set_mute(&mut doc, false);
    assert!(matches!(publish(&doc), Err(DeliveryError::Rejected(_))));
    doc.replay(&declined.inverse).unwrap();
    assert!(publish(&doc).unwrap().is_none());
    set_mute(&mut doc, false);
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 2);
    run.stop().unwrap();
    let writes: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| (0x48..=0x4c).contains(code))
        .collect();
    assert_eq!(writes, [0x48, 0x49, 0x48, 0x48, 0x49]);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn dynamic_refusal_preserves_the_last_slot_and_only_confirmed_owners_can_reuse_it() {
    use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};

    let private = Private::new().unwrap();
    let (mut run, mut doc, startup, trace) = dynamic_session(&private, "routing-dynamic");
    let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    let edit = |doc: &mut ProjectDocument, change| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
            .unwrap()
            .unwrap()
    };
    let first = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(matches!(
        publish(&mut run, &doc),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(run.confirmed_dynamic_routes().unwrap().is_empty());
    // An unrelated edit cannot retry the refused opening. A return
    // to the acknowledged topology clears the fence without a wire write.
    let source = doc.mixer_snapshot().channels[0].id.clone();
    // The gate projection ignores the declined new return. An exact
    // switch match cannot clear a refusal of the topology itself.
    let another = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_gates(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
        .is_none()
    );
    doc.replay(&another.inverse).unwrap();
    let level = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -3.0,
        },
    );
    assert!(matches!(
        publish(&mut run, &doc),
        Err(DeliveryError::Rejected(_))
    ));
    doc.replay(&level.inverse).unwrap();
    doc.replay(&first.inverse).unwrap();
    assert!(publish(&mut run, &doc).unwrap().is_none());
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source,
            level: -7.0,
        },
    );
    assert!(publish(&mut run, &doc).unwrap().is_none());
    edit(&mut doc, MixerEdit::AddSubchannel {});
    assert_eq!(
        publish(&mut run, &doc).unwrap().unwrap().audible_revision,
        1
    );
    assert!(matches!(
        run.write_mixer_routing_control(3, MixerRouteControlKind::Level, -7.0),
        Err(DeliveryError::Unsupported)
    ));
    let target = doc.mixer_snapshot().channels[2].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target,
            level: -7.0,
        },
    );
    assert_eq!(
        publish(&mut run, &doc).unwrap().unwrap().audible_revision,
        2
    );
    edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(matches!(
        publish(&mut run, &doc),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(run.state().unwrap().running);
    run.stop().unwrap();
    let writes: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| (0x48..=0x4c).contains(code))
        .collect();
    assert_eq!(writes, [0x48, 0x48, 0x49, 0x48, 0x49]);
    fs::remove_dir_all(&private.dir).unwrap();
}

fn route_curve(value: f64) -> Curve {
    Curve {
        resolution: "-1".into(),
        ..test_automation("", value).curve
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn dynamic_denial_preserves_restore_handle_and_stale_response_never_retries() {
    use blue_data::project::{MixerEdit, ProjectOperation};
    let private = Private::new().unwrap();
    let (mut run, mut doc, startup, trace) = dynamic_session(&private, "routing-dynamic-preview");
    assert!(run.confirmed_dynamic_routes().unwrap().is_empty());
    doc.submit(ProjectOperation::Mixer(
        doc.mixer_patch(MixerEdit::AddSubchannel {}),
    ))
    .unwrap()
    .unwrap();
    run.publish_current_routing_and_effect(
        doc.live_mixer_routing_update(&startup).unwrap(),
        Arc::new(AtomicU32::new(doc.revision())),
    )
    .unwrap()
    .unwrap();
    let controls = run.confirmed_dynamic_routes().unwrap();
    let [level] = &*controls else {
        panic!("expected a single Subchannel")
    };
    // The original automation feature alone cannot protect a handoff.
    // Reject the install while retaining ordinary preview support.
    assert!(matches!(
        run.set_dynamic_mixer_automation(level, Some(route_curve(-6.))),
        Err(DeliveryError::Unsupported)
    ));
    run.write_dynamic_mixer_control(level, -3.).unwrap();
    assert!(matches!(
        run.write_dynamic_mixer_control(level, -9.),
        Err(DeliveryError::Rejected(_))
    ));
    run.write_dynamic_mixer_control(level, level.target().amount)
        .unwrap();
    assert!(matches!(
        run.write_dynamic_mixer_control(level, -6.),
        Err(DeliveryError::Fenced)
    ));
    run.stop().unwrap();
    let ops: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .skip_while(|code| *code != 0x4c)
        .filter(|c| matches!(c, 0x47 | 0x4c))
        .collect();
    assert_eq!(ops, [0x4c; 4]);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_declined_warm_move_cannot_ride_a_gate_and_restoration_permits_a_retry() {
    use blue_data::project::{MixerEdit, MixerTap, ProjectDocument, ProjectOperation};
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "routing-warm");
    let mut doc = ProjectDocument::default();
    let fixture = include_str!("../../../../../../fixtures/live-delay.blue");
    let (start, tail) = fixture.split_once("</effect>").unwrap();
    let (_, end) = tail.split_once("</effectsChain>").unwrap();
    let xml = format!("{start}</effect></effectsChain>{end}").replace("<ksmps>64", "<ksmps>32");
    assert!(doc.load_xml(&xml, "warm.blue", "host-test").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let preparation = LiveRoutingPreparation::new("host-test", doc.revision(), &startup).unwrap();
    let mut run = EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(preparation)),
    )
    .unwrap();
    run.routing_binding = Some(startup.binding());
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let move_delay = |channel: &str, tap| MixerEdit::MoveEntryTo {
        target: master.post[0].id.clone(),
        channel: channel.to_owned(),
        tap,
        index: 0,
    };
    let mut submit = |edit, gates| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        let candidate = if gates {
            doc.live_mixer_routing_gates(&startup)
        } else {
            doc.live_mixer_routing_update(&startup)
        }
        .unwrap();
        run.publish_current_routing_and_effect(candidate, Arc::new(AtomicU32::new(doc.revision())))
    };
    assert!(matches!(
        submit(move_delay(&source.id, MixerTap::Pre), false),
        Err(DeliveryError::Rejected(_))
    ));
    let mute = |muted| MixerEdit::SetChannelGates {
        target: source.id.clone(),
        muted: Some(muted),
        solo: None,
    };
    assert_eq!(
        submit(mute(true), true).unwrap().unwrap().audible_revision,
        1
    );
    assert!(matches!(
        submit(mute(false), true),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(matches!(
        submit(mute(true), true),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(
        submit(move_delay(&master.id, MixerTap::Post), false)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        submit(move_delay(&source.id, MixerTap::Pre), false)
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    assert_eq!(
        submit(move_delay(&master.id, MixerTap::Post), false)
            .unwrap()
            .unwrap()
            .audible_revision,
        3
    );
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: master.post[0].id.clone(),
        enabled,
    };
    // Both at home and on a source, a later full image must not retry
    // a declined bypass, even if its other values have ordinary writers.
    for away in [false, true] {
        if away {
            assert!(
                submit(move_delay(&source.id, MixerTap::Pre), false)
                    .unwrap()
                    .is_some()
            );
        }
        assert!(matches!(
            submit(switch(false), false),
            Err(DeliveryError::Rejected(_))
        ));
        if !away {
            // Request 6 closes the Master on the retained enabled token.
            assert!(
                submit(
                    MixerEdit::SetChannelGates {
                        target: master.id.clone(),
                        muted: Some(true),
                        solo: None,
                    },
                    true
                )
                .unwrap()
                .is_some()
            );
        }
        assert!(matches!(
            submit(
                MixerEdit::SetChannelLevel {
                    target: source.id.clone(),
                    level: if away { -3. } else { -6. },
                },
                false
            ),
            Err(DeliveryError::Rejected(_))
        ));
        assert!(submit(switch(true), false).unwrap().is_none());
        assert!(submit(switch(false), false).unwrap().is_some());
        assert!(submit(switch(true), false).unwrap().is_some());
    }
    // A locally refused switch cannot ride an unrelated Undo, either.
    // Request 12 left the enabled token on source Pre. Neither refusal,
    // partial restoration nor exact restoration may send request 13.
    for operation in [
        MixerEdit::AddSubchannel {},
        move_delay(&source.id, MixerTap::Post),
    ] {
        let bypass = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(switch(false))))
            .unwrap()
            .unwrap();
        let other = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(operation)))
            .unwrap()
            .unwrap();
        let mut publish = |doc: &ProjectDocument| {
            run.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
        };
        assert!(matches!(
            publish(&doc),
            Err(DeliveryError::Rejected(_) | DeliveryError::Unsupported)
        ));
        doc.replay(&other.inverse).unwrap();
        assert!(matches!(publish(&doc), Err(DeliveryError::Rejected(_))));
        doc.replay(&bypass.inverse).unwrap();
        assert!(publish(&doc).unwrap().is_none());
    }
    run.stop().unwrap();
    let writes: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| (0x48..=0x4c).contains(code))
        .collect();
    let mut expected = Vec::new();
    for request in 1..=12 {
        expected.push(0x48);
        if !matches!(request, 1 | 5 | 10) {
            expected.push(0x49);
        }
    }
    assert_eq!(writes, expected);
    fs::remove_dir_all(&private.dir).unwrap();
}

fn cold_session(
    config: EngineConfig,
) -> (
    blue_data::project::ProjectDocument,
    blue_data::project::LiveMixerRoutingStartup,
    EngineSession,
) {
    let (doc, startup, _, run) = cold_score(config);
    (doc, startup, run)
}

fn cold_score(
    config: EngineConfig,
) -> (
    blue_data::project::ProjectDocument,
    blue_data::project::LiveMixerRoutingStartup,
    blue_data::project::EnginePlan,
    EngineSession,
) {
    use blue_data::project::ProjectDocument;
    let mut doc = ProjectDocument::default();
    let fixture = include_str!("../../../../../../fixtures/live-delay.blue");
    let (start, tail) = fixture.split_once("<effect>").unwrap();
    let (_, end) = tail.split_once("</effectsChain>").unwrap();
    let xml = format!("{start}</effectsChain>{end}").replace("<ksmps>64", "<ksmps>32");
    assert!(doc.load_xml(&xml, "cold.blue", "host-test").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let preparation = LiveRoutingPreparation::new("host-test", doc.revision(), &startup).unwrap();
    let mut run = EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(preparation)),
    )
    .unwrap();
    run.routing_binding = Some(startup.binding());
    (doc, startup, plan, run)
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn cold_transfer_needs_restoration_after_refusal_and_retirement_never_reuses_the_slot() {
    use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectDocument, ProjectOperation};
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "routing-cold-transfer");
    let (mut doc, startup, mut run) = cold_session(config);
    let edit = |doc: &mut ProjectDocument, change| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
            .unwrap()
            .unwrap()
    };
    let mut publish = |doc: &ProjectDocument| {
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Cold gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let disable = || MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled: false,
    };
    let off = edit(&mut doc, disable());
    assert!(publish(&doc).unwrap().is_none());
    doc.replay(&off.inverse).unwrap();
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 1);
    let change = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert!(matches!(publish(&doc), Err(DeliveryError::Rejected(_))));
    assert!(matches!(publish(&doc), Err(DeliveryError::InvalidInput(_))));
    let unrelated = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source,
            level: -3.,
        },
    );
    assert!(matches!(publish(&doc), Err(DeliveryError::Rejected(_))));
    doc.replay(&unrelated.inverse).unwrap();
    let retry = doc.replay(&change.inverse).unwrap();
    assert!(publish(&doc).unwrap().is_none());
    doc.replay(&retry.inverse).unwrap();
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 2);
    let remove = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 3);
    doc.replay(&remove.inverse).unwrap();
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 4);
    edit(&mut doc, disable());
    assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 5);
    run.stop().unwrap();
    assert_eq!(
        fs::read(trace)
            .unwrap()
            .iter()
            .filter(|&&code| code == 0x48)
            .count(),
        6
    );
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn scoped_gain_needs_both_flags_and_a_distinct_staging_receipt() {
    use blue_data::project::{
        EffectEdit, MixerEdit, MixerTap, ProjectDocument, ProjectOpcodeEdit, ProjectOperation,
    };
    let mut study = ProjectDocument::default();
    let fixture = include_str!("../../../../../../fixtures/live-private-gain.blue");
    assert!(study.load_xml(fixture, "gain.blue", "gain-source").ok);
    let key = study.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let effect = study.copy_effect(&key).unwrap().xml();
    for mode in [
        "routing-gain-echo",
        "routing-gain-decline",
        "routing-gain-no-numeric",
        "routing-gain-no-scoping",
    ] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, mut run) = cold_session(config);
        let mut publish = |doc: &ProjectDocument| {
            run.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
        };
        let paste = MixerEdit::PasteEffect {
            channel: doc.mixer_snapshot().channels[0].id.clone(),
            tap: MixerTap::Pre,
            after: None,
            effect: doc.detached_effect_transfer(&effect).unwrap(),
        };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(paste)))
            .unwrap()
            .unwrap();
        let first = publish(&doc);
        if mode.starts_with("routing-gain-no-") {
            assert!(matches!(first, Err(DeliveryError::Unsupported)));
            run.stop().unwrap();
            assert!(
                !fs::read(trace)
                    .unwrap()
                    .iter()
                    .any(|code| matches!(code, 0x46 | 0x48 | 0x49))
            );
            continue;
        }
        assert_eq!(first.unwrap().unwrap().audible_revision, 1);
        let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
            .id
            .clone();
        let edit = MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Edit {
                    id,
                    code: Some("aValue xin\nxout aValue * 0.25".into()),
                    name: None,
                    inputs: None,
                    out_types: None,
                    comments: None,
                },
            }],
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        let mut expected = vec![0x48, 0x49, 0x48, 0x46];
        let result = publish(&doc);
        if mode == "routing-gain-echo" {
            assert!(matches!(
                result,
                Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
            ));
        } else {
            assert!(matches!(result, Err(DeliveryError::Rejected(_))));
            let redo = doc.replay(&change.inverse).unwrap();
            assert!(publish(&doc).unwrap().is_none());
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(publish(&doc).unwrap().unwrap().audible_revision, 2);
            expected.extend([0x4a, 0x48, 0x46, 0x49]);
            run.stop().unwrap();
        }
        assert_reaped(&trace);
        let writes: Vec<_> = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|code| matches!(code, 0x46 | 0x48..=0x4a))
            .collect();
        assert_eq!(writes, expected, "{mode}");
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn manual_preview_retires_on_inconsistent_replies_and_requires_ordering() {
    for mode in [
        "routing-gain-preview",
        "routing-gain-preview-stale",
        "routing-gain-preview-ended",
        "routing-gain-preview-legacy",
    ] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, mut run) = cold_session(config);
        assert!(run.confirmed_manual_gain().is_none());
        insert_manual_gain(&mut doc);
        let image = doc.live_mixer_routing_update(&startup).unwrap();
        let desired = Arc::new(AtomicU32::new(doc.revision()));
        run.publish_current_routing_and_effect(image, desired)
            .unwrap()
            .unwrap();
        if mode.ends_with("-legacy") {
            assert!(run.confirmed_manual_gain().is_none());
            drop(run);
            assert_reaped(&trace);
            continue;
        }
        let control = run.confirmed_manual_gain().unwrap();
        for bad in [-0.01, 1.01, f64::INFINITY, f64::NAN] {
            assert!(matches!(
                run.write_manual_gain(&control, bad),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        run.write_manual_gain(&control, 0.5).unwrap();
        assert_eq!(run.confirmed_manual_gain().unwrap().amount(), 0.75);

        assert!(matches!(
            run.write_manual_gain(&control, 0.5),
            Err(DeliveryError::Rejected(_))
        ));
        assert!(matches!(
            run.write_manual_gain(&control, 0.5),
            Err(DeliveryError::Unresolved(_))
        ));
        assert!(run.confirmed_manual_gain().is_none());
        assert!(run.write_manual_gain(&control, 0.5).is_err());
        assert_reaped(&trace);
        let writes: Vec<_> = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|code| matches!(code, 0x46 | 0x48..=0x4a))
            .collect();
        assert_eq!(writes, [0x48, 0x49, 0x46, 0x46, 0x46]);
    }
}

fn insert_manual_gain(doc: &mut blue_data::project::ProjectDocument) {
    paste_study_gain(doc, str::to_owned);
}

fn paste_study_gain(
    doc: &mut blue_data::project::ProjectDocument,
    transform: impl FnOnce(&str) -> String,
) -> blue_data::project::ProjectChange {
    use blue_data::project::{MixerEdit, MixerTap, ProjectDocument};
    // Use the study's Master Post knob without its unrelated private UDO.
    let xml = include_str!("../../../../../../fixtures/mixer-insert-study.blue");
    let (head, opcodes) = xml.rsplit_once("<opcodeList>").unwrap();
    let (_, tail) = opcodes.split_once("</opcodeList>").unwrap();
    let mut study = ProjectDocument::default();
    assert!(
        study
            .load_xml(&transform(&format!("{head}{tail}")), "study.blue", "study")
            .ok
    );
    let master = study.mixer_snapshot().channels.pop().unwrap();
    let effect = study.copy_effect(&master.post[0].id).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
    };
    capacity::edit(doc, paste)
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn declined_manual_gain_cancels_without_replacing_the_confirmed_value_or_owner() {
    use blue_data::project::{BsbEdit, EffectEdit, MixerEdit, ProjectDocument};
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "routing-gain-decline-manual");
    let (mut doc, startup, mut run) = cold_session(config);
    insert_manual_gain(&mut doc);
    let target = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let widget = doc.effect_snapshot(&target).unwrap().interface.widgets[1]
        .id
        .clone();
    let initial = doc.live_mixer_routing_update(&startup).unwrap();
    let (binding, value) = initial.cold_manual_gain().unwrap();
    assert_eq!(value, 0.75);
    let publish = |run: &mut EngineSession, doc: &ProjectDocument, value| {
        let next = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(next.cold_manual_gain(), Some((binding, value)));
        assert_eq!(next.effect(), initial.effect());
        run.publish_current_routing_and_effect(next, Arc::new(AtomicU32::new(doc.revision())))
    };
    assert_eq!(
        publish(&mut run, &doc, 0.75)
            .unwrap()
            .unwrap()
            .audible_revision,
        1
    );
    let handle = run.confirmed_manual_gain().unwrap();
    assert_eq!(handle.binding(), binding);
    assert_eq!(handle.owner(), initial.effect().processors[0].key);
    let change = capacity::edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget,
                    value: 0.25,
                },
            }],
        },
    );
    assert!(matches!(
        publish(&mut run, &doc, 0.25),
        Err(DeliveryError::Rejected(_))
    ));
    let retained = run.confirmed_manual_gain().unwrap();
    assert!(Arc::ptr_eq(&retained.0, &handle.0));
    assert_eq!(retained.amount(), 0.75);
    // Undo must already match the confirmed owner and scalar. Only the
    // subsequent fresh request can stage the declined value again.
    let redo = doc.replay(&change.inverse).unwrap();
    assert!(publish(&mut run, &doc, 0.75).unwrap().is_none());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        publish(&mut run, &doc, 0.25)
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    assert_eq!(run.confirmed_manual_gain().unwrap().amount(), 0.25);
    assert!(matches!(
        run.write_manual_gain(&handle, 0.1),
        Err(DeliveryError::Fenced)
    ));
    run.stop().unwrap();
    assert_reaped(&trace);
    let writes: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|code| matches!(code, 0x46 | 0x48..=0x4a))
        .collect();
    assert_eq!(writes, [0x48, 0x49, 0x48, 0x46, 0x4a, 0x48, 0x46, 0x49]);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn routed_launcher_requires_both_feature_sets_before_creating_a_performer() {
    let private = Private::new().unwrap();
    let (_, score) = pause_audition::scheduled_score();
    for mode in ["clips-audition-valid", "routing-valid"] {
        let (config, trace) = scripted(&private, mode);
        let result = EngineSession::start_worker(
            config,
            pass(1),
            program(),
            None,
            Some(Preparation::Clips {
                orchestra: None,
                score: Box::new(score.clone().into()),
                media: None,
                loop_range: None,
                routing: Some(Box::new(LiveRoutingPreparation::fixture(graph(2)))),
            }),
        );
        assert!(
            matches!(result, Err(EngineError::UnsupportedCapability(_))),
            "{mode}"
        );
        assert_eq!(fs::read(&trace).unwrap(), [9, 0x13]);
        assert_reaped(&trace);
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn refused_restore_keeps_automation_locked_and_retries_only_the_scoped_write() {
    use blue_data::project::{MixerEdit, ProjectOperation};
    let private = Private::new().unwrap();
    let (mut run, mut doc, startup, trace) =
        dynamic_session(&private, "routing-dynamic-automation");
    doc.submit(ProjectOperation::Mixer(
        doc.mixer_patch(MixerEdit::AddSubchannel {}),
    ))
    .unwrap()
    .unwrap();
    run.publish_current_routing_and_effect(
        doc.live_mixer_routing_update(&startup).unwrap(),
        Arc::new(AtomicU32::new(doc.revision())),
    )
    .unwrap()
    .unwrap();
    let controls = run.confirmed_dynamic_routes().unwrap();
    let level = &controls[0];
    run.set_dynamic_mixer_automation(level, Some(route_curve(-6.)))
        .unwrap();
    assert!(matches!(
        run.set_dynamic_mixer_automation(level, Some(route_curve(-3.))),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(matches!(
        run.write_dynamic_mixer_control(level, -9.),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(matches!(
        run.set_dynamic_mixer_automation(level, None),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(matches!(
        run.write_dynamic_mixer_control(level, -9.),
        Err(DeliveryError::Rejected(_))
    ));
    // Deletion succeeded, but handback is incomplete. The original
    // Subchannel may still be muted. Reopening must stop before prepare.
    let mut publish_gates = |run: &mut EngineSession, muted| {
        if let Some(muted) = muted {
            doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
                MixerEdit::SetChannelGates {
                    target: level.target().owner.clone(),
                    muted: Some(muted),
                    solo: None,
                },
            )))
            .unwrap()
            .unwrap();
        }
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_gates(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
    };
    assert_eq!(
        publish_gates(&mut run, Some(true))
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    assert!(matches!(
        publish_gates(&mut run, Some(false)),
        Err(DeliveryError::InvalidInput(message)) if message.contains("prevents opening this gate")
    ));
    assert!(matches!(
        run.set_dynamic_mixer_automation(level, None),
        Err(DeliveryError::Fenced)
    ));
    let refreshed = run.confirmed_dynamic_routes().unwrap();
    assert_eq!(refreshed[0].target(), level.target());
    assert!(matches!(
        run.write_dynamic_mixer_control(&refreshed[0], -9.),
        Err(DeliveryError::Rejected(_))
    ));
    run.set_dynamic_mixer_automation(&refreshed[0], None)
        .unwrap();
    // Re-submit the very same unmute now that restoration succeeded.
    assert_eq!(
        publish_gates(&mut run, None)
            .unwrap()
            .unwrap()
            .audible_revision,
        3
    );
    run.stop().unwrap();
    let ops: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|c| matches!(c, 0x27 | 0x21 | 0x22 | 0x48 | 0x49 | 0x4c))
        .collect();
    assert_eq!(
        ops,
        [
            0x48, 0x49, 0x27, 0x21, 0x22, 0x4c, 0x48, 0x49, 0x4c, 0x48, 0x49
        ]
    );
    fs::remove_dir_all(&private.dir).unwrap();
}
