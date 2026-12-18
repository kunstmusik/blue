//! PianoRoll pitch and template expansion. The scale is shared with MIDI input.
use super::super::{
    CompileError,
    midi::Scale,
    timing::{DISPLAYS, SNAP_VALUES},
    xml::number,
};
use super::{Element, Result, Writer};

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
    "useGlobalRuler",
    "primaryTimeDisplay",
    "secondaryTimeDisplay",
    "secondaryRulerEnabled",
    "fieldDef",
    "pianoNote",
];
#[derive(Clone, Debug)]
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
    global: bool,
    primary: String,
    secondary: String,
    secondary_enabled: bool,
    defs: Vec<Field>,
    events: Vec<Event>,
}
#[derive(Clone, Debug)]
struct Field {
    name: String,
    discrete: bool,
    min: f64,
    max: f64,
    default: f64,
}
#[derive(Clone, Debug)]
struct Event {
    octave: i64,
    degree: i64,
    start: f64,
    duration: f64,
    template: Option<String>,
    values: Vec<(usize, f64)>,
}

fn integer(node: &Element, name: &str, default: i64, min: i64, max: i64) -> Result<i64> {
    Ok(node
        .one(name)
        .map(|f| f.integer(min, max))
        .transpose()?
        .unwrap_or(default))
}

impl Piano {
    pub fn read(n: &Element) -> Result<Self> {
        let template = n.string_or("noteTemplate", "i <INSTR_ID> <START> <DUR> <FREQ> <AMP>")?;
        let mut defs: Vec<Field> = vec![];
        for f in n.many("fieldDef") {
            f.shape(&["name", "fieldType", "min", "max", "default"], &[], &[])?;
            let name = f.require_attr("name")?.to_owned();
            let discrete = match f.require_attr("fieldType")? {
                "CONTINUOUS" => false,
                "DISCRETE" => true,
                _ => return Err(f.unsupported("field type")),
            };
            let min = f.attr_number("min")?;
            let max = f.attr_number("max")?;
            let default = f.attr_number("default")?;
            if !(min..=max).contains(&default)
                || name.is_empty()
                || defs.iter().any(|d| d.name == name)
            {
                return Err(f.unsupported("invalid field definition"));
            }
            defs.push(Field {
                name,
                discrete,
                min,
                max,
                default,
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
            let convert = |i: usize, v: f64| {
                if defs[i].discrete {
                    (v + 0.5).floor()
                } else {
                    v
                }
            };
            for f in p.many("field") {
                f.shape(&["name", "val"], &[], &[])?;
                let name = f.require_attr("name")?;
                let Some(i) = defs.iter().position(|d| d.name == name) else {
                    return Err(f.unsupported("unknown piano field"));
                };
                let v = f.attr_number("val")?;
                if !(defs[i].min..=defs[i].max).contains(&v) || seen[i] {
                    return Err(f.unsupported("duplicate or out-of-range field"));
                }
                seen[i] = true;
                values.push((i, convert(i, v)));
            }
            // Authored fields retain their relative order. Missing values
            // are appended from the declaration list in definition order.
            for (i, d) in defs.iter().enumerate() {
                if !seen[i] {
                    values.push((i, convert(i, d.default)));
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
                    .filter(|t| !t.is_empty() && *t != template)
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
            return Err(n.unsupported("snap value"));
        }
        Ok(Self {
            template,
            instrument: n.string_or("instrumentId", "1")?,
            scale: n
                .one("scale")
                .map(Scale::read)
                .transpose()?
                .unwrap_or_default(),
            method: integer(n, "pchGenerationMethod", 0, 0, 2)?,
            transpose: integer(n, "transposition", 0, i32::MIN.into(), i32::MAX.into())?,
            pixel: integer(n, "pixelSecond", 64, 1, i32::MAX.into())?,
            height: integer(n, "noteHeight", 15, 1, i32::MAX.into())?,
            snap: n.bool_or("snapEnabled", true)?,
            snap_value,
            global: n.bool_or("useGlobalRuler", false)?,
            primary: display("primaryTimeDisplay", "BBF")?,
            secondary: display("secondaryTimeDisplay", "TIME")?,
            secondary_enabled: n.bool_or("secondaryRulerEnabled", false)?,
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
        for d in &self.defs {
            w.empty(
                "fieldDef",
                &[
                    ("name", &d.name),
                    (
                        "fieldType",
                        if d.discrete { "DISCRETE" } else { "CONTINUOUS" },
                    ),
                    ("min", &number(d.min)),
                    ("max", &number(d.max)),
                    ("default", &number(d.default)),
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
                w.empty("field", &[("name", &d.name), ("val", &number(v))]);
            }
            w.close("pianoNote");
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = std::result::Result<String, CompileError>> + '_ {
        let count = if self.method == 2 {
            12
        } else {
            self.scale.ratios.len() as i64
        };
        self.events.iter().map(move |n| {
            let pitch = n.degree + self.transpose;
            let octave = n.octave + pitch.div_euclid(count);
            let degree = pitch.rem_euclid(count);
            let frequency = match self.method {
                1 => format!("{octave}.{degree}"),
                2 => (octave * 12 + degree).to_string(),
                _ => {
                    let hz = self.scale.octave.powf((octave - 8) as f64)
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
            let mut text = n
                .template
                .as_ref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&self.template)
                .replace("<INSTR_ID>", self.instrument.trim())
                .replace("<INSTR_NAME>", &self.instrument)
                .replace("<START>", &number(n.start))
                .replace("<DUR>", &number(n.duration))
                .replace("<FREQ>", &frequency);
            for &(index, v) in &n.values {
                let d = &self.defs[index];

                text = text.replace(&format!("<{}>", d.name), &number(v));
            }
            Ok(text)
        })
    }
}
