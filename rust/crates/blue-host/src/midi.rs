//! Opt-in physical MIDI input. The caller owns the connection on its worker
//! thread and releases its managed voices on any read error.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
mod inbox;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Connection, run_input_worker};

#[cfg(any(
    target_os = "linux",
    target_os = "windows",
    all(test, target_os = "macos")
))]
mod poll;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod polled;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use polled::Connection;

use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct Device {
    /// Opaque backend identity. Pass it back with the complete scan result.
    pub id: String,
    pub name: String,
    #[cfg(target_os = "macos")]
    selection: macos::Selection,
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const MAX_PORTS: usize = 4096;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const INCOMPLETE: &str = "MIDI input scan was incomplete. Scan again.";
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const AMBIGUOUS: &str = "MIDI input identities are missing or ambiguous. Scan again.";

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn ports(input: &midir::MidiInput) -> Result<Vec<midir::MidiInputPort>, String> {
    let count = input.port_count();
    if count > MAX_PORTS {
        return Err("Too many MIDI inputs to enumerate.".into());
    }
    let ports = input.ports();
    if ports.len() != count || input.port_count() != count {
        return Err(INCOMPLETE.into());
    }
    Ok(ports)
}

/// Enumerate on explicit scan or approved startup. Reject detectable incomplete scans.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub fn discover() -> Result<Vec<Device>, String> {
    #[cfg(target_os = "macos")]
    let mut devices = macos::discover()?;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let mut devices = polled::discover()?;
    devices.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(devices)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn display_name(name: String) -> String {
    let name = name.trim();
    if name.is_empty() {
        "MIDI Input".into()
    } else {
        name.into()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn discover() -> Result<Vec<Device>, String> {
    Err("Physical MIDI input is unavailable on this platform.".into())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
const UNQUALIFIED: &str = "Physical MIDI input is unavailable on this platform.";

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub struct Connection {
    _private: (),
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
impl Connection {
    pub fn open(_device: &Device) -> Result<Self, String> {
        Err(UNQUALIFIED.into())
    }

    pub fn open_remembered(_device: &Device) -> Result<Self, String> {
        Err(UNQUALIFIED.into())
    }

    pub fn set_generation(&mut self, _generation: u64) -> Result<(), String> {
        Err(UNQUALIFIED.into())
    }

    pub fn drain(&mut self, out: &mut Vec<[u8; 3]>) -> Result<(), String> {
        out.clear();
        Err(UNQUALIFIED.into())
    }
}

#[cfg(all(
    test,
    not(any(target_os = "macos", target_os = "linux", target_os = "windows"))
))]
#[test]
fn unqualified_platform_cannot_start_a_connection() {
    let device = Device {
        id: "opaque".into(),
        name: "Piano".into(),
    };
    assert!(matches!(Connection::open(&device),Err(error) if error == UNQUALIFIED));
}
