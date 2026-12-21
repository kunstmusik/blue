//! Note processors and named presets. Presets are templates, never applied implicitly.
pub(in crate::project) mod editing;
mod mapping;
mod tuning;
use super::super::xml::number;
use super::{Element, PROCESSORS, Result, Writer};
use mapping::Mapping;
pub(super) use tuning::Tuning;

#[derive(Debug, Clone, Default)]
pub(super) struct Chain(pub Vec<Processor>);
#[derive(Debug, Clone)]
pub(super) enum Processor {
    Field { field: usize, op: Op },
    Python(String),
    Switch(usize, usize),
    Tune(usize, Tuning),
    Retrograde,
    Rotate(i64),
    SubList(usize, usize),
    TimeWarp(Mapping),
}
#[derive(Debug, Clone)]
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
        chain.shape(&[], &["noteProcessor"], &["noteProcessor"])?;
        let mut processors = vec![];
        for p in &chain.children {
            let index = |name, min, default| {
                p.one(name)
                    .map(|n| n.integer(min, i32::MAX.into()))
                    .transpose()
                    .map(|v| v.unwrap_or(default))
            };
            let kind = p.require_attr("type")?;
            match kind {
                "blue.noteProcessor.PythonProcessor" | "PythonProcessor" => {
                    p.shape(&["type"], &["code"], &[])?;
                    processors.push(Processor::Python(p.string_or("code", "")?));
                    continue;
                }
                "blue.noteProcessor.SwitchProcessor" | "SwitchProcessor" => {
                    p.shape(&["type"], &["pfield1", "pfield2"], &[])?;
                    processors.push(Processor::Switch(
                        index("pfield1", 1, 4)? as usize,
                        index("pfield2", 1, 5)? as usize,
                    ));
                    continue;
                }
                "blue.noteProcessor.TuningProcessor" | "TuningProcessor" => {
                    p.shape(&["type"], &["pfield", "scale", "baseFrequency"], &[])?;
                    processors.push(Processor::Tune(
                        index("pfield", 4, 4)? as usize,
                        Tuning::read(p)?,
                    ));
                    continue;
                }
                "blue.noteProcessor.RetrogradeProcessor" => {
                    p.shape(&["type"], &[], &[])?;
                    processors.push(Processor::Retrograde);
                    continue;
                }
                "blue.noteProcessor.RotateProcessor" => {
                    p.shape(&["type"], &["noteIndex"], &[])?;
                    processors.push(Processor::Rotate(index("noteIndex", i32::MIN.into(), 1)?));
                    continue;
                }
                "blue.noteProcessor.SubListProcessor" => {
                    p.shape(&["type"], &["start", "end"], &[])?;
                    processors.push(Processor::SubList(
                        index("start", 1, 1)? as usize,
                        index("end", 1, 2)? as usize,
                    ));
                    continue;
                }
                "blue.noteProcessor.TimeWarpProcessor" | "TimeWarpProcessor" => {
                    p.shape(&["type"], &["timeWarpString"], &[])?;
                    processors.push(Processor::TimeWarp(read_mapping(
                        p,
                        "timeWarpString",
                        "0 60",
                        true,
                    )?));
                    continue;
                }
                "blue.noteProcessor.RandomAddProcessor"
                | "RandomAddProcessor"
                | "blue.noteProcessor.RandomMultiplyProcessor"
                | "RandomMultiplyProcessor" => {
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
                            multiply: kind.ends_with("RandomMultiplyProcessor"),
                        },
                    });
                    continue;
                }
                "blue.noteProcessor.LineAddProcessor"
                | "LineAddProcessor"
                | "blue.noteProcessor.LineMultiplyProcessor"
                | "LineMultiplyProcessor" => {
                    let multiply = kind.ends_with("LineMultiplyProcessor");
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
            let value = || p.one("value").map(Element::number).transpose();
            let field = p
                .one("pfield")
                .map(|n| n.integer(1, i32::MAX.into()))
                .transpose()?
                .unwrap_or(4) as usize;
            let op = match kind {
                "blue.noteProcessor.PchAddProcessor" => {
                    Op::PitchAdd(index("value", i32::MIN.into(), 0)?)
                }
                "blue.noteProcessor.PchInversionProcessor" => {
                    Op::PitchInvert(value()?.unwrap_or(8.))
                }
                "blue.noteProcessor.AddProcessor" => Op::Add(value()?.unwrap_or(0.)),
                "blue.noteProcessor.MultiplyProcessor" => Op::Multiply(value()?.unwrap_or(1.)),
                "blue.noteProcessor.InversionProcessor" => Op::Invert(value()?.unwrap_or(10.)),
                "blue.noteProcessor.EqualsProcessor" => {
                    value()?;
                    Op::Equals(p.string_or("value", "2.0")?)
                }
                _ => {
                    return Err(p.issue(
                        "unsupported",
                        Some("@type"),
                        Some(kind),
                        "Unsupported note processor.",
                        "Keep the original project and open it in the full Blue editor.",
                    ));
                }
            };
            p.shape(&["type"], &["pfield", "value"], &[])?;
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
        node.shape(&[], &["npc"], &["npc"])?;
        let mut entries = vec![];
        for n in &node.children {
            n.shape(&["name"], &[PROCESSORS], &[])?;
            n.required(PROCESSORS)?;
            let name = n.require_attr("name")?;
            if name.trim().is_empty() || entries.iter().any(|(key, _)| key == name) {
                return Err(n.unsupported("empty or duplicate preset name"));
            }
            entries.push((name.into(), Self::read(n)?));
        }
        Ok(entries)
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
