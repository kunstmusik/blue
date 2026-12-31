#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Message {
    NoteOn { channel: u8, key: u8, velocity: u8 },
    NoteOff { channel: u8, key: u8 },
    AllNotesOff { channel: u8 },
    Reset,
}

impl Message {
    pub(super) fn decode(status: u8, data: &[u8]) -> Option<Self> {
        if status == 0xff {
            return Some(Self::Reset);
        }
        let &[key @ 0..=127, value @ 0..=127] = data else {
            return None;
        };
        let channel = (status & 0x0f) + 1;
        match status & 0xf0 {
            0x80 => Some(Self::NoteOff { channel, key }),
            0x90 if value == 0 => Some(Self::NoteOff { channel, key }),
            0x90 => Some(Self::NoteOn {
                channel,
                key,
                velocity: value,
            }),
            0xb0 if matches!(key, 120 | 123) => Some(Self::AllNotesOff { channel }),
            _ => None,
        }
    }
}
