#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub channel: u8,
    pub key: u8,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    On(u8),
    Off,
}

/// One CoreMIDI packet contains complete MIDI 1 messages or a fragment of a
/// system-exclusive message. Running status is forbidden by the packet ABI.
#[cfg(any(target_os = "macos", test))]
pub(super) fn parse(mut bytes: &[u8], mut emit: impl FnMut(Note) -> bool) -> bool {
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
        if let [key, velocity] = data
            && matches!(status & 0xf0, 0x80 | 0x90)
            && !emit(Note {
                channel: (status & 0x0f) + 1,
                key: *key,
                kind: if status & 0xf0 == 0x80 || *velocity == 0 {
                    Kind::Off
                } else {
                    Kind::On(*velocity)
                },
            })
        {
            return false;
        }
        bytes = rest;
    }
    true
}
