//! Opt-in physical MIDI 1.0 input. A connection owns one source and one
//! document mapping and engine lease. The UI drops it when its host loses
//! eligibility. The worker drops all voice guards before closing the source.
#[cfg(any(target_os = "macos", test))]
mod message;
mod panel;
pub(super) use panel::Panel;
#[cfg(all(
    target_os = "macos",
    target_arch = "aarch64",
    feature = "physical-midi"
))]
mod host;
#[cfg(all(
    target_os = "macos",
    not(all(target_arch = "aarch64", feature = "physical-midi"))
))]
mod macos;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(in crate::workbench) use tests::simulate_input_termination;

#[cfg(any(target_os = "macos", test))]
use crate::engine::input::MidiTarget;
use crate::{
    engine::input::{Port, Press, routing::Routing},
    settings::MidiPreferenceKey,
};
use blue_data::project::{MidiInputSnapshot, ProjectDocument};
use gpui_kit::{BackgroundExecutor, Task};
#[cfg(all(
    target_os = "macos",
    target_arch = "aarch64",
    feature = "physical-midi"
))]
use host as backend;
#[cfg(all(
    target_os = "macos",
    not(all(target_arch = "aarch64", feature = "physical-midi"))
))]
use macos as backend;
#[cfg(any(target_os = "macos", test))]
use message::Message;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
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
pub(in crate::workbench) const UNSUPPORTED: &str =
    "Physical MIDI input is currently supported only on macOS.";

#[cfg(target_os = "macos")]
pub(in crate::workbench) use backend::Device;
#[cfg(not(target_os = "macos"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) struct Device {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) enum State {
    Connecting,
    // Only the macOS worker reports this.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Listening,
    Ended(String),
}

pub(crate) fn supported() -> bool {
    cfg!(target_os = "macos")
}

/// Called only in response to manual discovery or a saved startup request.
pub(in crate::workbench) fn discover(
    executor: &BackgroundExecutor,
) -> Task<Result<Vec<Device>, String>> {
    executor.spawn(async move { discover_now() })
}

fn discover_now() -> Result<Vec<Device>, String> {
    if cfg!(test) {
        return Err("Tests use a simulated MIDI input device.".into());
    }
    #[cfg(target_os = "macos")]
    {
        backend::discover()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(UNSUPPORTED.into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MidiDeviceSummary {
    pub key: MidiPreferenceKey,
    pub name: String,
}

/// Settings only receives labels and durable preference keys. It cannot
/// open a port from the results of this scan.
pub(crate) fn discover_midi_preferences(
    executor: &BackgroundExecutor,
) -> Task<Result<Vec<MidiDeviceSummary>, String>> {
    executor.spawn(async move {
        discover_now()?
            .into_iter()
            .map(|device| {
                let key = preference_key(&device)
                    .ok_or("MIDI input has no usable preference identity.")?;
                Ok(MidiDeviceSummary {
                    key,
                    name: device.name,
                })
            })
            .collect()
    })
}

pub(in crate::workbench::midi) fn preference_key(device: &Device) -> Option<MidiPreferenceKey> {
    // Both qualified macOS namespaces read CoreMIDI UniqueID. Retain it only
    // as a preference label across scans. A connect still validates Device.
    #[cfg(all(
        target_os = "macos",
        target_arch = "aarch64",
        feature = "physical-midi"
    ))]
    {
        device
            .id
            .parse()
            .ok()
            .and_then(MidiPreferenceKey::core_midi)
    }
    #[cfg(all(
        target_os = "macos",
        not(all(target_arch = "aarch64", feature = "physical-midi"))
    ))]
    {
        MidiPreferenceKey::core_midi(device.preference_id())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = device;
        None
    }
}

/// Ordinals describe entries in this scan only. Each menu action captures
/// the actual backend device and scan generation separately.
pub(crate) fn device_labels<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Vec<String> {
    let mut counts = HashMap::new();
    for name in names.clone() {
        *counts.entry(name).or_insert(0) += 1;
    }
    let mut ordinals = HashMap::new();
    names
        .map(|name| {
            if counts[name] == 1 {
                return name.to_owned();
            }
            let ordinal = ordinals.entry(name).or_insert(0);
            loop {
                *ordinal += 1;
                let label = format!("{name} ({ordinal})");
                if !counts.contains_key(label.as_str()) {
                    break label;
                }
            }
        })
        .collect()
}

pub(in crate::workbench) struct Session {
    document: String,
    mapping: MidiInputSnapshot,
    port: Port,
    state: Arc<Mutex<State>>,
    cancelled: Arc<AtomicBool>,
    worker: thread::Thread,
    voices: Arc<Mutex<Voices<Arc<Press>>>>,
}

impl Session {
    /// The caller supplies a freshly qualified Port from the active editable
    /// project. An old port or a replacement frame must never be reused.
    pub(in crate::workbench) fn start(
        device: Device,
        document: ProjectDocument,
        port: Port,
        routing: Routing,
        automatic: bool,
    ) -> Result<Self, String> {
        #[cfg(all(
            test,
            target_os = "macos",
            not(all(target_arch = "aarch64", feature = "physical-midi"))
        ))]
        if device == Device::simulated() && port.ready() {
            return Ok(Self {
                document: document.document_id().into(),
                mapping: document.midi_input().map_err(|error| error.to_string())?,
                port,
                state: Arc::new(Mutex::new(State::Listening)),
                cancelled: Default::default(),
                worker: thread::current(),
                voices: Default::default(),
            });
        }
        if cfg!(test) {
            return Err("Tests use a simulated MIDI input device.".into());
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (device, document, port, routing, automatic);
            Err(UNSUPPORTED.into())
        }
        #[cfg(target_os = "macos")]
        {
            if !port.ready() {
                return Err("Turn on Project Audio before enabling physical MIDI input.".into());
            }
            let document_id = document.document_id().to_owned();
            let mapping = document.midi_input().map_err(|error| error.to_string())?;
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
                    let mut reader = None;
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if output.live_only_targets().is_none() {
                            routing.qualified_voice(&document)?;
                        }
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        let source = reader.insert(backend::Connection::open(&device, automatic)?);
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        if let Ok(mut state) = report.lock() {
                            *state = State::Listening;
                        }
                        run(
                            source,
                            &output,
                            &document,
                            |channel| routing.resolve_active(&document, &output, channel).ok(),
                            &stop,
                            &held,
                            || thread::park_timeout(TICK),
                        )
                    }))
                    .unwrap_or_else(|_| Err("The MIDI input worker stopped unexpectedly.".into()));
                    // Publish the terminal state before closing the native port.
                    // The port can block during teardown. The voice guards have
                    // already been cleared by `run`.
                    if let Ok(mut state) = report.lock() {
                        *state = State::Ended(
                            result.err().unwrap_or_else(|| "MIDI input stopped.".into()),
                        );
                    }
                })
                .map_err(|error| format!("Cannot start the MIDI input worker: {error}"))?;
            Ok(Self {
                document: document_id,
                mapping,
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
            && self.port.same_run(port)
            && port.ready()
            && !self.cancelled.load(Ordering::Acquire)
            && document
                .midi_input()
                .is_ok_and(|mapping| mapping == self.mapping)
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
        revoke(&self.cancelled, &self.voices);
        self.worker.unpark();
    }
}

fn revoke<Held>(cancelled: &AtomicBool, held: &Mutex<Voices<Held>>) {
    cancelled.store(true, Ordering::Release);
    release(held);
}

fn release<Held>(held: &Mutex<Voices<Held>>) {
    held.lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
}

#[cfg(any(target_os = "macos", test))]
trait Adapter {
    /// A failed read ends this source generation and releases all its notes.
    fn drain(&mut self, messages: &mut Vec<Message>) -> Result<(), String>;
}

#[cfg(any(target_os = "macos", test))]
trait Sink {
    type Held;
    fn ready(&self) -> bool;
    fn press(
        &self,
        target: MidiTarget,
        key: u8,
        pitch: f64,
        velocity: f64,
    ) -> Result<Self::Held, String>;
}

#[cfg(any(target_os = "macos", test))]
impl Sink for Port {
    type Held = Arc<Press>;

    fn ready(&self) -> bool {
        Port::ready(self)
    }

    fn press(
        &self,
        target: MidiTarget,
        key: u8,
        pitch: f64,
        velocity: f64,
    ) -> Result<Self::Held, String> {
        self.press_midi(target, key, pitch, velocity)
    }
}

struct Voices<Held> {
    // An inaudible attack still owns its place in the source's FIFO. Its
    // release must not consume a newer sounding attack of the same key.
    notes: BTreeMap<(u8, u8), VecDeque<Option<Held>>>,
    count: usize,
}

impl<Held> Default for Voices<Held> {
    fn default() -> Self {
        Self {
            notes: BTreeMap::new(),
            count: 0,
        }
    }
}

impl<Held> Voices<Held> {
    fn clear(&mut self) {
        self.notes.clear();
        self.count = 0;
    }

    #[cfg(any(target_os = "macos", test))]
    fn clear_channel(&mut self, channel: u8) {
        self.notes.retain(|(source, _), _| *source != channel);
        self.count = self.notes.values().map(VecDeque::len).sum();
    }

    #[cfg(any(target_os = "macos", test))]
    fn release_note(&mut self, channel: u8, key: u8) {
        if let std::collections::btree_map::Entry::Occupied(mut entry) =
            self.notes.entry((channel, key))
        {
            if entry.get_mut().pop_front().is_some() {
                self.count -= 1;
            }
            if entry.get().is_empty() {
                entry.remove();
            }
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn run<S: Sink>(
    adapter: &mut impl Adapter,
    sink: &S,
    document: &ProjectDocument,
    resolve: impl Fn(u8) -> Option<MidiTarget>,
    cancelled: &AtomicBool,
    held: &Mutex<Voices<S::Held>>,
    mut wait: impl FnMut(),
) -> Result<(), String> {
    // No device call owns this mutex. The UI can revoke and release all
    // managed voices without waiting for the OS to close or read the port.
    struct Release<'a, Held>(&'a Mutex<Voices<Held>>);
    impl<Held> Drop for Release<'_, Held> {
        fn drop(&mut self) {
            release(self.0);
        }
    }

    let _release = Release(held);
    let mut events = Vec::with_capacity(MAX_PENDING);
    while !cancelled.load(Ordering::Acquire) {
        if !sink.ready() {
            return Err("Project Audio is no longer ready for physical MIDI input.".into());
        }
        adapter.drain(&mut events)?;
        for message in events.drain(..) {
            let mut bank = held
                .lock()
                .map_err(|_| "MIDI voice state is unavailable.")?;
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            match message {
                Message::AllNotesOff { channel } => bank.clear_channel(channel),
                Message::Reset => bank.clear(),
                Message::NoteOff { channel, key } => bank.release_note(channel, key),
                Message::NoteOn {
                    channel,
                    key,
                    velocity,
                } => {
                    if bank.count >= MAX_HELD {
                        return Err(
                            "Too many unreleased physical MIDI presses. Input was stopped.".into(),
                        );
                    }
                    let press = if let Some(target) = resolve(channel) {
                        let (pitch, velocity) = document
                            .map_midi_input(key, velocity)
                            .map_err(|error| error.to_string())?;
                        Some(sink.press(target, key, pitch, velocity)?)
                    } else {
                        None
                    };
                    bank.notes
                        .entry((channel, key))
                        .or_default()
                        .push_back(press);
                    bank.count += 1;
                }
            }
        }
        wait();
    }
    Ok(())
}
