use super::{Adapter, MAX_PENDING, message::Message};
pub(in crate::workbench) use blue_host::midi::Device;
pub(super) use blue_host::midi::discover;

pub(super) struct Connection {
    input: blue_host::midi::Connection,
    bytes: Vec<[u8; 3]>,
}

impl Connection {
    pub(super) fn open(device: &Device, automatic: bool) -> Result<Self, String> {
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
