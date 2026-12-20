//! Opt-in physical MIDI 1.0 input. A connection owns one source and one
//! document revision and engine run. The UI drops it when its host loses
//! eligibility. The worker drops all voice guards before closing the source.
#[cfg(any(target_os = "macos", test))]
mod message;
mod panel;
pub(super) use panel::Panel;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(test)]
mod tests;

use crate::engine::input::{Port, Press};
use blue_data::project::ProjectDocument;
use gpui_kit::{BackgroundExecutor, Task};
#[cfg(any(target_os = "macos", test))]
use message::{Kind, Note};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[cfg(target_os = "macos")]
const TICK: std::time::Duration = std::time::Duration::from_millis(4);
#[cfg(any(target_os = "macos", test))]
const MAX_PENDING: usize = 512;
#[cfg(any(target_os = "macos", test))]
const MAX_HELD: usize = 128;
#[cfg(not(target_os = "macos"))]
const UNSUPPORTED: &str = "Physical MIDI input is currently supported only on macOS.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) struct Device {
    pub id: i32,
    pub name: String,
    #[cfg(target_os = "macos")]
    endpoint: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) enum State {
    Connecting,
    Listening,
    Ended(String),
}

pub(in crate::workbench) fn supported() -> bool {
    cfg!(target_os = "macos")
}

/// Called only in response to an explicit device-discovery command.
pub(in crate::workbench) fn discover(
    executor: &BackgroundExecutor,
) -> Task<Result<Vec<Device>, String>> {
    executor.spawn(async move {
        if cfg!(test) {
            return Err("Tests use a simulated MIDI input device.".into());
        }
        #[cfg(target_os = "macos")]
        {
            macos::discover()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(UNSUPPORTED.into())
        }
    })
}

pub(in crate::workbench) struct Session {
    document: String,
    revision: u32,
    port: Port,
    state: Arc<Mutex<State>>,
    cancelled: Arc<AtomicBool>,
    worker: thread::Thread,
    voices: Arc<Mutex<Voices<Press>>>,
}

impl Session {
    /// The caller supplies a freshly qualified Port from the active editable
    /// project. An old port or a replacement frame must never be reused.
    pub(in crate::workbench) fn start(
        device: Device,
        document: ProjectDocument,
        port: Port,
    ) -> Result<Self, String> {
        if cfg!(test) {
            return Err("Tests use a simulated MIDI input device.".into());
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (device, document, port);
            Err(UNSUPPORTED.into())
        }
        #[cfg(target_os = "macos")]
        {
            if !port.ready() {
                return Err("Turn on Project Audio before enabling physical MIDI input.".into());
            }
            let document_id = document.document_id().to_owned();
            let revision = document.revision();
            let state = Arc::new(Mutex::new(State::Connecting));
            let cancelled = Arc::new(AtomicBool::new(false));
            let output = port.clone();
            let voices = Arc::new(Mutex::new(Voices::default()));
            let held = voices.clone();
            let report = state.clone();
            let stop = cancelled.clone();
            let worker = thread::Builder::new()
                .name("blue-midi-input".into())
                .spawn(move || {
                    let result = (|| {
                        let target = exact_channel(&document)?;
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        let mut reader = macos::Connection::open(&device)?;
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        if let Ok(mut state) = report.lock() {
                            *state = State::Listening;
                        }
                        run(
                            &mut reader,
                            &output,
                            &document,
                            target,
                            &stop,
                            &held,
                            || thread::park_timeout(TICK),
                        )
                    })();
                    if let Ok(mut state) = report.lock() {
                        *state = State::Ended(
                            result.err().unwrap_or_else(|| "MIDI input stopped.".into()),
                        );
                    }
                })
                .map_err(|error| format!("Cannot start the MIDI input worker: {error}"))?;
            Ok(Self {
                document: document_id,
                revision,
                port,
                state,
                cancelled,
                worker: worker.thread().clone(),
                voices,
            })
        }
    }

    pub(in crate::workbench) fn matches(&self, document: &ProjectDocument, port: &Port) -> bool {
        self.document == document.document_id()
            && self.revision == document.revision()
            && self.port.same_run(port)
            && port.ready()
            && !self.cancelled.load(Ordering::Acquire)
    }

    pub(in crate::workbench) fn state(&self) -> State {
        self.state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_else(|_| State::Ended("MIDI input status is unavailable.".into()))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.voices
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        self.worker.unpark();
    }
}

fn exact_channel(document: &ProjectDocument) -> Result<u8, String> {
    let target = document
        .midi_input_target()
        .map_err(|error| error.to_string())?;
    u8::try_from(target)
        .ok()
        .filter(|target| (1..=16).contains(target))
        .ok_or("The input instrument must have an ID from 1 to 16 to receive physical MIDI.".into())
}

#[cfg(any(target_os = "macos", test))]
trait Adapter {
    /// A failed read ends this source generation and releases all its notes.
    fn drain(&mut self, notes: &mut Vec<Note>) -> Result<(), String>;
}

#[cfg(any(target_os = "macos", test))]
trait Sink {
    type Held;
    fn ready(&self) -> bool;
    fn press(&self, target: u32, pitch: f64, velocity: f64) -> Result<Self::Held, String>;
}

#[cfg(target_os = "macos")]
impl Sink for Port {
    type Held = Press;

    fn ready(&self) -> bool {
        Port::ready(self)
    }

    fn press(&self, target: u32, pitch: f64, velocity: f64) -> Result<Press, String> {
        Port::press(self, target, pitch, velocity)
    }
}

struct Voices<Held> {
    notes: [std::collections::VecDeque<Held>; 128],
    count: usize,
}

impl<Held> Default for Voices<Held> {
    fn default() -> Self {
        Self {
            notes: std::array::from_fn(|_| Default::default()),
            count: 0,
        }
    }
}

impl<Held> Voices<Held> {
    fn clear(&mut self) {
        for note in &mut self.notes {
            note.clear();
        }
        self.count = 0;
    }
}

#[cfg(any(target_os = "macos", test))]
fn run<S: Sink>(
    adapter: &mut impl Adapter,
    sink: &S,
    document: &ProjectDocument,
    target: u8,
    cancelled: &AtomicBool,
    held: &Mutex<Voices<S::Held>>,
    mut wait: impl FnMut(),
) -> Result<(), String> {
    // No device call owns this mutex. The UI can revoke and release all
    // managed voices without waiting for the OS to close or read the port.
    struct Release<'a, Held>(&'a Mutex<Voices<Held>>);
    impl<Held> Drop for Release<'_, Held> {
        fn drop(&mut self) {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clear();
        }
    }

    let _release = Release(held);
    let mut events = Vec::with_capacity(MAX_PENDING);
    while !cancelled.load(Ordering::Acquire) {
        if !sink.ready() {
            return Err("Project Audio is no longer ready for physical MIDI input.".into());
        }
        adapter.drain(&mut events)?;
        for note in events.drain(..) {
            if note.channel != target {
                continue;
            }
            let mut bank = held
                .lock()
                .map_err(|_| "MIDI voice state is unavailable.")?;
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            let Voices { notes, count } = &mut *bank;
            let Some(voices) = notes.get_mut(usize::from(note.key)) else {
                continue;
            };
            match note.kind {
                Kind::Off => {
                    if voices.pop_front().is_some() {
                        *count -= 1;
                    }
                }
                Kind::On(velocity) => {
                    if *count >= MAX_HELD {
                        return Err(
                            "Too many active physical MIDI notes. Input was stopped.".into()
                        );
                    }
                    let (pitch, velocity) = document
                        .map_midi_input(note.key, velocity)
                        .map_err(|error| error.to_string())?;
                    voices.push_back(sink.press(u32::from(target), pitch, velocity)?);
                    *count += 1;
                }
            }
        }
        wait();
    }
    Ok(())
}
