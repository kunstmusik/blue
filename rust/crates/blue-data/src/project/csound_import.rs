//! Convert a bounded subset of Csound source into an editable Blue document.
use super::{
    PROJECT_XML_VERSION,
    csd::authored_tempo,
    opcode::{InactiveSpan, active_code, active_code_with_spans},
    properties,
    score::{ImportedScoreObject, imported_score_objects},
    timing::write_beats,
    xml::{Writer, number, valid_text},
};
use crate::time::{Curve, TempoPoint};
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
};

const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;
const MAX_XML_BYTES: usize = 16 * 1024 * 1024;
const MAX_ALIASES: usize = 64;
const MAX_ASSIGNMENTS: usize = 512;
const MAX_TEMPO_POINTS: usize = 512;
const XML_WRAPPER_BYTES: usize = 16 * 1024;
pub(super) const XML_SCORE_OBJECT_BYTES: usize = 512;

// Use the attribute cost for every string so a single budget covers all
// subsequent placements and escaped leaf text.
pub(super) fn escaped_bytes(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            b'&' => 5,
            b'<' | b'>' => 4,
            b'\r' | b'\t' | b'\n' => 5,
            b'"' => 6,
            _ => 1,
        })
        .sum()
}

fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes)
        .ok_or("The expanded Csound project exceeds the 16 MiB XML limit.")?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsoundScoreImport {
    Global,
    SingleObject,
    PerInstrument,
}

pub struct CsoundImport {
    pub xml: String,
    pub has_options: bool,
}

pub fn import_csd(
    source: &str,
    title: &str,
    mode: CsoundScoreImport,
) -> Result<CsoundImport, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("A CSD source file may be at most 16 MiB.".into());
    }
    let mut source = source.trim_start_matches('\u{feff}').trim();
    // Blue exports its title and provenance as leading Csound line comments.
    loop {
        if source.starts_with(';') || source.starts_with("//") {
            source = source
                .split_once(['\r', '\n'])
                .map_or("", |(_, rest)| rest)
                .trim_start();
        } else if let Some(declaration) = source.strip_prefix("<?xml") {
            source = declaration
                .split_once("?>")
                .ok_or("The XML declaration is incomplete.")?
                .1
                .trim_start();
        } else if let Some(comment) = source.strip_prefix("<!--") {
            source = comment
                .split_once("-->")
                .ok_or("The XML comment is incomplete.")?
                .1
                .trim_start();
        } else {
            break;
        }
    }
    let source = source
        .strip_prefix("<CsoundSynthesizer>")
        .and_then(|source| source.strip_suffix("</CsoundSynthesizer>"))
        .ok_or("Expected one <CsoundSynthesizer> document.")?;
    let mut rest = 0;
    let mut options = None;
    let mut orc = None;
    let mut score = None;
    while rest < source.len() {
        let tail = source[rest..].trim_start();
        if tail.is_empty() {
            break;
        }
        rest = source.len() - tail.len();
        if let Some(comment) = tail.strip_prefix("<!--") {
            let (body, _) = comment.split_once("-->").ok_or("Incomplete CSD comment.")?;
            rest += 4 + body.len() + 3;
            continue;
        }
        let Some((tag, closing, slot)) = [
            ("<CsOptions>", "</CsOptions>", &mut options),
            ("<CsInstruments>", "</CsInstruments>", &mut orc),
            ("<CsScore>", "</CsScore>", &mut score),
        ]
        .into_iter()
        .find(|(tag, _, _)| tail.starts_with(tag)) else {
            return Err(
                "Unexpected CSD content outside CsOptions, CsInstruments or CsScore.".into(),
            );
        };
        let start = rest + tag.len();
        let close = active_code_with_spans(&source[start..], |_, _| {})
            .find(closing)
            .ok_or_else(|| format!("Missing {closing}."))?;
        if slot.replace(&source[start..start + close]).is_some() {
            return Err(format!("Repeated {tag}."));
        }
        rest = start + close + closing.len();
    }
    let xml = import_orc_sco(
        orc.ok_or("Missing <CsInstruments>.")?,
        score.ok_or("Missing <CsScore>.")?,
        title,
        mode,
    )?;
    Ok(CsoundImport {
        xml,
        has_options: options.is_some_and(|value| !active_code(value).trim().is_empty()),
    })
}

pub fn import_orc_sco(
    orc: &str,
    score: &str,
    title: &str,
    mode: CsoundScoreImport,
) -> Result<String, String> {
    if orc
        .len()
        .saturating_add(score.len())
        .saturating_add(title.len())
        > MAX_SOURCE_BYTES
    {
        return Err("The total Csound source may be at most 16 MiB.".into());
    }
    if title.contains(['\r', '\n']) || ![orc, score, title].into_iter().all(valid_text) {
        return Err("Csound import requires text that can be stored in a .blue project.".into());
    }
    let orchestra = Orchestra::read(&normalize(orc))?;
    let score = normalize(score);
    let ScoreParts {
        tables,
        global,
        notes,
        tempo,
    } = split_score(&score, mode)?;
    let mut remaining = MAX_XML_BYTES - XML_WRAPPER_BYTES;
    for text in [title, &tables, &global] {
        charge(&mut remaining, escaped_bytes(text))?;
    }
    charge(&mut remaining, tempo.len() * 256)?;
    orchestra.charge_xml(&mut remaining)?;
    let objects =
        imported_score_objects(&notes, mode == CsoundScoreImport::PerInstrument, remaining)
            .map_err(|error| error.to_string())?;

    let mut writer = Writer::default();
    writer.open("blueData", &[("version", PROJECT_XML_VERSION)]);
    orchestra.write_properties(title, &mut writer);
    orchestra.write_instruments(&mut writer);
    writer.leaf("tables", tables);
    writer.open("globalOrcSco", &[]);
    writer.leaf("globalOrc", &orchestra.globals);
    writer.leaf("globalSco", global);
    writer.close("globalOrcSco");
    writer.open("score", &[]);
    write_tempo_map(&tempo, &mut writer);
    writer.open("soundObject", &[("type", "blue.soundObject.PolyObject")]);
    writer.leaf("name", "SoundObject Layer Group");
    writer.leaf("timeBehavior", 2);
    if objects.is_empty() {
        writer.empty("soundLayer", &[("name", "Layer 1")]);
    } else {
        for object in objects {
            write_score_object(&object, &mut writer);
        }
    }
    writer.close("soundObject");
    writer.close("score");
    writer.close("blueData");
    let xml = writer.finish();
    debug_assert!(xml.len() <= MAX_XML_BYTES);
    Ok(xml)
}

fn normalize(source: &str) -> String {
    source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

#[derive(Default)]
struct Orchestra {
    globals: String,
    globals_settings: BTreeMap<&'static str, String>,
    instruments: Vec<Instrument>,
}

struct Instrument {
    ids: Vec<String>,
    name: String,
    body: String,
}

impl Orchestra {
    fn read(source: &str) -> Result<Self, String> {
        let lex = Lex::read(source)?;
        let mut result = Self::default();
        let mut current: Option<Instrument> = None;
        let mut ids = HashSet::new();
        for (index, (range, line, code)) in lex.lines(source).enumerate() {
            let fail = |message: &str| format!("Orchestra line {}: {message}", index + 1);
            let code = code.trim();
            let extraction = || lex.guard_extract(&range).map_err(fail);
            if let Some(definition) = current.as_mut() {
                if code == "endin" {
                    extraction()?;
                    result.instruments.push(current.take().unwrap());
                } else if keyword(code, "instr").is_some() || keyword(code, "endin").is_some() {
                    return Err(fail("Expected an instrument body and a standalone endin."));
                } else {
                    definition.body.push_str(line);
                }
            } else if let Some(header) = keyword(code, "instr") {
                extraction()?;
                let start = line.trim_start();
                if !start.starts_with("instr") || header.is_empty() {
                    return Err(fail("Expected a standalone instr declaration with an ID."));
                }
                let name = start.split_once(';').map_or("", |(_, name)| name.trim());
                let instruments = header
                    .split(',')
                    .enumerate()
                    .map(|(alias, id)| {
                        if alias >= MAX_ALIASES || ids.len() >= MAX_ASSIGNMENTS {
                            return Err(fail(
                                "The instrument alias or arrangement limit was exceeded.",
                            ));
                        }
                        let id = id.trim();
                        let id = id.parse::<u32>().ok().filter(|&n| n > 0).map_or_else(
                            || {
                                id.as_bytes()
                                    .first()
                                    .filter(|byte| byte.is_ascii_alphabetic())
                                    .filter(|_| {
                                        id.bytes().all(|byte| {
                                            byte.is_ascii_alphanumeric() || byte == b'_'
                                        })
                                    })
                                    .map(|_| id.to_owned())
                            },
                            |n| Some(n.to_string()),
                        );
                        let id = id.ok_or_else(|| fail("Unsupported instrument ID."))?;
                        if !ids.insert(id.clone()) {
                            return Err(fail("Duplicate instrument ID."));
                        }
                        Ok(id)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                current = Some(Instrument {
                    ids: instruments,
                    name: name.to_owned(),
                    body: String::new(),
                });
            } else if keyword(code, "endin").is_some() {
                return Err(fail("endin has no instrument declaration."));
            } else if result.read_setting(code).map_err(fail)? {
                extraction()?;
            } else {
                result.globals.push_str(line);
            }
        }
        if current.is_some() {
            return Err("An instr declaration is missing endin.".into());
        }
        // Old Csound orchestras may declare kr instead of ksmps.
        if let Some(kr) = result.globals_settings.remove("kr") {
            let rate = result
                .globals_settings
                .get("sr")
                .map_or(44100., |sr| sr.parse::<f64>().unwrap());
            let ratio = rate / kr.parse::<f64>().unwrap();
            let block = ratio.round();
            if block < 1.
                || block > i32::MAX as f64
                || (ratio - block).abs() > 1e-9
                || result
                    .globals_settings
                    .get("ksmps")
                    .is_some_and(|value| value.parse::<f64>().unwrap() != block)
            {
                return Err("The sr, kr and ksmps values do not agree.".into());
            }
            result
                .globals_settings
                .insert("ksmps", (block as u32).to_string());
        }
        let channels = result
            .globals_settings
            .get("nchnls")
            .map_or(1, |value| properties::channel_count(value).unwrap());
        if result
            .globals_settings
            .get("ksmps")
            .is_some_and(|value| !properties::valid_block_size(value, channels))
        {
            return Err("ksmps is too large for the channel count.".into());
        }
        Ok(result)
    }

    fn read_setting(&mut self, line: &str) -> Result<bool, &'static str> {
        for name in ["sr", "kr", "ksmps", "nchnls", "0dbfs"] {
            let Some(value) = keyword(line, name).and_then(|tail| tail.strip_prefix('=')) else {
                continue;
            };
            let value = value.trim();
            let valid = match name {
                "nchnls" => properties::channel_count(value).is_some(),
                "ksmps" => properties::valid_block_size(value, 1),
                _ => properties::valid_positive_number(value),
            };
            if !valid {
                return Err("Expected a supported positive numeric audio setting.");
            }
            if self.globals_settings.insert(name, value.into()).is_some() {
                return Err("Repeated audio setting.");
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn write_properties(&self, title: &str, writer: &mut Writer) {
        writer.open("projectProperties", &[]);
        writer.leaf("title", title);
        for (key, fallback, realtime, disk) in [
            ("sr", "44100", "sampleRate", "diskSampleRate"),
            ("ksmps", "10", "ksmps", "diskKsmps"),
            ("nchnls", "1", "channels", "diskChannels"),
            ("0dbfs", "1", "zeroDbFS", "diskZeroDbFS"),
        ] {
            let value = self
                .globals_settings
                .get(key)
                .map_or(fallback, String::as_str);
            writer.leaf(realtime, value);
            writer.leaf(disk, value);
        }
        let zero_db = self.globals_settings.contains_key("0dbfs");
        writer.leaf("useZeroDbFS", zero_db);
        writer.leaf("diskUseZeroDbFS", zero_db);
        writer.close("projectProperties");
    }

    fn charge_xml(&self, remaining: &mut usize) -> Result<(), String> {
        charge(remaining, escaped_bytes(&self.globals))?;
        for value in self.globals_settings.values() {
            charge(remaining, escaped_bytes(value) * 2)?;
        }
        for instrument in &self.instruments {
            let repeated = 512 + escaped_bytes(&instrument.body) + escaped_bytes(&instrument.name);
            for id in &instrument.ids {
                charge(remaining, repeated + escaped_bytes(id) * 2)?;
            }
        }
        Ok(())
    }

    fn write_instruments(&self, writer: &mut Writer) {
        writer.open("arrangement", &[]);
        for instrument in &self.instruments {
            for id in &instrument.ids {
                writer.open("instrumentAssignment", &[("arrangementId", id)]);
                writer.open(
                    "instrument",
                    &[("type", "blue.orchestra.GenericInstrument")],
                );
                writer.leaf(
                    "name",
                    if instrument.name.is_empty() {
                        id
                    } else {
                        &instrument.name
                    },
                );
                writer.leaf("instrumentText", &instrument.body);
                writer.close("instrument");
                writer.close("instrumentAssignment");
            }
        }
        writer.close("arrangement");
    }
}

fn keyword<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(word)?;
    if rest.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_') {
        return None;
    }
    Some(rest.trim_start())
}

fn score_opcode(line: &str, opcode: char) -> Option<&str> {
    let rest = line.trim_start().strip_prefix(opcode)?;
    if rest.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_') {
        return None;
    }
    Some(rest.trim())
}

// Store only multiline inactive ranges. A range that straddles either edge
// of a moved or dropped line would change which text Csound interprets.
struct Lex {
    active: String,
    multiline: Vec<Range<usize>>,
}

impl Lex {
    fn read(source: &str) -> Result<Self, String> {
        let mut multiline = vec![];
        let mut incomplete_comment = false;
        let active = active_code_with_spans(source, |range, kind| {
            let text = &source[range.clone()];
            if matches!(kind, InactiveSpan::BlockComment) && !text.ends_with("*/") {
                incomplete_comment = true;
            }
            if text.contains('\n') {
                multiline.push(range);
            }
        });
        if incomplete_comment {
            return Err("A Csound block comment is missing its closing */.".into());
        }
        // Extracting instruments, settings or tempo from a conditional
        // changes which statements are active. Never run a preprocessor at import.
        if active
            .lines()
            .any(|line| line.trim_start().starts_with('#'))
        {
            return Err(
                "Csound preprocessor directives cannot be safely split into a project.".into(),
            );
        }
        Ok(Self { active, multiline })
    }

    fn lines<'a>(
        &'a self,
        source: &'a str,
    ) -> impl Iterator<Item = (Range<usize>, &'a str, &'a str)> {
        source
            .split_inclusive('\n')
            .zip(self.active.split_inclusive('\n'))
            .scan(0, |offset, (line, code)| {
                let range = *offset..*offset + line.len();
                *offset = range.end;
                Some((range, line, code))
            })
    }

    fn guard_extract(&self, line: &Range<usize>) -> Result<(), &'static str> {
        let crosses = |boundary| {
            self.multiline
                .get(self.multiline.partition_point(|span| span.end <= boundary))
                .is_some_and(|span| span.start < boundary)
        };
        if crosses(line.start) || crosses(line.end) {
            return Err("A multiline Csound comment or string crosses an import boundary.");
        }
        Ok(())
    }
}

#[derive(Default)]
struct ScoreParts {
    tables: String,
    global: String,
    notes: String,
    tempo: Vec<TempoPoint>,
}

fn split_score(score: &str, mode: CsoundScoreImport) -> Result<ScoreParts, String> {
    let lex = Lex::read(score)?;
    let terminal = lex.active.trim_end().len();
    let mut parts = ScoreParts::default();
    let mut in_prelude = true;
    let mut in_section = false;
    for (index, (range, line, code)) in lex.lines(score).enumerate() {
        let fail = |message: &str| format!("Score line {}: {message}", index + 1);
        let extraction = || lex.guard_extract(&range).map_err(fail);
        if in_prelude && score_opcode(code, 'f').is_some_and(is_table_definition) {
            extraction()?;
            parts.tables.push_str(line);
        } else if range.end >= terminal && score_opcode(code, 'e') == Some("") {
            extraction()?;
            // Blue emits a terminal e statement.
        } else if score_opcode(code, 't').is_some() {
            extraction()?;
            if in_section || !parts.tempo.is_empty() {
                return Err(fail(
                    "A project can import one tempo statement outside score sections.",
                ));
            }
            parts.tempo = tempo_points(line).map_err(fail)?;
        } else if mode == CsoundScoreImport::Global || code.trim().is_empty() {
            if score_opcode(code, 's').is_some() {
                if !parts.tempo.is_empty() {
                    return Err(fail(
                        "A sectioned score cannot share one imported tempo map.",
                    ));
                }
                in_section = true;
            }
            in_prelude &= code.trim().is_empty();
            parts.global.push_str(line);
        } else if score_opcode(code, 'i').is_some() {
            extraction()?;
            in_prelude = false;
            parts.notes.push_str(line);
        } else {
            return Err(fail(
                "This statement cannot be placed on the timeline. Use Global Score to preserve it.",
            ));
        }
    }
    Ok(parts)
}

fn is_table_definition(body: &str) -> bool {
    let mut fields = body.split_whitespace();
    fields
        .next()
        .is_some_and(|id| id.parse::<i64>().is_ok_and(|id| id != 0))
        && fields.take(3).count() == 3
}

fn tempo_points(line: &str) -> Result<Vec<TempoPoint>, &'static str> {
    let line = line.trim();
    let numeric = line.split_once(';').map_or(line, |(head, _)| head);
    let numeric = numeric.split_once("//").map_or(numeric, |(head, _)| head);
    if numeric
        .split_ascii_whitespace()
        .take(MAX_TEMPO_POINTS * 2 + 2)
        .count()
        > MAX_TEMPO_POINTS * 2 + 1
    {
        return Err("The tempo table exceeds 512 points.");
    }
    let map =
        authored_tempo(numeric).ok_or("Expected a numeric tempo table beginning at beat zero.")?;
    let mut points: Vec<TempoPoint> = vec![];
    for next in map.points() {
        let n = points.len();
        if n > 0 && next.beat == points[n - 1].beat {
            if n > 1 && points[n - 1].bpm != points[n - 2].bpm {
                return Err(
                    "A tempo ramp ending in a jump cannot be stored in the project tempo map.",
                );
            }
            if n > 1 {
                points[n - 2].curve = Curve::Constant;
            }
            points[n - 1] = next;
        } else {
            points.push(next);
        }
    }
    Ok(points)
}

fn write_tempo_map(points: &[TempoPoint], writer: &mut Writer) {
    if points.is_empty() {
        return;
    }
    writer.open("timeContext", &[]);
    writer.open("tempoMap", &[]);
    writer.leaf("enabled", true);
    for point in points {
        let bpm = number(point.bpm);
        let curve = match point.curve {
            Curve::Linear => "LINEAR",
            Curve::Constant => "CONSTANT",
        };
        writer.open("tempoPoint", &[("tempo", &bpm), ("curve", curve)]);
        write_beats(writer, "timePosition", point.beat);
        writer.close("tempoPoint");
    }
    writer.close("tempoMap");
    writer.close("timeContext");
}

fn write_score_object(object: &ImportedScoreObject, writer: &mut Writer) {
    writer.open("soundLayer", &[("name", &object.name)]);
    writer.open("soundObject", &[("type", "blue.soundObject.GenericScore")]);
    writer.leaf("name", &object.name);
    write_beats(writer, "startTime", object.start);
    write_beats(writer, "subjectiveDuration", object.duration);
    writer.leaf("timeBehavior", 2);
    writer.leaf("score", &object.text);
    writer.close("soundObject");
    writer.close("soundLayer");
}
