//! Tracker grids retain every ordered cell, including historical surplus fields.
pub(in crate::project) mod editing;
use super::{Element, Issue, MAX_SAFE_INTEGER, Result, Writer};
use crate::project::{
    midi::Scale,
    xml::{double, number},
};

const DEFAULT_NOTE_TEMPLATE: &str = "i <INSTR_ID> <START> <DUR> <pch> <db>";

#[derive(Retained, Clone, Debug)]
pub(super) struct Tracker {
    steps_per_beat: i64,
    duration: Option<f64>,
    grid: Grid,
}
#[derive(Retained, Clone, Debug)]
struct Grid {
    steps: i64,
    tracks: Vec<Track>,
}
#[derive(Retained, Clone, Debug)]
struct Track {
    name: String,
    template: String,
    instrument: String,
    columns: Vec<Column>,
    notes: Vec<Note>,
}
// Column ordinals are part of the Java tracker XML format.
#[derive(Retained, Clone, Copy, Debug)]
enum ColumnType {
    Pitch = 0,
    BluePitch = 1,
    Midi = 2,
    Text = 3,
    Numeric = 4,
}

#[derive(Retained, Clone, Debug)]
struct Column {
    name: String,
    min: f64,
    max: f64,
    kind: ColumnType,
    integer: bool,
    ranged: bool,
    scale: Scale,
    frequency: bool,
}
#[derive(Retained, Clone, Debug)]
struct Note {
    tied: bool,
    off: bool,
    cells: Vec<String>,
}

impl Tracker {
    pub fn read(n: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let duration = if let Some(field) = n.one("duration") {
            let value = field.number()?;
            let warning = field.issue(
                "SL-TRACKER-OBJECTIVE-DURATION",
                Some("duration"),
                Some(&number(value)),
                "Historical TrackerObject objective duration is retained separately from subjective duration.",
                "The value is saved as duration; current TypeScript generation uses subjectiveDuration.",
            );
            warnings.push(warning.warning());
            Some(value)
        } else {
            None
        };
        let steps_per_beat = n
            .one("stepsPerBeat")
            .map(|v| v.integer(1, i32::MAX.into()))
            .transpose()?
            .unwrap_or(1);
        let grid = match (n.one("trackList"), n.one("tracks")) {
            (Some(current), Some(old)) => {
                let grid = Grid::read(current, warnings)?;
                let previous = Grid::read(old, warnings)?;
                let canonical = |g: &Grid| {
                    let mut w = Writer::default();
                    g.write(&mut w);
                    w.finish()
                };
                if canonical(&grid) != canonical(&previous) {
                    return Err(old.issue(
                        "conflict",
                        None,
                        None,
                        "Competing tracker list representations.",
                        "Keep one equivalent tracker list.",
                    ));
                }
                grid
            }
            (Some(input), None) | (None, Some(input)) => Grid::read(input, warnings)?,
            (None, None) => Grid {
                steps: 64,
                tracks: vec![],
            },
        };
        Ok(Self {
            duration,
            steps_per_beat,
            grid,
        })
    }
    pub fn write(&self, w: &mut Writer) {
        w.leaf("stepsPerBeat", self.steps_per_beat);
        if let Some(d) = self.duration {
            w.leaf("duration", double(d));
        }
        self.grid.write(w);
    }
}
impl Grid {
    fn read(n: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        n.shape(&[], &["steps", "track"], &["track"])?;
        let steps = n
            .one("steps")
            .map(|v| v.integer(0, i32::MAX.into()))
            .transpose()?
            .unwrap_or(64);
        let mut tracks = vec![];
        for child in n.many("track") {
            let track = Track::read(child, warnings)?;
            if track.notes.len() != steps as usize {
                return Err(child.issue(
                    "value",
                    None,
                    None,
                    "Tracker note count differs from declared grid steps.",
                    "Provide exactly one tracker note per grid step.",
                ));
            }
            tracks.push(track);
        }
        Ok(Self { steps, tracks })
    }
    fn write(&self, w: &mut Writer) {
        w.open("trackList", &[]);
        w.leaf("steps", self.steps);
        for track in &self.tracks {
            track.write(w);
        }
        w.close("trackList");
    }
}
impl Track {
    fn read(n: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        n.shape(
            &[],
            &[
                "name",
                "noteTemplate",
                "instrumentId",
                "columns",
                "trackerNotes",
            ],
            &[],
        )?;
        let mut columns = vec![];
        if let Some(list) = n.one("columns") {
            list.shape(&[], &["column", "track"], &["column", "track"])?;
            for child in &list.children {
                columns.push(Column::read(child)?);
            }
        }
        let mut notes = vec![];
        if let Some(list) = n.one("trackerNotes") {
            list.shape(&[], &["trackerNote"], &["trackerNote"])?;
            for child in &list.children {
                notes.push(Note::read(child, &columns, warnings)?);
            }
        }
        Ok(Self {
            name: n.string_or("name", "")?,
            template: n.string_or("noteTemplate", DEFAULT_NOTE_TEMPLATE)?,
            instrument: n.string_or("instrumentId", "1")?,
            columns,
            notes,
        })
    }
    fn write(&self, w: &mut Writer) {
        w.open("track", &[]);
        w.leaf("name", &self.name);
        w.leaf("noteTemplate", &self.template);
        w.leaf("instrumentId", &self.instrument);
        if self.columns.is_empty() {
            w.empty("columns", &[]);
        } else {
            w.open("columns", &[]);
            for column in &self.columns {
                column.write(w);
            }
            w.close("columns");
        }
        if self.notes.is_empty() {
            w.empty("trackerNotes", &[]);
        } else {
            w.open("trackerNotes", &[]);
            for note in &self.notes {
                note.write(w);
            }
            w.close("trackerNotes");
        }
        w.close("track");
    }
}
impl Column {
    fn read(n: &Element) -> Result<Self> {
        n.shape(
            &[],
            &[
                "name",
                "rangeMin",
                "rangeMax",
                "type",
                "restrictedToInteger",
                "usingRange",
                "scale",
                "outputFrequency",
            ],
            &[],
        )?;
        Ok(Self {
            name: n.string_or("name", "col")?,
            min: n
                .one("rangeMin")
                .map(Element::number)
                .transpose()?
                .unwrap_or(0.0),
            max: n
                .one("rangeMax")
                .map(Element::number)
                .transpose()?
                .unwrap_or(0.0),
            kind: match n.one("type").map(|v| v.integer(0, 4)).transpose()? {
                Some(0) => ColumnType::Pitch,
                Some(1) => ColumnType::BluePitch,
                Some(2) => ColumnType::Midi,
                Some(4) => ColumnType::Numeric,
                _ => ColumnType::Text,
            },
            integer: n.bool_or("restrictedToInteger", false)?,
            ranged: n.bool_or("usingRange", false)?,
            scale: n
                .one("scale")
                .map(Scale::read)
                .transpose()?
                .unwrap_or_default(),
            frequency: n.bool_or("outputFrequency", true)?,
        })
    }
    fn validate(&self, n: &Element, value: &str) -> Result<()> {
        self.check_cell(value)
            .map_err(|issue| issue.xml_issue(n, value))
    }

    fn check_cell(&self, value: &str) -> std::result::Result<(), CellIssue> {
        let token = value.trim();
        if token.is_empty() {
            return Ok(());
        }
        let integer = |min, max| {
            token
                .parse::<i64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
        };
        let number = || token.parse::<f64>().ok().filter(|n| n.is_finite());
        match self.kind {
            ColumnType::Pitch => {
                if token.matches('.').count() != 1 {
                    return Err(CellIssue::Pitch);
                }
                number().ok_or(CellIssue::Number)?;
            }
            ColumnType::BluePitch => {
                let (_, degree) = token
                    .split_once('.')
                    .filter(|(a, b)| a.parse::<i32>().is_ok() && b.parse::<i32>().is_ok())
                    .ok_or(CellIssue::BluePitch)?;
                if degree.len() > 1 && degree.starts_with('0') {
                    return Err(CellIssue::PaddedDegree);
                }
            }
            ColumnType::Midi => {
                integer(0, 127).ok_or(CellIssue::Midi)?;
            }
            ColumnType::Numeric => {
                let v = if self.integer {
                    integer(-MAX_SAFE_INTEGER, MAX_SAFE_INTEGER).ok_or(CellIssue::Integer)? as f64
                } else {
                    number().ok_or(CellIssue::Number)?
                };
                if self.ranged && (v < self.min || v > self.max) {
                    return Err(CellIssue::Range);
                }
            }
            ColumnType::Text => {}
        }
        Ok(())
    }

    fn write(&self, w: &mut Writer) {
        w.open("column", &[]);
        w.leaf("name", &self.name);
        w.leaf("rangeMin", number(self.min));
        w.leaf("rangeMax", number(self.max));
        w.leaf("type", self.kind as u8);
        w.leaf("restrictedToInteger", self.integer);
        w.leaf("usingRange", self.ranged);
        self.scale.write(w);
        w.leaf("outputFrequency", self.frequency);
        w.close("column");
    }
}
enum CellIssue {
    Pitch,
    BluePitch,
    PaddedDegree,
    Midi,
    Integer,
    Number,
    Range,
}

impl CellIssue {
    fn xml_issue(self, node: &Element, value: &str) -> Box<Issue> {
        let (member, message, recovery) = match self {
            Self::Pitch => (
                None,
                "Tracker pitch must use decimal pitch notation.",
                "Supply an octave.degree pitch.",
            ),
            Self::BluePitch => (
                None,
                "Blue pitch must contain integral octave and degree values.",
                "Supply an octave.degree pitch.",
            ),
            Self::PaddedDegree => (
                None,
                "Blue pitch degrees use unpadded integers.",
                "Remove redundant degree zero padding.",
            ),
            Self::Midi => (
                Some("@val"),
                "Expected an exact integer between 0 and 127.",
                "Supply an integer within the supported range.",
            ),
            Self::Integer => {
                // This diagnostic uses the XML reader's safe-integer limits.
                return node.issue(
                    "value",
                    Some("#text"),
                    Some(value.trim()),
                    &format!(
                        "Expected an exact integer between {} and {}.",
                        -MAX_SAFE_INTEGER, MAX_SAFE_INTEGER
                    ),
                    "Supply an integer within the supported range.",
                );
            }
            Self::Number => (
                Some("#text"),
                "Expected a complete finite numeric token.",
                "Supply a finite decimal number without trailing content.",
            ),
            Self::Range => (
                None,
                "Tracker numeric cell is outside its column range.",
                "Supply a value within the declared column range.",
            ),
        };
        let value = if member.is_some() {
            value.trim()
        } else {
            value
        };
        node.issue("value", member, Some(value), message, recovery)
    }
}

impl Note {
    fn read(n: &Element, columns: &[Column], warnings: &mut Vec<Issue>) -> Result<Self> {
        n.shape(
            &[],
            &["tied", "off", "field", "pitch", "amp", "otherField"],
            &["field", "otherField"],
        )?;
        let mut cells = vec![];
        for child in &n.children {
            let value = match child.name.as_str() {
                "pitch" | "amp" => child.text()?,
                "field" | "otherField" => {
                    child.shape(&["val"], &[], &[])?;
                    child.attr("val").ok_or_else(|| {
                        child.issue(
                            "value",
                            Some("@val"),
                            None,
                            "Tracker cell value is required.",
                            "Supply a val attribute, including empty text for an inactive cell.",
                        )
                    })?
                }
                _ => continue,
            };
            if let Some(column) = columns.get(cells.len()) {
                column.validate(child, value)?;
            }
            cells.push(value.to_owned());
        }
        if cells.len() != columns.len() {
            let warning = n.issue(
                "SL-TRACKER-CELL-COUNT",
                Some("trackerNote"),
                Some(&format!("{}/{}",cells.len(),columns.len())),
                "Tracker cell count differs from its declared columns.",
                "All ordered cells are retained; type-specific validation applies only to cells with a declared column.",
            );
            warnings.push(warning.warning());
        }
        Ok(Self {
            tied: n.bool_or("tied", false)?,
            off: n.bool_or("off", false)?,
            cells,
        })
    }
    fn write(&self, w: &mut Writer) {
        w.open("trackerNote", &[]);
        w.leaf("tied", self.tied);
        w.leaf("off", self.off);
        for cell in &self.cells {
            w.empty("field", &[("val", cell)]);
        }
        w.close("trackerNote");
    }
}

// Expansion order and defaults follow @blue/data sound-objects/tracker (MIT).
use crate::project::CompileError;
type Generated<T> = std::result::Result<T, CompileError>;

fn invalid(message: &str) -> CompileError {
    CompileError::new(
        "/blueData/score/soundObject/soundLayer/soundObject/trackList",
        message,
    )
}

// Charge all template scans and growth before allocating. Cell values can
// contain later placeholders, so even a single row can expand exponentially.
fn substitute(text: &mut String, key: &str, value: &str, remaining: &mut usize) -> Generated<()> {
    let limit = || invalid("Tracker template expansion exceeds the work limit.");
    *remaining = remaining
        .checked_sub(text.len() + key.len())
        .ok_or_else(limit)?;
    let count = text.matches(key).count();
    if count != 0 {
        let bytes = count.checked_mul(value.len()).ok_or_else(limit)?;
        *remaining = remaining.checked_sub(bytes).ok_or_else(limit)?;
        *text = text.replace(key, value);
    }
    Ok(())
}

impl Column {
    fn output(&self, cell: &str) -> Generated<String> {
        let value = if cell.trim().is_empty() {
            match self.kind {
                ColumnType::Pitch | ColumnType::BluePitch => "8.00".to_owned(),
                ColumnType::Midi => "60".to_owned(),
                ColumnType::Text => String::new(),
                ColumnType::Numeric => number(if self.integer {
                    self.max.floor()
                } else {
                    self.max
                }),
            }
        } else {
            cell.to_owned()
        };
        if !matches!(self.kind, ColumnType::BluePitch) || !self.frequency {
            return Ok(value);
        }
        let bad = || invalid("Invalid tracker scale pitch or non-finite frequency.");
        let (octave, degree) = value.trim().split_once('.').ok_or_else(bad)?;
        let degree = degree.parse::<i64>().map_err(|_| bad())?;
        let count = self.scale.ratios.len() as i64;
        // TypeScript's negative wrap indexes past the last ratio for
        // exact negative octaves. Diagnose its non-finite result.
        if degree < 0 && degree % count == 0 {
            return Err(bad());
        }
        let exponent = octave
            .parse::<i64>()
            .map_err(|_| bad())?
            .checked_add(degree.div_euclid(count))
            .and_then(|oct| oct.checked_sub(8))
            .ok_or_else(bad)?;
        let ratio = self.scale.ratios[degree.rem_euclid(count) as usize];
        let frequency = self.scale.octave.powf(exponent as f64) * self.scale.base * ratio;
        if !frequency.is_finite() || frequency <= 0. {
            return Err(bad());
        }
        Ok(number(frequency))
    }
}

impl Note {
    fn boundary(&self) -> bool {
        self.off || self.cells.iter().any(|cell| !cell.is_empty())
    }
}

pub(super) struct TrackerRow {
    pub(super) track: usize,
    pub(super) step: usize,
    pub(super) text: String,
}

impl Tracker {
    pub(super) fn generate(&self, budget: usize) -> Generated<(Vec<TrackerRow>, f64)> {
        let mut events = Vec::new();
        let mut remaining = 64 * 1024 * 1024;
        let speed = self.steps_per_beat as f64;
        for (track_index, track) in self.grid.tracks.iter().enumerate() {
            let mut template = track.template.clone();
            let id = &track.instrument;
            let instrument = if id.trim().parse::<f64>().is_ok() {
                id.clone()
            } else {
                format!("\"{id}\"")
            };
            substitute(&mut template, "<INSTR_ID>", &instrument, &mut remaining)?;
            substitute(&mut template, "<INSTR_NAME>", id, &mut remaining)?;
            let mut boundaries = track
                .notes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.boundary())
                .peekable();
            while let Some((start, note)) = boundaries.next() {
                if note.off {
                    continue;
                }
                if events.len() >= budget {
                    return Err(invalid("Tracker exceeds the event limit."));
                }
                let track_number = track_index + 1;
                let step = start + 1;
                let position = |mut error: CompileError| {
                    error.message = format!(
                        "Tracker track {track_number}, step {step}: {}",
                        error.message
                    );
                    error
                };
                let end = boundaries.peek().map_or(track.notes.len(), |(i, _)| *i);
                let duration = (end - start) as f64 / speed;
                let mut event = template.clone();
                substitute(
                    &mut event,
                    "<START>",
                    &number(start as f64 / speed),
                    &mut remaining,
                )
                .map_err(position)?;
                substitute(
                    &mut event,
                    "<DUR>",
                    &number(if note.tied { -duration } else { duration }),
                    &mut remaining,
                )
                .map_err(position)?;
                for (index, column) in track.columns.iter().enumerate() {
                    let cell = note.cells.get(index).map_or("", String::as_str);
                    substitute(
                        &mut event,
                        &format!("<{}>", column.name),
                        &column.output(cell).map_err(position)?,
                        &mut remaining,
                    )
                    .map_err(position)?;
                }
                // Tracker rows are single notes, not score blocks. Do not let
                // a comment or newline hide the remaining fields from parsing.
                if event.trim().contains(['\n', '\r', ';'])
                    || event.contains("//")
                    || event.contains("/*")
                {
                    return Err(position(invalid(
                        "Expected one uncommented numeric tracker event.",
                    )));
                }
                events.push(TrackerRow {
                    track: track_number,
                    step,
                    text: event,
                });
            }
        }
        // Time behavior uses the complete grid, even with silent trailing rows.
        Ok((events, self.grid.steps as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extreme_octaves_fail_before_integer_overflow() {
        // XML restricts octave and degree to i32. Exercise the wider conversion directly.
        let column = Column {
            name: "pitch".into(),
            min: 0.,
            max: 0.,
            kind: ColumnType::BluePitch,
            integer: false,
            ranged: false,
            scale: Scale::default(),
            frequency: true,
        };
        for pitch in [
            format!("{}.12", i64::MAX),
            format!("{}.0", i64::MIN),
            format!("{}.-1", i64::MIN),
        ] {
            assert!(column.output(&pitch).is_err(), "{pitch}");
        }
    }
}
