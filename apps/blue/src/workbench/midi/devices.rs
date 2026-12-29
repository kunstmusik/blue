//! The application owns physical MIDI 1.0 inputs. Each worker keeps
//! reading its device even when there is no eligible audio destination.
mod host;
mod message;
pub(super) mod service;
#[cfg(test)]
mod tests;
use crate::engine::input::MidiTarget;
use crate::{
    engine::input::{Port, Press, routing::Routing},
    settings::MidiPreferenceKey,
};
use blue_data::project::{MidiInputSnapshot, ProjectDocument};
use gpui_kit::{BackgroundExecutor, Task};
use host as backend;
use message::Message;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
#[cfg(test)]
pub(in crate::workbench) use tests::simulate_input_termination;

const TICK: std::time::Duration = std::time::Duration::from_millis(4);
const MAX_PENDING: usize = 512;
const MAX_HELD: usize = 128;
pub(in crate::workbench) const UNSUPPORTED: &str =
    "Physical MIDI input requires Apple Silicon, Windows or Linux.";

pub(in crate::workbench) use backend::Device;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Connecting,
    Listening,
    Rejected(String),
    Ended(String),
}

pub(crate) fn supported() -> bool {
    cfg!(any(
        all(target_os = "macos", target_arch = "aarch64"),
        target_os = "linux",
        target_os = "windows"
    ))
}

fn discover_now() -> Result<Vec<Device>, String> {
    if !supported() {
        return Err(UNSUPPORTED.into());
    }
    backend::discover()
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
    MidiPreferenceKey::from_backend(&device.id)
}

/// Ordinals describe entries in this scan only. They never authorize input.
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

// One immutable mapping for the active audio lease. Routing itself remains
// live, so focus and mode affect new attacks without retargeting releases.
struct Route {
    document: ProjectDocument,
    mapping: MidiInputSnapshot,
    port: Port,
    routing: Routing,
    direct: [bool; 16],
}

impl Route {
    fn new(document: &ProjectDocument, port: Port, routing: Routing) -> Option<Self> {
        // Capture the channels before another edit changes the port's moved
        // set in place. Never prepare a live score just to compare routes.
        let live = port.live_only_targets();
        let scheduled = if live.is_none() {
            document
                .midi_input_assignment()
                .ok()
                .map(|(_, number)| number)
        } else {
            None
        };
        let direct = std::array::from_fn(|index| {
            let channel = index as u32 + 1;
            (scheduled == Some(channel)
                || live
                    .as_ref()
                    .is_some_and(|targets| targets.orchestra_numeric.contains(&channel)))
                && !port.moved(&MidiTarget::Number(channel))
        });
        Some(Self {
            mapping: document.midi_input().ok()?,
            document: document.clone(),
            port,
            routing,
            direct,
        })
    }

    fn continues(&self, next: &Self) -> bool {
        self.port.same_run(&next.port)
            && self.document.document_id() == next.document.document_id()
            && self.mapping == next.mapping
            && (self.direct == next.direct
                || self.routing.mode() == crate::engine::input::routing::Mode::Focused)
    }
}

struct Input {
    state: State,
    route: Option<Arc<Route>>,
    generation: u64,
    voices: Voices<Arc<Press>>,
    activity: bool,
}

impl Input {
    fn replace_route(&mut self, route: Option<Arc<Route>>) {
        // Compatible edits advance the worker snapshot, preserving every
        // held key and pending release. Changed admission fences old packets.
        if let (Some(old), Some(next)) = (&self.route, &route)
            && old.continues(next)
        {
            self.route = route;
            return;
        }
        self.voices.clear();
        if matches!(self.state, State::Rejected(_)) {
            self.state = State::Listening;
        }
        self.generation += 1;
        self.route = route;
    }

    fn deliver(&mut self, generation: u64, message: Message) -> Result<(), String> {
        if generation != self.generation {
            return Ok(());
        }
        self.activity = true;
        let Some(route) = &self.route else {
            return Ok(());
        };
        if !route.port.ready() {
            self.voices.clear();
            return Ok(());
        }
        let result = self
            .voices
            .receive(message, &route.port, &route.document, |channel| {
                route
                    .routing
                    .resolve_active(&route.document, &route.port, channel)
                    .ok()
            });
        // A panic or audio retirement between resolving and enqueueing is
        // an invalidated lease, not a source failure.
        if result.is_err() && !route.port.ready() {
            self.voices.clear();
            return Ok(());
        }
        match result? {
            Outcome::Rejected(message) => self.state = State::Rejected(message),
            Outcome::Accepted => self.state = State::Listening,
            Outcome::Ignored => {}
        }
        Ok(())
    }
}

fn selected<'a>(
    devices: &'a [Device],
    key: &MidiPreferenceKey,
    name: &str,
) -> Result<&'a Device, String> {
    let mut matches = devices
        .iter()
        .filter(|device| preference_key(device).as_ref() == Some(key));
    match (matches.next(), matches.next()) {
        (None, _) => Err("MIDI input is unavailable. Reconnect it and retry.".into()),
        (Some(_), Some(_)) => Err("Duplicate MIDI identity. Check devices and rescan.".into()),
        (Some(device), None)
            if device.name != name || !crate::settings::MidiPreferences::eligible_label(name) =>
        {
            Err("MIDI input changed names. Check Program Settings.".into())
        }
        (Some(device), None) => Ok(device),
    }
}

struct Session {
    input: Arc<Mutex<Input>>,
    cancelled: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Session {
    fn start(
        key: MidiPreferenceKey,
        name: String,
        route: Option<Arc<Route>>,
    ) -> Result<Self, String> {
        Self::spawn(route, move |stop| {
            let devices = discover_now()?;
            let device = selected(&devices, &key, &name)?;
            if stop.load(Ordering::Acquire) {
                return Err("MIDI input stopped.".into());
            }
            backend::Connection::open(device)
        })
    }

    fn spawn<A: Adapter>(
        route: Option<Arc<Route>>,
        open: impl FnOnce(&AtomicBool) -> Result<A, String> + Send + 'static,
    ) -> Result<Self, String> {
        let input = Arc::new(Mutex::new(Input {
            state: State::Connecting,
            route,
            generation: 1,
            voices: Voices::default(),
            activity: false,
        }));
        let cancelled = Arc::new(AtomicBool::new(false));
        let shared = input.clone();
        let stop = cancelled.clone();
        let worker = thread::Builder::new()
            .name("blue-midi-input".into())
            .spawn(move || {
                let mut reader = None;
                let lock = || {
                    shared
                        .lock()
                        .map_err(|_| "MIDI input state is unavailable.".to_owned())
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if stop.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let source = reader.insert(open(&stop)?);
                    lock()?.state = State::Listening;
                    pump(
                        source,
                        &stop,
                        || Ok(lock()?.generation),
                        |generation, message| lock()?.deliver(generation, message),
                        || thread::park_timeout(TICK),
                    )
                }))
                .unwrap_or_else(|_| Err("The MIDI input worker stopped unexpectedly.".into()));
                // Only clear poisoned state. Never reuse a failed source.
                // Drop guards before any possibly blocking native close.
                let mut input = shared.lock().unwrap_or_else(|poison| poison.into_inner());
                input.replace_route(None);
                input.state =
                    State::Ended(result.err().unwrap_or_else(|| "MIDI input stopped.".into()));
            })
            .map_err(|error| format!("Cannot start the MIDI input worker: {error}"))?;
        Ok(Self {
            input,
            cancelled,
            worker: Some(worker),
        })
    }

    fn poll(&self) -> (State, bool) {
        self.input
            .lock()
            .map(|mut input| (input.state.clone(), std::mem::take(&mut input.activity)))
            .unwrap_or_else(|_| {
                (
                    State::Ended("MIDI input status is unavailable.".into()),
                    false,
                )
            })
    }

    fn replace_route(&self, route: Option<Arc<Route>>) {
        if let Ok(mut input) = self.input.lock() {
            input.replace_route(route);
        }
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }

    fn stop(mut self) -> thread::JoinHandle<()> {
        let worker = self.worker.take().expect("the session owns its worker");
        drop(self);
        worker.thread().unpark();
        worker
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.replace_route(None);
    }
}

fn pump(
    adapter: &mut impl Adapter,
    cancelled: &AtomicBool,
    mut current: impl FnMut() -> Result<u64, String>,
    mut deliver: impl FnMut(u64, Message) -> Result<(), String>,
    mut wait: impl FnMut(),
) -> Result<(), String> {
    let mut events = Vec::with_capacity(MAX_PENDING);
    let mut installed = 0;
    while !cancelled.load(Ordering::Acquire) {
        let generation = current()?;
        // Native calls never hold the delivery lock. Fence callbacks at
        // their producer, then recheck the stamp after every blocking read.
        if installed != generation {
            adapter.set_generation(generation)?;
            installed = generation;
        }
        adapter.drain(&mut events)?;
        for message in events.drain(..) {
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            deliver(generation, message)?;
        }
        wait();
    }
    Ok(())
}

trait Adapter {
    fn set_generation(&mut self, generation: u64) -> Result<(), String>;
    /// A failed read ends this source generation and releases all its notes.
    fn drain(&mut self, messages: &mut Vec<Message>) -> Result<(), String>;
}
trait Sink {
    type Held;
    fn press(
        &self,
        target: MidiTarget,
        key: u8,
        pitch: f64,
        velocity: f64,
    ) -> Result<Self::Held, String>;
}
impl Sink for Port {
    type Held = Arc<Press>;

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

enum Outcome {
    Accepted,
    Ignored,
    Rejected(String),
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
    fn clear_channel(&mut self, channel: u8) {
        self.notes.retain(|(source, _), _| *source != channel);
        self.count = self.notes.values().map(VecDeque::len).sum();
    }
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

    fn receive(
        &mut self,
        message: Message,
        sink: &impl Sink<Held = Held>,
        document: &ProjectDocument,
        resolve: impl Fn(u8) -> Option<MidiTarget>,
    ) -> Result<Outcome, String> {
        match message {
            Message::AllNotesOff { channel } => self.clear_channel(channel),
            Message::Reset => self.clear(),
            Message::NoteOff { channel, key } => self.release_note(channel, key),
            Message::NoteOn {
                channel,
                key,
                velocity,
            } => {
                if self.count >= MAX_HELD {
                    return Err(
                        "Too many unreleased physical MIDI presses. Input was stopped.".into(),
                    );
                }
                // Even a rejected press must consume its own release. Bad
                // mapping text and a full audio queue are recoverable here.
                let (press, outcome) = if let Some(target) = resolve(channel) {
                    match document
                        .map_midi_input(key, velocity)
                        .map_err(|error| format!("Check MIDI Mapping. {error}"))
                        .and_then(|(pitch, amplitude)| sink.press(target, key, pitch, amplitude))
                    {
                        Ok(press) => (Some(press), Outcome::Accepted),
                        Err(error) => (None, Outcome::Rejected(error)),
                    }
                } else {
                    (None, Outcome::Ignored)
                };
                self.notes
                    .entry((channel, key))
                    .or_default()
                    .push_back(press);
                self.count += 1;
                return Ok(outcome);
            }
        }
        Ok(Outcome::Ignored)
    }
}
