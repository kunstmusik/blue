//! Structural checks for rendered audio, written from the file formats.
use super::command::{Container, Format, SampleFormat};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

/// Chunk and metadata walks stop here, whatever the header claims.
const CHUNKS: usize = 4096;
const W64_RIFF: &[u8; 16] = b"riff\x2e\x91\xcf\x11\xa5\xd6\x28\xdb\x04\xc1\x00\x00";
/// The tail shared by the W64 `wave`, `fmt ` and `data` GUIDs.
const W64_TAIL: &[u8; 12] = b"\xf3\xac\xd3\x11\x8c\xd1\x00\xc0\x4f\x8e\xdb\x8a";

/// `expected` is `None` when project options may have changed the container.
/// Then a recognized header is checked and other nonempty data is accepted.
pub(super) fn validate(file: &File, path: &Path, expected: Option<Format>) -> io::Result<()> {
    let len = file.metadata()?.len();
    ensure(len > 0)?;
    let mut audio = Audio { file, len };
    let found = audio.identify()?;
    let Some(Format { container, sample }) = expected else {
        return found.map_or(Ok(()), |found| audio.check(found, None));
    };
    match container {
        Container::Raw => ensure(sample.is_none_or(|sample| len % width(sample) == 0)),
        Container::Sd2 => resource_fork(path),
        Container::Wavex => {
            ensure(found == Some(Container::Wav))?;
            audio.check(container, sample)
        }
        _ => {
            ensure(found == Some(container))?;
            audio.check(container, sample)
        }
    }
}

fn ensure(valid: bool) -> io::Result<()> {
    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The file does not match its audio format",
        ))
    }
}

fn width(sample: SampleFormat) -> u64 {
    match sample {
        SampleFormat::Alaw | SampleFormat::Ulaw | SampleFormat::Schar | SampleFormat::Uchar => 1,
        SampleFormat::Short => 2,
        SampleFormat::Bits24 => 3,
        SampleFormat::Float | SampleFormat::Long => 4,
    }
}

/// SD2 keeps its header in the macOS resource fork.
fn resource_fork(path: &Path) -> io::Result<()> {
    if cfg!(target_os = "macos") {
        ensure(path.join("..namedfork/rsrc").metadata()?.len() > 0)?;
    }
    Ok(())
}

fn le16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn be16(bytes: &[u8]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn le64(bytes: &[u8]) -> u64 {
    u64::from(le32(bytes)) | (u64::from(le32(&bytes[4..])) << 32)
}

struct Audio<'a> {
    file: &'a File,
    len: u64,
}

impl Audio<'_> {
    fn bytes<const N: usize>(&mut self, at: u64) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        self.file.seek(SeekFrom::Start(at))?;
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn identify(&mut self) -> io::Result<Option<Container>> {
        let mut head = [0; 16];
        let known = self.len.min(16) as usize;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.read_exact(&mut head[..known])?;
        Ok(match (&head[..4], &head[8..12]) {
            (b"RIFF", b"WAVE") => Some(Container::Wav),
            (b"FORM", b"AIFF" | b"AIFC") => Some(Container::Aiff),
            (b".snd" | b"dns.", _) => Some(Container::Au),
            _ if &head == W64_RIFF => Some(Container::W64),
            ([0x64, 0xa3, 1..=4, 0] | [0, 1..=4, 0xa3, 0x64], _) => Some(Container::Ircam),
            (b"fLaC", _) => Some(Container::Flac),
            (b"OggS", _) => Some(Container::Ogg),
            _ => None,
        })
    }

    fn check(&mut self, container: Container, sample: Option<SampleFormat>) -> io::Result<()> {
        match container {
            Container::Wav => self.wave(sample, false),
            Container::Wavex => self.wave(sample, true),
            Container::Aiff => self.aiff(sample),
            Container::Au => self.au(sample),
            Container::W64 => self.w64(sample),
            Container::Ircam => ensure(self.len > 1024),
            Container::Flac => self.flac(sample),
            Container::Ogg => self.ogg(),
            Container::Raw | Container::Sd2 => Ok(()),
        }
    }

    fn wave(&mut self, sample: Option<SampleFormat>, extensible: bool) -> io::Result<()> {
        let end = 8 + u64::from(le32(&self.bytes::<4>(4)?));
        ensure(end == self.len)?;
        let (mut at, mut format, mut data) = (12, false, false);
        for _ in 0..CHUNKS {
            if at >= end {
                break;
            }
            let chunk = self.bytes::<8>(at)?;
            let size = u64::from(le32(&chunk[4..]));
            ensure(size <= end - at - 8)?;
            match &chunk[..4] {
                b"fmt " => {
                    self.wave_format(at + 8, size, sample, extensible)?;
                    format = true;
                }
                b"data" => data = size > 0,
                _ => {}
            }
            // A final odd chunk may omit its pad byte.
            at += 8 + size + size % 2;
        }
        ensure(at >= end && format && data)
    }

    fn wave_format(
        &mut self,
        at: u64,
        size: u64,
        sample: Option<SampleFormat>,
        extensible: bool,
    ) -> io::Result<()> {
        ensure(size >= 16)?;
        let format = self.bytes::<16>(at)?;
        let (channels, rate) = (le16(&format[2..]), le32(&format[4..]));
        let (align, bits) = (le16(&format[12..]), le16(&format[14..]));
        ensure(channels > 0 && rate > 0 && align > 0)?;
        let mut tag = le16(&format);
        if tag == 0xfffe {
            ensure(size >= 40)?;
            tag = le16(&self.bytes::<2>(at + 24)?);
        } else {
            ensure(!extensible)?;
        }
        ensure(sample.is_none_or(|sample| {
            (tag, bits)
                == match sample {
                    SampleFormat::Alaw => (6, 8),
                    SampleFormat::Ulaw => (7, 8),
                    SampleFormat::Schar | SampleFormat::Uchar => (1, 8),
                    SampleFormat::Short => (1, 16),
                    SampleFormat::Bits24 => (1, 24),
                    SampleFormat::Long => (1, 32),
                    SampleFormat::Float => (3, 32),
                }
        }))
    }

    fn aiff(&mut self, sample: Option<SampleFormat>) -> io::Result<()> {
        let head = self.bytes::<12>(0)?;
        let end = 8 + u64::from(be32(&head[4..]));
        ensure(end == self.len)?;
        let compressed = &head[8..] == b"AIFC";
        let (mut at, mut common, mut sound) = (12, false, false);
        for _ in 0..CHUNKS {
            if at >= end {
                break;
            }
            let chunk = self.bytes::<8>(at)?;
            let size = u64::from(be32(&chunk[4..]));
            ensure(size <= end - at - 8)?;
            match &chunk[..4] {
                b"COMM" => {
                    ensure(size >= if compressed { 22 } else { 18 })?;
                    let comm = self.bytes::<18>(at + 8)?;
                    let kind = if compressed {
                        self.bytes::<4>(at + 26)?
                    } else {
                        *b"NONE"
                    };
                    ensure(be16(&comm) > 0 && be32(&comm[2..]) > 0)?;
                    ensure(
                        sample.is_none_or(|sample| aiff_sample(sample, &kind, be16(&comm[6..]))),
                    )?;
                    common = true;
                }
                b"SSND" => {
                    ensure(size >= 8)?;
                    let offset = u64::from(be32(&self.bytes::<4>(at + 8)?));
                    sound = size - 8 > offset;
                }
                _ => {}
            }
            at += 8 + size + size % 2;
        }
        ensure(at >= end && common && sound)
    }

    fn au(&mut self, sample: Option<SampleFormat>) -> io::Result<()> {
        let head = self.bytes::<24>(0)?;
        let word = if &head[..4] == b".snd" { be32 } else { le32 };
        let (offset, size) = (word(&head[4..]), word(&head[8..]));
        ensure(offset >= 24 && size > 0 && word(&head[20..]) > 0)?;
        ensure(u64::from(offset) + u64::from(size) == self.len)?;
        ensure(sample.is_none_or(|sample| {
            word(&head[12..])
                == match sample {
                    SampleFormat::Ulaw => 1,
                    SampleFormat::Schar => 2,
                    SampleFormat::Short => 3,
                    SampleFormat::Bits24 => 4,
                    SampleFormat::Long => 5,
                    SampleFormat::Float => 6,
                    SampleFormat::Alaw => 27,
                    SampleFormat::Uchar => 0,
                }
        }))
    }

    fn w64(&mut self, sample: Option<SampleFormat>) -> io::Result<()> {
        let head = self.bytes::<40>(0)?;
        ensure(le64(&head[16..]) == self.len)?;
        ensure(&head[24..28] == b"wave" && &head[28..] == W64_TAIL)?;
        let (mut at, mut format, mut data) = (40, false, false);
        for _ in 0..CHUNKS {
            if at >= self.len {
                break;
            }
            // Chunk sizes include the 24 byte GUID and size header.
            let chunk = self.bytes::<24>(at)?;
            let size = le64(&chunk[16..]);
            ensure(size >= 24 && size <= self.len - at)?;
            if &chunk[4..16] == W64_TAIL {
                match &chunk[..4] {
                    b"fmt " => {
                        self.wave_format(at + 24, size - 24, sample, false)?;
                        format = true;
                    }
                    b"data" => data = size > 24,
                    _ => {}
                }
            }
            at = at.saturating_add(size.checked_next_multiple_of(8).unwrap_or(u64::MAX));
        }
        ensure(at >= self.len && format && data)
    }

    fn flac(&mut self, sample: Option<SampleFormat>) -> io::Result<()> {
        let block = self.bytes::<4>(4)?;
        ensure(block[0] & 0x7f == 0 && block[1..] == [0, 0, 34])?;
        let info = self.bytes::<34>(8)?;
        // 20 bits of rate, 3 of channels, 5 of sample size and 36 of length.
        let packed = (u64::from(be32(&info[10..])) << 32) | u64::from(be32(&info[14..]));
        ensure(packed & ((1 << 36) - 1) > 0)?;
        ensure(sample.is_none_or(|sample| ((packed >> 36) & 31) + 1 == width(sample) * 8))?;
        let mut at = 4;
        for _ in 0..CHUNKS {
            let block = self.bytes::<4>(at)?;
            at += 4 + u64::from(be32(&block) & 0x00ff_ffff);
            if block[0] & 0x80 != 0 {
                return ensure(at < self.len);
            }
        }
        ensure(false)
    }

    fn ogg(&mut self) -> io::Result<()> {
        let (mut at, mut flags, mut position) = (0, 0, 0);
        // Every page advances by at least its 27 byte header.
        while at < self.len {
            let page = self.bytes::<27>(at)?;
            ensure(&page[..4] == b"OggS" && page[4] == 0 && (at > 0 || page[5] & 2 != 0))?;
            let mut table = [0; 255];
            let table = &mut table[..usize::from(page[26])];
            self.file.read_exact(table)?;
            let body: u64 = table.iter().map(|&segment| u64::from(segment)).sum();
            at += 27 + table.len() as u64 + body;
            (flags, position) = (page[5], le64(&page[6..]));
        }
        ensure(at == self.len && flags & 4 != 0 && position != 0 && position != u64::MAX)
    }
}

fn aiff_sample(sample: SampleFormat, kind: &[u8; 4], bits: u16) -> bool {
    let pcm = matches!(kind, b"NONE" | b"twos" | b"sowt" | b"in24" | b"in32");
    match sample {
        SampleFormat::Alaw => kind.eq_ignore_ascii_case(b"alaw"),
        SampleFormat::Ulaw => kind.eq_ignore_ascii_case(b"ulaw"),
        SampleFormat::Float => kind.eq_ignore_ascii_case(b"fl32"),
        SampleFormat::Uchar => kind == b"raw ",
        SampleFormat::Schar => pcm && bits == 8,
        SampleFormat::Short => pcm && bits == 16,
        SampleFormat::Bits24 => pcm && bits == 24,
        SampleFormat::Long => pcm && bits == 32,
    }
}

#[cfg(test)]
mod tests;
