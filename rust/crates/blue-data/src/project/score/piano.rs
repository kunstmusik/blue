//! PianoRoll pitch and template expansion. The scale is shared with MIDI input.
mod audition;
mod editing;
mod tuning;
use crate::project::format::is_ecmascript_whitespace;
pub use audition::{PianoAuditionField, PianoAuditionNote, PianoAuditionPitch};
pub use editing::{
    PatternSourcePianoRollPatch, PianoFieldDefinition, PianoFieldType, PianoFieldValue,
    PianoNoteClipboard, PianoNoteDetails, PianoNoteMove, PianoNotePaste, PianoNoteProjection,
    PianoNoteResize, PianoRollEdit, PianoRollOwner, PianoRollPatch, PianoRollProjection,
    PianoRollTarget, PianoRollZoom,
};
pub(in crate::project) use editing::{PianoRollAction, swap_direct_notes};
use tuning::octave_factor;

use super::super::{
    CompileError,
    midi::Scale,
    timing::{DISPLAYS, SNAP_VALUES, nearest_snap, ruler_interval},
    xml::number,
};
use super::{Element, Issue, MAX_SCORE_EVENT_BYTES, Result, Writer};
use std::borrow::Cow;

pub(super) const FIELDS: &[&str] = &[
    "noteTemplate",
    "instrumentId",
    "scale",
    "pchGenerationMethod",
    "transposition",
    "pixelSecond",
    "noteHeight",
    "snapEnabled",
    "snapValueEnum",
    "snapValue",
    "timeDisplay",
    "timeUnit",
    "useGlobalRuler",
    "primaryTimeDisplay",
    "secondaryTimeDisplay",
    "secondaryRulerEnabled",
    "fieldDef",
    "pianoNote",
];
const DEFAULT_NOTE_TEMPLATE: &str = "i <INSTR_ID> <START> <DUR> <FREQ> <AMP>";

#[derive(Retained, Clone, Debug)]
pub(super) struct Piano {
    template: String,
    instrument: String,
    scale: Scale,
    method: i64,
    transpose: i64,
    pixel: i64,
    height: i64,
    snap: bool,
    snap_value: String,
    historical_ruler: Option<i32>,
    global: bool,
    primary: String,
    secondary: String,
    secondary_enabled: bool,
    defs: Vec<PianoFieldDefinition>,
    events: Vec<Event>,
}
impl PianoFieldDefinition {
    fn convert(&self, value: f64) -> Option<f64> {
        // Match Math.round, including negative ties and values just below a tie.
        let converted = if self.field_type == PianoFieldType::Continuous {
            value
        } else if value.fract() == -0.5 {
            value.ceil()
        } else {
            value.round()
        };
        // Canonical XML writes the converted value and checks it against these
        // same bounds on reload.
        (self.min_value..=self.max_value)
            .contains(&converted)
            .then_some(converted)
    }
}

#[derive(Retained, Clone, Debug)]
struct Event {
    octave: i64,
    degree: i64,
    start: f64,
    duration: f64,
    template: Option<String>,
    values: Vec<(usize, f64)>,
}

impl Event {
    fn field_values_in_definition_order(&self) -> Vec<f64> {
        let mut values = vec![0.; self.values.len()];
        for &(definition, value) in &self.values {
            values[definition] = value;
        }
        values
    }
}

fn note_template_override<'a>(template: &'a str, inherited: &str) -> Option<&'a str> {
    (!template.is_empty() && template != inherited).then_some(template)
}

// SL-H10: a historical TypeScript writer emitted an empty scale before
// the actual tuning. Keep both original paths for diagnostics.
fn read_scale(node: &Element, warnings: &mut Vec<Issue>) -> Result<Scale> {
    let mut scales = node.many("scale");
    let Some(first) = scales.next() else {
        return Ok(Scale::default());
    };
    let Some(second) = scales.next() else {
        return Scale::read(first);
    };
    if scales.next().is_some()
        || !first.attributes.is_empty()
        || !first.children.is_empty()
        || !first.content.chars().all(is_ecmascript_whitespace)
        || second.children.is_empty()
    {
        return Err(second.issue(
            "cardinality",
            None,
            None,
            "Duplicate piano-roll scales.",
            "Keep one populated scale.",
        ));
    }
    warnings.push(
        first
            .issue(
                "SL-H10",
                None,
                None,
                "Historical empty serializer scale placeholder normalized.",
                "Empty serializer placeholder removed; the populated scale is preserved.",
            )
            .warning(),
    );
    Scale::read(second)
}

fn integer(node: &Element, name: &str, default: i64, min: i64, max: i64) -> Result<i64> {
    Ok(node
        .one(name)
        .map(|f| f.integer(min, max))
        .transpose()?
        .unwrap_or(default))
}

impl Piano {
    pub(super) fn authored() -> Self {
        Self {
            template: DEFAULT_NOTE_TEMPLATE.into(),
            instrument: "1".into(),
            scale: Scale::default(),
            method: 0,
            transpose: 0,
            pixel: 64,
            height: 15,
            snap: true,
            snap_value: "SIXTEENTH".into(),
            historical_ruler: None,
            global: false,
            primary: "BBF".into(),
            secondary: "TIME".into(),
            secondary_enabled: false,
            defs: vec![PianoFieldDefinition {
                field_name: "AMP".into(),
                field_type: PianoFieldType::Continuous,
                min_value: 0.,
                max_value: 1.,
                default_value: 1.,
            }],
            events: vec![],
        }
    }

    pub(super) fn note_count(&self) -> usize {
        self.events.len()
    }

    pub fn read(n: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let template = n.string_or("noteTemplate", DEFAULT_NOTE_TEMPLATE)?;
        let mut defs: Vec<PianoFieldDefinition> = vec![];
        for f in n.many("fieldDef") {
            f.shape(&["name", "fieldType", "min", "max", "default"], &[], &[])?;
            let name = f.require_attr("name")?.to_owned();
            let field_type = match f.require_attr("fieldType")? {
                "CONTINUOUS" => PianoFieldType::Continuous,
                "DISCRETE" => PianoFieldType::Discrete,
                _ => return Err(f.unsupported("field type")),
            };
            let min = f.attr_number("min")?;
            let max = f.attr_number("max")?;
            let default = f.attr_number("default")?;
            if !(min..=max).contains(&default)
                || name.is_empty()
                || defs.iter().any(|d| d.field_name == name)
            {
                return Err(f.unsupported("invalid field definition"));
            }
            defs.push(PianoFieldDefinition {
                field_name: name,
                field_type,
                min_value: min,
                max_value: max,
                default_value: default,
            });
        }
        let mut events = vec![];
        for p in n.many("pianoNote") {
            p.shape(
                &[],
                &[
                    "octave",
                    "scaleDegree",
                    "start",
                    "duration",
                    "noteTemplate",
                    "field",
                ],
                &["field"],
            )?;
            let mut seen = vec![false; defs.len()];
            let mut values = Vec::with_capacity(defs.len());
            for f in p.many("field") {
                f.shape(&["name", "val"], &[], &[])?;
                let name = f.require_attr("name")?;
                let Some(i) = defs.iter().position(|d| d.field_name == name) else {
                    return Err(f.unsupported("unknown piano field"));
                };
                let v = f.attr_number("val")?;
                if !(defs[i].min_value..=defs[i].max_value).contains(&v) || seen[i] {
                    return Err(f.unsupported("duplicate or out-of-range field"));
                }
                let converted = defs[i].convert(v).ok_or_else(|| {
                    f.issue(
                        "value",
                        Some("@val"),
                        f.attr("val"),
                        "Piano note field value rounds outside its declared range.",
                        "Supply a value that stays in range after rounding.",
                    )
                })?;
                seen[i] = true;
                values.push((i, converted));
            }
            // Authored fields retain their relative order. Missing values
            // are appended from the declaration list in definition order.
            for (i, d) in defs.iter().enumerate() {
                if !seen[i] {
                    let converted = d.convert(d.default_value).ok_or_else(|| {
                        p.issue(
                            "value",
                            Some("field"),
                            Some(&d.field_name),
                            "Missing piano note field has a default that rounds outside its declared range.",
                            "Supply an explicit field value that stays in range after rounding.",
                        )
                    })?;
                    values.push((i, converted));
                }
            }
            let duration = p
                .one("duration")
                .map(Element::number)
                .transpose()?
                .unwrap_or(1.);
            if duration < 0. {
                return Err(p.unsupported("negative note duration"));
            }
            events.push(Event {
                octave: integer(p, "octave", 8, i32::MIN.into(), i32::MAX.into())?,
                degree: integer(p, "scaleDegree", 0, i32::MIN.into(), i32::MAX.into())?,
                start: p
                    .one("start")
                    .map(Element::number)
                    .transpose()?
                    .unwrap_or_default(),
                duration,
                template: p
                    .one("noteTemplate")
                    .map(Element::text)
                    .transpose()?
                    .and_then(|text| note_template_override(text, &template))
                    .map(str::to_owned),
                values,
            });
        }
        let display = |field, default| -> Result<String> {
            let value = n.string_or(field, default)?;
            if !DISPLAYS.contains(&value.as_str()) {
                return Err(n.unsupported("time display"));
            }
            Ok(value)
        };
        let mut snap_value = n.string_or("snapValueEnum", "SIXTEENTH")?;
        if snap_value == "QUARTER" {
            snap_value = "SIXTEENTH".into();
        }
        if !SNAP_VALUES.contains(&snap_value.as_str()) {
            return Err(n.required("snapValueEnum")?.issue(
                "value",
                None,
                Some(&snap_value),
                "Unsupported piano-roll snap value.",
                "Choose a supported snap enum.",
            ));
        }
        if let Some(old) = n.one("snapValue") {
            let value = old.number()?;
            if value <= 0.0 {
                return Err(old.issue(
                    "value",
                    None,
                    Some(&number(value)),
                    "Historical snap interval must be positive.",
                    "Supply a positive snap interval.",
                ));
            }
            let converted = nearest_snap(value);
            if n.one("snapValueEnum").is_some() && converted != snap_value {
                return Err(old.issue(
                    "conflict",
                    None,
                    None,
                    "Conflicting snap representations.",
                    "Keep equivalent snap settings.",
                ));
            }
            snap_value = converted.into();
        }
        let mut primary = display("primaryTimeDisplay", "BBF")?;
        if let Some(old) = n.one("timeDisplay") {
            let converted = if old.integer(0, 1)? == 0 {
                "TIME"
            } else {
                "BEATS"
            };
            if n.one("primaryTimeDisplay").is_some() && converted != primary {
                return Err(old.issue(
                    "conflict",
                    None,
                    None,
                    "Conflicting ruler display representations.",
                    "Keep equivalent primary ruler settings.",
                ));
            }
            primary = converted.into();
        }
        Ok(Self {
            template,
            instrument: n.string_or("instrumentId", "1")?,
            method: integer(n, "pchGenerationMethod", 0, 0, 2)?,
            transpose: integer(n, "transposition", 0, i32::MIN.into(), i32::MAX.into())?,
            pixel: integer(n, "pixelSecond", 64, 1, i32::MAX.into())?,
            height: integer(n, "noteHeight", 15, 1, i32::MAX.into())?,
            snap: n.bool_or("snapEnabled", true)?,
            snap_value,
            global: n.bool_or("useGlobalRuler", false)?,
            primary,
            historical_ruler: n.one("timeUnit").map(ruler_interval).transpose()?,
            secondary: display("secondaryTimeDisplay", "TIME")?,
            secondary_enabled: n.bool_or("secondaryRulerEnabled", false)?,
            scale: read_scale(n, warnings)?,
            defs,
            events,
        })
    }
    pub fn write(&self, w: &mut Writer) {
        w.leaf("noteTemplate", &self.template);
        w.leaf("instrumentId", &self.instrument);
        self.scale.write(w);
        w.leaf("pchGenerationMethod", self.method);
        w.leaf("transposition", self.transpose);
        w.leaf("pixelSecond", self.pixel);
        w.leaf("noteHeight", self.height);
        w.leaf("snapEnabled", self.snap);
        w.leaf("snapValueEnum", &self.snap_value);
        w.leaf("useGlobalRuler", self.global);
        w.leaf("primaryTimeDisplay", &self.primary);
        w.leaf("secondaryTimeDisplay", &self.secondary);
        w.leaf("secondaryRulerEnabled", self.secondary_enabled);
        if let Some(interval) = self.historical_ruler {
            w.leaf("timeUnit", interval);
        }
        for d in &self.defs {
            w.empty(
                "fieldDef",
                &[
                    ("name", &d.field_name),
                    (
                        "fieldType",
                        match d.field_type {
                            PianoFieldType::Continuous => "CONTINUOUS",
                            PianoFieldType::Discrete => "DISCRETE",
                        },
                    ),
                    ("min", &number(d.min_value)),
                    ("max", &number(d.max_value)),
                    ("default", &number(d.default_value)),
                ],
            );
        }
        for n in &self.events {
            w.open("pianoNote", &[]);
            w.leaf("octave", n.octave);
            w.leaf("scaleDegree", n.degree);
            w.leaf("start", number(n.start));
            w.leaf("duration", number(n.duration));
            if let Some(t) = &n.template {
                w.leaf("noteTemplate", t);
            }
            for &(index, v) in &n.values {
                let d = &self.defs[index];
                w.empty("field", &[("name", &d.field_name), ("val", &number(v))]);
            }
            w.close("pianoNote");
        }
    }

    fn uses_midi(&self) -> bool {
        self.method == 2
    }

    fn degree_count(&self) -> usize {
        if self.uses_midi() {
            12
        } else {
            self.scale.ratios.len()
        }
    }

    pub(super) fn qualifies_scheduled_template(&self, target: u32, track: bool) -> bool {
        let target = target.to_string();
        let qualified = |template: &str| {
            let template = template.trim();
            if template.contains(['\r', '\n']) {
                return false;
            }
            let Some(body) = template.strip_prefix('i') else {
                return false;
            };
            let mut fields = body.split_whitespace();
            let instrument = fields.next();
            let instrument = match instrument {
                Some("<INSTR_ID>") => self.instrument.trim(),
                Some(id) => id,
                None => return false,
            };
            let matches_target =
                instrument == target || (track && instrument.parse::<u32>().is_ok_and(|id| id > 0));
            matches_target
                && fields.next() == Some("<START>")
                && fields.next() == Some("<DUR>")
                && fields.clone().count() >= 2
                && fields.all(|field| {
                    field.parse::<f64>().is_ok_and(f64::is_finite)
                        || field == "<FREQ>"
                        || field
                            .strip_prefix('<')
                            .and_then(|name| name.strip_suffix('>'))
                            .is_some_and(|name| self.defs.iter().any(|def| def.field_name == name))
                })
        };
        qualified(&self.template)
            && self
                .events
                .iter()
                .all(|note| note.template.as_deref().is_none_or(qualified))
    }

    pub fn lines(&self) -> impl Iterator<Item = std::result::Result<String, CompileError>> + '_ {
        self.lines_for(&self.events)
    }

    fn lines_for<'a>(
        &'a self,
        events: &'a [Event],
    ) -> impl Iterator<Item = std::result::Result<String, CompileError>> + 'a {
        let count = self.degree_count() as i64;
        // Match Electron's trimmed decimal-prefix test for <INSTR_ID>.
        // <INSTR_NAME> still expands to the exact authored string.
        let trimmed = self.instrument.trim_matches(is_ecmascript_whitespace);
        let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
        let numeric_id = unsigned.as_bytes().first().is_some_and(u8::is_ascii_digit);
        let malformed_name = invalid_instrument_text(&self.instrument);
        let needs_quotes = trimmed.chars().any(char::is_whitespace)
            || trimmed.contains(';')
            || trimmed.contains("//");
        let malformed_id = invalid_instrument_text(trimmed) || (numeric_id && needs_quotes);
        events.iter().map(move |n| {
            let pitch = n.degree + self.transpose;
            let octave = n.octave + pitch.div_euclid(count);
            let degree = pitch.rem_euclid(count);
            let frequency = match self.method {
                // Blue's PCH spelling retains the terminal degree at an
                // exact downward wrap. Frequency and MIDI use normalized pitch.
                1 if pitch < 0 && degree == 0 => format!("{}.{count}", octave - 1),
                1 => format!("{octave}.{degree}"),
                2 => (octave * 12 + degree).to_string(),
                _ => {
                    let hz = octave_factor(self.scale.octave, octave - 8)
                        * self.scale.base
                        * self.scale.ratios[degree as usize];
                    if !hz.is_finite() {
                        return Err(CompileError::new(
                            "/blueData/score/pianoNote",
                            "Frequency overflow.",
                        ));
                    }
                    number(hz)
                }
            };
            let template = n
                .template
                .as_ref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&self.template);
            if template.len() > MAX_SCORE_EVENT_BYTES {
                return Err(template_expansion_limit());
            }
            let mut text = Cow::Borrowed(template.as_str());
            if text.contains("<INSTR_ID>") {
                if malformed_id {
                    return Err(CompileError::new(
                        "/blueData/score/pianoNote",
                        "Piano roll instrument ID cannot be rendered as a single score field.",
                    ));
                }
                if numeric_id {
                    substitute(&mut text, "<INSTR_ID>", &[trimmed])?;
                } else {
                    substitute(&mut text, "<INSTR_ID>", &["\"", trimmed, "\""])?;
                }
            }
            // Substitutions can introduce later placeholders, so inspect the
            // current template before substituting the raw instrument name.
            if text.contains("<INSTR_NAME>")
                && (malformed_name || (needs_quotes && unquoted_name_target(&text)))
            {
                return Err(CompileError::new(
                    "/blueData/score/pianoNote",
                    "Piano roll instrument name cannot be rendered as a single score field.",
                ));
            }
            substitute(&mut text, "<INSTR_NAME>", &[&self.instrument])?;
            substitute(&mut text, "<START>", &[&number(n.start)])?;
            substitute(&mut text, "<DUR>", &[&number(n.duration)])?;
            substitute(&mut text, "<FREQ>", &[&frequency])?;
            for &(index, v) in &n.values {
                let field = &self.defs[index];
                if field.field_name.len().saturating_add(2) <= text.len() {
                    substitute(&mut text, &format!("<{}>", field.field_name), &[&number(v)])?;
                }
            }
            Ok(text.into_owned())
        })
    }
}

// A raw name in p1 must not supply its own p2, p3 or comment. Explicitly
// quoted targets keep ordinary spaces and comment delimiters as name data.
fn unquoted_name_target(template: &str) -> bool {
    template.lines().any(|line| {
        line.trim_start()
            .strip_prefix('i')
            .and_then(|body| body.split_whitespace().next())
            .is_some_and(|p1| !p1.starts_with('"') && p1.contains("<INSTR_NAME>"))
    })
}

fn invalid_instrument_text(value: &str) -> bool {
    value.contains(['"', '\\', '\u{2028}', '\u{2029}']) || value.chars().any(char::is_control)
}

fn template_expansion_limit() -> CompileError {
    CompileError::new(
        "/blueData/score/pianoNote",
        "Piano roll note template expansion exceeds 16 MiB.",
    )
}

fn substitute(
    text: &mut Cow<'_, str>,
    key: &str,
    replacement: &[&str],
) -> std::result::Result<(), CompileError> {
    let count = text.matches(key).count();
    if count == 0 {
        return Ok(());
    }
    let replacement_len = replacement
        .iter()
        .try_fold(0usize, |len, part| len.checked_add(part.len()));
    // Non-overlapping matched keys cannot occupy more bytes than text.
    let unchanged = text.len() - count * key.len();
    let len = replacement_len
        .and_then(|bytes| bytes.checked_mul(count))
        .and_then(|bytes| unchanged.checked_add(bytes))
        .filter(|&bytes| bytes <= MAX_SCORE_EVENT_BYTES)
        .ok_or_else(template_expansion_limit)?;

    let mut expanded = String::with_capacity(len);
    let mut end = 0;
    for (offset, _) in text.match_indices(key) {
        expanded.push_str(&text[end..offset]);
        for part in replacement {
            expanded.push_str(part);
        }
        end = offset + key.len();
    }
    expanded.push_str(&text[end..]);
    *text = Cow::Owned(expanded);
    Ok(())
}
