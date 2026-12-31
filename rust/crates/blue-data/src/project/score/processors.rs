//! Note processors and named presets. Presets are templates, never applied implicitly.
pub(in crate::project) mod editing;
mod mapping;
mod tuning;
use super::super::xml::number;
use super::{Element, PROCESSORS, Result, Writer};
use mapping::Mapping;
pub(super) use tuning::Tuning;

#[derive(Retained, Debug, Clone, Default)]
pub(super) struct Chain(pub Vec<Processor>);
#[derive(Retained, Debug, Clone)]
pub(super) enum Processor {
    Field { field: usize, op: Op },
    Python(String),
    Switch(usize, usize),
    Tune(usize, Tuning),
    Retrograde,
    Rotate(i64),
    SubList(i32, usize),
    TimeWarp(Mapping),
}
#[derive(Retained, Debug, Clone)]
pub(super) enum Op {
    Add(f64),
    Multiply(f64),
    Equals(String),
    Invert(f64),
    PitchAdd(i64),
    PitchInvert(f64),
    Random {
        min: f64,
        max: f64,
        seed: i64,
        seed_used: bool,
        multiply: bool,
    },
    Line {
        mapping: Mapping,
        multiply: bool,
    },
}

impl Chain {
    // Relative to the soundObject that writes this chain. An embedded
    // tuning can reach noteProcessorChain/noteProcessor/scale/ratios/ratio.
    pub(super) fn phrase_xml_depth(&self) -> usize {
        self.0
            .iter()
            .map(|processor| match processor {
                Processor::Retrograde => 2,
                Processor::Tune(_, Tuning::Embedded(_)) => 5,
                _ => 3,
            })
            .max()
            .unwrap_or(2)
    }

    pub fn read(node: &Element) -> Result<Self> {
        let Some(chain) = node.one(PROCESSORS) else {
            return Ok(Self::default());
        };
        Self::read_chain(chain, &[])
    }

    fn read_chain(chain: &Element, attributes: &[&str]) -> Result<Self> {
        chain.shape(attributes, &["noteProcessor"], &["noteProcessor"])?;
        let mut processors = vec![];
        for p in &chain.children {
            let index = |name, min, default| {
                p.one(name)
                    .map(|n| n.integer(min, i32::MAX.into()))
                    .transpose()
                    .map(|v| v.unwrap_or(default))
            };
            let raw = p.attr("type").unwrap_or("");
            let kind = raw.strip_prefix("blue.noteProcessor.").unwrap_or(raw);
            match kind {
                "AddProcessor" | "MultiplyProcessor" => {
                    processors.push(arithmetic(p, kind == "MultiplyProcessor")?);
                    continue;
                }
                "PythonProcessor" => {
                    p.shape(&["type"], &["code"], &[])?;
                    processors.push(Processor::Python(p.string_or("code", "")?));
                    continue;
                }
                "SwitchProcessor" => {
                    p.shape(&["type"], &["pfield1", "pfield2"], &[])?;
                    processors.push(Processor::Switch(
                        index("pfield1", 1, 4)? as usize,
                        index("pfield2", 1, 5)? as usize,
                    ));
                    continue;
                }
                "TuningProcessor" => {
                    p.shape(&["type"], &["pfield", "scale", "baseFrequency"], &[])?;
                    processors.push(Processor::Tune(
                        index("pfield", 4, 4)? as usize,
                        Tuning::read(p)?,
                    ));
                    continue;
                }
                "RetrogradeProcessor" => {
                    p.shape(&["type"], &[], &[])?;
                    processors.push(Processor::Retrograde);
                    continue;
                }
                "RotateProcessor" => {
                    p.shape(&["type"], &["noteIndex"], &[])?;
                    processors.push(Processor::Rotate(index("noteIndex", i32::MIN.into(), 1)?));
                    continue;
                }
                "SubListProcessor" => {
                    p.shape(&["type"], &["start", "end"], &[])?;
                    processors.push(Processor::SubList(
                        index("start", i32::MIN.into(), 1)? as i32,
                        index("end", 1, 2)? as usize,
                    ));
                    continue;
                }
                "TimeWarpProcessor" => {
                    p.shape(&["type"], &["timeWarpString"], &[])?;
                    processors.push(Processor::TimeWarp(read_mapping(
                        p,
                        "timeWarpString",
                        "0 60",
                        true,
                    )?));
                    continue;
                }
                "RandomAddProcessor" | "RandomMultiplyProcessor" => {
                    p.shape(
                        &["type"],
                        &["pfield", "min", "max", "seedUsed", "seed"],
                        &[],
                    )?;
                    let bound = |name, default| {
                        p.one(name)
                            .map(Element::number)
                            .transpose()
                            .map(|v| v.unwrap_or(default))
                    };
                    let min = bound("min", 0.)?;
                    let max = bound("max", 1.)?;
                    if min > max {
                        return Err(p.issue(
                            "value",
                            None,
                            None,
                            "Random processor minimum exceeds maximum.",
                            "Correct the bounds.",
                        ));
                    }
                    let seed = p
                        .one("seed")
                        .map(|seed| {
                            let text = seed.text()?;
                            editing::NoteProcessor::parse_seed(text).ok_or_else(|| {
                                seed.issue(
                                    "value",
                                    Some("#text"),
                                    Some(text),
                                    "Expected a signed 64-bit seed.",
                                    "Supply a decimal integer within the supported range.",
                                )
                            })
                        })
                        .transpose()?
                        .unwrap_or(0);
                    processors.push(Processor::Field {
                        field: index("pfield", 1, 4)? as usize,
                        op: Op::Random {
                            min,
                            max,
                            seed,
                            seed_used: p.bool_or("seedUsed", false)?,
                            multiply: kind == "RandomMultiplyProcessor",
                        },
                    });
                    continue;
                }
                "LineAddProcessor" | "LineMultiplyProcessor" => {
                    let multiply = kind == "LineMultiplyProcessor";
                    let (name, default) = line_field(multiply);
                    p.shape(&["type"], &["pfield", name], &[])?;
                    processors.push(Processor::Field {
                        field: index("pfield", 1, 4)? as usize,
                        op: Op::Line {
                            mapping: read_mapping(p, name, default, false)?,
                            multiply,
                        },
                    });
                    continue;
                }
                _ => {}
            }
            // Validate members before interpreting any child as a value.
            // Unknown processor names retain their own type diagnostic.
            if matches!(
                kind,
                "PchAddProcessor"
                    | "PchInversionProcessor"
                    | "InversionProcessor"
                    | "EqualsProcessor"
            ) {
                p.shape(&["type"], &["pfield", "value"], &[])?;
            }
            let value = || p.one("value").map(Element::number).transpose();

            let op = match kind {
                "PchAddProcessor" => Op::PitchAdd(index("value", i32::MIN.into(), 0)?),
                "PchInversionProcessor" => Op::PitchInvert(value()?.unwrap_or(8.)),
                "InversionProcessor" => Op::Invert(value()?.unwrap_or(10.)),
                // XML stores literal replacement text. Numeric validation
                // belongs to new edits and generation, not preservation.
                "EqualsProcessor" => Op::Equals(p.string_or("value", "2.0")?),
                _ => {
                    return Err(p.issue(
                        "type",
                        Some("@type"),
                        Some(raw),
                        "Unsupported note processor type.",
                        "Use a registered processor type.",
                    ));
                }
            };
            let field = index("pfield", 1, 4)? as usize;
            processors.push(Processor::Field { field, op });
        }
        Ok(Self(processors))
    }

    pub fn write(&self, w: &mut Writer) {
        if self.0.is_empty() {
            w.empty(PROCESSORS, &[]);
            return;
        }
        w.open(PROCESSORS, &[]);
        for p in &self.0 {
            let (field, op) = match p {
                Processor::Field { field, op } => (field, op),
                Processor::Python(code) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.PythonProcessor")],
                    );
                    w.leaf("code", code);
                    w.close("noteProcessor");
                    continue;
                }
                Processor::Switch(first, second) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.SwitchProcessor")],
                    );
                    w.leaf("pfield1", first);
                    w.leaf("pfield2", second);
                    w.close("noteProcessor");
                    continue;
                }
                Processor::Tune(field, tuning) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.TuningProcessor")],
                    );
                    w.leaf("pfield", field);
                    tuning.write(w);
                    w.close("noteProcessor");
                    continue;
                }
                Processor::Retrograde => {
                    w.empty(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.RetrogradeProcessor")],
                    );
                    continue;
                }
                Processor::Rotate(i) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.RotateProcessor")],
                    );
                    w.leaf("noteIndex", i);
                    w.close("noteProcessor");
                    continue;
                }
                Processor::TimeWarp(mapping) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.TimeWarpProcessor")],
                    );
                    w.leaf("timeWarpString", mapping.text());
                    w.close("noteProcessor");
                    continue;
                }
                Processor::SubList(start, end) => {
                    w.open(
                        "noteProcessor",
                        &[("type", "blue.noteProcessor.SubListProcessor")],
                    );
                    w.leaf("start", start);
                    w.leaf("end", end);
                    w.close("noteProcessor");
                    continue;
                }
            };
            let (kind, value) = match op {
                Op::PitchAdd(v) => ("blue.noteProcessor.PchAddProcessor", v.to_string()),
                Op::PitchInvert(v) => ("blue.noteProcessor.PchInversionProcessor", number(*v)),
                Op::Add(v) => ("blue.noteProcessor.AddProcessor", number(*v)),
                Op::Multiply(v) => ("blue.noteProcessor.MultiplyProcessor", number(*v)),
                Op::Invert(v) => ("blue.noteProcessor.InversionProcessor", number(*v)),
                Op::Equals(v) => ("blue.noteProcessor.EqualsProcessor", v.clone()),
                Op::Random {
                    min,
                    max,
                    seed,
                    seed_used,
                    multiply,
                } => {
                    let kind = if *multiply {
                        "blue.noteProcessor.RandomMultiplyProcessor"
                    } else {
                        "blue.noteProcessor.RandomAddProcessor"
                    };
                    w.open("noteProcessor", &[("type", kind)]);
                    w.leaf("pfield", field);
                    w.leaf("min", number(*min));
                    w.leaf("max", number(*max));
                    w.leaf("seedUsed", seed_used);
                    w.leaf("seed", seed);
                    w.close("noteProcessor");
                    continue;
                }
                Op::Line { mapping, multiply } => {
                    let kind = if *multiply {
                        "blue.noteProcessor.LineMultiplyProcessor"
                    } else {
                        "blue.noteProcessor.LineAddProcessor"
                    };
                    w.open("noteProcessor", &[("type", kind)]);
                    w.leaf("pfield", field);
                    w.leaf(line_field(*multiply).0, mapping.text());
                    w.close("noteProcessor");
                    continue;
                }
            };
            w.open("noteProcessor", &[("type", kind)]);
            w.leaf("pfield", field);
            w.leaf("value", value);
            w.close("noteProcessor");
        }
        w.close(PROCESSORS);
    }

    pub fn read_map(node: Option<&Element>) -> Result<Vec<(String, Self)>> {
        let Some(node) = node else { return Ok(vec![]) };
        let forms = &["npc", PROCESSORS];
        node.shape(&[], forms, forms)?;
        let mut entries: Vec<(String, Self)> = Vec::new();
        let mut seen = std::collections::BTreeMap::<(&str, bool), usize>::new();
        for n in &node.children {
            let direct = n.name == PROCESSORS;
            if !direct {
                n.shape(&["name"], &[PROCESSORS], &[])?;
            }
            let name = n.attr("name").unwrap_or("");
            let chain = if direct { Some(n) } else { n.one(PROCESSORS) };
            let Some(chain) = chain.filter(|_| {
                !name
                    .trim_matches(crate::project::format::is_ecmascript_whitespace)
                    .is_empty()
            }) else {
                return Err(n.issue(
                    "conflict",
                    None,
                    None,
                    "Chain map requires a nonempty name and one chain.",
                    "Correct the named chain entry.",
                ));
            };
            let value = Self::read_chain(chain, if direct { &["name"] } else { &[] })?;
            // One entry in each representation may denote the same preset.
            // Compare canonical payloads only on collisions, preserving order.
            let other = seen.get(&(name, !direct)).copied();
            if seen.contains_key(&(name, direct))
                || other.is_some_and(|i| entries[i].1.canonical_xml() != value.canonical_xml())
            {
                return Err(n.issue(
                    "conflict",
                    Some("@name"),
                    Some(name),
                    "Duplicate or conflicting named chain.",
                    "Keep one unambiguous named chain.",
                ));
            }
            let index = other.unwrap_or_else(|| {
                entries.push((name.to_owned(), value));
                entries.len() - 1
            });
            seen.insert((name, direct), index);
        }
        Ok(entries)
    }

    fn canonical_xml(&self) -> String {
        let mut writer = Writer::default();
        self.write(&mut writer);
        writer.finish()
    }

    pub fn write_map(entries: &[(String, Self)], w: &mut Writer) {
        let tag = "noteProcessorChainMap";
        if entries.is_empty() {
            w.empty(tag, &[]);
            return;
        }
        w.open(tag, &[]);
        for (name, chain) in entries {
            w.open("npc", &[("name", name)]);
            chain.write(w);
            w.close("npc");
        }
        w.close(tag);
    }
}

// Only Add and Multiply have a historical one-based pFieldIndex alias.
fn arithmetic(p: &Element, multiply: bool) -> Result<Processor> {
    p.shape(&["type"], &["pfield", "pFieldIndex", "value"], &[])?;
    let (mut canonical, mut alias, mut value) = (None, None, None);
    for child in &p.children {
        match child.name.as_str() {
            "value" => value = Some(child.number()?),
            "pfield" => canonical = Some(child.integer(1, i32::MAX.into())?),
            _ => alias = Some(child.integer(1, i32::MAX.into())?),
        }
    }
    if canonical.zip(alias).is_some_and(|(a, b)| a != b) {
        return Err(p.issue(
            "conflict",
            None,
            None,
            "Conflicting pfield aliases.",
            "Keep one consistent pfield.",
        ));
    }
    let field = canonical.or(alias).unwrap_or(4) as usize;
    let op = if multiply {
        Op::Multiply(value.unwrap_or(1.))
    } else {
        Op::Add(value.unwrap_or(0.))
    };
    Ok(Processor::Field { field, op })
}

fn line_field(multiply: bool) -> (&'static str, &'static str) {
    if multiply {
        ("lineMultiplyString", "0 1")
    } else {
        ("lineAddString", "0 0")
    }
}

fn read_mapping(p: &Element, name: &str, default: &str, tempo: bool) -> Result<Mapping> {
    let text = p.string_or(name, default)?;
    Mapping::parse(&text, tempo).ok_or_else(|| {
        p.one(name).unwrap_or(p).issue(
        "value", None, Some(&text),
        "Mapping requires ordered nonnegative beats and finite values. Tempos must be positive.",
        "Correct the complete mapping.",
    )
    })
}
