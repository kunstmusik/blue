//! Bounded metadata inspection for the native SoundFont Viewer.
//! Layout reference: E-mu SoundFont 2.04 Technical Specification,
//! https://www.synthfont.com/sfspec24.pdf (RIFF form, PHDR and INST).
use std::{
    fmt,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

const MAX_CHUNKS_PER_LIST: usize = 4096;
const MAX_HEADER_RECORDS: usize = 65_536;
const PRESET_HEADER_SIZE: usize = 38;
const INSTRUMENT_HEADER_SIZE: usize = 22;
const NAME_SIZE: usize = 20;

#[derive(Debug, PartialEq, Eq)]
pub struct Instrument {
    pub number: usize,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Preset {
    pub number: usize,
    pub name: String,
    pub bank: u16,
    pub program: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SoundFontInfo {
    pub instruments: Vec<Instrument>,
    pub presets: Vec<Preset>,
}

#[derive(Debug)]
pub enum InspectError {
    Extension,
    NotFile,
    Format(&'static str),
    Io(io::Error),
}

impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Extension => write!(f, "Choose or drop an .sf2 SoundFont file."),
            Self::NotFile => write!(f, "The selected SoundFont is not a regular file."),
            Self::Format(detail) => write!(f, "Invalid SoundFont: {detail}"),
            Self::Io(error) => write!(f, "Could not read the SoundFont: {error}"),
        }
    }
}

impl std::error::Error for InspectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for InspectError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn is_soundfont_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sf2"))
}

/// Read only the preset and instrument headers. Sample data is skipped by
/// offset, and the result does not establish that the bank can be played.
pub fn inspect(path: &Path) -> Result<SoundFontInfo, InspectError> {
    if !is_soundfont_path(path) {
        return Err(InspectError::Extension);
    }
    if !path.metadata()?.is_file() {
        return Err(InspectError::NotFile);
    }
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(InspectError::NotFile);
    }
    read_metadata(&mut file, metadata.len())
}

#[derive(Clone, Copy)]
struct Chunk {
    kind: [u8; 4],
    data: u64,
    size: usize,
}

impl Chunk {
    fn end(self) -> u64 {
        self.data + self.size as u64
    }

    fn form(self, source: &mut (impl Read + Seek)) -> Result<[u8; 4], InspectError> {
        if self.size < 4 {
            return Err(InspectError::Format("missing RIFF list type."));
        }
        source.seek(SeekFrom::Start(self.data))?;
        let mut form = [0; 4];
        source.read_exact(&mut form)?;
        Ok(form)
    }
}

// Every offset passed here is inside the RIFF form (whose size is a u32)
// or zero for the RIFF header itself. All offset arithmetic fits in u64.
fn read_chunk(
    source: &mut (impl Read + Seek),
    offset: u64,
    limit: u64,
) -> Result<Chunk, InspectError> {
    if limit.saturating_sub(offset) < 8 {
        return Err(InspectError::Format("truncated chunk header."));
    }
    source.seek(SeekFrom::Start(offset))?;
    let mut kind = [0; 4];
    let mut size = [0; 4];
    source.read_exact(&mut kind)?;
    source.read_exact(&mut size)?;
    let chunk = Chunk {
        kind,
        data: offset + 8,
        size: u32::from_le_bytes(size) as usize,
    };
    if chunk.end() + (chunk.size % 2) as u64 > limit {
        return Err(InspectError::Format("chunk extends past its container."));
    }
    Ok(chunk)
}

fn visit_chunks<R: Read + Seek>(
    source: &mut R,
    mut offset: u64,
    end: u64,
    mut visit: impl FnMut(Chunk, &mut R) -> Result<(), InspectError>,
) -> Result<(), InspectError> {
    for _ in 0..MAX_CHUNKS_PER_LIST {
        if offset == end {
            return Ok(());
        }
        let chunk = read_chunk(source, offset, end)?;
        visit(chunk, source)?;
        offset = chunk.end() + (chunk.size % 2) as u64;
    }
    if offset == end {
        return Ok(());
    }
    Err(InspectError::Format("too many RIFF chunks."))
}

fn read_metadata(
    source: &mut (impl Read + Seek),
    length: u64,
) -> Result<SoundFontInfo, InspectError> {
    let riff = read_chunk(source, 0, length)?;
    if &riff.kind != b"RIFF" || riff.form(source)? != *b"sfbk" {
        return Err(InspectError::Format("expected a RIFF SoundFont bank."));
    }
    let (mut has_info, mut has_sample_data, mut preset_data) = (false, false, None);
    visit_chunks(source, riff.data + 4, riff.end(), |chunk, source| {
        if &chunk.kind == b"LIST" {
            match &chunk.form(source)? {
                b"INFO" if !has_info => has_info = true,
                b"sdta" if !has_sample_data => has_sample_data = true,
                b"pdta" if preset_data.is_none() => preset_data = Some(chunk),
                b"INFO" | b"sdta" | b"pdta" => {
                    return Err(InspectError::Format("duplicate SoundFont list."));
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    if !has_info || !has_sample_data {
        return Err(InspectError::Format("missing INFO or sdta list."));
    }
    let data = preset_data.ok_or(InspectError::Format("missing pdta list."))?;
    let (mut presets, mut instruments) = (None, None);
    visit_chunks(source, data.data + 4, data.end(), |chunk, _| {
        let table = match &chunk.kind {
            b"phdr" => &mut presets,
            b"inst" => &mut instruments,
            _ => return Ok(()),
        };
        if table.replace(chunk).is_some() {
            return Err(InspectError::Format("duplicate metadata table."));
        }
        Ok(())
    })?;
    let instrument_headers = read_headers::<INSTRUMENT_HEADER_SIZE>(source, instruments, "inst")?;
    let preset_headers = read_headers::<PRESET_HEADER_SIZE>(source, presets, "phdr")?;
    let instruments = instrument_headers
        .chunks_exact(INSTRUMENT_HEADER_SIZE)
        .enumerate()
        .map(|(number, header)| Instrument {
            number,
            name: name(header),
        })
        .collect();
    let mut presets: Vec<_> = preset_headers
        .chunks_exact(PRESET_HEADER_SIZE)
        .map(|header| Preset {
            number: 0,
            name: name(header),
            bank: u16::from_le_bytes([header[22], header[23]]),
            program: u16::from_le_bytes([header[20], header[21]]),
        })
        .collect();
    // Electron shows Csound sfplist indexes. Csound orders by bank * 128 +
    // program before numbering (sfont.c at d3e7dec6c).
    presets.sort_by_key(|preset| u32::from(preset.bank) * 128 + u32::from(preset.program));
    for (number, preset) in presets.iter_mut().enumerate() {
        preset.number = number;
    }
    Ok(SoundFontInfo {
        instruments,
        presets,
    })
}

fn read_headers<const SIZE: usize>(
    source: &mut (impl Read + Seek),
    table: Option<Chunk>,
    kind: &str,
) -> Result<Vec<u8>, InspectError> {
    let (missing, invalid) = if kind == "inst" {
        ("missing inst table.", "invalid inst table size.")
    } else {
        ("missing phdr table.", "invalid phdr table size.")
    };
    let table = table.ok_or(InspectError::Format(missing))?;
    let records = table.size / SIZE;
    if !table.size.is_multiple_of(SIZE) || !(1..=MAX_HEADER_RECORDS).contains(&records) {
        return Err(InspectError::Format(invalid));
    }
    source.seek(SeekFrom::Start(table.data))?;
    let mut headers = vec![0; table.size];
    source.read_exact(&mut headers)?;
    // The final record is structural. Its conventional EOP/EOI name is optional.
    headers.truncate(table.size - SIZE);
    Ok(headers)
}

fn name(header: &[u8]) -> String {
    let fixed = &header[..NAME_SIZE];
    let end = fixed
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(NAME_SIZE);
    String::from_utf8_lossy(&fixed[..end])
        .trim()
        .chars()
        .map(|ch| if ch.is_control() { '�' } else { ch })
        .collect()
}

#[cfg(test)]
mod tests;
