#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Message {
    NoteOn { channel: u8, key: u8, velocity: u8 },
    NoteOff { channel: u8, key: u8 },
    AllNotesOff { channel: u8 },
    Reset,
}

impl Message {
    pub(super) fn applies_to(self, target: u8) -> bool {
        match self {
            Self::NoteOn { channel, .. }
            | Self::NoteOff { channel, .. }
            | Self::AllNotesOff { channel } => channel == target,
            Self::Reset => true,
        }
    }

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

/// One CoreMIDI packet contains complete MIDI 1 messages or a fragment of a
/// system-exclusive message. Running status is forbidden by the packet ABI.
#[cfg(any(
    all(
        target_os = "macos",
        not(all(target_arch = "aarch64", feature = "physical-midi"))
    ),
    test
))]
pub(super) fn parse(mut bytes: &[u8], mut emit: impl FnMut(Message) -> bool) -> bool {
    if bytes
        .first()
        .is_some_and(|status| *status < 0x80 || *status == 0xf0)
    {
        // SysEx material never reaches the engine and is never retained.
        return true;
    }
    while let Some((&status, remaining)) = bytes.split_first() {
        let length = match status {
            0x80..=0xbf | 0xe0..=0xef | 0xf2 => 2,
            0xc0..=0xdf | 0xf1 | 0xf3 => 1,
            0xf6..=0xff => 0,
            _ => return false,
        };
        let Some((data, rest)) = remaining.split_at_checked(length) else {
            return false;
        };
        if data.iter().any(|byte| *byte >= 0x80) {
            return false;
        }
        if let Some(message) = Message::decode(status, data)
            && !emit(message)
        {
            return false;
        }
        bytes = rest;
    }
    true
}
