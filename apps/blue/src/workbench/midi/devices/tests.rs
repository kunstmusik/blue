use super::{
    Adapter, AtomicBool, Message, MidiTarget, Ordering, ProjectDocument, Sink, Voices, pump,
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

    fn press(
        &self,
        channel: MidiTarget,
        _key: u8,
        pitch: f64,
        velocity: f64,
    ) -> Result<Guard, String> {
        let MidiTarget::Number(channel) = channel else {
            panic!("unexpected named target: {channel:?}");
        };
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
    fn set_generation(&mut self, generation: u64) -> Result<(), String> {
        assert_eq!(generation, 1);
        Ok(())
    }

    fn drain(&mut self, output: &mut Vec<Message>) -> Result<(), String> {
        output.extend(self.0.pop_front().expect("unexpected MIDI read")?);
        Ok(())
    }
}

fn run<S: Sink>(
    adapter: &mut impl Adapter,
    sink: &S,
    document: &ProjectDocument,
    resolve: impl Fn(u8) -> Option<MidiTarget>,
    cancelled: &AtomicBool,
    held: &Mutex<Voices<S::Held>>,
    wait: impl FnMut(),
) -> Result<(), String> {
    let result = pump(
        adapter,
        cancelled,
        || Ok(1),
        |_, message| {
            held.lock()
                .unwrap()
                .receive(message, sink, document, &resolve)
                .map(|_| ())
        },
        wait,
    );
    held.lock().unwrap().clear();
    result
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

fn direct_route(document: &ProjectDocument) -> impl Fn(u8) -> Option<MidiTarget> + use<> {
    use crate::engine::input::routing::{Mode, Routing};
    let routing = Routing::default();
    routing.set_mode(Mode::Direct);
    let voice = document.midi_input_assignment().unwrap();
    move |channel| {
        routing
            .resolve(&voice, channel)
            .ok()
            .map(MidiTarget::Number)
    }
}

fn direct_channel(document: &ProjectDocument) -> u8 {
    document.midi_input_target().unwrap().try_into().unwrap()
}

#[test]
fn decoded_midi_messages_preserve_channels_and_zero_velocity_releases() {
    assert_eq!(
        Message::decode(0x90, &[60, 100]),
        Some(Message::NoteOn {
            channel: 1,
            key: 60,
            velocity: 100
        })
    );
    assert_eq!(
        Message::decode(0x9f, &[61, 0]),
        Some(Message::NoteOff {
            channel: 16,
            key: 61
        })
    );
    assert_eq!(
        Message::decode(0x80, &[61, 7]),
        Some(Message::NoteOff {
            channel: 1,
            key: 61
        })
    );
    assert_eq!(
        Message::decode(0xbf, &[123, 0]),
        Some(Message::AllNotesOff { channel: 16 })
    );
    assert_eq!(Message::decode(0xff, &[]), Some(Message::Reset));
    assert_eq!(Message::decode(0xf0, &[1, 2]), None);
    assert_eq!(Message::decode(0x91, &[60]), None);
    assert_eq!(Message::decode(0x91, &[60, 0xff]), None);
}

#[test]
fn disconnect_releases_overlapping_presses_and_ignores_unmatched_channels() {
    let doc = document();
    let channel = direct_channel(&doc);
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
            direct_route(&doc),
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
    let channel = direct_channel(&doc);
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
        direct_route(&doc),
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
    let channel = direct_channel(&doc);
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
            direct_route(&doc),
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
        fn set_generation(&mut self, generation: u64) -> Result<(), String> {
            assert_eq!(generation, 1);
            Ok(())
        }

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
    let channel = direct_channel(&doc);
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
            cancelled.store(true, Ordering::Release);
            held.lock().unwrap().clear();
            assert!(matches!(
                output.0.lock().unwrap().as_slice(),
                [Received::Attack(0, _, _, _), Received::Release(0),]
            ));
            resume.send(()).unwrap();
        });
        run(
            &mut reader,
            output,
            &doc,
            direct_route(&doc),
            cancelled,
            held,
            || (),
        )
        .unwrap();
    });
    assert_eq!(reader.reads, 2);
    assert_eq!(output.0.lock().unwrap().len(), 2);
}

#[test]
fn failed_drain_releases_held_voices_and_never_routes_an_incomplete_batch() {
    struct Interrupted(Option<Message>, Message);

    impl Adapter for Interrupted {
        fn set_generation(&mut self, generation: u64) -> Result<(), String> {
            assert_eq!(generation, 1);
            Ok(())
        }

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
    let channel = direct_channel(&doc);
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
            direct_route(&doc),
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

#[test]
fn focused_physical_notes_use_the_same_mapping_and_release_after_focus_and_mode_changes() {
    use crate::engine::input::routing::{FocusedTarget, Mode, Routing};
    let doc = document();
    let voice = doc.midi_input_assignment().unwrap();
    let other = document().midi_input_assignment().unwrap().0;
    assert_ne!(voice.0, other);
    let routing = Routing::default();
    routing.focus(FocusedTarget::Orchestra(voice.0.clone()));
    let mut reader = Fake(VecDeque::from([
        Ok(vec![Message::NoteOn {
            channel: 7,
            key: 60,
            velocity: 64,
        }]),
        Ok(vec![
            Message::NoteOff {
                channel: 1,
                key: 60,
            }, // another source channel
            Message::NoteOn {
                channel: 7,
                key: 62,
                velocity: 64,
            }, // stale focus
            Message::NoteOff {
                channel: 7,
                key: 60,
            },
        ]),
        Ok(vec![Message::NoteOn {
            channel: 7,
            key: 64,
            velocity: 64,
        }]), // wrong direct channel
        Err("Synthetic endpoint disconnected."),
    ]));
    let sink = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let mut blocks = 0;
    let result = run(
        &mut reader,
        &sink,
        &doc,
        |channel| {
            routing
                .resolve(&voice, channel)
                .ok()
                .map(MidiTarget::Number)
        },
        &AtomicBool::new(false),
        &held,
        || {
            blocks += 1;
            if blocks == 1 {
                routing.focus(FocusedTarget::Orchestra(other.clone()));
            } else {
                routing.set_mode(Mode::Direct);
            }
        },
    );
    assert_eq!(result.unwrap_err(), "Synthetic endpoint disconnected.");
    let (pitch, velocity) = doc.map_midi_input(60, 64).unwrap();
    assert_eq!(
        *sink.0.lock().unwrap(),
        [
            Received::Attack(0, voice.1, pitch, velocity),
            Received::Release(0)
        ]
    );
}

#[test]
fn ignored_attack_keeps_its_fifo_slot_ahead_of_a_later_sounding_attack() {
    use crate::engine::input::routing::{FocusedTarget, Routing};
    let doc = document();
    let voice = doc.midi_input_assignment().unwrap();
    let routing = Routing::default();
    let channel = 7;
    let key = 60;
    let on = Message::NoteOn {
        channel,
        key,
        velocity: 64,
    };
    let off = Message::NoteOff { channel, key };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![on]),  // ignored before focus
        Ok(vec![on]),  // sounds after focus
        Ok(vec![off]), // release of ignored note
        Ok(vec![off]), // release of sounding note
        Err("Synthetic endpoint disconnected."),
    ]));
    let sink = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let mut block = 0;
    let result = run(
        &mut reader,
        &sink,
        &doc,
        |channel| {
            routing
                .resolve(&voice, channel)
                .ok()
                .map(MidiTarget::Number)
        },
        &AtomicBool::new(false),
        &held,
        || {
            let heard = sink.0.lock().unwrap();
            let count = held.lock().unwrap().count;
            match block {
                0 => {
                    assert_eq!(count, 1);
                    assert!(heard.is_empty());
                    routing.focus(FocusedTarget::Orchestra(voice.0.clone()));
                }
                1 => {
                    assert_eq!(count, 2);
                    assert_eq!(heard.len(), 1);
                }
                2 => {
                    assert_eq!(count, 1);
                    assert_eq!(
                        heard.len(),
                        1,
                        "the ignored note-off released a newer attack"
                    );
                }
                3 => {
                    assert_eq!(count, 0);
                    assert_eq!(heard.last(), Some(&Received::Release(0)));
                }
                _ => unreachable!(),
            }
            block += 1;
        },
    );
    assert_eq!(result.unwrap_err(), "Synthetic endpoint disconnected.");
    assert_eq!(block, 4);
}

#[test]
fn ignored_fifo_slots_are_bounded_and_cleared_on_reset_or_disconnect() {
    use super::MAX_HELD;
    let doc = document();
    let on = Message::NoteOn {
        channel: 7,
        key: 60,
        velocity: 64,
    };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![on; MAX_HELD]),
        Ok(vec![Message::AllNotesOff { channel: 7 }, on]),
        Err("Synthetic endpoint disconnected."),
    ]));
    let sink = FakeSink::default();
    let held = Mutex::new(Voices::default());
    let mut counts = Vec::new();
    let result = run(
        &mut reader,
        &sink,
        &doc,
        |_| None,
        &AtomicBool::new(false),
        &held,
        || counts.push(held.lock().unwrap().count),
    );
    assert_eq!(result.unwrap_err(), "Synthetic endpoint disconnected.");
    assert_eq!(counts, [MAX_HELD, 1]);
    assert_eq!(held.lock().unwrap().count, 0);
    assert!(sink.0.lock().unwrap().is_empty());

    let mut reader = Fake(VecDeque::from([Ok(vec![on; MAX_HELD + 1])]));
    let result = run(
        &mut reader,
        &sink,
        &doc,
        |_| None,
        &AtomicBool::new(false),
        &held,
        || panic!("unchecked ignored-press overflow"),
    );
    assert!(
        result
            .unwrap_err()
            .contains("Too many unreleased physical MIDI presses")
    );
    assert_eq!(held.lock().unwrap().count, 0);
}

#[test]
fn track_focus_change_releases_the_original_note_before_routing_the_next_attack() {
    use crate::engine::input::routing::{FocusedTarget, Routing, test_track_input};
    let (doc, port, _worker) = test_track_input();
    let groups = doc.keyed_score_timeline();
    let target = |i: usize| FocusedTarget::Track(groups[0].layers[i].key.clone());
    let routing = Routing::default();
    routing.focus(target(0));
    let targets = port.live_only_targets().unwrap();
    let (first, second) = (targets.tracks["one"], targets.tracks["two"]);
    assert_ne!(first, second);
    let on = Message::NoteOn {
        channel: 7,
        key: 60,
        velocity: 64,
    };
    let off = Message::NoteOff {
        channel: 7,
        key: 60,
    };
    let mut reader = Fake(VecDeque::from([
        Ok(vec![on]),
        Ok(vec![off, on, off]),
        Err("Disconnected."),
    ]));
    let sink = FakeSink::default();
    let mut blocks = 0;
    let result = run(
        &mut reader,
        &sink,
        &doc,
        |channel| routing.resolve_active(&doc, &port, channel).ok(),
        &AtomicBool::new(false),
        &Mutex::new(Voices::default()),
        || {
            blocks += 1;
            if blocks == 1 {
                assert!(routing.focus(target(1)));
            } else {
                // Check before disconnect cleanup could mask a missed note-off.
                let (pitch, velocity) = doc.map_midi_input(60, 64).unwrap();
                assert_eq!(
                    *sink.0.lock().unwrap(),
                    [
                        Received::Attack(0, first, pitch, velocity),
                        Received::Release(0),
                        Received::Attack(2, second, pitch, velocity),
                        Received::Release(2),
                    ]
                );
            }
        },
    );
    assert_eq!(blocks, 2);
    assert_eq!(result.unwrap_err(), "Disconnected.");
}

/// Feed the device loop without opening an endpoint. Repeated presses share
/// one Port voice but each consumes a position in the device's release FIFO.
pub(in crate::workbench) fn simulate_input_termination(
    port: &crate::engine::input::Port,
    doc: &ProjectDocument,
    overflow: bool,
    mut while_held: impl FnMut(),
) {
    use super::MAX_HELD;
    const DISCONNECTED: &str = "Synthetic endpoint disconnected.";
    const FULL: &str = "Too many unreleased physical MIDI presses. Input was stopped.";
    let note = Message::NoteOn {
        channel: 1,
        key: 69,
        velocity: 80,
    };
    let second = if overflow {
        Ok(vec![note; MAX_HELD])
    } else {
        Err(DISCONNECTED)
    };
    let mut reader = Fake(VecDeque::from([Ok(vec![note]), second]));
    let held = Mutex::new(Voices::default());
    let presses = std::cell::Cell::new(0);
    let mut voice = None;
    let result = run(
        &mut reader,
        port,
        doc,
        |channel| {
            assert_eq!(channel, 1);
            presses.set(presses.get() + 1);
            Some(MidiTarget::Number(1))
        },
        &AtomicBool::new(false),
        &held,
        || {
            assert!(voice.is_none(), "unexpected additional device poll");
            {
                let bank = held.lock().unwrap();
                assert_eq!(bank.count, 1);
                let press = bank.notes[&(1, 69)][0].as_ref().unwrap();
                assert!(press.active());
                voice = Some(Arc::downgrade(press));
            }
            while_held();
            assert!(voice.as_ref().unwrap().upgrade().unwrap().active());
        },
    );
    assert_eq!(
        result.unwrap_err(),
        if overflow { FULL } else { DISCONNECTED }
    );
    assert_eq!(presses.get(), if overflow { MAX_HELD } else { 1 });
    assert!(reader.0.is_empty());
    assert!(voice.expect("missing held callback").upgrade().is_none());
    let bank = held.lock().unwrap();
    assert_eq!(bank.count, 0);
    assert!(bank.notes.is_empty());
}
