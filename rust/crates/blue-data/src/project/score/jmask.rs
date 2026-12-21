//! Deterministic JMask generation, following the TypeScript generator order.
//! Only inactive default modifiers are accepted. Compare them structurally so
//! customized values are never replaced by defaults during a save.
pub(in crate::project) mod editing;

use super::super::{
    CompileError, blue_number,
    xml::{double, number},
};
use super::{Element, MAX_SAFE_INTEGER, Result, Writer};
const CONSTANT: &str = "blue.soundObject.jmask.Constant";
const RANDOM: &str = "blue.soundObject.jmask.Random";
const PATH: &str = "/blueData/score/soundObject/field";
#[derive(Clone, Debug)]
pub(super) struct JMask {
    seed: i64,
    seed_used: bool,
    mode: i64,
    fields: Vec<Parameter>,
}
#[derive(Clone, Debug)]
struct Parameter {
    name: String,
    visible: bool,
    generator: Generator,
}
#[derive(Clone, Debug)]
enum Generator {
    Constant(f64),
    Random(f64, f64),
}

fn table(w: &mut Writer, id: &str, minimum: &str, first: &str) {
    w.open("table", &[("tableId", id)]);
    w.leaf("min", minimum);
    w.leaf("max", "1.0");
    w.leaf("interpolationType", 1);
    w.leaf("interpolation", "0.0");
    w.open("points", &[]);
    w.empty("point", &[("time", "0"), ("value", first)]);
    w.empty("point", &[("time", "1"), ("value", "0.5")]);
    w.close("points");
    w.close("table");
}
fn quantizer(w: &mut Writer) {
    w.open("quantizer", &[]);
    w.leaf("gridSize", "1.0");
    w.leaf("strength", "1.0");
    w.leaf("offset", "0.0");
    for tag in [
        "gridSizeTableEnabled",
        "strengthTableEnabled",
        "offsetTableEnabled",
        "enabled",
    ] {
        w.leaf(tag, false);
    }
    table(w, "gridSizeTable", "5e-324", "1");
    table(w, "strengthTable", "0.0", "1");
    table(w, "offsetTable", "0.0", "0");
    w.close("quantizer");
}
fn accumulator(w: &mut Writer) {
    w.open("accumulator", &[]);
    table(w, "highTable", "0.0", "0.5");
    table(w, "lowTable", "0.0", "0.5");
    w.leaf("highTableEnabled", false);
    w.leaf("lowTableEnabled", false);
    w.leaf("mode", 0);
    w.leaf("low", "0.0");
    w.leaf("high", "1.0");
    w.leaf("initialValue", "0.0");
    w.leaf("enabled", false);
    w.close("accumulator");
}
fn default_modifier(write: fn(&mut Writer)) -> Result<Element> {
    let mut w = Writer::default();
    write(&mut w);
    Element::parse(&w.finish())
}
fn same(a: &Element, b: &Element) -> bool {
    a.name == b.name
        && a.attributes == b.attributes
        && a.content.trim() == b.content.trim()
        && a.children.len() == b.children.len()
        && a.children.iter().zip(&b.children).all(|(l, r)| same(l, r))
}

impl JMask {
    fn default_parameters() -> Vec<Parameter> {
        ["Instrument ID", "Start", "Duration"]
            .into_iter()
            .map(|name| Parameter {
                name: name.into(),
                visible: true,
                generator: Generator::Constant(1.),
            })
            .collect()
    }

    pub fn read(n: &Element) -> Result<Self> {
        let seed = n
            .one("seed")
            .map(|f| f.integer(-MAX_SAFE_INTEGER, MAX_SAFE_INTEGER))
            .transpose()?
            .unwrap_or(0);
        let seed_used = n.bool_or("seedUsed", false)?;
        let mode = n
            .one("generationMode")
            .map(|f| f.integer(1, 2))
            .transpose()?
            .unwrap_or(1);
        let mut fields = vec![];
        if let Some(field) = n.one("field") {
            field.shape(&[], &["parameter"], &["parameter"])?;
            let q = default_modifier(quantizer)?;
            let a = default_modifier(accumulator)?;
            for p in &field.children {
                p.shape(
                    &["name", "visible"],
                    &["generator", "accumulator", "quantizer"],
                    &[],
                )?;
                let g = p.required("generator")?;
                let generator = match g.require_attr("type")? {
                    CONSTANT => {
                        g.shape(&["type"], &["value"], &[])?;
                        Generator::Constant(
                            g.one("value")
                                .map(Element::number)
                                .transpose()?
                                .unwrap_or(1.),
                        )
                    }
                    RANDOM => {
                        g.shape(&["type"], &["min", "max"], &[])?;
                        Generator::Random(
                            g.one("min").map(Element::number).transpose()?.unwrap_or(0.),
                            g.one("max").map(Element::number).transpose()?.unwrap_or(1.),
                        )
                    }
                    _ => return Err(g.unsupported("this JMask generator")),
                };
                if p.one("accumulator").is_some_and(|m| !same(m, &a))
                    || p.one("quantizer").is_some_and(|m| {
                        !matches!(generator, Generator::Random(..)) || !same(m, &q)
                    })
                {
                    return Err(p.unsupported("custom JMask modifiers"));
                }
                fields.push(Parameter {
                    name: p.attr("name").unwrap_or_default().into(),
                    visible: p
                        .attr("visible")
                        .map(|_| p.attr_bool("visible"))
                        .transpose()?
                        .unwrap_or(true),
                    generator,
                });
            }
        } else {
            fields = Self::default_parameters();
        }
        if fields.len() < 3 {
            return Err(n.unsupported("JMask with fewer than three parameters"));
        }
        Ok(Self {
            seed,
            seed_used,
            mode,
            fields,
        })
    }
    pub fn write(&self, w: &mut Writer) {
        if self.mode == 2 {
            w.leaf("generationMode", 2);
        }
        w.leaf("seedUsed", self.seed_used);
        w.leaf("seed", self.seed);
        w.open("field", &[]);
        for p in &self.fields {
            w.open(
                "parameter",
                &[("visible", &p.visible.to_string()), ("name", &p.name)],
            );
            match p.generator {
                Generator::Constant(v) => {
                    w.open("generator", &[("type", CONSTANT)]);
                    w.leaf("value", double(v));
                    w.close("generator");
                }
                Generator::Random(min, max) => {
                    w.open("generator", &[("type", RANDOM)]);
                    w.leaf("min", double(min));
                    w.leaf("max", double(max));
                    w.close("generator");
                    quantizer(w);
                }
            }
            accumulator(w);
            w.close("parameter");
        }
        w.close("field");
    }
    pub fn generate(
        &self,
        duration: f64,
        limit: usize,
    ) -> std::result::Result<String, CompileError> {
        // java.util.Random's 48-bit recurrence. A nextDouble consumes two draws.
        let mut state = (self.seed as u64) ^ 0x5deece66d;
        let mut draw = |bits: u32| -> u64 {
            state = state.wrapping_mul(0x5deece66d).wrapping_add(11) & ((1 << 48) - 1);
            state >> (48 - bits)
        };
        let mut value = |i: usize| match self.fields[i].generator {
            Generator::Constant(v) => Ok(v),
            Generator::Random(min, max) => {
                if !self.seed_used {
                    return Err(CompileError::new(
                        PATH,
                        "Random JMask generation requires a seed.",
                    ));
                }
                let unit = ((draw(26) << 27) + draw(27)) as f64 / (1u64 << 53) as f64;
                let v = min + (max - min) * unit;
                if !v.is_finite() {
                    return Err(CompileError::new(PATH, "JMask generator overflow."));
                }
                Ok(v)
            }
        };
        let mut start = 0.;
        let mut error = 0.;
        let mut score = String::new();
        let mut count = 0usize;
        while start < duration {
            let beat = blue_number(start);
            if self.mode == 2 && beat.parse::<f64>().unwrap() >= duration {
                break;
            }
            count += 1;
            if count > limit || !start.is_finite() {
                return Err(CompileError::new(PATH, "JMask exceeds event capacity."));
            }
            // Event count alone does not bound a wide field list. Apply the
            // Tracker expansion budget before building an unbounded score.
            if count.saturating_mul(self.fields.len()) > 1_048_576 || score.len() > 64 * 1024 * 1024
            {
                return Err(CompileError::new(
                    PATH,
                    "JMask exceeds the field expansion limit.",
                ));
            }
            let instrument = value(0)?.max(1.);
            score.push('i');
            score.push_str(&number(if self.mode == 1 {
                instrument.round()
            } else {
                instrument
            }));
            score.push(' ');
            score.push_str(&beat);
            for i in 2..self.fields.len() {
                let v = value(i)?;
                score.push(' ');
                if v < 0. {
                    score.push('-');
                }
                score.push_str(&blue_number(v.abs()));
            }
            score.push('\n');
            let step = value(1)?;
            if step <= 0. {
                return Err(CompileError::new(PATH, "JMask step must be positive."));
            }
            let adjusted = step - error;
            let next = start + adjusted;
            if self.mode == 2 {
                error = next - start - adjusted;
            }
            start = next;
        }
        Ok(score)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_masks_have_a_cumulative_field_budget() {
        let mut mask = JMask::authored();
        mask.fields[1].generator = Generator::Constant(0.001);
        mask.fields.resize(1024, mask.fields[0].clone());
        assert!(
            mask.generate(4., 8192)
                .unwrap_err()
                .message
                .contains("field expansion")
        );
    }
}
