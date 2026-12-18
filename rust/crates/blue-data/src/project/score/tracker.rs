//! Tracker grids retain every ordered cell, including historical surplus fields.
use super::{Element, Issue, MAX_SAFE_INTEGER, Result, Writer};
use crate::project::{
    midi::Scale,
    xml::{double, number},
};

#[derive(Clone, Debug)]
pub(super) struct Tracker {
    steps_per_beat: i64,
    duration: Option<f64>,
    grid: Grid,
}
#[derive(Clone, Debug)]
struct Grid {
    steps: i64,
    tracks: Vec<Track>,
}
#[derive(Clone, Debug)]
struct Track {
    name: String,
    template: String,
    instrument: String,
    columns: Vec<Column>,
    notes: Vec<Note>,
}
// Column ordinals are part of the Java tracker XML format.
#[derive(Clone, Copy, Debug)]
enum ColumnType {
    Pitch = 0,
    BluePitch = 1,
    Midi = 2,
    Text = 3,
    Numeric = 4,
}

#[derive(Clone, Debug)]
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
#[derive(Clone, Debug)]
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
            template: n.string_or("noteTemplate", "i <INSTR_ID> <START> <DUR> <pch> <db>")?,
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
        let token = value.trim();
        if token.is_empty() {
            return Ok(());
        }
        let invalid = |msg, recovery| n.issue("value", None, Some(value), msg, recovery);
        match self.kind {
            ColumnType::Pitch => {
                if token.matches('.').count() != 1 {
                    return Err(invalid(
                        "Tracker pitch must use decimal pitch notation.",
                        "Supply an octave.degree pitch.",
                    ));
                }
                n.parse_number(token, "#text")?;
            }
            ColumnType::BluePitch => {
                let (_, degree) = token
                    .split_once('.')
                    .filter(|(a, b)| a.parse::<i32>().is_ok() && b.parse::<i32>().is_ok())
                    .ok_or_else(|| {
                        invalid(
                            "Blue pitch must contain integral octave and degree values.",
                            "Supply an octave.degree pitch.",
                        )
                    })?;
                if degree.len() > 1 && degree.starts_with('0') {
                    return Err(invalid(
                        "Blue pitch degrees use unpadded integers.",
                        "Remove redundant degree zero padding.",
                    ));
                }
            }
            ColumnType::Midi => {
                n.parse_int(token, "@val", 0, 127)?;
            }
            ColumnType::Numeric => {
                let v = if self.integer {
                    n.parse_int(token, "#text", -MAX_SAFE_INTEGER, MAX_SAFE_INTEGER)? as f64
                } else {
                    n.parse_number(token, "#text")?
                };
                if self.ranged && (v < self.min || v > self.max) {
                    return Err(invalid(
                        "Tracker numeric cell is outside its column range.",
                        "Supply a value within the declared column range.",
                    ));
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
