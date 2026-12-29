//! midir owns the input port. Its CoreMIDI backend exposes messages but no
//! topology or driver errors, so an independent notification client fences
//! every scan and connection and invalidates it even when input is idle.
use super::{AMBIGUOUS, Device, INCOMPLETE, MAX_PORTS, display_name, inbox, ports};
use core_foundation::runloop::{CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
use coremidi::{AnyObject, Client, Notification, NotifyCallback, Properties, Source, Sources};
use midir::MidiInput;
mod worker;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
pub use worker::run_input_worker;

const NOT_PERMITTED: i32 = -10844;
const UNKNOWN_PROPERTY: i32 = -10835;
const CHECK_INTERVAL: Duration = Duration::from_millis(100);
const SOURCE_CHANGED: &str = "MIDI input or its driver changed. Scan again to reconnect.";
const OBSERVER_STOPPED: &str = "CoreMIDI input notifications are unavailable. Scan again.";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Selection {
    source: Source,
    stamp: Stamp,
}

#[derive(Clone)]
struct Stamp {
    epoch: Arc<AtomicU64>,
    scanned_at: u64,
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.epoch, &other.epoch) && self.scanned_at == other.scanned_at
    }
}
impl Eq for Stamp {}

impl Stamp {
    fn new(epoch: &Arc<AtomicU64>) -> Result<Self, String> {
        let stamp = Self {
            scanned_at: epoch.load(Ordering::Acquire),
            epoch: epoch.clone(),
        };
        stamp.check()?;
        Ok(stamp)
    }

    fn check(&self) -> Result<(), String> {
        let now = self.epoch.load(Ordering::Acquire);
        if now == 0 {
            Err(OBSERVER_STOPPED.into())
        } else if now != self.scanned_at {
            Err(SOURCE_CHANGED.into())
        } else {
            Ok(())
        }
    }
}

// The scan epoch rejects stale selections globally. An established port has
// a narrower lifetime: remember explicit removal even if an identical endpoint
// is already present by the next drain. The notification thread never calls
// native APIs under this lock. Dead entries are pruned on the next open.
#[derive(Default)]
struct Active(Mutex<HashMap<Source, Weak<AtomicBool>>>);

impl Active {
    fn watch(&self, source: &Source) -> Result<Arc<AtomicBool>, String> {
        let mut sources = self.0.lock().map_err(|_| OBSERVER_STOPPED)?;
        sources.retain(|_, state| state.strong_count() > 0);
        if let Some(state) = sources.get(source).and_then(Weak::upgrade)
            && !state.load(Ordering::Acquire)
        {
            return Ok(state);
        }
        let lost = Arc::new(AtomicBool::new(false));
        sources.insert(source.clone(), Arc::downgrade(&lost));
        Ok(lost)
    }

    fn notify(&self, notification: &Notification) -> Result<(), ()> {
        let object = match notification {
            Notification::ObjectRemoved(info) => Some(&info.child),
            // A name notification requests revalidation on the input worker.
            // Only a changed approved label, not a manual port, loses consent.
            Notification::PropertyChanged(info)
                if matches!(info.property_name.as_str(), "offline" | "uniqueID") =>
            {
                Some(&info.object)
            }
            // The binding exposes a driver device but no endpoint-to-device
            // association. Fail closed if loss cannot be attributed safely.
            Notification::IoError(_) => None,
            _ => return Ok(()),
        };
        let sources = self.0.lock().map_err(|_| ())?;
        for (source, state) in sources.iter() {
            if object.is_none_or(
                |object| matches!(object, AnyObject::Source(changed) if source == changed),
            ) && let Some(lost) = state.upgrade()
            {
                lost.store(true, Ordering::Release);
            }
        }
        Ok(())
    }
}

struct Monitor {
    active: Arc<Active>,
    epoch: Arc<AtomicU64>,
    scanner: Mutex<Option<MidiInput>>,
}

static MONITOR: Mutex<Option<Arc<Monitor>>> = Mutex::new(None);

fn advance(epoch: &AtomicU64) {
    let mut current = epoch.load(Ordering::Acquire);
    while current != 0 {
        match epoch.compare_exchange_weak(
            current,
            current.wrapping_add(1),
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

fn affects_input(notification: &Notification) -> bool {
    match notification {
        Notification::SetupChanged
        | Notification::ObjectAdded(_)
        | Notification::ObjectRemoved(_)
        | Notification::SerialPortOwnerChanged
        | Notification::IoError(_) => true,
        Notification::PropertyChanged(info) => {
            matches!(
                info.property_name.as_str(),
                "offline" | "uniqueID" | "name" | "displayName"
            )
        }
        Notification::ThruConnectionsChanged => false,
    }
}

fn monitor() -> Result<Arc<Monitor>, String> {
    let mut slot = MONITOR
        .lock()
        .map_err(|_| "CoreMIDI input monitor is unavailable.")?;
    if let Some(monitor) = slot.as_ref()
        && monitor.epoch.load(Ordering::Acquire) != 0
    {
        return Ok(monitor.clone());
    }

    let epoch = Arc::new(AtomicU64::new(1));
    let thread_epoch = epoch.clone();
    let active = Arc::new(Active::default());
    let watches = active.clone();
    let (running, ready) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("blue-midi-notifications".into())
        .spawn(move || {
            let callback_epoch = thread_epoch.clone();
            let client = Client::new_with_notifications(
                "Blue MIDI Notifications",
                NotifyCallback::by_reference(move |notification| {
                    if affects_input(notification) {
                        if watches.notify(notification).is_err() {
                            callback_epoch.store(0, Ordering::Release);
                        }
                        advance(&callback_epoch);
                    }
                }),
            );
            let _client = match client {
                Ok(client) => client,
                Err(code) => {
                    let _ = running.send(Err(status("start input notifications", code)));
                    return;
                }
            };
            // SAFETY: This immutable CoreFoundation mode is valid for the
            // lifetime of the process. Run it on the thread that owns the
            // notification client, as required by MIDIClientCreateWithBlock.
            let mode = unsafe { kCFRunLoopDefaultMode };
            let running_mode = CFRunLoop::run_in_mode(mode, Duration::from_millis(1), false);
            if matches!(
                running_mode,
                CFRunLoopRunResult::Finished | CFRunLoopRunResult::Stopped
            ) {
                thread_epoch.store(0, Ordering::Release);
                let _ = running.send(Err(OBSERVER_STOPPED.into()));
                return;
            }
            if running.send(Ok(())).is_ok() {
                CFRunLoop::run_current();
            }
            thread_epoch.store(0, Ordering::Release);
        })
        .map_err(|error| format!("Cannot start the MIDI notification worker: {error}"))?;
    ready
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| OBSERVER_STOPPED.to_owned())??;
    let monitor = Arc::new(Monitor {
        active,
        epoch,
        scanner: Mutex::new(None),
    });
    *slot = Some(monitor.clone());
    Ok(monitor)
}

impl Monitor {
    fn scan_with<T>(
        &self,
        read: impl FnOnce(&MidiInput) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut scanner = self
            .scanner
            .lock()
            .map_err(|_| "CoreMIDI input scanner is unavailable.")?;
        // coremidi keeps clients alive for the process lifetime. Reuse the
        // enumeration client across scans and never create clients in drain.
        let input = match scanner.as_mut() {
            Some(input) => input,
            None => scanner.insert(new_input("Blue MIDI Discovery")?),
        };
        read(input)
    }
}

pub(super) fn discover() -> Result<Vec<Device>, String> {
    let monitor = monitor()?;
    let stamp = Stamp::new(&monitor.epoch)?;
    let devices = monitor.scan_with(|input| {
        let ports = ports(input)?;
        let mut native = native_sources()?;
        if native.len() != ports.len() {
            return Err(INCOMPLETE.into());
        }

        let mut devices = Vec::new();
        for port in ports {
            let id = port.id();
            let source = native.remove(&id).ok_or(AMBIGUOUS.to_owned())?;
            if offline(&source)? {
                continue;
            }
            let name = input.port_name(&port).map_err(|_| INCOMPLETE.to_owned())?;
            devices.push(Device {
                id,
                name: display_name(name),
                selection: Selection {
                    source,
                    stamp: stamp.clone(),
                },
            });
        }
        Ok(devices)
    })?;
    stamp.check()?;
    Ok(devices)
}

fn native_sources() -> Result<HashMap<String, Source>, String> {
    let count = Sources::count();
    if count > MAX_PORTS {
        return Err("Too many MIDI inputs to enumerate.".into());
    }
    let mut sources = HashMap::with_capacity(count);
    for index in 0..count {
        let source = Source::from_index(index).ok_or(INCOMPLETE.to_owned())?;
        let id: i32 = source
            .get_property(&Properties::unique_id())
            .map_err(|code| status("read input identity", code))?;
        if id == 0 || sources.insert((id as u32).to_string(), source).is_some() {
            return Err(AMBIGUOUS.into());
        }
    }
    if Sources::count() != count {
        return Err(INCOMPLETE.into());
    }
    Ok(sources)
}

fn offline(source: &Source) -> Result<bool, String> {
    match source.get_property(&Properties::offline()) {
        Ok(offline) => Ok(offline),
        Err(UNKNOWN_PROPERTY) => Ok(false),
        Err(code) => Err(status("read input availability", code)),
    }
}

fn new_input(name: &str) -> Result<MidiInput, String> {
    // midir collapses OSStatus into InitError. Querying the notification
    // client and source properties separately preserves their diagnostics.
    MidiInput::new(name).map_err(|_| "Could not initialize CoreMIDI input.".into())
}

fn status(action: &str, code: i32) -> String {
    if code == NOT_PERMITTED {
        "CoreMIDI access denied. Allow MIDI input before scanning again.".into()
    } else {
        format!("CoreMIDI could not {action} (OSStatus {code}).")
    }
}

impl Device {
    fn verify(&self) -> Result<(), String> {
        self.selection.stamp.check()?;
        let sources = native_sources()?;
        match sources.get(&self.id) {
            Some(source) if source == &self.selection.source && !offline(source)? => {
                self.selection.stamp.check()
            }
            _ => Err(SOURCE_CHANGED.into()),
        }
    }
}

/// One opt-in connection owns its queue and retires it before port teardown.
pub struct Connection {
    worker: worker::Worker,
    lost: Arc<AtomicBool>,
    failed: bool,
    remembered: bool,
    device: Device,
    checked_at: Instant,
}

impl Connection {
    /// The embedding executable must call `run_input_worker` before normal
    /// startup. One private child owns each input port until this object drops.
    pub fn open(device: &Device) -> Result<Self, String> {
        Self::open_checked(device, None)
    }

    /// Restore only an explicitly remembered, named port. Recheck its label
    /// in the child which owns the actual native connection.
    pub fn open_remembered(device: &Device) -> Result<Self, String> {
        if device.name.trim().is_empty() || device.name.eq_ignore_ascii_case("MIDI Input") {
            return Err(SOURCE_CHANGED.into());
        }
        Self::open_checked(device, Some(&device.name))
    }

    fn open_checked(device: &Device, expected: Option<&str>) -> Result<Self, String> {
        device.verify()?;
        if !cfg!(target_arch = "aarch64") {
            return Err("This MIDI input backend requires Apple Silicon.".into());
        }
        let connection = Self {
            lost: monitor()?.active.watch(&device.selection.source)?,
            worker: worker::Worker::start(device, expected)?,
            failed: false,
            remembered: expected.is_some(),
            device: device.clone(),
            checked_at: Instant::now(),
        };
        device.verify()?;
        connection.check_label()?;
        Ok(connection)
    }

    fn check_label(&self) -> Result<(), String> {
        // midir 0.11.2 reads the CoreMIDI display name for port_name. Use
        // the original endpoint here, without creating another MIDI client.
        if self.remembered
            && !self
                .device
                .selection
                .source
                .display_name()
                .is_some_and(|name| worker::unchanged(self.device.name.as_bytes(), &name))
        {
            return Err(
                "MIDI input name changed or became unavailable. Check MIDI Settings and rescan."
                    .into(),
            );
        }
        Ok(())
    }

    fn check_active(&mut self) -> Result<(), String> {
        let selection = &mut self.device.selection;
        let now = selection.stamp.epoch.load(Ordering::Acquire);
        if now == 0 {
            return Err(OBSERVER_STOPPED.into());
        }
        if self.lost.load(Ordering::Acquire) {
            return Err(SOURCE_CHANGED.into());
        }
        if now != selection.stamp.scanned_at || self.checked_at.elapsed() >= CHECK_INTERVAL {
            let id = self.device.id.parse().map_err(|_| SOURCE_CHANGED)?;
            if Source::from_unique_id(id).as_ref() != Some(&selection.source)
                || offline(&selection.source)?
            {
                return Err(SOURCE_CHANGED.into());
            }
            self.check_label()?;
            self.device.selection.stamp.scanned_at = now;
            self.checked_at = Instant::now();
        }
        Ok(())
    }

    /// Fence pending packets when the application changes the destination.
    /// Generations must increase on each transition. Repeating one is a no-op.
    pub fn set_generation(&mut self, generation: u64) -> Result<(), String> {
        if self.failed {
            return Err(SOURCE_CHANGED.into());
        }
        let result = self
            .check_active()
            .and_then(|_| self.worker.set_generation(generation));
        self.failed = result.is_err();
        result
    }

    /// Replace `out` with the pending channel messages and padded system
    /// resets. A failed read discards the batch and permanently retires input.
    pub fn drain(&mut self, out: &mut Vec<[u8; 3]>) -> Result<(), String> {
        let result = (|| {
            if self.failed {
                return Err(SOURCE_CHANGED.into());
            }
            self.check_active()?;
            self.worker.drain(out)?;
            self.check_active()
        })();
        if result.is_err() {
            // The session releases its voice guards before dropping the worker.
            self.failed = true;
            out.clear();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "aarch64")]
    use coremidi::PacketBuffer;

    #[test]
    fn permission_denial_is_distinct_from_an_incomplete_scan() {
        assert!(status("read input identity", NOT_PERMITTED).contains("access denied"));
        assert!(!status("read input identity", UNKNOWN_PROPERTY).contains("access denied"));
    }

    #[test]
    fn topology_change_fences_all_handles_from_an_earlier_scan() {
        let epoch = Arc::new(AtomicU64::new(1));
        let old = Stamp::new(&epoch).unwrap();
        advance(&epoch);
        advance(&epoch);
        let replacement = Stamp::new(&epoch).unwrap();
        assert!(old.check().is_err());
        assert!(replacement.check().is_ok());
        epoch.store(0, Ordering::Release);
        advance(&epoch);
        assert!(replacement.check().is_err());
        assert!(Stamp::new(&epoch).is_err());
    }

    #[test]
    #[cfg(target_arch = "aarch64")]
    #[ignore = "requires the macOS MIDI service and creates a temporary virtual source"]
    fn virtual_source_messages_and_same_id_replug() {
        fn wait_until(mut condition: impl FnMut() -> bool) {
            let end = Instant::now() + Duration::from_secs(3);
            while !condition() {
                assert!(Instant::now() < end, "timed out awaiting virtual MIDI");
                thread::sleep(Duration::from_millis(5));
            }
        }

        let monitor = monitor().unwrap();
        let epoch = Stamp::new(&monitor.epoch).unwrap();
        let client = Client::new("Blue MIDI Virtual Test").unwrap();
        let name = format!("Blue Test MIDI {}", std::process::id());
        let source = client.virtual_source(&name).unwrap();
        let id = source.unique_id().unwrap();
        wait_until(|| epoch.check().is_err());

        let mut opened = None;
        wait_until(|| {
            opened = discover()
                .ok()
                .and_then(|devices| {
                    devices
                        .into_iter()
                        .find(|device| device.id == id.to_string())
                })
                .and_then(|device| {
                    Connection::open(&device)
                        .ok()
                        .map(|connection| (device, connection))
                });
            opened.is_some()
        });
        let (old, mut connection) = opened.unwrap();

        // CoreMIDI may group several complete messages in one packet.
        let messages = [0x92, 60, 100, 0x82, 60, 1, 0xb2, 123, 0, 0xff];
        let packet = PacketBuffer::new(0, &messages);
        source.received(&*packet).unwrap();
        let mut received = Vec::new();
        let mut output = Vec::new();
        wait_until(|| {
            connection.drain(&mut output).unwrap();
            received.extend_from_slice(&output);
            received.len() >= 4
        });
        assert_eq!(
            received,
            [[0x92, 60, 100], [0x82, 60, 1], [0xb2, 123, 0], [0xff, 0, 0]]
        );

        // Starting a different input must not revoke an established port.
        let second = client.virtual_source(&format!("{name} second")).unwrap();
        let second_id = second.unique_id().unwrap().to_string();
        let mut second_connection = None;
        wait_until(|| {
            second_connection = discover()
                .ok()
                .and_then(|devices| devices.into_iter().find(|device| device.id == second_id))
                .and_then(|device| Connection::open_remembered(&device).ok());
            second_connection.is_some()
        });
        let mut second_connection = second_connection.unwrap();

        // Queue input for the old destination before advancing the route.
        source.received(&*packet).unwrap();
        connection.set_generation(1).unwrap();
        let fresh = PacketBuffer::new(0, &[0x90, 65, 90]);
        wait_until(|| {
            source.received(&*fresh).unwrap();
            connection.drain(&mut output).unwrap();
            assert!(output.iter().all(|message| *message == [0x90, 65, 90]));
            !output.is_empty()
        });

        drop(source);
        let replacement = client.virtual_source(&name).unwrap();
        replacement
            .set_property(&Properties::unique_id(), id as i32)
            .unwrap();
        wait_until(|| connection.drain(&mut output).is_err());
        assert!(output.is_empty());
        assert!(Connection::open(&old).is_err());
        second.received(&*fresh).unwrap();
        wait_until(|| {
            second_connection.drain(&mut output).unwrap();
            !output.is_empty()
        });
        assert_eq!(output, [[0x90, 65, 90]]);
        let replacement = discover()
            .unwrap()
            .into_iter()
            .find(|device| device.id == old.id);
        assert!(connection.failed);
        assert!(connection.drain(&mut output).is_err());
        drop(connection);
        let mut next = Connection::open(&replacement.unwrap()).unwrap();
        // The endpoint ID is still present, but its remembered name no
        // longer matches. Retire this input even if no new packets arrive.
        second
            .set_property(&Properties::name(), format!("{name} renamed"))
            .unwrap();
        wait_until(|| second_connection.drain(&mut output).is_err());
        assert!(output.is_empty());
        second.received(&*fresh).unwrap();
        assert!(second_connection.drain(&mut output).is_err());
        assert!(output.is_empty());
        next.drain(&mut output).unwrap();
        next.worker.stop_for_test();
        assert!(next.drain(&mut output).is_err());
        assert!(output.is_empty());
    }
}
