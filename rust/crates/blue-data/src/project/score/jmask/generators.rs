//! Authored generators and their per-render state. Behavior follows the
//! MIT-licensed @blue/data sound-objects/jmask/generators.ts.
use super::{
    CompileError, Element, PATH, Result, Writer, double, number,
    probability::JMaskProbability,
    tables::{JMaskFrequency, JMaskTable},
};
use crate::project::operation::named;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum JMaskGenerator {
    Constant {
        value: f64,
    },
    Random {
        min: f64,
        max: f64,
    },
    Oscillator {
        oscillator_type: u8,
        phase_init: f64,
        frequency: f64,
        freq_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        freq_table: JMaskTable,
        exponent: f64,
    },
    Segment {
        #[serde(deserialize_with = "named")]
        table: JMaskTable,
    },
    ItemList {
        list_type: u8,
        index: usize,
        direction: u8,
        list_items: Vec<f64>,
    },
    Probability {
        #[serde(deserialize_with = "named")]
        settings: Box<JMaskProbability>,
    },
}

impl JMaskGenerator {
    pub fn oscillator() -> Self {
        Self::Oscillator {
            oscillator_type: 0,
            phase_init: 0.,
            frequency: 1.,
            freq_table_enabled: false,
            exponent: 1.,
            freq_table: JMaskTable::with_endpoints(0.001, 10., 1., 1.),
        }
    }
    pub fn supports_mask(&self) -> bool {
        matches!(self, Self::Oscillator { .. } | Self::Probability { .. })
    }
    pub fn supports_quantizer(&self) -> bool {
        !matches!(self, Self::Constant { .. } | Self::ItemList { .. })
    }
    pub(super) fn validate(&self) -> bool {
        match self {
            Self::Constant { value } => value.is_finite(),
            Self::Random { min, max } => min.is_finite() && max.is_finite(),
            Self::Oscillator {
                oscillator_type,
                phase_init,
                frequency,
                freq_table,
                exponent,
                ..
            } => {
                *oscillator_type <= 7
                    && phase_init.is_finite()
                    && frequency.is_finite()
                    && exponent.is_finite()
                    && freq_table.validate().is_ok()
            }
            Self::Segment { table } => table.validate().is_ok(),
            Self::ItemList {
                list_type,
                direction,
                index,
                list_items,
            } => {
                *list_type <= 3
                    && *direction <= 1
                    && *index <= list_items.len().saturating_sub(1)
                    && list_items.iter().all(|v| v.is_finite())
            }
            Self::Probability { settings } => settings.validate().is_ok(),
        }
    }
    pub(super) fn read(g: &Element) -> Result<Self> {
        let real = |name: &str, default| -> Result<f64> {
            Ok(g.one(name)
                .map(Element::number)
                .transpose()?
                .unwrap_or(default))
        };
        let integer = |name: &str, max| -> Result<i64> {
            Ok(g.one(name)
                .map(|v| v.integer(0, max))
                .transpose()?
                .unwrap_or(0))
        };
        let ty = g.require_attr("type")?;
        let value = match ty.strip_prefix("blue.soundObject.jmask.").unwrap_or(ty) {
            "Constant" => {
                g.shape(&["type"], &["value"], &[])?;
                Self::Constant {
                    value: real("value", 1.)?,
                }
            }
            "Random" => {
                g.shape(&["type"], &["min", "max"], &[])?;
                Self::Random {
                    min: real("min", 0.)?,
                    max: real("max", 1.)?,
                }
            }
            "Oscillator" => {
                g.shape(
                    &["type"],
                    &[
                        "oscillatorType",
                        "phaseInit",
                        "frequency",
                        "freqTableEnabled",
                        "table",
                        "exponent",
                    ],
                    &[],
                )?;

                Self::Oscillator {
                    oscillator_type: integer("oscillatorType", 7)? as u8,
                    phase_init: real("phaseInit", 0.)?,
                    frequency: real("frequency", 1.)?,
                    freq_table_enabled: g.bool_or("freqTableEnabled", false)?,
                    freq_table: g
                        .one("table")
                        .map(|t| JMaskTable::read(t, None))
                        .transpose()?
                        .unwrap_or_else(|| JMaskTable::with_endpoints(0.001, 10., 1., 1.)),
                    exponent: real("exponent", 1.)?,
                }
            }
            "Segment" => {
                g.shape(&["type"], &["table"], &[])?;
                Self::Segment {
                    table: JMaskTable::read(g.required("table")?, None)?,
                }
            }
            "ItemList" => {
                g.shape(
                    &["type"],
                    &["listType", "index", "direction", "listItems"],
                    &[],
                )?;
                let mut list_items = vec![];
                if let Some(items) = g.one("listItems") {
                    items.shape(&[], &["item"], &["item"])?;
                    for item in &items.children {
                        list_items.push(item.number()?);
                    }
                }
                Self::ItemList {
                    list_type: integer("listType", 3)? as u8,
                    index: integer("index", i32::MAX as i64)? as usize,
                    direction: integer("direction", 1)? as u8,
                    list_items,
                }
            }
            "Probability" => Self::Probability {
                settings: Box::new(JMaskProbability::read(g)?),
            },
            _ => return Err(g.unsupported("this JMask generator")),
        };
        if !value.validate() {
            return Err(g.unsupported("invalid generator settings"));
        }
        Ok(value)
    }

    pub(super) fn write(&self, w: &mut Writer) {
        let name = match self {
            Self::Constant { .. } => "Constant",
            Self::Random { .. } => "Random",
            Self::Oscillator { .. } => "Oscillator",
            Self::Segment { .. } => "Segment",
            Self::ItemList { .. } => "ItemList",
            Self::Probability { .. } => "Probability",
        };
        w.open(
            "generator",
            &[("type", &format!("blue.soundObject.jmask.{name}"))],
        );
        match self {
            Self::Constant { value } => w.leaf("value", double(*value)),
            Self::Random { min, max } => {
                w.leaf("min", double(*min));
                w.leaf("max", double(*max));
            }
            Self::Segment { table } => table.write(w, None),
            Self::Oscillator {
                oscillator_type,
                phase_init,
                frequency,
                freq_table_enabled,
                freq_table,
                exponent,
            } => {
                w.leaf("oscillatorType", *oscillator_type);
                w.leaf("phaseInit", double(*phase_init));
                w.leaf("frequency", double(*frequency));
                w.leaf("freqTableEnabled", *freq_table_enabled);
                freq_table.write(w, None);
                w.leaf("exponent", double(*exponent));
            }
            Self::ItemList {
                list_type,
                index,
                direction,
                list_items,
            } => {
                w.leaf("listType", *list_type);
                w.leaf("index", *index);
                w.leaf("direction", *direction);
                if list_items.is_empty() {
                    w.empty("listItems", &[]);
                } else {
                    w.open("listItems", &[]);
                    for item in list_items {
                        w.leaf("item", number(*item));
                    }
                    w.close("listItems");
                }
            }
            Self::Probability { settings } => settings.write(w),
        }
        w.close("generator");
    }
}

pub(super) struct GeneratorRun<'a> {
    source: &'a JMaskGenerator,
    frequency: Option<JMaskFrequency<'a>>,
    constant: Option<f64>,
    index: usize,
    heap: Vec<f64>,
}

impl<'a> GeneratorRun<'a> {
    pub(super) fn new(source: &'a JMaskGenerator) -> Self {
        use JMaskGenerator::*;
        let mut frequency = None;
        let mut constant = None;
        let mut heap = vec![];
        match source {
            Oscillator {
                freq_table_enabled: true,
                freq_table,
                ..
            } => {
                let first = freq_table.points.first().map_or(0., |p| p.value);
                constant = freq_table
                    .points
                    .iter()
                    .all(|p| p.value == first)
                    .then_some(first);
                frequency = Some(freq_table.prepare_frequency());
            }
            ItemList {
                list_type: 3,
                list_items,
                ..
            } => heap.clone_from(list_items),
            _ => {}
        }
        Self {
            source,
            frequency,
            constant,
            index: 0,
            heap,
        }
    }
    pub(super) fn sample(
        &mut self,
        time: f64,
        duration: f64,
        mode: i64,
        rng: &mut Draws,
    ) -> std::result::Result<f64, CompileError> {
        use JMaskGenerator::*;
        let value = match self.source {
            Constant { value } => *value,
            Random { min, max } => min + (max - min) * rng.next()?,
            Segment { table } => table.scaled_value(time, duration),
            ItemList {
                list_type,
                list_items,
                ..
            } => {
                let n = list_items.len();
                if n <= 1 {
                    return Ok(list_items.first().copied().unwrap_or(0.));
                }
                let item = match list_type {
                    1 => {
                        let half = n - 1;
                        let cursor = self.index % (2 * half);
                        list_items[half - half.abs_diff(cursor)]
                    }
                    2 => list_items[(rng.next()? * n as f64) as usize],
                    3 => {
                        // The reference shuffles outside its seeded stream. Keep each
                        // block a permutation but make it reproducible across targets.
                        if self.index.is_multiple_of(n) {
                            for i in (1..n).rev() {
                                self.heap
                                    .swap(i, (rng.shuffle()? * ((i + 1) as f64)) as usize);
                            }
                        }
                        self.heap[self.index % n]
                    }
                    _ => list_items[self.index % n],
                };
                self.index += 1;
                item
            }
            Oscillator {
                oscillator_type,
                phase_init,
                frequency,
                exponent,
                ..
            } => {
                let phase = match &self.frequency {
                    None => phase_init + time * frequency,
                    Some(run) if mode == 1 => phase_init + run.legacy_phase(time),
                    Some(run) => {
                        if let Some(fixed) = self.constant {
                            phase_init + time * fixed
                        } else {
                            let phase = phase_init + duration * run.integrate(time / duration);
                            let steps = if *oscillator_type == 4 { 2. } else { 1. };
                            let boundary = (phase * steps).round() / steps;
                            let tolerance = (phase.abs() * f64::EPSILON * 2.).min(1e-10);
                            if (phase - boundary).abs() <= tolerance {
                                boundary
                            } else {
                                phase
                            }
                        }
                    }
                };
                if !phase.is_finite() {
                    return Err(CompileError::new(PATH, "JMask oscillator phase overflow."));
                }
                let unit = phase.rem_euclid(1.);
                match oscillator_type {
                    0 => (std::f64::consts::TAU * phase).sin() * 0.5 + 0.5,
                    1 => (std::f64::consts::TAU * phase).cos() * 0.5 + 0.5,
                    2 => unit,
                    3 => 1. - unit,
                    4 => {
                        if unit < 0.5 {
                            1.
                        } else {
                            0.
                        }
                    }
                    5 => 2. * unit.min(1. - unit),
                    6 => unit.powf(exponent.exp2()),
                    _ => (1. - unit).powf(exponent.exp2()),
                }
            }
            Probability { settings } => settings.sample(time / duration, rng)?,
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(CompileError::new(PATH, "JMask generator overflow."))
        }
    }
}

/// The same java.util.Random stream serves every parameter of a run. Bound
/// rejection sampling as well as the count of generated events.
pub(super) struct Draws {
    state: Option<u64>,
    shuffle_state: Option<u64>,
    remaining: usize,
}
impl Draws {
    pub(super) fn new(seed: Option<i64>) -> Self {
        Self {
            state: seed.map(|s| s as u64 ^ 0x5deece66d),
            // Heap uses Math.random in Electron. Give it its own reproducible
            // stream so permutations never shift seeded pitch or timing draws.
            shuffle_state: seed.map(|s| s as u64 ^ 0x6a09_e667_f3bc),
            remaining: 16 * 1024 * 1024,
        }
    }
    pub(super) fn next(&mut self) -> std::result::Result<f64, CompileError> {
        Self::draw(&mut self.state, &mut self.remaining)
    }
    fn shuffle(&mut self) -> std::result::Result<f64, CompileError> {
        Self::draw(&mut self.shuffle_state, &mut self.remaining)
    }
    fn draw(
        state: &mut Option<u64>,
        remaining: &mut usize,
    ) -> std::result::Result<f64, CompileError> {
        let state = state
            .as_mut()
            .ok_or_else(|| CompileError::new(PATH, "Random JMask generation requires a seed."))?;
        *remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "JMask exceeded its random draw limit."))?;
        let mut draw = |bits: u32| {
            *state = state.wrapping_mul(0x5deece66d).wrapping_add(11) & ((1 << 48) - 1);
            *state >> (48 - bits)
        };
        Ok(((draw(26) << 27) + draw(27)) as f64 / (1u64 << 53) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_permutations_leave_seeded_fields_on_their_own_stream() {
        let list = JMaskGenerator::ItemList {
            list_type: 3,
            index: 0,
            direction: 0,
            list_items: vec![1., 2.],
        };
        let mut run = GeneratorRun::new(&list);
        let mut rng = Draws::new(Some(42));
        let mut baseline = Draws::new(Some(42));
        for _ in 0..5 {
            let a = run.sample(0., 1., 2, &mut rng).unwrap();
            let b = run.sample(0., 1., 2, &mut rng).unwrap();
            assert_eq!(a + b, 3.);
            assert_eq!(rng.next().unwrap(), baseline.next().unwrap());
        }
    }
}
