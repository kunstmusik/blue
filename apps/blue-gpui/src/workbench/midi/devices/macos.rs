//! The legacy CoreMIDI C callback receives complete MIDI 1.0 packets. The
//! installed SDK declares these structures with four-byte packing, and
//! MIDIPacketNext aligns the next packet to four bytes only on ARM.
use super::{
    Adapter, MAX_PENDING,
    message::{self, Message},
};
use std::{
    ffi::{CStr, c_char, c_void},
    panic::catch_unwind,
    ptr::{self, NonNull},
    slice,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

type CFStringRef = *const c_void;
type Notify = unsafe extern "C" fn(*const c_void, *mut c_void);
type Receive = unsafe extern "C" fn(*const u8, *mut c_void, *mut c_void);

#[link(name = "CoreMIDI", kind = "framework")]
unsafe extern "C" {
    static kMIDIPropertyUniqueID: CFStringRef;
    static kMIDIPropertyDisplayName: CFStringRef;
    static kMIDIPropertyOffline: CFStringRef;
    fn MIDIClientCreate(
        name: CFStringRef,
        notify: Option<Notify>,
        context: *mut c_void,
        client: *mut u32,
    ) -> i32;
    fn MIDIGetNumberOfSources() -> usize;
    fn MIDIGetSource(index: usize) -> u32;
    fn MIDIObjectGetIntegerProperty(source: u32, property: CFStringRef, result: *mut i32) -> i32;
    fn MIDIObjectGetStringProperty(
        source: u32,
        property: CFStringRef,
        result: *mut CFStringRef,
    ) -> i32;
    fn MIDIInputPortCreate(
        client: u32,
        name: CFStringRef,
        receive: Receive,
        context: *mut c_void,
        port: *mut u32,
    ) -> i32;
    fn MIDIPortConnectSource(port: u32, source: u32, context: *mut c_void) -> i32;
    fn MIDIPortDisconnectSource(port: u32, source: u32) -> i32;
    fn MIDIPortDispose(port: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        text: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(text: CFStringRef, buffer: *mut c_char, size: isize, encoding: u32)
    -> u8;
    fn CFRelease(value: *const c_void);
}

const UTF8: u32 = 0x0800_0100;
const MAX_SOURCES: usize = 4096;
const MAX_PACKETS: u32 = 512;
const MAX_PACKET_BYTES: usize = 4096;
const SOURCE_CHECK: Duration = Duration::from_millis(100);

// Apple discourages disposing the application's last client: a subsequent
// MIDIClientCreate in this process can then fail. Only the inert client
// survives for the process lifetime. Every opt-in owns and disposes its port.
static CLIENT: Mutex<Option<u32>> = Mutex::new(None);

struct StringRef(NonNull<c_void>);

impl StringRef {
    fn new(value: &CStr) -> Result<Self, String> {
        // SAFETY: The NUL-terminated string lives throughout the call. A null
        // allocator selects the default Core Foundation allocator.
        let string = unsafe { CFStringCreateWithCString(ptr::null(), value.as_ptr(), UTF8) };
        NonNull::new(string.cast_mut())
            .map(Self)
            .ok_or("Could not create the CoreMIDI client name.".into())
    }
}

impl Drop for StringRef {
    fn drop(&mut self) {
        // SAFETY: Both CFStringCreate and the MIDI property out parameter
        // give the caller one owning reference, released exactly here.
        unsafe { CFRelease(self.0.as_ptr()) };
    }
}

fn client() -> Result<u32, String> {
    let mut slot = CLIENT
        .lock()
        .map_err(|_| "CoreMIDI client state is unavailable.")?;
    if let Some(id) = *slot {
        return Ok(id);
    }
    let name = StringRef::new(c"Blue")?;
    let mut id = 0;
    // SAFETY: The CFString and output pointer are valid for the call. Passing
    // no notification callback requires no owner run loop or callback storage.
    status("create client", unsafe {
        MIDIClientCreate(name.0.as_ptr(), None, ptr::null_mut(), &mut id)
    })?;
    if id == 0 {
        return Err("CoreMIDI returned an invalid client.".into());
    }
    *slot = Some(id);
    Ok(id)
}

pub(super) fn discover() -> Result<Vec<Device>, String> {
    client()?;
    let mut devices = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for endpoint in sources()? {
        if let Some(id) = connected_id(endpoint)? {
            if !ids.insert(id) {
                return Err(
                    "Duplicate MIDI input identity. Reconnect the devices and scan again.".into(),
                );
            }
            devices.push(Device {
                id,
                name: display_name(endpoint).unwrap_or_else(|| "MIDI input".into()),
                endpoint,
            });
        }
    }
    devices.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
    Ok(devices)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) struct Device {
    id: i32,
    pub name: String,
    endpoint: u32,
}

impl Device {
    #[cfg(test)]
    pub(super) fn simulated() -> Self {
        Self {
            id: 1,
            name: "Piano".into(),
            endpoint: 0,
        }
    }

    pub(super) fn preference_id(&self) -> u32 {
        self.id as u32
    }
}

fn sources() -> Result<impl Iterator<Item = u32>, String> {
    // SAFETY: The CoreMIDI client is initialized before enumeration. The list
    // may change concurrently; CoreMIDI returns zero for an unavailable index.
    let count = unsafe { MIDIGetNumberOfSources() };
    if count > MAX_SOURCES {
        return Err("Too many CoreMIDI input sources to enumerate.".into());
    }
    Ok((0..count).filter_map(|index| {
        // SAFETY: CoreMIDI accepts a source index and returns an opaque ID.
        let endpoint = unsafe { MIDIGetSource(index) };
        (endpoint != 0).then_some(endpoint)
    }))
}

// MIDIServices.h OSStatus values. Missing optional Offline differs from
// a source disappearing during enumeration or a failed access check.
const UNKNOWN_ENDPOINT: i32 = -10834;
const UNKNOWN_PROPERTY: i32 = -10835;
const OBJECT_NOT_FOUND: i32 = -10842;
const NOT_PERMITTED: i32 = -10844;

fn connected_id(endpoint: u32) -> Result<Option<i32>, String> {
    let mut id = 0;
    let mut offline = 0;
    // SAFETY: The property keys are framework-owned constants and the out
    // values are valid i32 locations. Stale endpoint IDs yield error status.
    unsafe {
        let result = MIDIObjectGetIntegerProperty(endpoint, kMIDIPropertyUniqueID, &mut id);
        if matches!(result, UNKNOWN_ENDPOINT | OBJECT_NOT_FOUND) {
            return Ok(None);
        }
        status("read input identity", result)?;
        let result = MIDIObjectGetIntegerProperty(endpoint, kMIDIPropertyOffline, &mut offline);
        if matches!(result, UNKNOWN_ENDPOINT | OBJECT_NOT_FOUND) {
            return Ok(None);
        }
        if result != UNKNOWN_PROPERTY {
            status("read input availability", result)?;
        }
    }
    Ok((id != 0 && offline == 0).then_some(id))
}

fn display_name(endpoint: u32) -> Option<String> {
    let mut raw = ptr::null();
    // SAFETY: The framework initializes the CFString out parameter on success.
    if unsafe { MIDIObjectGetStringProperty(endpoint, kMIDIPropertyDisplayName, &mut raw) } != 0 {
        return None;
    }
    let name = StringRef(NonNull::new(raw.cast_mut())?);
    let mut buffer = [0 as c_char; 1024];
    // SAFETY: Both the CFString and fixed output buffer are valid, and the
    // length passed exactly fits the buffer. CFStringGetCString terminates it.
    if unsafe {
        CFStringGetCString(
            name.0.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as isize,
            UTF8,
        )
    } == 0
    {
        return None;
    }
    // SAFETY: Core Foundation returned success and wrote a C string above.
    let name = unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_str()
        .ok()?
        .trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub(super) struct Connection {
    device: Device,
    port: u32,
    inbox: Registration,
    checked_at: Instant,
    connected: bool,
}

impl Connection {
    pub(super) fn open(device: &Device, automatic: bool) -> Result<Self, String> {
        let client = client()?;
        verify_open(device, automatic)?;
        let inbox = Registration::claim()?;
        let name = StringRef::new(c"Blue Physical Input")?;
        let mut port = 0;
        // SAFETY: The callback carries an opaque generation value that is
        // never dereferenced. The static slot rejects all retired generations.
        status("create input port", unsafe {
            MIDIInputPortCreate(
                client,
                name.0.as_ptr(),
                receive,
                ptr::without_provenance_mut(inbox.generation),
                &mut port,
            )
        })?;
        if port == 0 {
            return Err("CoreMIDI returned an invalid input port.".into());
        }
        let mut this = Self {
            device: device.clone(),
            port,
            inbox,
            checked_at: Instant::now(),
            connected: false,
        };
        // SAFETY: The port is owned here and the selected source was verified.
        // Only one source can feed this port, so no source refcon is needed.
        status("connect source", unsafe {
            MIDIPortConnectSource(port, device.endpoint, ptr::null_mut())
        })?;
        this.connected = true;
        verify_open(device, automatic)?;
        Ok(this)
    }
}

impl Adapter for Connection {
    fn drain(&mut self, messages: &mut Vec<Message>) -> Result<(), String> {
        if self.checked_at.elapsed() >= SOURCE_CHECK {
            verify(&self.device)?;
            self.checked_at = Instant::now();
        }
        self.inbox.drain(messages)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.inbox.retire();
        // SAFETY: This object owns the port. Retirement makes even a late
        // callback a harmless no-op, including if either OS call fails.
        unsafe {
            if self.connected {
                MIDIPortDisconnectSource(self.port, self.device.endpoint);
            }
            MIDIPortDispose(self.port);
        }
    }
}

fn verify_open(device: &Device, automatic: bool) -> Result<(), String> {
    if !automatic {
        return verify(device);
    }
    // A durable preference does not authorize a replacement endpoint.
    // discover rejects duplicate live IDs and filters offline sources.
    if still_selected(device, &discover()?) {
        Ok(())
    } else {
        Err("MIDI input changed. Scan again to reconnect.".into())
    }
}

fn still_selected(device: &Device, live: &[Device]) -> bool {
    crate::settings::MidiPreferences::startup_label(&device.name)
        && live.contains(device)
        && live.iter().filter(|source| source.id == device.id).count() == 1
}

#[test]
fn remembered_endpoint_must_still_be_unique_and_named_at_open() {
    let device = Device::simulated();
    assert!(still_selected(&device, std::slice::from_ref(&device)));
    let mut other = device.clone();
    other.name = "Renamed".into();
    assert!(!still_selected(&device, &[other.clone()]));
    other = device.clone();
    other.endpoint += 1;
    assert!(!still_selected(&device, &[other.clone()]));
    assert!(!still_selected(&device, &[other, device.clone()]));
}

fn verify(device: &Device) -> Result<(), String> {
    if sources()?.any(|endpoint| endpoint == device.endpoint)
        && connected_id(device.endpoint)? == Some(device.id)
    {
        Ok(())
    } else {
        Err(format!(
            "MIDI input {} disconnected. Scan again to reconnect.",
            device.name
        ))
    }
}

fn status(action: &str, result: i32) -> Result<(), String> {
    if result == NOT_PERMITTED {
        Err("CoreMIDI access denied. Allow MIDI input before scanning again.".into())
    } else if result == 0 {
        Ok(())
    } else {
        Err(format!("CoreMIDI could not {action} (OSStatus {result})."))
    }
}

const SLOT_COUNT: usize = 8;
static NEXT_GENERATION: AtomicUsize = AtomicUsize::new(1);
static SLOTS: [Slot; SLOT_COUNT] = [const { Slot::new() }; SLOT_COUNT];

struct Slot {
    active: AtomicUsize,
    missed: AtomicUsize,
    notes: Mutex<Vec<Message>>,
}

impl Slot {
    const fn new() -> Self {
        Self {
            active: AtomicUsize::new(0),
            missed: AtomicUsize::new(0),
            notes: Mutex::new(Vec::new()),
        }
    }
}

struct Registration {
    generation: usize,
}

impl Registration {
    fn claim() -> Result<Self, String> {
        for _ in 0..SLOT_COUNT {
            let generation = NEXT_GENERATION
                .try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
                    next.checked_add(1)
                })
                .map_err(|_| "CoreMIDI input generations are exhausted.")?;
            let slot = &SLOTS[generation % SLOT_COUNT];
            if slot
                .active
                .compare_exchange(0, generation, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let registration = Self { generation };
                let mut notes = slot
                    .notes
                    .lock()
                    .map_err(|_| "MIDI input queue is unavailable.")?;
                *notes = Vec::with_capacity(MAX_PENDING);
                return Ok(registration);
            }
        }
        Err("Another MIDI input connection is still closing. Try again.".into())
    }

    fn drain(&self, output: &mut Vec<Message>) -> Result<(), String> {
        let slot = &SLOTS[self.generation % SLOT_COUNT];
        {
            let mut notes = slot
                .notes
                .lock()
                .map_err(|_| "MIDI input queue is unavailable.")?;
            std::mem::swap(&mut *notes, output);
        }
        if slot.missed.load(Ordering::Acquire) == self.generation {
            return Err(
                "MIDI input messages were lost. Input was stopped to release held notes.".into(),
            );
        }
        Ok(())
    }

    fn retire(&mut self) {
        if self.generation == 0 {
            return;
        }
        let slot = &SLOTS[self.generation % SLOT_COUNT];
        let mut notes = slot
            .notes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        notes.clear();
        slot.active.store(0, Ordering::Release);
        self.generation = 0;
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.retire();
    }
}

/// The framework owns `packets` throughout this call. No callback ever
/// dereferences its context pointer. Interrupt the connection on lost input
/// instead of risking a discarded note-off and an indefinitely sounding note.
unsafe extern "C" fn receive(packets: *const u8, context: *mut c_void, _: *mut c_void) {
    let generation = context.addr();
    let slot = &SLOTS[generation % SLOT_COUNT];
    if generation == 0 || slot.active.load(Ordering::Acquire) != generation {
        return;
    }
    let accepted = catch_unwind(|| {
        let mut notes = None;
        // SAFETY: CoreMIDI passes a valid MIDIPacketList for the call duration.
        unsafe {
            read_packets(packets, |note| {
                if notes.is_none() {
                    let Ok(guard) = slot.notes.try_lock() else {
                        return false;
                    };
                    if slot.active.load(Ordering::Acquire) != generation {
                        return true;
                    }
                    notes = Some(guard);
                }
                let Some(output) = notes.as_mut() else {
                    return false;
                };
                if output.len() >= MAX_PENDING {
                    return false;
                }
                output.push(note);
                true
            })
        }
    });
    if !matches!(accepted, Ok(true)) {
        slot.missed.fetch_max(generation, Ordering::Release);
    }
}

unsafe fn read_packets(list: *const u8, mut emit: impl FnMut(Message) -> bool) -> bool {
    if list.is_null() {
        return false;
    }
    // SAFETY: The list starts with its u32 count and a variable packet array
    // at byte 4. Each packet's length follows the 8-byte timestamp. The OS
    // guarantees that each declared packet and its payload fit the list.
    unsafe {
        let count = list.cast::<u32>().read_unaligned();
        if count > MAX_PACKETS {
            return false;
        }
        let mut packet = list.add(4);
        for index in 0..count {
            let length = usize::from(packet.add(8).cast::<u16>().read_unaligned());
            let data = packet.add(10);
            let bytes = slice::from_raw_parts(data, length);
            if length > MAX_PACKET_BYTES
                && bytes
                    .first()
                    .is_some_and(|byte| *byte >= 0x80 && *byte != 0xf0)
            {
                return false;
            }
            if !message::parse(bytes, &mut emit) {
                return false;
            }
            if index + 1 < count {
                packet = data.add(length);
                if cfg!(target_arch = "aarch64") {
                    packet = packet.map_addr(|address| address.next_multiple_of(4));
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{MAX_PENDING, Message, Registration, receive};
    use std::ptr;

    #[test]
    fn permission_failure_is_not_an_empty_device_list() {
        assert!(
            super::status("read input identity", super::NOT_PERMITTED)
                .unwrap_err()
                .contains("access denied")
        );
    }

    #[test]
    fn callback_reads_packed_packets_and_ignores_retired_refcons() {
        // Align the first packet by four bytes and give each payload the
        // SDK's architecture-specific packet stride.
        let mut bytes = 2_u32.to_ne_bytes().to_vec();
        for data in [[0x91, 60, 64], [0x81, 60, 0]] {
            bytes.extend_from_slice(&0_u64.to_ne_bytes());
            bytes.extend_from_slice(&3_u16.to_ne_bytes());
            bytes.extend_from_slice(&data);
            if cfg!(target_arch = "aarch64") {
                bytes.resize(bytes.len().next_multiple_of(4), 0);
            }
        }
        let mut registration = Registration::claim().unwrap();
        let id = registration.generation;
        // SAFETY: The bytes were encoded in MIDIPacketList layout above and
        // remain allocated throughout the callback. The context is opaque.
        unsafe {
            receive(
                bytes.as_ptr(),
                ptr::without_provenance_mut(id),
                ptr::null_mut(),
            )
        };
        let mut notes = Vec::with_capacity(MAX_PENDING);
        registration.drain(&mut notes).unwrap();
        assert_eq!(
            notes,
            [
                Message::NoteOn {
                    channel: 2,
                    key: 60,
                    velocity: 64,
                },
                Message::NoteOff {
                    channel: 2,
                    key: 60,
                },
            ]
        );
        let slot = &super::SLOTS[id % super::SLOT_COUNT];
        let mut clock = 1_u32.to_ne_bytes().to_vec();
        clock.extend_from_slice(&0_u64.to_ne_bytes());
        clock.extend_from_slice(&1_u16.to_ne_bytes());
        clock.push(0xf8);
        let lock = slot.notes.lock().unwrap();
        // SAFETY: Both buffers encode a complete packet list as above.
        unsafe {
            receive(
                clock.as_ptr(),
                ptr::without_provenance_mut(id),
                ptr::null_mut(),
            );
            assert_ne!(slot.missed.load(super::Ordering::Acquire), id);
            receive(
                bytes.as_ptr(),
                ptr::without_provenance_mut(id),
                ptr::null_mut(),
            );
            assert_eq!(slot.missed.load(super::Ordering::Acquire), id);
        }
        drop(lock);
        registration.retire();

        // SAFETY: retire cleared the active generation and claim never reuses
        // an ID. receive rejects this retired ID before reading the null packet
        // pointer and uses only the address of the context as an integer.
        unsafe {
            receive(
                ptr::null(),
                ptr::without_provenance_mut(id),
                ptr::null_mut(),
            )
        };
        let mut replacement = Registration::claim().unwrap();
        assert_ne!(replacement.generation, id);
        notes.clear();
        replacement.drain(&mut notes).unwrap();
        assert!(notes.is_empty());
        replacement.retire();
    }
}
