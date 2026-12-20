use super::{
    Adapter, AtomicBool, Message, Ordering, ProjectDocument, Sink, Voices, exact_channel, message,
    revoke, run,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

#[derive(Debug, PartialEq)]
enum Received {
    Attack(usize, u32, f64, f64),
    Release(usize),
}

#[derive(Default)]
struct FakeSink(Arc<Mutex<Vec<Received>>>);

struct Guard {
    id: usize,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.received
            .lock()
            .unwrap()
            .push(Received::Release(self.id));
    }
}

impl Sink for FakeSink {
    type Held = Guard;

    fn ready(&self) -> bool {
        true
    }

    fn press(&self, channel: u32, pitch: f64, velocity: f64) -> Result<Guard, String> {
        let mut received = self.0.lock().unwrap();
        let id = received.len();
        received.push(Received::Attack(id, channel, pitch, velocity));
        Ok(Guard {
            id,
            received: self.0.clone(),
        })
    }
}

struct Fake(VecDeque<Result<Vec<Message>, &'static str>>);

impl Adapter for Fake {
    fn drain(&mut self, output: &mut Vec<Message>) -> Result<(), String> {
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
        &[
            0x90, 60, 100, 0xf8, 0xb0, 123, 0, 0x9f, 61, 0, 0x80, 61, 7, 0xff
        ],
        |note| {
            notes.push(note);
            true
        }
    ));
    assert_eq!(
        notes,
        [
            Message::NoteOn {
                channel: 1,
                key: 60,
                velocity: 100,
            },
            Message::AllNotesOff { channel: 1 },
            Message::NoteOff {
                channel: 16,
                key: 61,
            },
            Message::NoteOff {
                channel: 1,
                key: 61,
            },
            Message::Reset,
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
    let channel = exact_channel(&doc).unwrap();
    let other = if channel == 16 { 1 } else { channel + 1 };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![
            Message::NoteOn {
                channel: other,
                key: 60,
                velocity: 100,
            },
            Message::NoteOn {
                channel,
                key: 61,
                velocity: 100,
            },
            Message::NoteOn {
                channel,
                key: 61,
                velocity: 32,
            },
            Message::NoteOff {
                channel: other,
                key: 61,
            },
        ]),
        Ok(vec![Message::NoteOff { channel, key: 61 }]),
        Err("Synthetic endpoint disconnected."),
    ]));
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    assert_eq!(
        run(
            &mut reader,
            &output,
            &doc,
            channel,
            &AtomicBool::new(false),
            &held,
            || ()
        ),
        Err("Synthetic endpoint disconnected.".into())
    );
    let first = doc.map_midi_input(61, 100).unwrap();
    let second = doc.map_midi_input(61, 32).unwrap();
    assert_eq!(
        *output.0.lock().unwrap(),
        [
            Received::Attack(0, channel.into(), first.0, first.1),
            Received::Attack(1, channel.into(), second.0, second.1),
            Received::Release(0),
            Received::Release(1),
        ]
    );
    assert_eq!(held.lock().unwrap().count, 0);
}

#[test]
fn retirement_drops_all_voice_guards_and_stops_before_the_next_read() {
    let doc = document();
    let channel = exact_channel(&doc).unwrap();
    let note = Message::NoteOn {
        channel,
        key: 42,
        velocity: 80,
    };
    let mut reader = Fake(VecDeque::from([Ok(vec![note]), Ok(vec![note])]));
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let cancelled = AtomicBool::new(false);
    run(
        &mut reader,
        &output,
        &doc,
        channel,
        &cancelled,
        &held,
        || cancelled.store(true, Ordering::Release),
    )
    .unwrap();
    assert_eq!(reader.0.len(), 1);
    assert_eq!(held.lock().unwrap().count, 0);
    assert!(matches!(
        output.0.lock().unwrap().as_slice(),
        [Received::Attack(0, _, _, _), Received::Release(0)]
    ));
}

#[test]
fn channel_reset_releases_only_this_sources_matching_channel_and_system_reset_releases_all() {
    let doc = document();
    let channel = exact_channel(&doc).unwrap();
    let other = if channel == 16 { 1 } else { channel + 1 };
    let note = Message::NoteOn {
        channel,
        key: 60,
        velocity: 80,
    };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![
            note,
            Message::AllNotesOff { channel: other },
            note,
            Message::AllNotesOff { channel },
            note,
            Message::Reset,
        ]),
        Err("Synthetic driver error."),
    ]));
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    assert!(
        run(
            &mut reader,
            &output,
            &doc,
            channel,
            &AtomicBool::new(false),
            &held,
            || ()
        )
        .is_err()
    );
    assert!(matches!(
        output.0.lock().unwrap().as_slice(),
        [
            Received::Attack(0, _, _, _),
            Received::Attack(1, _, _, _),
            Received::Release(0),
            Received::Release(1),
            Received::Attack(4, _, _, _),
            Received::Release(4),
        ]
    ));
    assert_eq!(held.lock().unwrap().count, 0);
}

#[test]
fn cancellation_releases_held_voice_before_a_blocked_read_returns_and_discards_late_input() {
    struct Blocked {
        note: Message,
        gate: Option<mpsc::Sender<()>>,
        resume: mpsc::Receiver<()>,
        reads: usize,
    }

    impl Adapter for Blocked {
        fn drain(&mut self, output: &mut Vec<Message>) -> Result<(), String> {
            self.reads += 1;
            if self.reads == 2 {
                self.gate.take().unwrap().send(()).unwrap();
                self.resume.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            output.push(self.note);
            Ok(())
        }
    }

    let doc = document();
    let channel = exact_channel(&doc).unwrap();
    let note = Message::NoteOn {
        channel,
        key: 60,
        velocity: 80,
    };
    let (reading, blocked) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    let mut reader = Blocked {
        note,
        gate: Some(reading),
        resume: resumed,
        reads: 0,
    };
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let cancelled = AtomicBool::new(false);
    thread::scope(|scope| {
        let (cancelled, held, output) = (&cancelled, &held, &output);
        scope.spawn(move || {
            blocked.recv_timeout(Duration::from_secs(5)).unwrap();
            revoke(cancelled, held);
            assert!(matches!(
                output.0.lock().unwrap().as_slice(),
                [Received::Attack(0, _, _, _), Received::Release(0),]
            ));
            resume.send(()).unwrap();
        });
        run(&mut reader, output, &doc, channel, cancelled, held, || ()).unwrap();
    });
    assert_eq!(reader.reads, 2);
    assert_eq!(output.0.lock().unwrap().len(), 2);
}

#[test]
fn failed_drain_releases_held_voices_and_never_routes_an_incomplete_batch() {
    struct Interrupted(Option<Message>, Message);

    impl Adapter for Interrupted {
        fn drain(&mut self, output: &mut Vec<Message>) -> Result<(), String> {
            if let Some(note) = self.0.take() {
                output.push(note);
                return Ok(());
            }
            output.push(self.1);
            Err("Synthesized MIDI queue loss.".into())
        }
    }

    let doc = document();
    let channel = exact_channel(&doc).unwrap();
    let note = Message::NoteOn {
        channel,
        key: 60,
        velocity: 80,
    };
    let mut reader = Interrupted(Some(note), note);
    let output = FakeSink::default();
    let held = Mutex::new(Voices::default());
    assert_eq!(
        run(
            &mut reader,
            &output,
            &doc,
            channel,
            &AtomicBool::new(false),
            &held,
            || ()
        ),
        Err("Synthesized MIDI queue loss.".into())
    );
    assert!(matches!(
        output.0.lock().unwrap().as_slice(),
        [Received::Attack(0, _, _, _), Received::Release(0),]
    ));
}
