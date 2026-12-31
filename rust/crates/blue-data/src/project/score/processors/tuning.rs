//! TuningProcessor's historical scalar forms are local to this processor.
//! The embedded scale itself shares MIDI and piano-roll validation and writing.
use super::{Element, Result, Writer, number};
use crate::project::midi::Scale;

#[derive(Retained, Debug, Clone)]
pub(in crate::project::score) enum Tuning {
    Embedded(Scale),
    External { filename: String, base: Option<f64> },
}

impl Tuning {
    pub(in crate::project::score) fn default_scale() -> Scale {
        Scale {
            base: 261.626,
            // Live TS TuningProcessor uses 2^(i/12) directly, unlike the
            // cumulative default Scale ratios. Freeze binary64 for WASM.
            ratios: vec![
                1.,
                1.0594630943592953,
                1.122462048309373,
                1.189207115002721,
                1.2599210498948732,
                1.3348398541700344,
                std::f64::consts::SQRT_2,
                1.4983070768766815,
                1.5874010519681994,
                1.681792830507429,
                1.7817974362806785,
                1.8877486253633868,
            ],
            ..Scale::default()
        }
    }

    pub(super) fn read(p: &Element) -> Result<Self> {
        let top = p.one("baseFrequency");
        let base = top.map(Element::number).transpose()?;
        if let Some(node) = top
            && base.is_some_and(|v| v <= 0.)
        {
            return Err(node.issue(
                "value",
                None,
                None,
                "Tuning frequency must be positive.",
                "Supply a positive frequency.",
            ));
        }
        let mut scale = match p.one("scale") {
            None => Self::default_scale(),
            Some(node) if node.children.is_empty() => {
                let filename = node.text()?;
                if filename.trim().is_empty() {
                    return Err(node.issue(
                        "value",
                        None,
                        None,
                        "Empty external scale reference.",
                        "Supply a scale filename.",
                    ));
                }
                return Ok(Self::External {
                    filename: filename.into(),
                    base,
                });
            }
            Some(node) => {
                let scale = read_scale(node)?;
                if let Some(top) = top
                    && node.one("baseFrequency").is_some()
                    && base != Some(scale.base)
                {
                    return Err(top.issue(
                        "conflict",
                        None,
                        None,
                        "Conflicting tuning frequency values.",
                        "Keep one consistent frequency.",
                    ));
                }
                scale
            }
        };
        if let Some(base) = base {
            scale.base = base;
        }
        Ok(Self::Embedded(scale))
    }

    pub(super) fn write(&self, w: &mut Writer) {
        match self {
            Self::Embedded(scale) => scale.write(w),
            Self::External { filename, base } => {
                w.leaf("scale", filename);
                if let Some(base) = base {
                    w.leaf("baseFrequency", number(*base));
                }
            }
        }
    }

    pub(in crate::project::score) fn frequency(scale: &Scale, pitch: &str) -> Option<f64> {
        let (octave, degree) = pitch.trim().split_once('.').unwrap_or((pitch.trim(), "0"));
        let degree = degree.parse::<u32>().ok()? as usize;
        let octave = octave.parse::<i32>().ok()? as f64 + (degree / scale.ratios.len()) as f64;
        let frequency =
            scale.base * scale.ratios[degree % scale.ratios.len()] * scale.octave.powf(octave - 8.);
        (frequency.is_finite() && frequency > 0.).then_some(frequency)
    }
}

fn read_scale(node: &Element) -> Result<Scale> {
    let Some(values) = node
        .one("ratios")
        .filter(|r| r.children.is_empty() && !r.content.trim().is_empty())
    else {
        return Scale::read(node);
    };
    // Validate the original scalar, then reuse Scale for all remaining fields.
    let mut normalized = node.clone();
    normalized.children.retain(|n| n.name != "ratios");
    node.shape(
        &[],
        &["scaleName", "baseFrequency", "octave", "ratios"],
        &[],
    )?;
    let mut scale = Scale::read(&normalized)?;
    scale.ratios = values
        .text()?
        .split_whitespace()
        .map(|text| {
            let value = values.parse_number(text, "#text")?;
            if value <= 0. {
                return Err(values.issue(
                    "value",
                    None,
                    Some(text),
                    "Scale values must be positive.",
                    "Supply a positive finite value.",
                ));
            }
            Ok(value)
        })
        .collect::<Result<_>>()?;
    Ok(scale)
}
