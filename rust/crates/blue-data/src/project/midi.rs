//! Ordered tuning data shared by MIDI input and piano roll XML.
use super::xml::{Element, Result, Writer, number};

mod editing;
pub use editing::{MidiInputEdit, MidiInputPatch, MidiInputScale, MidiInputSnapshot};
use serde::{Deserialize, Serialize};

macro_rules! mapping_kind {
    ($name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        #[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $label)] $variant,)+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)+
                }
            }
        }
    };
}

mapping_kind! { MidiKeyMapping {
    Midi => "MIDI",
    Pch => "PCH",
    Oct => "OCT",
    Constant => "CONSTANT",
    TuningBluePch => "TUNING_BLUE_PCH",
    TuningCps => "TUNING_CPS",
} }

mapping_kind! { MidiVelocityMapping {
    Midi => "MIDI",
    Constant => "CONSTANT",
    Amp0Dbfs => "AMP_0DBFS",
    Amp => "AMP",
} }
const DEFAULT_SCALE_NAME: &str = "12TET";
const DEFAULT_BASE_FREQUENCY: f64 = 261.625565;
const DEFAULT_OCTAVE: f64 = 2.0;
// Canonical TypeScript binary64 tuning. pow implementations can round differently across hosts.
const DEFAULT_SCALE_RATIOS: [f64; 12] = [
    1.0,
    1.0594630943592953,
    1.122462048309373,
    1.1892071150027212,
    1.2599210498948734,
    1.3348398541700346,
    1.4142135623730954,
    1.498307076876682,
    1.5874010519682,
    1.6817928305074297,
    1.7817974362806794,
    1.887748625363388,
];

#[derive(Retained, Clone, Debug, PartialEq)]
pub(super) struct Scale {
    pub(super) name: String,
    pub(super) base: f64,
    pub(super) octave: f64,
    pub(super) ratios: Vec<f64>,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            name: DEFAULT_SCALE_NAME.into(),
            base: DEFAULT_BASE_FREQUENCY,
            octave: DEFAULT_OCTAVE,
            ratios: DEFAULT_SCALE_RATIOS.to_vec(),
        }
    }
}

fn positive(node: &Element) -> Result<f64> {
    let value = node.number()?;
    if value <= 0.0 {
        return Err(node.issue(
            "value",
            None,
            Some(node.text()?),
            "Scale values must be positive.",
            "Supply a positive finite value.",
        ));
    }
    Ok(value)
}

impl Scale {
    pub(super) fn read(node: &Element) -> Result<Self> {
        node.shape(
            &[],
            &["scaleName", "baseFrequency", "octave", "ratios"],
            &[],
        )?;
        let ratios = if let Some(values) = node.one("ratios") {
            values.shape(&[], &["ratio"], &["ratio"])?;
            if values.children.is_empty() {
                return Err(values.issue("cardinality",None,None,"A supplied scale requires at least one ratio.","Supply the complete tuning ratios or omit the scale for the documented default."));
            }
            values.many("ratio").map(positive).collect::<Result<_>>()?
        } else {
            DEFAULT_SCALE_RATIOS.to_vec()
        };
        Ok(Self {
            name: node.string_or("scaleName", DEFAULT_SCALE_NAME)?,
            base: node
                .one("baseFrequency")
                .map(positive)
                .transpose()?
                .unwrap_or(DEFAULT_BASE_FREQUENCY),
            octave: node
                .one("octave")
                .map(positive)
                .transpose()?
                .unwrap_or(DEFAULT_OCTAVE),
            ratios,
        })
    }
    pub(super) fn write(&self, w: &mut Writer) {
        w.open("scale", &[]);
        w.leaf("scaleName", &self.name);
        w.leaf("baseFrequency", number(self.base));
        w.leaf("octave", number(self.octave));
        w.open("ratios", &[]);
        for ratio in &self.ratios {
            w.leaf("ratio", number(*ratio));
        }
        w.close("ratios");
        w.close("scale");
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct MidiInputProcessor {
    key: MidiKeyMapping,
    velocity: MidiVelocityMapping,
    pitch_constant: String,
    amp_constant: String,
    scale: Scale,
}

impl MidiInputProcessor {
    pub(super) fn read(node: Option<&Element>) -> Result<Self> {
        let empty = Element::container("midiInputProcessor", String::new());
        let node = node.unwrap_or(&empty);
        node.shape(
            &[],
            &[
                "keyMapping",
                "velMapping",
                "pitchConstant",
                "ampConstant",
                "scale",
            ],
            &[],
        )?;
        Ok(Self {
            key: mapping(
                node.one("keyMapping"),
                MidiKeyMapping::Pch,
                MidiKeyMapping::ALL,
                MidiKeyMapping::as_str,
            )?,
            velocity: mapping(
                node.one("velMapping"),
                MidiVelocityMapping::Midi,
                MidiVelocityMapping::ALL,
                MidiVelocityMapping::as_str,
            )?,
            pitch_constant: node.string_or("pitchConstant", "")?,
            amp_constant: node.string_or("ampConstant", "")?,
            scale: node
                .one("scale")
                .map(Scale::read)
                .transpose()?
                .unwrap_or_default(),
        })
    }
    pub(super) fn write(&self, w: &mut Writer) {
        w.open("midiInputProcessor", &[]);
        w.leaf("keyMapping", self.key.as_str());
        w.leaf("velMapping", self.velocity.as_str());
        w.leaf("pitchConstant", &self.pitch_constant);
        w.leaf("ampConstant", &self.amp_constant);
        self.scale.write(w);
        w.close("midiInputProcessor");
    }
}

fn mapping<T: Copy>(
    node: Option<&Element>,
    default: T,
    options: &[T],
    label: impl Fn(T) -> &'static str,
) -> Result<T> {
    let Some(node) = node else { return Ok(default) };
    let value = node.text()?.trim();
    options
        .iter()
        .copied()
        .find(|&v| label(v) == value)
        .ok_or_else(|| {
            node.issue(
                "value",
                Some("#text"),
                Some(value),
                &format!(
                    "Expected one of {}.",
                    options
                        .iter()
                        .copied()
                        .map(label)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                "Choose a supported enum value.",
            )
        })
}
