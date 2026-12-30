//! Change the authorized source after native preparation, before publication.
use super::*;
use crate::{Options, prepare_mixer_sample};
use blue_data::project::{MixerEdit, MixerTap, ProjectDocument};
use std::path::Path;

const SUPERSEDED: &str = "routing-sample-superseded";
const MODE: &str = "routing-sample-change";
const INVALID: &str = "routing-sample-invalid-cancel";

pub(super) fn active(mode: &str) -> bool {
    matches!(mode, MODE | INVALID | SUPERSEDED)
}

const NAME: &str = "present.wav";
const RATE: u32 = 48_000;

fn recording(value: i16) -> Vec<u8> {
    let mut bytes = b"RIFF(\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x04\0\0\0");
    bytes.extend(value.to_le_bytes());
    bytes.extend(value.to_le_bytes());
    bytes
}

#[derive(Default)]
pub(super) struct Reader {
    prepared: Option<(u64, u64)>,
    cancelled: Option<u64>,
}

impl Reader {
    pub(super) fn reply(
        &mut self,
        mode: &str,
        kind: u8,
        request: u64,
        revision: u64,
        body: &[u8],
        audible: &mut u64,
    ) -> Vec<u8> {
        assert_eq!(*audible, 0);
        let outcome = match (kind, request) {
            (0x48, 1 | 2) => {
                assert!(self.prepared.replace((request, revision)).is_none());
                let trace = PathBuf::from(std::env::var_os("BLUE_ENGINE_SCRIPTED_TRACE").unwrap());
                let root = trace
                    .parent()
                    .unwrap()
                    .join("authorized takes")
                    .canonicalize()
                    .unwrap();
                if request == 1 {
                    check_reader(body, 0, &root, -8192);
                    if mode == SUPERSEDED {
                        fs::write(root.join("prepared"), []).unwrap();
                        wait_for(&root.join("superseded"));
                    }
                    // A same-size, valid replacement between Prepare and Prepared.
                    fs::write(root.join(NAME), recording(8192)).unwrap();
                } else {
                    assert!(revision > self.cancelled.unwrap());
                    check_reader(body, 1, &root, 8192);
                }
                1
            }
            (0x4a, 1) => {
                assert_eq!(self.prepared.take(), Some((request, revision)));
                assert!(body.is_empty());
                self.cancelled = Some(revision);
                if mode == INVALID {
                    *audible = 1;
                    3
                } else {
                    4
                }
            }
            (0x49, 2) => {
                assert_eq!(self.prepared.take(), Some((request, revision)));
                assert!(body.is_empty());
                *audible = 1;
                3
            }
            _ => panic!("unexpected sample operation {kind:#x} for request {request}"),
        };
        receipt(outcome, *audible, request, revision)
    }
}

fn check_reader(body: &[u8], slot: u16, root: &Path, value: i16) {
    let (rows, definition) = body.split_at(1028);
    let mut expected = 512_u16.to_le_bytes().to_vec();
    expected.extend(warm_rows(2));
    expected[8..10].copy_from_slice(&slot.to_le_bytes());
    assert_eq!(rows, expected);
    assert_eq!(&definition[..4], &[1, slot as u8, 0, 1]);
    let (opcode, definition) = definition[4..].split_at(2 + "blueRustMixerSample".len());
    assert_eq!(&opcode[2..], b"blueRustMixerSample");
    let length = u32::from_le_bytes(definition[..4].try_into().unwrap()) as usize;
    let (program, initial) = definition[4..].split_at(length);
    let reader = std::str::from_utf8(program).unwrap();
    let port = format!("gS_blueRustMixerSample_{slot}");
    assert!(reader.contains(&format!("diskin2 {port}, 1, 0, 1")));
    assert!(!reader.contains(".wav"));
    assert!(!reader.contains(root.to_str().unwrap()));

    // Zero gain controls, one private string control. Neither authored
    // text nor the authorized directory is an initial value.
    assert_eq!(&initial[..4], &[0, 0, 1, 0]);
    let (name, binding) = initial[6..].split_at(port.len());
    assert_eq!(name, port.as_bytes());
    let path = Path::new(std::str::from_utf8(&binding[2..]).unwrap());
    assert_eq!(
        u16::from_le_bytes(binding[..2].try_into().unwrap()) as usize,
        path.as_os_str().len()
    );
    assert!(path.is_absolute() && !path.starts_with(root));
    assert!(!path.ends_with(NAME));
    assert_eq!(fs::read(path).unwrap(), recording(value));
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn changed_sample_after_prepare_cancels_and_a_fresh_reader_publishes_on_the_dry_graph() {
    exercise(MODE);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn an_adoption_reply_to_a_cancelled_sample_retires_the_pass() {
    exercise(INVALID);
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_superseded_sample_cannot_block_the_next_correction() {
    exercise(SUPERSEDED);
}

fn wait_for(path: &Path) {
    let until = Instant::now() + Duration::from_secs(2);
    while !path.exists() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn exercise(mode: &str) {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, mode);
    let root = private.dir.join("authorized takes");
    fs::create_dir(&root).unwrap();
    fs::write(root.join(NAME), recording(-8192)).unwrap();
    let options = Options {
        audio_root: Some(root.canonicalize().unwrap()),
        ..Options::default()
    };

    let (mut doc, startup, mut run) = cold_session(config);
    let mut donor = ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-mixer-sample.blue");
    assert!(donor.load_xml(xml, "sample.blue", "donor").ok);
    let source = donor.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let transfer = donor.copy_effect(&source).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Pre,
        after: None,
        effect: doc.detached_effect_transfer(&transfer.xml()).unwrap(),
    };
    let inserted = capacity::edit(&mut doc, paste);
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    let mut publish = |doc: &ProjectDocument| {
        run.publish_current_routing_with_sample(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(prepare_mixer_sample(NAME, &options, RATE).unwrap()),
            desired.clone(),
        )
    };
    let refused = std::thread::scope(|scope| {
        if mode == SUPERSEDED {
            scope.spawn(|| {
                wait_for(&root.join("prepared"));
                desired.fetch_add(1, Ordering::Release);
                fs::write(root.join("superseded"), []).unwrap();
            });
        }
        publish(&doc)
    });
    if mode == INVALID {
        assert!(matches!(refused, Err(DeliveryError::Unresolved(_))));
        assert_reaped(&trace);
        let requests: Vec<_> = fs::read(&trace)
            .unwrap()
            .into_iter()
            .filter(|code| (0x48..=0x4b).contains(code))
            .collect();
        assert_eq!(requests, [0x48, 0x4a]);
        fs::remove_dir_all(&private.dir).unwrap();
        return;
    }
    if mode == SUPERSEDED {
        assert!(matches!(refused, Err(DeliveryError::Fenced)));
    } else {
        assert!(
            matches!(&refused, Err(DeliveryError::Rejected(message)) if message.contains("changed")),
            "{refused:?}"
        );
    }
    let removed = doc.replay(&inserted.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    desired.store(doc.revision(), Ordering::Release);
    let applied = publish(&doc).unwrap().unwrap();
    assert_eq!(
        (applied.revision, applied.audible_revision),
        (doc.revision(), 1)
    );
    run.stop().unwrap();
    assert_reaped(&trace);
    let requests: Vec<_> = fs::read(&trace)
        .unwrap()
        .into_iter()
        .filter(|code| (0x48..=0x4b).contains(code))
        .collect();
    assert_eq!(requests, [0x48, 0x4a, 0x48, 0x49]);
    fs::remove_dir_all(&private.dir).unwrap();
}
