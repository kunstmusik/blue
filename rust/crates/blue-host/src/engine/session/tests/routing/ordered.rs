//! Scripted ordinary Score. The host must authenticate the new delay, both
//! surviving inserts and the redirected Send before adopting a restored strip.
use super::*;
use blue_data::project::{EffectEdit, MixerEdit, MixerTap};
use capacity::{edit, publish, start_session};

pub(super) const CAPACITY: &str = "routing-ordered-capacity";
pub(super) const FAILED: &str = "routing-ordered-failed";
pub(super) const CANCELLED: &str = "routing-ordered-cancelled";
const EXACT: &str = "routing-ordered-exact";
const TOKEN: &str = "routing-ordered-token";
const COUNT: &str = "routing-ordered-count";
const REMOVAL_RESERVED: &str = "routing-ordered-removal-reserved";
const RESERVED: &str = "routing-ordered-reserved";
const NEXT_STALE: &str = "routing-ordered-next-stale";
const FRAME: &str = "routing-ordered-frame";
const STALE: &str = "routing-ordered-stale";
const DIRECT: &str = "routing-ordered-direct";

pub(super) fn image(audible: u64) -> LiveMixerRoutingGraph {
    // Avoid rebuilding the project on every time-bounded peer exchange.
    static START: std::sync::OnceLock<LiveMixerRoutingGraph> = std::sync::OnceLock::new();
    let mut graph = START.get_or_init(|| indexed::study(true).1.graph).clone();
    if audible == 3 {
        graph.strips.remove(1);
        graph.sends[0].destination = 2;
    } else if audible >= 4 {
        graph.strips[1].incarnation = 2;
    }
    graph
}

fn rows(audible: u64) -> Vec<u8> {
    let room: &[u16] = match audible {
        0 => &[1],
        1 => &[1, 3], // Live delay after startup gain.
        2 => &[0x8001, 3],
        3 => &[],
        4 => &[4], // Restoring the bypassed gain spends no token.
        5 => &[5, 4],
        _ => panic!("unexpected ordered revision {audible}"),
    };
    let mut rows = vec![0_u16, 2, 0, 1024]; // Source Pre and Post.
    rows.push(room.len() as u16);
    rows.extend_from_slice(room);
    rows.extend([0, 0, 1, 2]); // Room Post and both Master sites.
    rows.resize(512 + 3 + room.len(), 0);
    rows.into_iter().flat_map(u16::to_le_bytes).collect()
}

pub(super) fn check_request(request: u64, bytes: &[u8]) {
    let expected = rows(request);
    let (actual, definitions) = bytes.split_at(expected.len());
    assert_eq!(actual, expected);
    match request {
        1 => assert_eq!(&definitions[..4], &[1, 3, 0, 1]),
        4 | 5 => assert_eq!(&definitions[..4], &[1, request as u8, 0, 1]),
        _ => assert!(definitions.is_empty()),
    }
}

#[derive(Default)]
pub(super) struct Recovery {
    revision: u64,
    saw_removal: bool,
}

// Settled preflights observe 512 frames after the previous adoption.
fn adoption(audible: u64) -> u64 {
    audible * 1024
}

impl Recovery {
    pub(super) fn commit(
        &mut self,
        mode: &str,
        audible: u64,
        request: u64,
        revision: u64,
    ) -> Vec<u8> {
        assert_eq!(request, audible);
        self.revision = revision;
        if (audible == 4 && mode != DIRECT) || (audible == 3 && mode == REMOVAL_RESERVED) {
            return receipt(0, audible, request, revision); // Unknown, require status.
        }
        let mut bytes = receipt(3, audible, request, revision);
        let frame = match audible {
            4 => adoption(3) + 512,
            // Later than Undo, but already completed in its recovery snapshot.
            5 if mode == NEXT_STALE => adoption(4) + 512,
            _ => adoption(audible),
        };
        bytes[33..41].copy_from_slice(&frame.to_le_bytes());
        bytes
    }

    pub(super) fn status(&mut self, mode: &str, audible: u64) -> Vec<u8> {
        let rapid = audible == 3 && !self.saw_removal;
        self.saw_removal |= rapid;
        let (active, cold) = match audible {
            0 => (3_u16, 0_u16),
            2 => (3, 1),
            3 => (2, 0),
            4 => (3, u16::from(mode != COUNT)),
            _ => panic!("unexpected status at revision {audible}"),
        };
        let mut frame = adoption(audible) + if rapid { 32 } else { 512 };
        if audible == 4 && mode == FRAME {
            frame += 1; // A completed block cannot end between engine boundaries.
        }
        let mut mixer = vec![111];
        mixer.extend(GENERATION.to_le_bytes());
        mixer.extend(audible.to_le_bytes());
        for limit in [512_u16, 2048, 128] {
            mixer.extend(limit.to_le_bytes());
        }
        mixer.extend(frame.to_le_bytes());
        mixer.extend(48000_u32.to_le_bytes());
        // MixerRevisionPublication discards both owners when the strip
        // disappears. Rapid Undo must still wait for the correction window
        // even with no draining rows. The installed rack remains resident.
        let resident = if audible == 0 { 3 } else { 4 };
        // A pending reservation makes even the right count inconclusive.
        let reserved = u16::from(
            (audible == 4 && mode == RESERVED) || (audible == 3 && mode == REMOVAL_RESERVED),
        );
        for count in [cold, reserved, 0, active, resident, resident] {
            mixer.extend(count.to_le_bytes());
        }
        mixer.extend((if audible >= 3 { 2_u64 } else { 0 }).to_le_bytes());
        if audible == 0 {
            mixer.extend([0; 30]);
        } else {
            mixer.extend(9_u16.to_le_bytes());
            mixer.extend(b"host-test");
            let applied = if audible == 4 && mode == STALE {
                adoption(3) + 512
            } else {
                adoption(audible)
            };
            for field in [audible, self.revision, applied] {
                mixer.extend(field.to_le_bytes());
            }
            mixer.extend(0_u32.to_le_bytes());
        }
        mixer.extend(512_u16.to_le_bytes());
        let mut entries = rows(audible);
        if audible == 4 && mode == TOKEN {
            entries[10..12].copy_from_slice(&3_u16.to_le_bytes()); // Retired delay.
        }
        mixer.extend(entries);

        let mut reply = vec![1];
        reply.extend(1_u64.to_le_bytes());
        reply.extend(256_u16.to_le_bytes());
        reply.extend(1024_u16.to_le_bytes());
        reply.extend((mixer.len() as u32).to_le_bytes());
        reply.extend(mixer);
        reply.extend(graph_bytes(image(audible)));
        reply
    }
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn ordered_subchannel_undo_waits_for_retirement_and_authenticates_the_fresh_delay() {
    let private = Private::new().unwrap();
    for mode in [
        EXACT,
        TOKEN,
        COUNT,
        RESERVED,
        REMOVAL_RESERVED,
        FRAME,
        STALE,
        DIRECT,
        NEXT_STALE,
        CAPACITY,
        FAILED,
        CANCELLED,
    ] {
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup) = indexed::study(true);
        let mut run = start_session(config, &doc, &startup);
        let room = doc.mixer_snapshot().channels.remove(1);
        let switch = |enabled| MixerEdit::SetEntryEnabled {
            target: room.pre[0].id.clone(),
            enabled,
        };
        let delay = MixerEdit::AddEffect {
            channel: room.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Stereo delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 delay ain1, .005\naout2 delay ain2, .005".into(),
                comments: String::new(),
            }],
        };
        for (change, revision) in [(delay, 1), (switch(false), 2)] {
            edit(&mut doc, change);
            assert_eq!(
                publish(&mut run, &doc, &startup)
                    .unwrap()
                    .unwrap()
                    .audible_revision,
                revision
            );
        }
        let removal = edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
        if mode == REMOVAL_RESERVED {
            assert!(matches!(
                publish(&mut run, &doc, &startup),
                Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
            ));
            drop(run);
            assert_reaped(&trace);
            continue;
        }
        assert_eq!(
            publish(&mut run, &doc, &startup)
                .unwrap()
                .unwrap()
                .audible_revision,
            3
        );
        let requests = || {
            fs::read(&trace)
                .unwrap()
                .into_iter()
                .filter(|b| (0x47..=0x4c).contains(b))
                .collect::<Vec<_>>()
        };
        let mut expected = vec![0x47, 0x48, 0x49, 0x48, 0x49, 0x47, 0x48, 0x49];
        assert_eq!(requests(), expected, "{mode}");
        let controls = run.confirmed_dynamic_routes().unwrap();
        let redirected = controls[0].target();
        let redo = doc.replay(&removal.inverse).unwrap();
        let refusal = publish(&mut run, &doc, &startup).unwrap_err();
        assert!(
            matches!(&refusal, DeliveryError::Rejected(message) if message.contains("fading")),
            "{mode}: {refusal:?}"
        );
        expected.push(0x47);
        assert_eq!(requests(), expected);
        assert_eq!(
            run.confirmed_dynamic_routes().unwrap()[0].target(),
            redirected
        );
        assert!(matches!(
            publish(&mut run, &doc, &startup),
            Err(DeliveryError::InvalidInput(_))
        ));
        assert_eq!(requests(), expected);

        // Return explicitly to the confirmed graph before trying Undo again.
        let retry = doc.replay(&redo.inverse).unwrap();
        assert!(publish(&mut run, &doc, &startup).unwrap().is_none());
        assert_eq!(requests(), expected);
        let restore = doc.replay(&retry.inverse).unwrap();
        let result = publish(&mut run, &doc, &startup);
        expected.extend([0x47, 0x48]);
        if !matches!(mode, CAPACITY | FAILED) {
            expected.push(0x49);
        }
        if matches!(mode, CAPACITY | FAILED | CANCELLED) {
            assert!(
                matches!(
                    (mode, &result),
                    (CAPACITY | FAILED, Err(DeliveryError::Rejected(_)))
                        | (CANCELLED, Err(DeliveryError::Fenced))
                ),
                "{mode}: {result:?}"
            );
            assert_eq!(
                run.confirmed_dynamic_routes().unwrap()[0].target(),
                redirected
            );
            assert!(matches!(
                publish(&mut run, &doc, &startup),
                Err(DeliveryError::InvalidInput(_))
            ));
            // Redo the removal. The redirected graph is still installed.
            doc.replay(&restore.inverse).unwrap();
            assert!(publish(&mut run, &doc, &startup).unwrap().is_none());
            assert_eq!(requests(), expected, "{mode}");
            run.stop().unwrap();
            assert_reaped(&trace);
            continue;
        }
        if mode != DIRECT {
            expected.push(0x47);
        }
        assert_eq!(requests(), expected, "{mode}");
        let result = if matches!(mode, EXACT | NEXT_STALE) {
            let restored = result.unwrap().unwrap();
            assert_eq!(restored.audible_revision, 4);
            assert_eq!(restored.revision, doc.revision());
            assert_eq!(restored.sample_frame, adoption(4));
            edit(&mut doc, switch(true));
            let next = publish(&mut run, &doc, &startup);
            expected.extend([0x48, 0x49]);
            assert_eq!(requests(), expected, "{mode}");
            next
        } else {
            result
        };
        if mode == EXACT {
            let enabled = result.unwrap().unwrap();
            assert_eq!(enabled.audible_revision, 5);
            assert_eq!(enabled.sample_frame, adoption(5));
            run.stop().unwrap();
        } else {
            assert!(
                matches!(
                    &result,
                    Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
                ),
                "{mode}: {result:?}"
            );
            drop(run);
        }
        assert_reaped(&trace);
    }
    fs::remove_dir_all(&private.dir).unwrap();
}
