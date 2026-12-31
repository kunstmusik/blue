//! Probability slot order, defaults and sampling follow the MIT-licensed
//! @blue/data JMask generators.ts and probability-distributions.ts.
use super::{
    CompileError, Element, PATH, Result, Writer, double,
    generators::Draws,
    tables::{JMaskTable, optional_number},
};
use crate::project::operation::{named, named_list};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const XML_PREFIX: &str = "blue.soundObject.jmask.probability.";
const SLOT_NAMES: [&str; 8] = [
    "Uniform",
    "Linear",
    "Triangle",
    "Exponential",
    "Gaussian",
    "Cauchy",
    "Beta",
    "Weibull",
];
const SAMPLE_ATTEMPTS: usize = 1024;

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskProbability {
    pub selected_index: usize,
    #[serde(deserialize_with = "named_list")]
    pub generators: Vec<JMaskDistribution>,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum JMaskDistribution {
    Uniform {},
    Linear {
        direction: u8,
    },
    Triangle {},
    Exponential {
        direction: u8,
        lambda: f64,
        lambda_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        lambda_table: JMaskTable,
    },
    Gaussian {
        sigma: f64,
        mu: f64,
        sigma_table_enabled: bool,
        mu_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        sigma_table: JMaskTable,
        #[serde(deserialize_with = "named")]
        mu_table: JMaskTable,
    },
    Cauchy {
        alpha: f64,
        mu: f64,
        alpha_table_enabled: bool,
        mu_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        alpha_table: JMaskTable,
        #[serde(deserialize_with = "named")]
        mu_table: JMaskTable,
    },
    Beta {
        a: f64,
        b: f64,
        a_table_enabled: bool,
        b_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        a_table: JMaskTable,
        #[serde(deserialize_with = "named")]
        b_table: JMaskTable,
    },
    Weibull {
        s: f64,
        t: f64,
        s_table_enabled: bool,
        t_table_enabled: bool,
        #[serde(deserialize_with = "named")]
        s_table: JMaskTable,
        #[serde(deserialize_with = "named")]
        t_table: JMaskTable,
    },
}

impl Default for JMaskProbability {
    fn default() -> Self {
        Self {
            selected_index: 0,
            generators: default_slots().into(),
        }
    }
}

fn default_slots() -> [JMaskDistribution; 8] {
    let flat = |value| JMaskTable::with_endpoints(0., 1., value, value);
    [
        JMaskDistribution::Uniform {},
        JMaskDistribution::Linear { direction: 0 },
        JMaskDistribution::Triangle {},
        JMaskDistribution::Exponential {
            direction: 0,
            lambda: 0.5,
            lambda_table_enabled: false,
            // Electron rescales the midpoint when setting the minimum on the default table.
            lambda_table: JMaskTable::with_endpoints(0.0001, 1., 0.50005, 0.50005),
        },
        JMaskDistribution::Gaussian {
            sigma: 0.1,
            mu: 0.5,
            sigma_table_enabled: false,
            mu_table_enabled: false,
            sigma_table: flat(0.1),
            mu_table: flat(0.5),
        },
        JMaskDistribution::Cauchy {
            alpha: 0.1,
            mu: 0.5,
            alpha_table_enabled: false,
            mu_table_enabled: false,
            alpha_table: flat(0.1),
            mu_table: flat(0.5),
        },
        JMaskDistribution::Beta {
            a: 0.1,
            b: 0.1,
            a_table_enabled: false,
            b_table_enabled: false,
            a_table: flat(0.1),
            b_table: flat(0.1),
        },
        JMaskDistribution::Weibull {
            s: 0.5,
            t: 2.,
            s_table_enabled: false,
            t_table_enabled: false,
            s_table: flat(0.5),
            t_table: JMaskTable::with_endpoints(0.001, 4., 2., 2.),
        },
    ]
}

impl JMaskProbability {
    pub(super) fn read(node: &Element) -> Result<Self> {
        node.shape(
            &["type"],
            &["selectedIndex", "probabilityGenerator"],
            &["probabilityGenerator"],
        )?;
        if node.name != "generator"
            || !matches!(
                node.require_attr("type")?,
                "Probability" | "blue.soundObject.jmask.Probability"
            )
        {
            return Err(xml_error(node, "Unexpected JMask probability owner."));
        }
        if node.many("probabilityGenerator").count() != SLOT_NAMES.len() {
            return Err(xml_error(
                node,
                "JMask Probability requires all eight distribution slots.",
            ));
        }
        let selected_index = node
            .one("selectedIndex")
            .map(|field| field.integer(0, SLOT_NAMES.len() as i64 - 1))
            .transpose()?
            .unwrap_or(0) as usize;
        let generators = node
            .many("probabilityGenerator")
            .zip(default_slots())
            .map(|(child, slot)| slot.read(child))
            .collect::<Result<_>>()?;
        Ok(Self {
            selected_index,
            generators,
        })
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.leaf("selectedIndex", self.selected_index);
        for generator in &self.generators {
            generator.write(writer);
        }
    }

    pub(super) fn validate(&self) -> std::result::Result<(), &'static str> {
        if self.selected_index >= SLOT_NAMES.len()
            || self.generators.len() != SLOT_NAMES.len()
            || self
                .generators
                .iter()
                .zip(SLOT_NAMES)
                .any(|(slot, name)| slot.name() != name)
        {
            return Err(
                "JMask Probability requires all eight slots in order and a valid selection.",
            );
        }
        self.generators
            .iter()
            .try_for_each(JMaskDistribution::validate)
    }

    pub(super) fn sample(
        &self,
        time: f64,
        rng: &mut Draws,
    ) -> std::result::Result<f64, CompileError> {
        self.generators
            .get(self.selected_index)
            .ok_or_else(|| {
                CompileError::new(PATH, "Invalid JMask probability distribution selection.")
            })?
            .sample(time, rng)
    }
}

impl JMaskDistribution {
    fn name(&self) -> &'static str {
        match self {
            Self::Uniform {} => "Uniform",
            Self::Linear { .. } => "Linear",
            Self::Triangle {} => "Triangle",
            Self::Exponential { .. } => "Exponential",
            Self::Gaussian { .. } => "Gaussian",
            Self::Cauchy { .. } => "Cauchy",
            Self::Beta { .. } => "Beta",
            Self::Weibull { .. } => "Weibull",
        }
    }

    fn read(mut self, node: &Element) -> Result<Self> {
        let kind = node.require_attr("type")?;
        if kind.strip_prefix(XML_PREFIX).unwrap_or(kind) != self.name() {
            return Err(node.issue(
                "value",
                Some("@type"),
                Some(kind),
                "JMask probability distribution is in the wrong slot.",
                "Supply the eight declared distributions in order.",
            ));
        }
        let fields: &[&str] = match &self {
            Self::Uniform {} | Self::Triangle {} => &[],
            Self::Linear { .. } => &["direction"],
            Self::Exponential { .. } => &["direction", "lambda", "lambdaTableEnabled", "table"],
            Self::Gaussian { .. } => &[
                "sigma",
                "mu",
                "sigmaTableEnabled",
                "muTableEnabled",
                "table",
            ],
            Self::Cauchy { .. } => &[
                "alpha",
                "mu",
                "alphaTableEnabled",
                "muTableEnabled",
                "table",
            ],
            Self::Beta { .. } => &["a", "b", "aTableEnabled", "bTableEnabled", "table"],
            Self::Weibull { .. } => &["s", "t", "sTableEnabled", "tTableEnabled", "table"],
        };
        let repeated: &[&str] = match &self {
            Self::Gaussian { .. }
            | Self::Cauchy { .. }
            | Self::Beta { .. }
            | Self::Weibull { .. } => &["table"],
            _ => &[],
        };
        node.shape(&["type"], fields, repeated)?;
        let integer = |maximum| -> Result<u8> {
            Ok(node
                .one("direction")
                .map(|field| field.integer(0, maximum))
                .transpose()?
                .unwrap_or(0) as u8)
        };
        match &mut self {
            Self::Uniform {} | Self::Triangle {} => {}
            Self::Linear { direction } => *direction = integer(1)?,
            Self::Exponential {
                direction,
                lambda,
                lambda_table_enabled,
                lambda_table,
            } => {
                *direction = integer(2)?;
                *lambda = optional_number(node, "lambda", *lambda)?;
                *lambda_table_enabled = node.bool_or("lambdaTableEnabled", false)?;
                if let Some(table) = node.one("table") {
                    *lambda_table = JMaskTable::read(table, None)?;
                }
            }
            Self::Gaussian {
                sigma,
                mu,
                sigma_table_enabled,
                mu_table_enabled,
                sigma_table,
                mu_table,
            } => {
                read_pair(
                    node,
                    SIGMA,
                    MU,
                    (sigma, sigma_table_enabled, sigma_table),
                    (mu, mu_table_enabled, mu_table),
                )?;
            }
            Self::Cauchy {
                alpha,
                mu,
                alpha_table_enabled,
                mu_table_enabled,
                alpha_table,
                mu_table,
            } => {
                read_pair(
                    node,
                    ALPHA,
                    MU,
                    (alpha, alpha_table_enabled, alpha_table),
                    (mu, mu_table_enabled, mu_table),
                )?;
            }
            Self::Beta {
                a,
                b,
                a_table_enabled,
                b_table_enabled,
                a_table,
                b_table,
            } => {
                read_pair(
                    node,
                    A,
                    B,
                    (a, a_table_enabled, a_table),
                    (b, b_table_enabled, b_table),
                )?;
            }
            Self::Weibull {
                s,
                t,
                s_table_enabled,
                t_table_enabled,
                s_table,
                t_table,
            } => {
                read_pair(
                    node,
                    S,
                    T,
                    (s, s_table_enabled, s_table),
                    (t, t_table_enabled, t_table),
                )?;
            }
        }
        self.validate()
            .map_err(|message| xml_error(node, message))?;
        Ok(self)
    }

    fn write(&self, writer: &mut Writer) {
        let kind = format!("{XML_PREFIX}{}", self.name());
        if matches!(self, Self::Uniform {} | Self::Triangle {}) {
            writer.empty("probabilityGenerator", &[("type", &kind)]);
            return;
        }
        writer.open("probabilityGenerator", &[("type", &kind)]);
        match self {
            Self::Uniform {} | Self::Triangle {} => {}
            Self::Linear { direction } => writer.leaf("direction", direction),
            Self::Exponential {
                direction,
                lambda,
                lambda_table_enabled,
                lambda_table,
            } => {
                writer.leaf("direction", direction);
                writer.leaf("lambda", double(*lambda));
                writer.leaf("lambdaTableEnabled", lambda_table_enabled);
                lambda_table.write(writer, None);
            }
            Self::Gaussian {
                sigma,
                mu,
                sigma_table_enabled,
                mu_table_enabled,
                sigma_table,
                mu_table,
            } => {
                write_pair(
                    writer,
                    SIGMA,
                    MU,
                    (*sigma, *sigma_table_enabled, sigma_table),
                    (*mu, *mu_table_enabled, mu_table),
                );
            }
            Self::Cauchy {
                alpha,
                mu,
                alpha_table_enabled,
                mu_table_enabled,
                alpha_table,
                mu_table,
            } => {
                write_pair(
                    writer,
                    ALPHA,
                    MU,
                    (*alpha, *alpha_table_enabled, alpha_table),
                    (*mu, *mu_table_enabled, mu_table),
                );
            }
            Self::Beta {
                a,
                b,
                a_table_enabled,
                b_table_enabled,
                a_table,
                b_table,
            } => {
                write_pair(
                    writer,
                    A,
                    B,
                    (*a, *a_table_enabled, a_table),
                    (*b, *b_table_enabled, b_table),
                );
            }
            Self::Weibull {
                s,
                t,
                s_table_enabled,
                t_table_enabled,
                s_table,
                t_table,
            } => {
                write_pair(
                    writer,
                    S,
                    T,
                    (*s, *s_table_enabled, s_table),
                    (*t, *t_table_enabled, t_table),
                );
            }
        }
        writer.close("probabilityGenerator");
    }

    fn validate(&self) -> std::result::Result<(), &'static str> {
        match self {
            Self::Uniform {} | Self::Triangle {} => Ok(()),
            Self::Linear { direction } => validate_direction(*direction, 1),
            Self::Exponential {
                direction,
                lambda,
                lambda_table,
                ..
            } => {
                validate_direction(*direction, 2)?;
                validate_parameter(*lambda, true, lambda_table)
            }
            Self::Gaussian {
                sigma,
                mu,
                sigma_table,
                mu_table,
                ..
            } => {
                validate_parameter(*sigma, true, sigma_table)?;
                validate_parameter(*mu, false, mu_table)
            }
            Self::Cauchy {
                alpha,
                mu,
                alpha_table,
                mu_table,
                ..
            } => {
                validate_parameter(*alpha, true, alpha_table)?;
                validate_parameter(*mu, false, mu_table)
            }
            Self::Beta {
                a,
                b,
                a_table,
                b_table,
                ..
            } => {
                validate_parameter(*a, true, a_table)?;
                validate_parameter(*b, true, b_table)
            }
            Self::Weibull {
                s,
                t,
                s_table,
                t_table,
                ..
            } => {
                validate_parameter(*s, true, s_table)?;
                validate_parameter(*t, true, t_table)
            }
        }
    }

    fn sample(&self, time: f64, rng: &mut Draws) -> std::result::Result<f64, CompileError> {
        match self {
            Self::Uniform {} => rng.next(),
            Self::Linear { direction } => {
                let first = rng.next()?;
                let second = rng.next()?;
                Ok(if *direction == 0 {
                    first.min(second)
                } else {
                    first.max(second)
                })
            }
            Self::Triangle {} => Ok((rng.next()? + rng.next()?) * 0.5),
            Self::Exponential {
                direction,
                lambda,
                lambda_table_enabled,
                lambda_table,
            } => {
                let lambda = parameter(time, *lambda, *lambda_table_enabled, lambda_table)?;
                bounded(self.name(), || {
                    let draw = rng.next()?;
                    if *direction == 2 {
                        let draw = 2. * draw;
                        let value = if draw > 1. {
                            -(2. - draw).ln()
                        } else {
                            draw.ln()
                        };
                        let value = value / 14. / lambda + 0.5;
                        Ok(in_unit_interval(value))
                    } else if draw == 0. {
                        Ok(None)
                    } else {
                        let value = -draw.ln() / 7. / lambda;
                        let result = if *direction == 1 { 1. - value } else { value };
                        Ok((value <= 1. || value.is_nan()).then_some(result))
                    }
                })
            }
            Self::Gaussian {
                sigma,
                mu,
                sigma_table_enabled,
                mu_table_enabled,
                sigma_table,
                mu_table,
            } => {
                let sigma = parameter(time, *sigma, *sigma_table_enabled, sigma_table)?;
                let mu = parameter(time, *mu, *mu_table_enabled, mu_table)?;
                bounded(self.name(), || {
                    let mut sum = 0.;
                    for _ in 0..12 {
                        sum += rng.next()?;
                    }
                    Ok(in_unit_interval(sigma * (sum - 6.) + mu))
                })
            }
            Self::Cauchy {
                alpha,
                mu,
                alpha_table_enabled,
                mu_table_enabled,
                alpha_table,
                mu_table,
            } => {
                let alpha = parameter(time, *alpha, *alpha_table_enabled, alpha_table)?;
                let mu = parameter(time, *mu, *mu_table_enabled, mu_table)?;
                bounded(self.name(), || {
                    let draw = rng.next()?;
                    Ok(if draw == 0.5 {
                        None
                    } else {
                        in_unit_interval(alpha * (draw * PI).tan() + mu)
                    })
                })
            }
            Self::Beta {
                a,
                b,
                a_table_enabled,
                b_table_enabled,
                a_table,
                b_table,
            } => {
                let a = parameter(time, *a, *a_table_enabled, a_table)?;
                let b = parameter(time, *b, *b_table_enabled, b_table)?;
                bounded(self.name(), || {
                    let first = rng.next()?.powf(1. / a);
                    let second = rng.next()?.powf(1. / b);
                    let sum = first + second;
                    Ok((sum <= 1. || sum.is_nan()).then(|| first / sum))
                })
            }
            Self::Weibull {
                s,
                t,
                s_table_enabled,
                t_table_enabled,
                s_table,
                t_table,
            } => {
                let s = parameter(time, *s, *s_table_enabled, s_table)?;
                let t = parameter(time, *t, *t_table_enabled, t_table)?;
                bounded(self.name(), || {
                    let reciprocal = 1. / (1. - rng.next()?);
                    let value = s * reciprocal.ln().powf(1. / t);
                    Ok((value <= 1. || value.is_nan()).then_some(value))
                })
            }
        }
    }
}

type Field = (&'static str, &'static str, &'static str);
const SIGMA: Field = ("sigma", "sigmaTableEnabled", "sigmaTable");
const MU: Field = ("mu", "muTableEnabled", "muTable");
const ALPHA: Field = ("alpha", "alphaTableEnabled", "alphaTable");
const A: Field = ("a", "aTableEnabled", "aTable");
const B: Field = ("b", "bTableEnabled", "bTable");
const S: Field = ("s", "sTableEnabled", "sTable");
const T: Field = ("t", "tTableEnabled", "tTable");

fn read_pair(
    node: &Element,
    first: Field,
    second: Field,
    a: (&mut f64, &mut bool, &mut JMaskTable),
    b: (&mut f64, &mut bool, &mut JMaskTable),
) -> Result<()> {
    let mut slots = [(first, a), (second, b)];
    for ((name, enabled, _), (value, uses_table, _)) in &mut slots {
        **value = optional_number(node, name, **value)?;
        **uses_table = node.bool_or(enabled, false)?;
    }
    let mut seen = [false; 2];
    for table in node.many("table") {
        let id = table.require_attr("tableId")?;
        let index = slots
            .iter()
            .position(|((_, _, table_id), _)| *table_id == id)
            .filter(|index| !seen[*index])
            .ok_or_else(|| {
                table.issue(
                    "value",
                    Some("@tableId"),
                    Some(id),
                    "Unknown or duplicate JMask probability table selector.",
                    "Use each declared contextual table selector at most once.",
                )
            })?;
        *slots[index].1.2 = JMaskTable::read(table, Some(id))?;
        seen[index] = true;
    }
    Ok(())
}

fn write_pair(
    writer: &mut Writer,
    first: Field,
    second: Field,
    a: (f64, bool, &JMaskTable),
    b: (f64, bool, &JMaskTable),
) {
    writer.leaf(first.0, double(a.0));
    writer.leaf(second.0, double(b.0));
    writer.leaf(first.1, a.1);
    writer.leaf(second.1, b.1);
    a.2.write(writer, Some(first.2));
    b.2.write(writer, Some(second.2));
}

fn xml_error(node: &Element, message: &str) -> Box<crate::project::Issue> {
    node.issue(
        "value",
        None,
        None,
        message,
        "Supply a valid JMask Probability definition.",
    )
}

fn validate_direction(direction: u8, max: u8) -> std::result::Result<(), &'static str> {
    if direction > max {
        return Err("Invalid JMask probability direction.");
    }
    Ok(())
}

fn validate_parameter(
    value: f64,
    positive: bool,
    table: &JMaskTable,
) -> std::result::Result<(), &'static str> {
    if !value.is_finite() || (positive && value <= 0.) {
        return Err("Invalid JMask probability parameter.");
    }
    table.validate()
}

fn parameter(
    time: f64,
    value: f64,
    enabled: bool,
    table: &JMaskTable,
) -> std::result::Result<f64, CompileError> {
    let value = if enabled { table.value(time) } else { value };
    if !value.is_finite() {
        return Err(CompileError::new(
            PATH,
            "JMask probability has a non-finite table value.",
        ));
    }
    Ok(value)
}

// NaN exits the reference rejection loop. Report a non-finite sample rather
// than spending the budget retrying it or writing it as a Csound p-field.
fn in_unit_interval(value: f64) -> Option<f64> {
    ((0. ..=1.).contains(&value) || value.is_nan()).then_some(value)
}

fn bounded(
    name: &str,
    mut candidate: impl FnMut() -> std::result::Result<Option<f64>, CompileError>,
) -> std::result::Result<f64, CompileError> {
    for _ in 0..SAMPLE_ATTEMPTS {
        if let Some(value) = candidate()? {
            if value.is_finite() {
                return Ok(value);
            }
            return Err(CompileError::new(
                PATH,
                format!("JMask {name} generated a non-finite sample."),
            ));
        }
    }
    Err(CompileError::new(
        PATH,
        format!("JMask {name} exceeded {SAMPLE_ATTEMPTS} probability attempts."),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_generator(probability: &JMaskProbability) -> String {
        let mut writer = Writer::default();
        writer.open(
            "generator",
            &[("type", "blue.soundObject.jmask.Probability")],
        );
        probability.write(&mut writer);
        writer.close("generator");
        writer.finish()
    }

    #[test]
    fn all_probability_slots_round_trip_selected_and_dormant_tables() {
        let mut settings = JMaskProbability {
            selected_index: 6,
            ..Default::default()
        };
        let JMaskDistribution::Cauchy {
            alpha_table_enabled,
            alpha_table,
            ..
        } = &mut settings.generators[5]
        else {
            panic!("Cauchy slot is missing");
        };
        *alpha_table_enabled = true;
        *alpha_table = JMaskTable::with_endpoints(0., 2., 0.25, 0.75);
        let xml = write_generator(&settings);
        let node = Element::parse(&xml).unwrap();
        assert_eq!(JMaskProbability::read(&node).unwrap(), settings);
        assert_eq!(
            serde_json::from_str::<JMaskProbability>(&serde_json::to_string(&settings).unwrap())
                .unwrap(),
            settings,
        );
        let short = xml.replace(XML_PREFIX, "");
        assert_eq!(
            JMaskProbability::read(&Element::parse(&short).unwrap()).unwrap(),
            settings
        );
    }

    #[test]
    fn probability_rejects_incomplete_wrong_and_malformed_slots() {
        for kind in ["uniform", "triangle"] {
            let unsupported = serde_json::json!({ "kind": kind, "extra": true });
            assert!(serde_json::from_value::<JMaskDistribution>(unsupported).is_err());
        }
        let xml = write_generator(&JMaskProbability::default());
        let mut settings = JMaskProbability::default();
        settings.generators.swap(0, 1);
        assert!(settings.validate().is_err());
        for bad in [
            xml.replace("probability.Uniform", "probability.Triangle"),
            xml.replace(
                "<selectedIndex>0</selectedIndex>",
                "<selectedIndex>8</selectedIndex>",
            ),
            xml.replace("<lambda>0.5</lambda>", "<lambda>0</lambda>"),
            xml.replace("tableId=\"sigmaTable\"", "tableId=\"muTable\""),
            xml.replace("tableId=\"sigmaTable\"", "tableId=\"unmappedTable\""),
            "<generator type=\"Probability\"/>".to_owned(),
        ] {
            assert!(
                JMaskProbability::read(&Element::parse(&bad).unwrap()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn seeded_distributions_are_reproducible_and_respect_distribution_shape() {
        let expected = [0.7275636800328681, 0.6832234717598454];
        let uniform = JMaskDistribution::Uniform {};
        let linear = JMaskDistribution::Linear { direction: 1 };
        let triangle = JMaskDistribution::Triangle {};
        assert_eq!(
            uniform.sample(0., &mut Draws::new(Some(42))).unwrap(),
            expected[0]
        );
        assert_eq!(
            linear.sample(0., &mut Draws::new(Some(42))).unwrap(),
            expected[0]
        );
        assert_eq!(
            triangle.sample(0., &mut Draws::new(Some(42))).unwrap(),
            (expected[0] + expected[1]) / 2.,
        );
        for distribution in default_slots() {
            let mut first = Draws::new(Some(42));
            let mut second = Draws::new(Some(42));
            for time in [0., 0.5, 1.] {
                let value = distribution.sample(time, &mut first).unwrap();
                assert!((0. ..=1.).contains(&value), "{distribution:?}: {value}");
                assert_eq!(value, distribution.sample(time, &mut second).unwrap());
            }
        }
    }

    #[test]
    fn sampling_uses_table_time_and_stops_impossible_rejections() {
        let gaussian = JMaskDistribution::Gaussian {
            sigma: 0.1,
            mu: 0.5,
            sigma_table_enabled: true,
            mu_table_enabled: true,
            sigma_table: JMaskTable::with_endpoints(0., 1., 0., 0.),
            mu_table: JMaskTable::with_endpoints(0., 1., 0.25, 0.75),
        };
        let mut draws = Draws::new(Some(42));
        assert_eq!(gaussian.sample(0.25, &mut draws).unwrap(), 0.375);
        assert_eq!(gaussian.sample(0.75, &mut draws).unwrap(), 0.625);
        let impossible = JMaskDistribution::Exponential {
            direction: 0,
            lambda: 1e-300,
            lambda_table_enabled: false,
            lambda_table: JMaskTable::default(),
        };
        let error = impossible.sample(0.5, &mut draws).unwrap_err();
        assert!(error.message.contains("1024 probability attempts"));
        assert!(
            gaussian
                .sample(0.25, &mut Draws::new(None))
                .unwrap_err()
                .message
                .contains("requires a seed")
        );
    }
}
