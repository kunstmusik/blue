//! Numeric p-field processors and named presets. Presets are templates, never applied implicitly.
use super::super::xml::number;
use super::{Element, PROCESSORS, Result, Writer};

#[derive(Debug, Clone, Default)]
pub(super) struct Chain(pub Vec<Processor>);
#[derive(Debug, Clone)]
pub(super) enum Processor {
    Field { field: usize, op: Op },
    Retrograde,
    Rotate(i64),
    SubList(usize, usize),
}
#[derive(Debug, Clone)]
pub(super) enum Op {
    Add(f64),
    Multiply(f64),
    Equals(String),
    Invert(f64),
    PitchAdd(i64),
    PitchInvert(f64),
}

impl Chain {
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
