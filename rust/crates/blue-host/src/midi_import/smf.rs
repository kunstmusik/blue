use super::MAX_NOTES;
use std::collections::{BTreeMap, VecDeque};

const MAX_TRACK_NAME_BYTES: usize = 1024;

pub(super) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn take(&mut self, size: usize) -> Result<&'a [u8], String> {
        let (head, tail) = self
            .0
            .split_at_checked(size)
            .ok_or("Truncated MIDI data.")?;
        self.0 = tail;
        Ok(head)
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().unwrap())
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.bytes::<1>()?[0])
    }

    fn data_byte(&mut self) -> Result<u8, String> {
        let value = self.byte()?;
        if value & 0x80 != 0 {
            return Err("Expected a MIDI data byte.".into());
        }
        Ok(value)
    }

    pub(super) fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_be_bytes(self.bytes()?))
    }

    pub(super) fn chunk(&mut self, kind: &[u8; 4]) -> Result<&'a [u8], String> {
        if self.bytes::<4>()? != *kind {
            return Err(format!(
                "Expected a {} chunk.",
                String::from_utf8_lossy(kind)
            ));
        }
        let size = u32::from_be_bytes(self.bytes()?);
        self.take(size as usize)
    }

    fn variable_length(&mut self) -> Result<u32, String> {
        let mut value = 0;
        for _ in 0..4 {
            let byte = self.byte()?;
            value = (value << 7) | u32::from(byte & 0x7f);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err("MIDI variable-length value exceeds four bytes.".into())
    }
}

pub(super) struct Note {
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) key: u8,
    pub(super) velocity: u8,
}

pub(super) struct Stream {
    pub(super) channel: u8,
    pub(super) first_tick: u64,
    pub(super) notes: Vec<Note>,
    pub(super) unmatched: usize,
    pub(super) dangling: usize,
}

#[derive(Default)]
pub(super) struct Track {
    pub(super) streams: Vec<Stream>,
    pub(super) name: Option<String>,
    pub(super) last_tick: u64,
}

pub(super) fn track(
    input: &mut Reader<'_>,
    tempos: &mut BTreeMap<u64, u32>,
    count: &mut usize,
) -> Result<Track, String> {
    let mut events = Reader::new(input.chunk(b"MTrk")?);
    let mut running_status = None;
    let mut tick = 0;
    let mut track = Track::default();
    let mut channels = [None; 16];
    let mut pending = BTreeMap::<(usize, u8), VecDeque<(u64, u8)>>::new();
    loop {
        tick += u64::from(events.variable_length()?);
        let next = events.0.first().copied().ok_or("Missing MIDI event.")?;
        let status = if next & 0x80 != 0 {
            events.byte()?
        } else {
            running_status.ok_or("MIDI event has no running status.")?
        };
        match status {
            0x80..=0xef => {
                running_status = Some(status);
                let first = events.data_byte()?;
                let kind = status >> 4;
                if kind == 0xc || kind == 0xd {
                    continue;
                }
                let second = events.data_byte()?;
                if kind != 0x8 && kind != 0x9 {
                    continue;
                }
                let channel = status & 0xf;
                let stream = *channels[usize::from(channel)].get_or_insert_with(|| {
                    track.streams.push(Stream {
                        channel,
                        first_tick: tick,
                        notes: Vec::new(),
                        unmatched: 0,
                        dangling: 0,
                    });
                    track.streams.len() - 1
                });
                if kind == 0x9 && second != 0 {
                    *count += 1;
                    if *count > MAX_NOTES {
                        return Err("MIDI import supports at most 250,000 notes.".into());
                    }
                    pending
                        .entry((stream, first))
                        .or_default()
                        .push_back((tick, second));
                } else if let Some((start, velocity)) = pending
                    .get_mut(&(stream, first))
                    .and_then(VecDeque::pop_front)
                {
                    track.streams[stream].notes.push(Note {
                        start,
                        end: tick,
                        key: first,
                        velocity,
                    });
                } else {
                    track.streams[stream].unmatched += 1;
                }
            }
            0xff => {
                running_status = None;
                let kind = events.byte()?;
                let size = events.variable_length()?;
                let data = events.take(size as usize)?;
                match (kind, data) {
                    (0x2f, []) if events.is_empty() => break,
                    (0x2f, _) => return Err("Invalid MIDI end-of-track event.".into()),
                    (0x51, &[a, b, c]) if a != 0 || b != 0 || c != 0 => {
                        tempos.insert(tick, u32::from_be_bytes([0, a, b, c]));
                        if tempos.len() > super::MAX_TEMPOS {
                            return Err("Too many MIDI tempo changes.".into());
                        }
                    }
                    (0x51, _) => return Err("Invalid MIDI tempo event.".into()),
                    (0x03, _) if track.name.is_none() => {
                        // Meta names are display-only. Bound copies in the
                        // preview and preserve valid UTF-8 where supplied.
                        let name = &data[..data.len().min(MAX_TRACK_NAME_BYTES)];
                        track.name = Some(String::from_utf8_lossy(name).into_owned());
                    }
                    _ => {}
                }
            }
            0xf0 | 0xf7 => {
                running_status = None;
                let size = events.variable_length()?;
                events.take(size as usize)?;
            }
            _ => return Err(format!("Unsupported MIDI event status 0x{status:02X}.")),
        }
    }
    track.last_tick = tick;
    for ((stream, key), remaining) in pending {
        for (start, velocity) in remaining {
            track.streams[stream].dangling += 1;
            track.streams[stream].notes.push(Note {
                start,
                end: tick,
                key,
                velocity,
            });
        }
    }
    for stream in &mut track.streams {
        stream
            .notes
            .sort_by_key(|note| (note.start, note.end, note.key));
    }
    Ok(track)
}
