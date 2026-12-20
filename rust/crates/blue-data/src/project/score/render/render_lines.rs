//! Render-local LineObject resources following @blue/data line-object.ts (MIT).
use super::{
    CompileError, Content, Generation, GenericInstrument, Note, Object, Score, TimeBehavior,
    blue_number, finite, java_double,
};
use crate::project::{TableNumbers, bsb::Line};
use std::collections::HashMap;
use std::fmt::Write;

const PATH: &str = "/blueData/score/soundObject/soundLayer/soundObject/line";

pub(super) struct LineResources {
    cursor: Option<TableNumbers>,
    bodies: HashMap<String, u32>,
    voices: HashMap<String, String>,
    pub(super) tables: String,
    points_left: usize,
}

impl LineResources {
    pub(super) fn new(cursor: Option<TableNumbers>) -> Self {
        Self {
            cursor,
            bodies: HashMap::new(),
            voices: HashMap::new(),
            tables: String::new(),
            points_left: 1_000_000,
        }
    }

    pub(super) fn next_audio_table(&mut self) -> Option<u32> {
        self.cursor.as_mut().and_then(TableNumbers::next_audio)
    }

    fn table(&mut self, line: &Line, first: &mut bool) -> Result<u32, CompileError> {
        self.points_left = self
            .points_left
            .checked_sub(line.points.len())
            .ok_or_else(|| CompileError::new(PATH, "Line render exceeds one million points."))?;
        // The XML owner verifies nondecreasing x. Equal times encode jumps.
        let mut body = String::from(" 0 16384 -7");
        let mut last = 0.;
        for (i, &(x, y)) in line.points.iter().enumerate() {
            let at = finite(x * 16384.)?;
            if i > 0 {
                let samples = finite(at - last)?.max(0.);
                if samples > f64::from(i32::MAX) {
                    return Err(CompileError::new(
                        PATH,
                        "Line segment exceeds the GEN07 sample range.",
                    ));
                }
                write!(body, " {}", blue_number(samples)).unwrap();
            }
            write!(body, " {}", blue_number(y)).unwrap();
            last = at;
        }
        if let Some(id) = self.bodies.get(&body) {
            return Ok(*id);
        }
        let id = self
            .cursor
            .as_mut()
            .and_then(Iterator::next)
            .ok_or_else(|| {
                CompileError::new(
                    PATH,
                    "LineObject requires an available timeline table number.",
                )
            })?;
        // CompileData.appendTables separates nonempty per-object buffers.
        if *first && !self.tables.is_empty() {
            self.tables.push('\n');
        }
        *first = false;
        writeln!(self.tables, "f{id}{body}").unwrap();
        self.bodies.insert(body, id);
        Ok(id)
    }
}

impl Score {
    // Relative phases and envelopes cannot be inferred from a clipped group
    // before the group time transform. Detect it before window filtering can
    // discard a source that would appear in the final selected span.
    pub(super) fn check_nested_resources(
        &self,
        source: &Object,
        left: &mut usize,
    ) -> Result<(), CompileError> {
        *left = left
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "Too many nested score objects."))?;
        match &source.content {
            Content::Machine(m) if m.output == "AUDIO" && !m.template.parameters().is_empty() => {
                return Err(CompileError::new(
                    "/blueData/score",
                    "Machine automation requires an untransformed audio placement.",
                ));
            }
            Content::Lines(lines) if lines.iter().any(|l| !l.points.is_empty()) => {
                return Err(CompileError::new(
                    PATH,
                    "LineObject inside a transformed group requires an unclipped timeline placement.",
                ));
            }
            Content::Instance(id) if id != "null" => {
                if let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) {
                    self.check_nested_resources(target, left)?;
                }
            }
            Content::Poly(group) => {
                let solo = group.has_solo();
                for layer in group
                    .layers
                    .iter()
                    .filter(|l| !l.muted && (!solo || l.solo))
                {
                    for child in &layer.objects {
                        self.check_nested_resources(child, left)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Instances normally normalize notes after generation. A clipped control
    // line instead needs its phase relative to the full placed duration.
    pub(super) fn line_source<'a>(
        &'a self,
        object: &'a Object,
    ) -> Result<Option<&'a [Line]>, CompileError> {
        let mut source = object;
        let mut supported = true;
        while let Content::Instance(id) = &source.content {
            if id == "null" {
                return Ok(None);
            }
            let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) else {
                return Ok(None);
            };
            supported &= source.basic.chain.0.is_empty()
                && (source.basic.behavior == TimeBehavior::Scale
                    || (source.basic.behavior == TimeBehavior::None
                        && source.basic.duration.beats == target.basic.duration.beats));
            source = target;
        }
        match &source.content {
            Content::Lines(lines) if supported => Ok(Some(lines)),
            Content::Lines(_) => Err(CompileError::new(
                PATH,
                "Unsupported LineObject instance timing or processors.",
            )),
            _ => Ok(None),
        }
    }
}

impl Generation<'_, '_> {
    pub(super) fn render_lines(
        &mut self,
        lines: &[Line],
        at: f64,
        length: f64,
        start: f64,
        end: f64,
    ) -> Result<Vec<Note>, CompileError> {
        let onset = at.max(start);
        let from = finite(onset - at)?;
        let until = if end > start {
            finite(end - at)?.min(length)
        } else {
            length
        };
        if until <= from {
            return Ok(vec![]);
        }
        self.budget = self
            .budget
            .checked_sub(lines.len())
            .ok_or_else(|| CompileError::new(PATH, "Too many line placements."))?;
        let duration = finite(until - from)?;
        let mut first = true;
        let mut notes = Vec::new();
        for line in lines.iter().filter(|line| !line.points.is_empty()) {
            let table = self.lines.table(line, &mut first)?;
            let name = &line.name;
            if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') || name.is_empty() {
                return Err(CompileError::new(
                    PATH,
                    "Expected a Csound control variable suffix.",
                ));
            }
            let instrument = if let Some(id) = self.lines.voices.get(name) {
                id.clone()
            } else {
                if self.next.is_none() {
                    return Err(CompileError::new(
                        PATH,
                        "LineObject requires an available timeline instrument.",
                    ));
                }
                let text = format!("kphase line p4, p3, p5\ngk{name}\ttablei kphase, p6, 1");
                let id = self.reserve(&GenericInstrument::audio("untitled", text))?;
                self.lines.voices.insert(name.clone(), id.clone());
                id
            };
            notes.push(Note {
                envelope: None,
                private_instrument_target: false,
                instrument,
                start: onset,
                duration,
                p2: None,
                p3: java_double(duration),
                tied: false,
                fields: vec![
                    blue_number(from / length),
                    blue_number(until / length),
                    table.to_string(),
                ],
            });
        }
        Ok(notes)
    }
}
