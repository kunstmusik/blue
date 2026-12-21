//! Bounded project construction from validated source stream mappings.
use super::{
    MidiImport, MidiImportLayerGroup, MidiImportPreview, MidiImportSettings,
    MidiImportStreamPreview, smf::Note,
};
use blue_data::project::java_double;
use std::{
    collections::BTreeMap,
    fmt::{self, Write as _},
};

pub const DEFAULT_NOTE_TEMPLATE: &str = "i<INSTR_ID> <START> <DUR> <KEY> <VELOCITY>";
pub const NOTE_PLACEHOLDERS: [&str; 9] = [
    "<INSTR_ID>",
    "<START>",
    "<DUR>",
    "<KEY>",
    "<KEY_PCH>",
    "<KEY_OCT>",
    "<KEY_CPS>",
    "<VELOCITY>",
    "<VELOCITY_AMP>",
];

const MAX_XML_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_INSTRUMENT_BYTES: usize = 256;
pub const MAX_TEMPLATE_BYTES: usize = 4096;

pub(super) fn build(
    preview: &MidiImportPreview,
    settings: &[MidiImportSettings],
    group: MidiImportLayerGroup,
) -> Result<MidiImport, String> {
    if settings.len() != preview.streams.len() {
        return Err("MIDI import settings do not match the parsed source streams.".into());
    }
    let mut by_key = BTreeMap::new();
    for setting in settings {
        if by_key
            .insert(setting.stream_key.as_str(), setting)
            .is_some()
        {
            return Err(
                "MIDI import settings contain the same source stream more than once.".into(),
            );
        }
    }
    let mut assignments = Vec::new();
    for (stream, notes) in preview.streams.iter().zip(&preview.notes) {
        let setting = by_key
            .get(stream.stream_key.as_str())
            .ok_or("MIDI import settings do not match the parsed source streams.")?;
        if setting.selected {
            validate_mapping(setting)?;
            let first = notes.first().ok_or_else(|| {
                format!("Stream {} contains no importable notes.", stream.stream_key)
            })?;
            assignments.push(Assignment {
                stream,
                notes,
                instrument: setting.instrument_id.trim(),
                template: Template::new(setting.note_template.trim()),
                first_tick: if setting.trim_time { first.start } else { 0 },
                last_tick: notes
                    .iter()
                    .map(|note| note.end)
                    .max()
                    .unwrap_or(first.start),
            });
        }
    }
    if assignments.is_empty() {
        return Err("Select at least one MIDI stream with importable notes.".into());
    }

    let xml = write_project(preview, &assignments, group)
        .map_err(|_| "The expanded MIDI project exceeds the 16 MiB XML limit.")?;
    Ok(MidiImport {
        xml: xml.0,
        stream_count: assignments.len(),
        note_count: assignments
            .iter()
            .map(|assignment| assignment.notes.len())
            .sum(),
        unmatched_note_offs: preview
            .streams
            .iter()
            .map(|stream| stream.unmatched_note_offs)
            .sum(),
        closed_note_ons: preview
            .streams
            .iter()
            .map(|stream| stream.closed_note_ons)
            .sum(),
    })
}

fn validate_mapping(setting: &MidiImportSettings) -> Result<(), String> {
    let key = &setting.stream_key;
    let instrument = setting.instrument_id.trim();
    if instrument.is_empty() {
        return Err(format!("Instrument ID is required for stream {key}."));
    }
    if numeric_zero(instrument) {
        return Err(format!("Instrument ID must not be zero for stream {key}."));
    }
    if setting.instrument_id.len() > MAX_INSTRUMENT_BYTES || !valid_text(instrument) {
        return Err(format!(
            "Enter an Instrument ID of at most {MAX_INSTRUMENT_BYTES} bytes with valid text for stream {key}."
        ));
    }
    let template = setting.note_template.trim();
    if template.is_empty() {
        return Err(format!("Note template is required for stream {key}."));
    }
    if setting.note_template.len() > MAX_TEMPLATE_BYTES || !valid_text(template) {
        return Err(format!(
            "Enter a note template of at most {MAX_TEMPLATE_BYTES} bytes with valid text for stream {key}."
        ));
    }
    Ok(())
}

fn numeric_zero(instrument: &str) -> bool {
    instrument.parse::<f64>().is_ok_and(|number| number == 0.)
        || ["0x", "0X", "0o", "0O", "0b", "0B"]
            .into_iter()
            .any(|prefix| {
                instrument.strip_prefix(prefix).is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|byte| byte == b'0')
                })
            })
}

fn valid_text(text: &str) -> bool {
    text.chars().all(|character| {
        matches!(character, '\t' | '\n' | '\r' | '\u{20}'..='\u{FFFD}' | '\u{10000}'..='\u{10ffff}')
    })
}

struct Assignment<'a, 'b> {
    stream: &'a MidiImportStreamPreview,
    notes: &'a [Note],
    instrument: &'b str,
    template: Template<'b>,
    first_tick: u64,
    last_tick: u64,
}

fn write_project(
    preview: &MidiImportPreview,
    assignments: &[Assignment<'_, '_>],
    group: MidiImportLayerGroup,
) -> Result<ScoreXml, fmt::Error> {
    let mut xml = ScoreXml(String::new());
    xml.write_str(
        "<blueData version=\"2.10.1\"><arrangement/><score trackLayerMuteSoloMode=\"event\">\
         <timeContext><tempoMap><enabled>true</enabled>",
    )?;
    for (&tick, &duration) in &preview.tempos {
        write!(
            xml,
            "<tempoPoint beat=\"{}\" tempo=\"{}\" curve=\"CONSTANT\"/>",
            preview.beats(tick),
            60_000_000. / f64::from(duration),
        )?;
    }
    xml.write_str("</tempoMap></timeContext>")?;
    match group {
        MidiImportLayerGroup::Track => xml.write_str(
            "<trackLayerGroup name=\"MIDI Import\" uniqueId=\"midi-track-group\"><tracks>",
        )?,
        MidiImportLayerGroup::SoundObject => {
            let end = assignments
                .iter()
                .map(|assignment| assignment.last_tick)
                .max()
                .unwrap_or(0);
            xml.write_str("<soundObject type=\"blue.soundObject.PolyObject\"><name>MIDI Import</name><timeBehavior>2</timeBehavior>")?;
            xml.beat_element("startTime", 0.)?;
            xml.beat_element("subjectiveDuration", preview.beats(end))?;
        }
    }
    for assignment in assignments {
        let stream = assignment.stream;
        let name = format!("Track {} Ch {}", stream.track_index, stream.channel + 1);
        match group {
            MidiImportLayerGroup::Track => write!(
                xml,
                "<track name=\"{name}\" uniqueId=\"midi-track-{}-{}\">",
                stream.track_index, stream.channel,
            )?,
            MidiImportLayerGroup::SoundObject => write!(xml, "<soundLayer name=\"{name}\">")?,
        }
        write!(
            xml,
            "<soundObject type=\"blue.soundObject.GenericScore\"><name>{name}</name>"
        )?;
        let start = preview.beats(assignment.first_tick);
        xml.beat_element("startTime", start)?;
        xml.beat_element(
            "subjectiveDuration",
            preview.beats(assignment.last_tick - assignment.first_tick),
        )?;
        xml.write_str("<score>")?;
        for (index, note) in assignment.notes.iter().enumerate() {
            if index > 0 {
                xml.write_char('\n')?;
            }
            assignment.template.write(
                &mut xml,
                assignment.instrument,
                note,
                preview.beats(note.start) - start,
                preview.beats(note.end - note.start),
            )?;
        }
        xml.write_str("</score></soundObject>")?;
        xml.write_str(match group {
            MidiImportLayerGroup::Track => "</track>",
            MidiImportLayerGroup::SoundObject => "</soundLayer>",
        })?;
    }
    xml.write_str(match group {
        MidiImportLayerGroup::Track => "</tracks></trackLayerGroup>",
        MidiImportLayerGroup::SoundObject => "</soundObject>",
    })?;
    xml.write_str("</score></blueData>")?;
    Ok(xml)
}

enum Part<'a> {
    Literal(&'a str),
    Placeholder(&'static str),
}

struct Template<'a>(Vec<Part<'a>>);

impl<'a> Template<'a> {
    fn new(source: &'a str) -> Self {
        let mut parts = Vec::new();
        let mut cursor = 0;
        for (offset, _) in source.match_indices('<') {
            if let Some(token) = NOTE_PLACEHOLDERS
                .iter()
                .copied()
                .find(|token| source[offset..].starts_with(*token))
            {
                parts.push(Part::Literal(&source[cursor..offset]));
                parts.push(Part::Placeholder(token));
                cursor = offset + token.len();
            }
        }
        parts.push(Part::Literal(&source[cursor..]));
        Self(parts)
    }

    fn write(
        &self,
        xml: &mut ScoreXml,
        instrument: &str,
        note: &Note,
        start: f64,
        duration: f64,
    ) -> fmt::Result {
        for part in &self.0 {
            let token = match part {
                Part::Placeholder(token) => *token,
                Part::Literal(text) => {
                    xml.text(text)?;
                    continue;
                }
            };
            let key = f64::from(note.key);
            let velocity = f64::from(note.velocity);
            match token {
                "<INSTR_ID>" => xml.text(instrument)?,
                "<START>" => xml.write_str(&java_double(start))?,
                "<DUR>" => xml.write_str(&java_double(duration))?,
                "<KEY>" => write!(xml, "{}", note.key)?,
                "<KEY_PCH>" => write!(xml, "{}.{:02}", note.key / 12 + 3, note.key % 12)?,
                "<KEY_OCT>" => xml.write_str(&java_double(key / 12. + 3.))?,
                "<KEY_CPS>" => xml.write_str(&java_double(
                    440. * (std::f64::consts::LN_2 * ((key - 69.) / 12.)).exp(),
                ))?,
                "<VELOCITY>" => write!(xml, "{}", note.velocity)?,
                "<VELOCITY_AMP>" => {
                    xml.write_str(&java_double((velocity * velocity / 16_239.) * 32_768.))?
                }
                _ => unreachable!("the template parser selected a known placeholder"),
            }
        }
        Ok(())
    }
}

/// Stop expansion before retaining more than the allowed serialized project.
struct ScoreXml(String);

impl fmt::Write for ScoreXml {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if text.len() > MAX_XML_BYTES - self.0.len() {
            return Err(fmt::Error);
        }
        self.0.push_str(text);
        Ok(())
    }
}

impl ScoreXml {
    fn beat_element(&mut self, element: &str, beats: f64) -> fmt::Result {
        write!(
            self,
            "<{element} type=\"BEATS\"><csoundBeats>{beats}</csoundBeats></{element}>"
        )
    }

    fn text(&mut self, text: &str) -> fmt::Result {
        let mut start = 0;
        for (offset, character) in text.match_indices(['&', '<', '>', '\r']) {
            self.write_str(&text[start..offset])?;
            self.write_str(match character {
                "&" => "&amp;",
                "<" => "&lt;",
                ">" => "&gt;",
                "\r" => "&#13;",
                _ => unreachable!(),
            })?;
            start = offset + 1;
        }
        self.write_str(&text[start..])
    }
}
