use super::{Adapter, MAX_PENDING, message::Message};
#[cfg(not(test))]
pub(in crate::workbench) use blue_host::midi::Device;
#[cfg(not(test))]
pub(super) use blue_host::midi::discover;

// The host owns native tokens. Test discovery and connection never touch hardware.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workbench) struct Device {
    pub id: String,
    pub name: String,
}

#[cfg(test)]
impl Device {
    pub(super) fn simulated() -> Self {
        Self {
            id: "1".into(),
            name: "Piano".into(),
        }
    }
}

#[cfg(test)]
pub(super) fn discover() -> Result<Vec<Device>, String> {
    Err("Tests use a simulated MIDI input device.".into())
}

pub(super) struct Connection {
    input: blue_host::midi::Connection,
    bytes: Vec<[u8; 3]>,
}

impl Connection {
    pub(super) fn open(device: &Device, automatic: bool) -> Result<Self, String> {
        #[cfg(test)]
        {
            let _ = (automatic, device, MAX_PENDING);
            Err("Tests use a simulated MIDI input device.".into())
        }
        #[cfg(not(test))]
        Ok(Self {
            input: if automatic {
                blue_host::midi::Connection::open_remembered(device)?
            } else {
                blue_host::midi::Connection::open(device)?
            },
            bytes: Vec::with_capacity(MAX_PENDING),
        })
    }
}

impl Adapter for Connection {
    fn drain(&mut self, messages: &mut Vec<Message>) -> Result<(), String> {
        self.input.drain(&mut self.bytes)?;
        messages.extend(
            self.bytes
                .drain(..)
                .filter_map(|[status, key, value]| Message::decode(status, &[key, value])),
        );
        Ok(())
    }
}
