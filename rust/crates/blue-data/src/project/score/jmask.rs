//! Deterministic JMask generation, following the TypeScript generator order.
mod generators;
mod modifiers;
mod probability;
mod tables;
use editing::JMaskParameter as Parameter;
use generators::{Draws, GeneratorRun, JMaskGenerator};
use modifiers::{JMaskAccumulator, JMaskMask, JMaskQuantizer};
pub(in crate::project) mod editing;

use super::super::{
    CompileError, blue_number,
    xml::{double, number},
};
use super::{Element, Result, Writer};
const PATH: &str = "/blueData/score/soundObject/field";
#[derive(Retained, Clone, Debug)]
pub(super) struct JMask {
    seed: i64,
    seed_used: bool,
    mode: i64,
    fields: Vec<Parameter>,
}
impl JMask {
    fn default_parameters() -> Vec<Parameter> {
        ["Instrument ID", "Start", "Duration"]
            .into_iter()
            .map(|name| Parameter {
                name: name.into(),
                visible: true,
                generator: JMaskGenerator::Constant { value: 1. },
                ..Parameter::default()
            })
            .collect()
    }

    pub fn read(n: &Element) -> Result<Self> {
        let seed = n
            .one("seed")
            .map(|f| f.integer(i64::MIN, i64::MAX))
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
            for p in &field.children {
                p.shape(
                    &["name", "visible"],
                    &["generator", "mask", "quantizer", "accumulator"],
                    &[],
                )?;
                let generator = JMaskGenerator::read(p.required("generator")?)?;
                if p.one("mask").is_some() && !generator.supports_mask()
                    || p.one("quantizer").is_some() && !generator.supports_quantizer()
                {
                    return Err(p.unsupported("modifiers incompatible with this JMask generator"));
                }
                fields.push(Parameter {
                    name: p.attr("name").unwrap_or_default().into(),
                    visible: p
                        .attr("visible")
                        .map(|_| p.attr_bool("visible"))
                        .transpose()?
                        .unwrap_or(true),
                    generator,
                    mask: p
                        .one("mask")
                        .map(JMaskMask::read)
                        .transpose()?
                        .filter(|v| v != &JMaskMask::default())
                        .map(Box::new),
                    quantizer: p
                        .one("quantizer")
                        .map(JMaskQuantizer::read)
                        .transpose()?
                        .filter(|v| v != &JMaskQuantizer::default())
                        .map(Box::new),
                    accumulator: p
                        .one("accumulator")
                        .map(JMaskAccumulator::read)
                        .transpose()?
                        .filter(|v| v != &JMaskAccumulator::default())
                        .map(Box::new),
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
        let defaults = (
            JMaskMask::default(),
            JMaskQuantizer::default(),
            JMaskAccumulator::default(),
        );
        for p in &self.fields {
            w.open(
                "parameter",
                &[("visible", &p.visible.to_string()), ("name", &p.name)],
            );
            p.generator.write(w);
            if p.generator.supports_mask() {
                p.mask.as_deref().unwrap_or(&defaults.0).write(w);
            }
            if p.generator.supports_quantizer() {
                p.quantizer.as_deref().unwrap_or(&defaults.1).write(w);
            }
            p.accumulator.as_deref().unwrap_or(&defaults.2).write(w);
            w.close("parameter");
        }
        w.close("field");
    }
    pub fn generate(
        &self,
        duration: f64,
        limit: usize,
        unseeded: Option<i64>,
    ) -> std::result::Result<String, CompileError> {
        if matches!(self.fields[1].generator, JMaskGenerator::Constant { value } if value <= 0.) {
            return Err(CompileError::new(PATH, "JMask step must be positive."));
        }
        let mut rng = Draws::new(self.seed_used.then_some(self.seed).or(unseeded));
        let mut runs = self
            .fields
            .iter()
            .map(|field| (GeneratorRun::new(&field.generator), None))
            .collect::<Vec<_>>();
        let mut value = |i: usize, time: f64| -> std::result::Result<f64, CompileError> {
            let param = &self.fields[i];
            let (generator, state) = &mut runs[i];
            let mut v = generator.sample(time, duration, self.mode, &mut rng)?;
            if let Some(mask) = &param.mask {
                v = mask.value(time, duration, v);
            }
            if let Some(quantizer) = &param.quantizer {
                v = quantizer.value(time, duration, v);
            }
            if let Some(accumulator) = &param.accumulator {
                v = accumulator.value(time, duration, v, state);
            }
            if v.is_finite() {
                Ok(v)
            } else {
                Err(CompileError::new(PATH, "JMask modifier overflow."))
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
            let instrument = value(0, start)?.max(1.);
            score.push('i');
            score.push_str(&number(if self.mode == 1 {
                instrument.round()
            } else {
                instrument
            }));
            score.push(' ');
            score.push_str(&beat);
            for i in 2..self.fields.len() {
                let v = value(i, start)?;
                score.push(' ');
                if v < 0. {
                    score.push('-');
                }
                score.push_str(&blue_number(v.abs()));
            }
            score.push('\n');
            let step = value(1, start)?;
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
        mask.fields[1].generator = JMaskGenerator::Constant { value: 0.001 };
        mask.fields.resize(1024, mask.fields[0].clone());
        assert!(
            mask.generate(4., 8192, None)
                .unwrap_err()
                .message
                .contains("field expansion")
        );
    }
}
