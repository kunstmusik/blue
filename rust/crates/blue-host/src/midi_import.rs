//! Standard MIDI File note and tempo import. Behavioral reference: Electron's
//! midi-import-parser.ts and @blue/data's midi-file-import.ts (MIT).
mod smf;

use std::{collections::BTreeMap, fmt::Write as _, fs::File, io::Read as _, path::Path};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_NOTES: usize = 250_000;
const MAX_TEMPOS: usize = 32_768;
const MAX_STREAMS: usize = 4_096;

#[derive(Debug)]
pub struct MidiImport {
    pub xml: String,
    pub stream_count: usize,
    pub note_count: usize,
    pub unmatched_note_offs: usize,
    pub closed_note_ons: usize,
}

/// Read a regular SMF without opening it for writing. Convert only paired notes
/// and tempo to an independent project with the standard Track layer default.
pub fn import_file(path: &Path) -> Result<MidiImport, String> {
    if !path
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Choose a regular MIDI file.".into());
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Choose a regular MIDI file.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("MIDI files must be at most 16 MiB.".into());
    }
    convert(&bytes)
}

fn convert(bytes: &[u8]) -> Result<MidiImport, String> {
    let mut input = smf::Reader::new(bytes);
    let mut header = smf::Reader::new(input.chunk(b"MThd")?);
    let format = header.u16()?;
    let track_count = header.u16()?;
    let division = header.u16()?;
    if format > 1 {
        return Err(format!(
            "Unsupported MIDI format {format}. Choose format 0 or 1."
        ));
    }
    if track_count == 0 || (format == 0 && track_count != 1) {
        return Err("Invalid MIDI track count.".into());
    }
    if division == 0 || division & 0x8000 != 0 {
        return Err("Unsupported MIDI timing. Choose a file with positive PPQ timing.".into());
    }

    let mut tempos = BTreeMap::from([(0, 500_000)]);
    let mut count = 0;
    let mut unmatched = 0;
    let mut dangling = 0;
    let mut layers = String::new();
    let mut stream_count = 0;
    let beats = |ticks| ticks as f64 / f64::from(division);
    for index in 0..track_count {
        let track = smf::track(&mut input, &mut tempos, &mut count)
            .map_err(|error| format!("MIDI track {index}: {error}"))?;
        unmatched += track.unmatched;
        dangling += track.dangling;
        for stream in track.streams {
            if stream.notes.is_empty() {
                continue;
            }
            stream_count += 1;
            if stream_count > MAX_STREAMS {
                return Err("Too many MIDI track and channel combinations.".into());
            }
            let name = format!("Track {index} Ch {}", stream.channel + 1);
            let end = stream.notes.iter().map(|note| note.end).max().unwrap_or(0);
            let duration = beats(end);
            write!(
                layers,
                "<track name=\"{name}\" uniqueId=\"midi-track-{index}-{}\">\
                 <soundObject type=\"blue.soundObject.GenericScore\"><name>{name}</name>\
                 <startTime type=\"BEATS\"><csoundBeats>0</csoundBeats></startTime>\
                 <subjectiveDuration type=\"BEATS\"><csoundBeats>{duration}</csoundBeats>\
                 </subjectiveDuration><score>",
                stream.channel,
            )
            .unwrap();
            for (index, note) in stream.notes.iter().enumerate() {
                if index != 0 {
                    layers.push('\n');
                }
                write!(
                    layers,
                    "i1 {} {} {} {}",
                    blue_data::project::java_double(beats(note.start)),
                    blue_data::project::java_double(beats(note.end - note.start)),
                    note.key,
                    note.velocity,
                )
                .unwrap();
            }
            layers.push_str("</score></soundObject></track>");
        }
    }
    if !input.is_empty() {
        return Err("MIDI data remains after the declared tracks.".into());
    }
    if count == 0 {
        return Err("The MIDI file does not contain any importable notes.".into());
    }

    let mut xml = String::from(
        "<blueData version=\"2.10.1\"><arrangement/><score trackLayerMuteSoloMode=\"event\">\
         <timeContext><tempoMap><enabled>true</enabled>",
    );
    for (tick, duration) in tempos {
        write!(
            xml,
            "<tempoPoint beat=\"{}\" tempo=\"{}\" curve=\"CONSTANT\"/>",
            beats(tick),
            60_000_000.0 / f64::from(duration)
        )
        .unwrap();
    }
    xml.push_str(
        "</tempoMap></timeContext><trackLayerGroup name=\"MIDI Import\" uniqueId=\"midi-track-group\"><tracks>",
    );
    xml.push_str(&layers);
    xml.push_str("</tracks></trackLayerGroup></score></blueData>");
    Ok(MidiImport {
        xml,
        stream_count,
        note_count: count,
        unmatched_note_offs: unmatched,
        closed_note_ons: dangling,
    })
}

#[cfg(test)]
mod tests;
