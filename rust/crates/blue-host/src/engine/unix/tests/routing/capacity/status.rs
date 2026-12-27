//! Recheck the restored delay's physical owner immediately before a move.
use super::*;

const WARM: &str = "routing-rack-move-warm";
const COLD: &str = "routing-rack-move-cold";
const TOKEN: &str = "routing-rack-move-token";
const STALE: &str = "routing-rack-move-stale";

fn cycles(mode: &str) -> u16 {
    if mode == COLD { 2 } else { 1 }
}

fn installed(slot: u16, master: bool) -> Vec<u8> {
    let mut image = rows(None);
    // The source Post Send precedes either destination in the wire rows.
    let index = 2 * (if master { 5 } else { 2 }) + 2;
    image[index] = 1;
    image.splice(index + 2..index + 2, slot.to_le_bytes());
    image
}

pub(in super::super) fn check_move(mode: &str, request: u64, bytes: &[u8]) {
    let slot = cycles(mode);
    let restored = u64::from(slot) * 2;
    if request <= restored {
        // Every second request installs a fresh definition at home.
        if request.is_multiple_of(2) {
            let expected = installed((request / 2) as u16, false);
            let (image, definition) = bytes.split_at(expected.len());
            assert_eq!(image, expected);
            assert_eq!(&definition[..4], &[1, (request / 2) as u8, 0, 1]);
        } else {
            assert_eq!(bytes, rows(None));
        }
    } else {
        assert!(request <= restored + 2);
        // Moving either way retains the same nonzero token and no definition.
        assert_eq!(bytes, installed(slot, request == restored + 1));
    }
}

#[derive(Default)]
pub(in super::super) struct Restored {
    pub(in super::super) revision: u64,
    inspected: bool,
}

impl Restored {
    pub(in super::super) fn snapshot(&mut self, mode: &str, audible: u64) -> Vec<u8> {
        let slot = cycles(mode);
        let master = audible == u64::from(slot) * 2 + 1;
        let draining = u16::from(!self.inspected && matches!(mode, WARM | COLD));
        self.inspected = true;
        // A warm tail counts as draining but does not consume a cold owner.
        let owned = 1 + if mode == COLD { draining } else { 0 };
        let mut mixer = vec![111];
        mixer.extend(GENERATION.to_le_bytes());
        mixer.extend(audible.to_le_bytes());
        for limit in [512_u16, 2048, 128] {
            mixer.extend(limit.to_le_bytes());
        }
        mixer.extend((audible * 64).to_le_bytes());
        mixer.extend(48000_u32.to_le_bytes());
        for count in [owned, 0, draining, 1, 2, 1 + draining] {
            mixer.extend(count.to_le_bytes());
        }
        mixer.extend((u64::from(slot - draining)).to_le_bytes());
        mixer.extend(9_u16.to_le_bytes());
        mixer.extend(b"host-test");
        // Every prepare so far applied exactly once, with no control writes.
        for field in [
            audible,
            self.revision - u64::from(mode == STALE),
            audible * 64,
        ] {
            mixer.extend(field.to_le_bytes());
        }
        mixer.extend(0_u32.to_le_bytes());
        mixer.extend(512_u16.to_le_bytes());
        mixer.extend(installed(if mode == TOKEN { 0 } else { slot }, master));

        let mut reply = vec![1];
        reply.extend(1_u64.to_le_bytes());
        reply.extend(256_u16.to_le_bytes());
        reply.extend(1024_u16.to_le_bytes());
        reply.extend((mixer.len() as u32).to_le_bytes());
        reply.extend(mixer);
        reply.extend(graph_bytes(startup_graph()));
        reply
    }
}

fn trace_since_launch(path: &std::path::Path) -> Vec<u8> {
    fs::read(path)
        .unwrap()
        .into_iter()
        .filter(|n| (0x47..=0x4c).contains(n))
        .collect()
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn restored_delay_status_fences_draining_and_mismatched_owners() {
    let private = Private::new().unwrap();
    for mode in [WARM, COLD, TOKEN, STALE] {
        let mut doc = study();
        let (mut run, startup, trace) = launch_for(&private, &doc, mode);
        let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let target = room.pre[0].id.clone();
        let mut base = 0;
        for _ in 0..cycles(mode) {
            let remove = edit(
                &mut doc,
                MixerEdit::RemoveEntry {
                    target: target.clone(),
                },
            );
            base += 1;
            assert_eq!(
                publish(&mut run, &doc, &startup)
                    .unwrap()
                    .unwrap()
                    .audible_revision,
                base
            );
            doc.replay(&remove.inverse).unwrap();
            base += 1;
            assert_eq!(
                publish(&mut run, &doc, &startup)
                    .unwrap()
                    .unwrap()
                    .audible_revision,
                base
            );
        }
        let controls = run.confirmed_dynamic_routes().unwrap();
        let mut expected = trace_since_launch(&trace);
        let moved = edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target,
                channel: master.id,
                tap: MixerTap::Post,
                index: 0,
            },
        );
        let refusal = publish(&mut run, &doc, &startup).unwrap_err();
        expected.push(0x47);
        assert_eq!(trace_since_launch(&trace), expected, "{mode}");
        if matches!(mode, TOKEN | STALE) {
            assert!(
                matches!(refusal, DeliveryError::Unresolved(_)),
                "{mode}: {refusal:?}"
            );
            drop(run);
            assert_reaped(&trace);
            continue;
        }
        assert!(
            matches!(&refusal,DeliveryError::Rejected(s) if s.contains("Undo") && s.contains("fading")),
            "{mode}: {refusal:?}"
        );
        assert_eq!(
            run.confirmed_dynamic_routes().unwrap()[0].target(),
            controls[0].target()
        );

        // Undo acknowledges the already installed image. Only explicit Redo
        // may recheck the now clear status and submit a transfer.
        let redo = doc.replay(&moved.inverse).unwrap();
        assert!(publish(&mut run, &doc, &startup).unwrap().is_none());
        assert_eq!(trace_since_launch(&trace), expected);
        let undo = doc.replay(&redo.inverse).unwrap();
        assert_eq!(
            publish(&mut run, &doc, &startup)
                .unwrap()
                .unwrap()
                .audible_revision,
            base + 1
        );
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(
            publish(&mut run, &doc, &startup)
                .unwrap()
                .unwrap()
                .audible_revision,
            base + 2
        );
        expected.extend([0x47, 0x48, 0x49, 0x47, 0x48, 0x49]);
        assert_eq!(trace_since_launch(&trace), expected);
        run.stop().unwrap();
        assert_reaped(&trace);
    }
    fs::remove_dir_all(&private.dir).unwrap();
}
