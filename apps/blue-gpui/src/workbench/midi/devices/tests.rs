use super::{
    Adapter, AtomicBool, Kind, Note, Ordering, ProjectDocument, Sink, Voices, exact_channel,
    message, run,
};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Mutex};

#[derive(Debug, PartialEq)]
enum Received {
    Attack(usize, u32, f64, f64),
    Release(usize),
}

#[derive(Default)]
struct FakeSink(Rc<RefCell<Vec<Received>>>);

struct Guard {
    id: usize,
    received: Rc<RefCell<Vec<Received>>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.received.borrow_mut().push(Received::Release(self.id));
    }
}

impl Sink for FakeSink {
    type Held = Guard;

    fn ready(&self) -> bool {
        true
    }

    fn press(&self, target: u32, pitch: f64, velocity: f64) -> Result<Guard, String> {
        let mut received = self.0.borrow_mut();
        let id = received.len();
        received.push(Received::Attack(id, target, pitch, velocity));
        Ok(Guard {
            id,
            received: self.0.clone(),
        })
    }
}

struct Fake(VecDeque<Result<Vec<Note>, &'static str>>);

impl Adapter for Fake {
    fn drain(&mut self, output: &mut Vec<Note>) -> Result<(), String> {
        output.extend(self.0.pop_front().expect("unexpected MIDI read")?);
        Ok(())
    }
}

fn document() -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let result = document.load_xml(
        include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue"),
        "physical input fixture",
        "midi-fixture",
    );
    assert!(result.ok, "{:?}", result.diagnostics);
    document
}

#[test]
fn packed_midi_messages_preserve_channels_and_zero_velocity_releases() {
    let mut notes = Vec::new();
    assert!(message::parse(
        &[0x90, 60, 100, 0xf8, 0xb0, 123, 0, 0x9f, 61, 0, 0x80, 61, 7],
        |note| {
            notes.push(note);
            true
        }
    ));
    assert_eq!(
        notes,
        [
            Note {
                channel: 1,
                key: 60,
                kind: Kind::On(100)
            },
            Note {
                channel: 16,
                key: 61,
                kind: Kind::Off
            },
            Note {
                channel: 1,
                key: 61,
                kind: Kind::Off
            },
        ]
    );
    assert!(message::parse(
        &[0xf0, 0x11, 0x90, 79, 10, 0xf7],
        |_| panic!("SysEx was routed")
    ));
    assert!(!message::parse(&[0x91, 60], |_| unreachable!()));
    assert!(!message::parse(&[0x91, 60, 0xff], |_| unreachable!()));
    assert!(!message::parse(&[0x91, 60, 1], |_| false));
}

#[test]
fn disconnect_releases_overlapping_presses_and_ignores_unmatched_channels() {
    let doc = document();
    let target = exact_channel(&doc).unwrap();
    let other = if target == 16 { 1 } else { target + 1 };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![
            Note {
                channel: other,
                key: 60,
                kind: Kind::On(100),
            },
            Note {
                channel: target,
                key: 61,
                kind: Kind::On(100),
            },
            Note {
                channel: target,
                key: 61,
                kind: Kind::On(32),
            },
            Note {
                channel: other,
                key: 61,
                kind: Kind::Off,
            },
        ]),
        Ok(vec![Note {
            channel: target,
            key: 61,
            kind: Kind::Off,
        }]),
        Err("Synthetic endpoint disconnected."),
    ]));
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    assert_eq!(
        run(
            &mut reader,
            &output,
            &doc,
            target,
            &AtomicBool::new(false),
            &held,
            || ()
        ),
        Err("Synthetic endpoint disconnected.".into())
    );
    let first = doc.map_midi_input(61, 100).unwrap();
    let second = doc.map_midi_input(61, 32).unwrap();
    assert_eq!(
        *output.0.borrow(),
        [
            Received::Attack(0, target.into(), first.0, first.1),
            Received::Attack(1, target.into(), second.0, second.1),
            Received::Release(0),
            Received::Release(1),
        ]
    );
    assert_eq!(held.lock().unwrap().count, 0);
}

#[test]
fn retirement_drops_all_voice_guards_and_stops_before_the_next_read() {
    let doc = document();
    let target = exact_channel(&doc).unwrap();
    let note = Note {
        channel: target,
        key: 42,
        kind: Kind::On(80),
    };
    let mut reader = Fake(VecDeque::from([Ok(vec![note]), Ok(vec![note])]));
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let cancelled = AtomicBool::new(false);
    run(
        &mut reader,
        &output,
        &doc,
        target,
        &cancelled,
        &held,
        || cancelled.store(true, Ordering::Release),
    )
    .unwrap();
    assert_eq!(reader.0.len(), 1);
    assert_eq!(held.lock().unwrap().count, 0);
    assert!(matches!(
        output.0.borrow().as_slice(),
        [Received::Attack(0, _, _, _), Received::Release(0)]
    ));
}
