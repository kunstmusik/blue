//! ALSA and WinMM expose no reliable loss notification through midir. Recheck
//! on the application input worker, even during silence. ALSA addresses can
//! be reused. A replacement with the same ID and label between checks, silent
//! unsubscribe, and overruns inside a driver or midir may be undetectable.
use super::{
    AMBIGUOUS, Device, INCOMPLETE, display_name, inbox,
    poll::{self, SOURCE_CHANGED},
    ports,
};
use midir::{ConnectErrorKind, Ignore, MidiInput, MidiInputConnection, MidiInputPort};
use std::{
    collections::HashSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::Ordering,
    time::Instant,
};

fn new_input() -> Result<MidiInput, String> {
    MidiInput::new("Blue MIDI Input").map_err(|_| {
        "Cannot access MIDI input. Check the MIDI service and device permissions.".into()
    })
}

fn label(input: &MidiInput, port: &MidiInputPort) -> Result<String, String> {
    input
        .port_name(port)
        .map(display_name)
        .map_err(|_| INCOMPLETE.into())
}

pub(super) fn discover() -> Result<Vec<Device>, String> {
    catch_unwind(|| {
        let input = new_input()?;
        let mut ids = HashSet::new();
        ports(&input)?
            .into_iter()
            .map(|port| {
                let id = port.id();
                if id.trim().is_empty() || !ids.insert(id.clone()) {
                    return Err(AMBIGUOUS.into());
                }
                Ok(Device {
                    id,
                    name: label(&input, &port)?,
                })
            })
            .collect()
    })
    .map_err(|_| INCOMPLETE)?
}

fn resolve(
    input: &MidiInput,
    device: &Device,
    ports: Vec<MidiInputPort>,
) -> Result<MidiInputPort, String> {
    poll::select(
        &device.id,
        &device.name,
        ports.into_iter().map(|port| (port.id(), port)),
        |port| label(input, port),
    )
}

fn verify(scanner: &MidiInput, device: &Device, opening: bool) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| {
        // WinMM can omit an inaccessible *other* interface. Require a complete
        // inventory for opening, then require the selected identity to remain
        // visible and unique without depending on the total count.
        let candidates = if opening {
            ports(scanner)?
        } else {
            scanner.ports()
        };
        resolve(scanner, device, candidates).map(drop)
    }))
    .map_err(|_| INCOMPLETE)?
}

/// One application worker owns this subscription. Field drop order retires
/// its queue before the native port closes (which can block).
pub struct Connection {
    inbox: inbox::Inbox,
    _subscription: MidiInputConnection<inbox::Producer>,
    scanner: MidiInput,
    device: Device,
    checked_at: Instant,
}

impl Connection {
    pub fn open(device: &Device) -> Result<Self, String> {
        // The ALSA backend can panic during initialization (e.g. queue
        // exhaustion). Report the failed open to the owner of this input.
        catch_unwind(|| Self::open_checked(device))
            .map_err(|_| "MIDI input initialization failed. Check the device and scan again.")?
    }

    pub fn open_remembered(device: &Device) -> Result<Self, String> {
        if device.name.trim().is_empty() || device.name.eq_ignore_ascii_case("MIDI Input") {
            return Err(SOURCE_CHANGED.into());
        }
        Self::open(device)
    }

    fn open_checked(device: &Device) -> Result<Self, String> {
        let mut input = new_input()?;
        input.ignore(Ignore::All);
        let scanner = new_input()?;
        let port = resolve(&input, device, ports(&input)?)?;
        let (inbox, producer) = inbox::channel();
        let subscription = input.connect(
            &port,
            "Blue Physical Input",
            |_, bytes, producer| producer.receive(bytes),
            producer,
        ).map_err(|error| match error.kind() {
            ConnectErrorKind::InvalidPort => SOURCE_CHANGED,
            ConnectErrorKind::Other(_) => "Could not open MIDI input. Check permissions and whether another app is using it.",
        })?;
        let connection = Self {
            inbox,
            _subscription: subscription,
            scanner,
            device: device.clone(),
            checked_at: Instant::now(),
        };
        verify(&connection.scanner, device, true)?;
        Ok(connection)
    }

    /// Use a higher generation for every new route, even after panic.
    pub fn set_generation(&mut self, generation: u64) -> Result<(), String> {
        self.inbox.check()?;
        if generation < self.inbox.generation().load(Ordering::Acquire) {
            self.inbox.retire();
            return Err(SOURCE_CHANGED.into());
        }
        self.inbox.generation().store(generation, Ordering::Release);
        Ok(())
    }

    pub fn drain(&mut self, out: &mut Vec<[u8; 3]>) -> Result<(), String> {
        poll::drain(&self.inbox, &mut self.checked_at, out, || {
            verify(&self.scanner, &self.device, false)
        })
    }
}
