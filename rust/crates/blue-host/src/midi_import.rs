//! Preview and convert Standard MIDI File notes and tempo. Behavioral
//! reference: Electron's midi-import-parser.ts and @blue/data's
//! midi-file-import.ts and midi-note-template.ts (MIT).
mod project;
mod smf;

pub use project::{
    DEFAULT_NOTE_TEMPLATE, MAX_INSTRUMENT_BYTES, MAX_TEMPLATE_BYTES, NOTE_PLACEHOLDERS,
};
use std::{collections::BTreeMap, fmt, fs::File, io::Read as _, path::Path};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_NOTES: usize = 250_000;
const MAX_TEMPOS: usize = 32_768;
const MAX_STREAMS: usize = 4_096;

/// A summary of one source track/channel. Channel and track index are zero-based.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiImportStreamPreview {
    pub stream_key: String,
    pub track_index: u16,
    pub track_name: Option<String>,
    pub channel: u8,
    pub note_count: usize,
    pub first_beat: f64,
    pub last_beat: f64,
    pub unmatched_note_offs: usize,
    pub closed_note_ons: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiImportSettings {
    pub stream_key: String,
    pub selected: bool,
    pub instrument_id: String,
    pub note_template: String,
    pub trim_time: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MidiImportLayerGroup {
    #[default]
    Track,
    SoundObject,
}

/// Immutable parse result. Building the project uses this capture even if
/// the original file is subsequently changed, moved or removed.
pub struct MidiImportPreview {
    file_name: String,
    format: u16,
    ticks_per_beat: u16,
    streams: Vec<MidiImportStreamPreview>,
    notes: Vec<Vec<smf::Note>>,
    tempos: BTreeMap<u64, u32>,
}

impl fmt::Debug for MidiImportPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MidiImportPreview")
            .field("file_name", &self.file_name)
            .field("format", &self.format)
            .field("ticks_per_beat", &self.ticks_per_beat)
            .field("stream_count", &self.streams.len())
            .finish_non_exhaustive()
    }
}

impl MidiImportPreview {
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    pub fn format(&self) -> u16 {
        self.format
    }

    pub fn ticks_per_beat(&self) -> u16 {
        self.ticks_per_beat
    }

    pub fn streams(&self) -> &[MidiImportStreamPreview] {
        &self.streams
    }

    pub fn default_settings(&self) -> Vec<MidiImportSettings> {
        self.streams
            .iter()
            .map(|stream| MidiImportSettings {
                stream_key: stream.stream_key.clone(),
                selected: stream.note_count > 0,
                instrument_id: "1".into(),
                note_template: DEFAULT_NOTE_TEMPLATE.into(),
                trim_time: false,
            })
            .collect()
    }

    /// Build an independent project from a complete set of per-row settings.
    /// A rejected mapping leaves the parsed file available for another attempt.
    pub fn build(
        &self,
        settings: &[MidiImportSettings],
        group: MidiImportLayerGroup,
    ) -> Result<MidiImport, String> {
        project::build(self, settings, group)
    }

    fn beats(&self, ticks: u64) -> f64 {
        ticks as f64 / f64::from(self.ticks_per_beat)
    }
}

#[derive(Debug)]
pub struct MidiImport {
    pub xml: String,
    pub stream_count: usize,
    pub note_count: usize,
    pub unmatched_note_offs: usize,
    pub closed_note_ons: usize,
}

pub fn import_file(path: &Path) -> Result<MidiImport, String> {
    let preview = preview_file(path)?;
    preview.build(&preview.default_settings(), MidiImportLayerGroup::Track)
}

/// Read and parse a regular SMF without changing the source file.
pub fn preview_file(path: &Path) -> Result<MidiImportPreview, String> {
    if !path
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Choose a regular MIDI file.".into());
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("Choose a regular MIDI file.".into());
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err("MIDI files must be at most 16 MiB.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    parse(&bytes, file_name)
}

fn parse(bytes: &[u8], file_name: String) -> Result<MidiImportPreview, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("MIDI files must be at most 16 MiB.".into());
    }
    let mut input = smf::Reader::new(bytes);
    let mut header = smf::Reader::new(input.chunk(b"MThd")?);
    let format = header.u16()?;
    let track_count = header.u16()?;
    let ticks_per_beat = header.u16()?;
    if format > 1 {
        return Err(format!(
            "Unsupported MIDI format {format}. Choose format 0 or 1."
        ));
    }
    if track_count == 0 || (format == 0 && track_count != 1) {
        return Err("Invalid MIDI track count.".into());
    }
    if ticks_per_beat == 0 || ticks_per_beat & 0x8000 != 0 {
        return Err("Unsupported MIDI timing. Choose a file with positive PPQ timing.".into());
    }

    let mut preview = MidiImportPreview {
        file_name,
        format,
        ticks_per_beat,
        streams: Vec::new(),
        notes: Vec::new(),
        tempos: BTreeMap::from([(0, 500_000)]),
    };
    let mut count = 0;
    for track_index in 0..track_count {
        let track = smf::track(&mut input, &mut preview.tempos, &mut count)
            .map_err(|error| format!("MIDI track {track_index}: {error}"))?;
        for stream in track.streams {
            if preview.streams.len() == MAX_STREAMS {
                return Err("Too many MIDI track and channel combinations.".into());
            }
            preview.streams.push(MidiImportStreamPreview {
                stream_key: format!("{track_index}:{}", stream.channel),
                track_index,
                track_name: track.name.clone(),
                channel: stream.channel,
                note_count: stream.notes.len(),
                first_beat: preview.beats(stream.first_tick),
                last_beat: preview.beats(track.last_tick),
                unmatched_note_offs: stream.unmatched,
                closed_note_ons: stream.dangling,
            });
            preview.notes.push(stream.notes);
        }
    }
    if !input.is_empty() {
        return Err("MIDI data remains after the declared tracks.".into());
    }
    if count == 0 {
        return Err("The MIDI file does not contain any importable notes.".into());
    }
    Ok(preview)
}

#[cfg(test)]
mod tests;
