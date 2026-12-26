//! Render-local control line resources following @blue/data line-object.ts and
//! zak-line-object.ts (MIT).
use super::{
    CompileError, Content, Generation, GenericInstrument, Note, Object, PlacedEnvelope, Score,
    TimeBehavior, blue_number, finite, java_double,
};
use crate::project::{TableNumbers, bsb::Line};
use std::collections::HashMap;
use std::fmt::Write;

const PATH: &str = "/blueData/score/soundObject/soundLayer/soundObject/line";
const ZAK_PATH: &str = "/blueData/score/soundObject/soundLayer/soundObject/zakline";

fn requires_resource(path: &'static str, resource: &str) -> CompileError {
    let kind = if path == ZAK_PATH {
        "ZakLineObject"
    } else {
        "LineObject"
    };
    CompileError::new(
        path,
        format!("{kind} requires an available timeline {resource}."),
    )
}

#[derive(Clone, Copy)]
pub(super) enum LineSource<'a> {
    Named(&'a [Line]),
    Zak(&'a [(i64, Line)]),
}

enum Target<'a> {
    Named(&'a str),
    Zak(i64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NestedResources {
    All,
    Zak,
}

impl<'a> LineSource<'a> {
    fn path(&self) -> &'static str {
        match self {
            Self::Named(_) => PATH,
            Self::Zak(_) => ZAK_PATH,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Named(lines) => lines.len(),
            Self::Zak(lines) => lines.len(),
        }
    }

    fn lines(self) -> impl Iterator<Item = (Target<'a>, &'a Line)> {
        let (named, zak) = match self {
            Self::Named(lines) => (lines, &[][..]),
            Self::Zak(lines) => (&[][..], lines),
        };
        named
            .iter()
            .map(|line| (Target::Named(line.name.as_str()), line))
            .chain(
                zak.iter()
                    .map(|(channel, line)| (Target::Zak(*channel), line)),
            )
    }
}

pub(super) struct LineResources {
    cursor: Option<TableNumbers>,
    bodies: HashMap<String, u32>,
    voices: HashMap<String, String>,
    zak_voices: HashMap<i64, String>,
    pub(super) tables: String,
    pub(super) absolute_zak: bool,
    points_left: usize,
}

impl LineResources {
    pub(super) fn new(cursor: Option<TableNumbers>) -> Self {
        Self {
            absolute_zak: cursor.is_some(),
            cursor,
            bodies: HashMap::new(),
            voices: HashMap::new(),
            zak_voices: HashMap::new(),
            tables: String::new(),
            points_left: 1_000_000,
        }
    }

    pub(super) fn next_audio_table(&mut self) -> Option<u32> {
        self.cursor.as_mut().and_then(TableNumbers::next_audio)
    }

    fn table(
        &mut self,
        line: &Line,
        first: &mut bool,
        path: &'static str,
    ) -> Result<u32, CompileError> {
        self.points_left = self
            .points_left
            .checked_sub(line.points.len())
            .ok_or_else(|| CompileError::new(path, "Line render exceeds one million points."))?;
        // The XML owner verifies nondecreasing x. Equal times encode jumps.
        let mut body = String::from(" 0 16384 -7");
        let mut last = 0.;
        for (i, &(x, y)) in line.points.iter().enumerate() {
            let at = finite(x * 16384.)?;
            if i > 0 {
                let samples = finite(at - last)?.max(0.);
                if samples > f64::from(i32::MAX) {
                    return Err(CompileError::new(
                        path,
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
            .ok_or_else(|| requires_resource(path, "table number"))?;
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
        check: NestedResources,
    ) -> Result<(), CompileError> {
        *left = left
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "Too many nested score objects."))?;
        match &source.content {
            // Filtering in the parent clock could discard a source whose
            // later repetition falls inside the requested render window.
            Content::EmbeddedCsd(_) => return Err(super::embedded_csd_unsupported()),
            Content::Machine(m)
                if check == NestedResources::All
                    && m.output == "AUDIO"
                    && !m.template.parameters().is_empty() =>
            {
                return Err(CompileError::new(
                    "/blueData/score",
                    "Machine automation requires an untransformed audio placement.",
                ));
            }
            Content::Lines(lines)
                if check == NestedResources::All && lines.iter().any(|l| !l.points.is_empty()) =>
            {
                return Err(CompileError::new(
                    PATH,
                    "LineObject inside a transformed group requires an unclipped timeline placement.",
                ));
            }
            Content::Zak { lines, .. } if lines.iter().any(|(_, l)| !l.points.is_empty()) => {
                return Err(CompileError::new(
                    ZAK_PATH,
                    "ZakLineObject inside a transformed group requires an unclipped timeline placement.",
                ));
            }
            Content::Instance(id) if id != "null" => {
                if let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) {
                    self.check_nested_resources(target, left, check)?;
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
                        self.check_nested_resources(child, left, check)?;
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
    ) -> Result<Option<LineSource<'a>>, CompileError> {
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
            Content::Lines(lines) if supported => Ok(Some(LineSource::Named(lines))),
            Content::Lines(_) => Err(CompileError::new(
                PATH,
                "Unsupported LineObject instance timing or processors.",
            )),
            Content::Zak { lines, .. } if supported => Ok(Some(LineSource::Zak(lines))),
            Content::Zak { .. } => Err(CompileError::new(
                ZAK_PATH,
                "Unsupported ZakLineObject instance timing or processors.",
            )),
            _ => Ok(None),
        }
    }
}

impl Generation<'_, '_> {
    fn line_instrument(
        &mut self,
        target: &Target<'_>,
        path: &'static str,
    ) -> Result<String, CompileError> {
        let cached = match target {
            Target::Named(name) => self.lines.voices.get(*name),
            Target::Zak(channel) => self.lines.zak_voices.get(channel),
        };
        if let Some(id) = cached {
            return Ok(id.clone());
        }
        if self.next.is_none() {
            return Err(requires_resource(path, "instrument"));
        }
        let text = match target {
            Target::Named(name) => {
                if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err(CompileError::new(
                        path,
                        "Expected a Csound control variable suffix.",
                    ));
                }
                format!("kphase line p4, p3, p5\ngk{name}\ttablei kphase, p6, 1")
            }
            Target::Zak(channel) => {
                format!("kphase line p4, p3, p5\nkline\ttablei kphase, p6, 1\nzkw kline, {channel}")
            }
        };
        let id = self.reserve(&GenericInstrument::audio("untitled", text))?;
        // A named control such as "zak3" and Zak channel 3 have different
        // outputs even when their curves share the same table.
        match target {
            Target::Named(name) => self.lines.voices.insert((*name).into(), id.clone()),
            Target::Zak(channel) => self.lines.zak_voices.insert(*channel, id.clone()),
        };
        Ok(id)
    }

    pub(super) fn render_lines(
        &mut self,
        source: LineSource<'_>,
        at: f64,
        length: f64,
        start: f64,
        end: f64,
    ) -> Result<Vec<Note>, CompileError> {
        let zak = matches!(source, LineSource::Zak(_));
        let absolute = zak && self.lines.absolute_zak;
        let (at, start, end) = if absolute {
            // An unscaled parent may have passed an open local end even
            // when the absolute window clips a child past the parent's span.
            let (start, end) = self.window;
            (finite(self.beat_origin + at)?, start, end)
        } else {
            (at, start, end)
        };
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
        let path = source.path();
        self.budget = self
            .budget
            .checked_sub(source.len())
            .ok_or_else(|| CompileError::new(path, "Too many line placements."))?;
        let duration = finite(until - from)?;
        let placed = if absolute {
            finite(onset - self.beat_origin)?
        } else {
            onset
        };
        let mut first = true;
        let mut notes = Vec::new();
        for (target, line) in source.lines().filter(|(_, line)| !line.points.is_empty()) {
            let table = self.lines.table(line, &mut first, path)?;
            let instrument = self.line_instrument(&target, path)?;
            notes.push(Note {
                envelope: zak.then_some(PlacedEnvelope::Zak {
                    onset: absolute.then_some(onset),
                }),
                private_instrument_target: zak,
                instrument,
                start: placed,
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
