//! Table XML and timing follow @blue/data's JMask core-table-modifiers.ts (MIT).
use crate::project::{
    operation::named_list,
    xml::{Element, Result, Writer, double, number},
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskTablePoint {
    pub time: f64,
    pub value: f64,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskTable {
    pub min: f64,
    pub max: f64,
    /// 0 selects steps, 1 shaped interpolation, and 2 cosine interpolation.
    pub interpolation_type: u8,
    pub interpolation: f64,
    #[serde(deserialize_with = "named_list")]
    pub points: Vec<JMaskTablePoint>,
}

impl Default for JMaskTable {
    fn default() -> Self {
        Self::with_endpoints(0., 1., 0.5, 0.5)
    }
}

impl JMaskTable {
    /// Construct a line with points at normalized time zero and one.
    pub fn with_endpoints(min: f64, max: f64, first: f64, last: f64) -> Self {
        Self {
            min,
            max,
            interpolation_type: 1,
            interpolation: 0.,
            points: vec![
                JMaskTablePoint {
                    time: 0.,
                    value: first,
                },
                JMaskTablePoint {
                    time: 1.,
                    value: last,
                },
            ],
        }
    }

    pub(super) fn read(node: &Element, table_id: Option<&str>) -> Result<Self> {
        node.shape(
            &["tableId"],
            &["min", "max", "interpolationType", "interpolation", "points"],
            &[],
        )?;
        if node.name != "table" || node.attr("tableId") != table_id {
            return Err(node.issue(
                "value",
                Some("@tableId"),
                node.attr("tableId"),
                "Unexpected JMask table or contextual table selector.",
                "Supply the table expected by this JMask owner.",
            ));
        }
        let mut points: Vec<JMaskTablePoint> = vec![];
        if let Some(container) = node.one("points") {
            container.shape(&[], &["point"], &["point"])?;
            points.reserve(container.children.len());
            for point in &container.children {
                point.shape(&["time", "value"], &[], &[])?;
                let time = point.attr_number("time")?;
                let value = point.attr_number("value")?;
                if points.last().is_some_and(|previous| previous.time > time) {
                    return Err(point.issue(
                        "value",
                        Some("@time"),
                        point.attr("time"),
                        "JMask table points must retain ascending time order.",
                        "Correct the ordered finite coordinates.",
                    ));
                }
                points.push(JMaskTablePoint { time, value });
            }
        }
        let table = Self {
            min: optional_number(node, "min", 0.)?,
            max: optional_number(node, "max", 1.)?,
            interpolation_type: node
                .one("interpolationType")
                .map(|field| field.integer(0, 2))
                .transpose()?
                .unwrap_or(1) as u8,
            interpolation: optional_number(node, "interpolation", 0.)?,
            points,
        };
        table.validate().map_err(|message| {
            node.issue("value", None, None, message, "Supply a valid JMask table.")
        })?;
        Ok(table)
    }

    pub(super) fn write(&self, writer: &mut Writer, table_id: Option<&str>) {
        match table_id {
            Some(id) => writer.open("table", &[("tableId", id)]),
            None => writer.open("table", &[]),
        }
        writer.leaf("min", double(self.min));
        writer.leaf("max", double(self.max));
        writer.leaf("interpolationType", self.interpolation_type);
        writer.leaf("interpolation", double(self.interpolation));
        if self.points.is_empty() {
            writer.empty("points", &[]);
            writer.close("table");
            return;
        }
        writer.open("points", &[]);
        for point in &self.points {
            writer.empty(
                "point",
                &[
                    ("time", &number(point.time)),
                    ("value", &number(point.value)),
                ],
            );
        }
        writer.close("points");
        writer.close("table");
    }

    pub(super) fn validate(&self) -> std::result::Result<(), &'static str> {
        if !self.min.is_finite() || !self.max.is_finite() || self.min > self.max {
            return Err("JMask table bounds must be finite and ordered.");
        }
        if self.interpolation_type > 2 || !self.interpolation.is_finite() {
            return Err("Invalid JMask table interpolation.");
        }
        if self
            .points
            .iter()
            .any(|point| !point.time.is_finite() || !point.value.is_finite())
        {
            return Err("JMask table points must be finite.");
        }
        if self
            .points
            .windows(2)
            .any(|pair| pair[1].time < pair[0].time)
        {
            return Err("JMask table points must retain ascending time order.");
        }
        Ok(())
    }

    pub(super) fn value(&self, time: f64) -> f64 {
        self.scaled_value(time, 1.)
    }

    // Segment scales each point into beat time. Dividing the query by the
    // duration could move a query across a duplicate point's step boundary.
    pub(super) fn scaled_value(&self, time: f64, time_scale: f64) -> f64 {
        let [first, others @ ..] = self.points.as_slice() else {
            return 0.;
        };
        if others.is_empty() || time <= 0. {
            return first.value;
        }
        let next = self
            .points
            .partition_point(|point| point.time * time_scale <= time);
        if next == self.points.len()
            || (next >= 2 && self.points[next - 1].time * time_scale == time)
        {
            return self.points[next - 1].value;
        }

        let left = next.saturating_sub(1);
        let a = self.points[left];
        let b = self.points[left + 1];
        if self.interpolation_type == 0 {
            return a.value;
        }
        let left_time = a.time * time_scale;
        let ratio = (time - left_time) / (b.time * time_scale - left_time);
        let delta = b.value - a.value;
        if self.interpolation_type == 2 {
            return a.value
                + ((std::f64::consts::PI * ratio + std::f64::consts::PI).cos() / 2. + 0.5) * delta;
        }
        let curve = self.interpolation;
        if curve == 0. {
            a.value + ratio * delta
        } else if reversed_shape(curve, a.value, b.value) {
            b.value + (1. - ratio).powf(curve.abs() + 1.) * (a.value - b.value)
        } else {
            a.value + ratio.powf(curve.abs() + 1.) * delta
        }
    }

    pub(super) fn prepare_frequency(&self) -> JMaskFrequency<'_> {
        let exponent = self.interpolation.exp2();
        let mut prefix = Vec::with_capacity(self.points.len().max(1));
        prefix.push((0., 0.));
        let mut legacy = 0.;
        let mut current = 0.;
        for pair in self.points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let width = to.time - from.time;
            legacy += if self.interpolation_type == 0 {
                to.time * from.value - from.time * from.value
            } else {
                self.legacy_area(width, from, to, exponent)
            };
            current += self.frequency_area(width, from, to);
            prefix.push((legacy, current));
        }
        let mut frequency = JMaskFrequency {
            table: self,
            prefix,
            exponent,
            origin: 0.,
        };
        frequency.origin = frequency.integral_at(0.);
        frequency
    }

    fn legacy_area(
        &self,
        elapsed: f64,
        from: JMaskTablePoint,
        to: JMaskTablePoint,
        exponent: f64,
    ) -> f64 {
        elapsed * from.value
            + (elapsed.powf(1. + exponent) * (to.value - from.value))
                / ((1. + exponent) * (to.time - from.time).powf(exponent))
    }

    fn frequency_area(&self, elapsed: f64, from: JMaskTablePoint, to: JMaskTablePoint) -> f64 {
        let width = to.time - from.time;
        if width == 0. || self.interpolation_type == 0 || from.value == to.value {
            return elapsed * from.value;
        }
        let ratio = elapsed / width;
        let area = if self.interpolation_type == 2 {
            let pi = std::f64::consts::PI;
            (ratio - (pi * ratio).sin() / pi) / 2.
        } else {
            let power = self.interpolation.abs() + 2.;
            if reversed_shape(self.interpolation, from.value, to.value) {
                ratio + ((1. - ratio).powf(power) - 1.) / power
            } else {
                ratio.powf(power) / power
            }
        };
        elapsed * from.value + width * (to.value - from.value) * area
    }
}

fn reversed_shape(curve: f64, from: f64, to: f64) -> bool {
    (curve > 0. && to < from) || (curve < 0. && to >= from)
}

/// Generation-local prefix areas. Preparing once keeps oscillator samples
/// logarithmic in the number of authored points.
pub(super) struct JMaskFrequency<'a> {
    table: &'a JMaskTable,
    prefix: Vec<(f64, f64)>,
    exponent: f64,
    origin: f64,
}

impl JMaskFrequency<'_> {
    pub(super) fn legacy_phase(&self, time: f64) -> f64 {
        if time.is_nan() {
            return time;
        }
        let points = &self.table.points;
        let Some(first) = points.first() else {
            return 0.;
        };
        let units = time * 1e10;
        let floor = units.floor();
        // Math.round ties toward +infinity, including negative half-steps.
        let rounded = (if units - floor >= 0.5 {
            floor + 1.
        } else {
            floor
        }) / 1e10;
        if points.len() == 1 {
            return rounded * first.value;
        }
        if rounded <= first.time {
            return first.time * first.value - rounded * first.value;
        }

        let next = points.partition_point(|point| point.time < rounded);
        let left = next - 1;
        let from = points[left];
        let prefix = self.prefix[left].0;
        if self.table.interpolation_type == 0 || next == points.len() {
            return prefix + (rounded * from.value - from.time * from.value);
        }
        // getphs switches to the final value at the endpoint, even if
        // the lower bound search found an earlier point at that same time.
        let last = points[points.len() - 1];
        if rounded == last.time {
            return prefix + (rounded * last.value - last.time * last.value);
        }
        let to = points[next];
        prefix
            + self
                .table
                .legacy_area(rounded - from.time, from, to, self.exponent)
    }

    pub(super) fn integrate(&self, time: f64) -> f64 {
        if time.is_nan() {
            return time;
        }
        let Some(first) = self.table.points.first() else {
            return 0.;
        };
        if time.max(0.) <= first.time {
            return time * first.value;
        }
        self.integral_at(time) - self.origin
    }

    fn integral_at(&self, time: f64) -> f64 {
        let points = &self.table.points;
        let Some(first) = points.first() else {
            return 0.;
        };
        if time < first.time {
            return (time - first.time) * first.value;
        }
        let next = points.partition_point(|point| point.time <= time);
        let left = next - 1;
        let from = points[left];
        let elapsed = time - from.time;
        let prefix = self.prefix[left].1;
        match points.get(next) {
            Some(to) => prefix + self.table.frequency_area(elapsed, from, *to),
            None => prefix + elapsed * from.value,
        }
    }
}

pub(super) fn optional_number(node: &Element, name: &str, default: f64) -> Result<f64> {
    Ok(node
        .one(name)
        .map(Element::number)
        .transpose()?
        .unwrap_or(default))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_validate_selectors_and_preserve_duplicate_points() {
        let xml = r#"<table tableId="lowTable"><points>
            <point time="0" value="0"/><point time="0.5" value="0.25"/>
            <point time="0.5" value="0.75"/><point time="1" value="1"/>
            </points></table>"#;
        let node = Element::parse(xml).unwrap();
        assert!(JMaskTable::read(&node, None).is_err());
        assert!(JMaskTable::read(&node, Some("highTable")).is_err());
        let table = JMaskTable::read(&node, Some("lowTable")).unwrap();
        assert_eq!(table.value(0.5), 0.75);
        assert_eq!(table.scaled_value(1.5, 3.), 0.75);
        assert_eq!(table.value(0.25), 0.125);
        assert_eq!(table.value(1.25), 1.);

        let mut writer = Writer::default();
        table.write(&mut writer, Some("lowTable"));
        let saved = Element::parse(&writer.finish()).unwrap();
        assert_eq!(JMaskTable::read(&saved, Some("lowTable")).unwrap(), table);

        let reversed = Element::parse(&xml.replace("time=\"1\"", "time=\"0.2\"")).unwrap();
        let issue = JMaskTable::read(&reversed, Some("lowTable")).unwrap_err();
        assert_eq!(issue.member.as_deref(), Some("@time"));
        assert!(issue.path.contains("point[4]"));
    }

    #[test]
    fn editable_tables_distinguish_missing_and_empty_curves() {
        let empty = Element::parse("<table/>").unwrap();
        assert_eq!(JMaskTable::read(&empty, None).unwrap().value(0.5), 0.);
        assert_eq!(JMaskTable::default().value(0.5), 0.5);
        for input in [
            r#"{"min":0,"max":1,"interpolationType":1,"interpolation":0}"#,
            r#"{"min":0,"max":1,"interpolationType":1,"interpolation":0,"points":[[0,1]]}"#,
            r#"{"min":0,"max":1,"interpolationType":1,"interpolation":0,"points":[],"extra":0}"#,
        ] {
            assert!(
                serde_json::from_str::<JMaskTable>(input).is_err(),
                "{input}"
            );
        }
    }

    #[test]
    fn interpolation_modes_use_distinct_shapes_and_integrals() {
        let mut table = JMaskTable::with_endpoints(0., 1., 0., 1.);
        table.interpolation_type = 0;
        assert_eq!(table.value(0.25), 0.);
        assert_eq!(table.prepare_frequency().integrate(0.25), 0.);

        table.interpolation_type = 1;
        table.interpolation = 1.;
        assert_eq!(table.value(0.5), 0.25);
        assert!((table.prepare_frequency().integrate(0.5) - 1. / 24.).abs() < 1e-12);
        assert!((table.prepare_frequency().legacy_phase(0.5) - 1. / 24.).abs() < 1e-12);

        table.interpolation_type = 2;
        assert!((table.value(0.5) - 0.5).abs() < 1e-12);
        assert!((table.prepare_frequency().integrate(1.) - 0.5).abs() < 1e-12);
        // Legacy mode deliberately takes the prior prefix at the final knot.
        assert_eq!(table.prepare_frequency().legacy_phase(1.), 0.);
    }
}
