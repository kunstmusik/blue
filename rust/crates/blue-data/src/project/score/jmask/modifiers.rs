//! Modifier XML, normalized table timing and accumulation follow
//! @blue/data's JMask core-table-modifiers.ts and field-parameter.ts (MIT).
use super::tables::{JMaskTable, optional_number};
use crate::project::{
    operation::named,
    xml::{Element, Result, Writer, double},
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskMask {
    pub high: f64,
    pub low: f64,
    pub map_value: f64,
    pub high_table_enabled: bool,
    pub low_table_enabled: bool,
    #[serde(deserialize_with = "named")]
    pub high_table: JMaskTable,
    #[serde(deserialize_with = "named")]
    pub low_table: JMaskTable,
    pub enabled: bool,
}

impl Default for JMaskMask {
    fn default() -> Self {
        Self {
            high: 1.,
            low: 0.,
            map_value: 0.,
            high_table_enabled: false,
            low_table_enabled: false,
            high_table: JMaskTable::default(),
            low_table: JMaskTable::default(),
            enabled: false,
        }
    }
}

impl JMaskMask {
    pub(super) fn read(node: &Element) -> Result<Self> {
        modifier_shape(
            node,
            "mask",
            &[
                "highTableEnabled",
                "lowTableEnabled",
                "low",
                "high",
                "mapValue",
                "enabled",
                "table",
            ],
        )?;
        let mut result = Self {
            high: optional_number(node, "high", 1.)?,
            low: optional_number(node, "low", 0.)?,
            map_value: optional_number(node, "mapValue", 0.)?,
            high_table_enabled: node.bool_or("highTableEnabled", false)?,
            low_table_enabled: node.bool_or("lowTableEnabled", false)?,
            enabled: node.bool_or("enabled", false)?,
            ..Self::default()
        };
        read_tables(
            node,
            [
                ("highTable", &mut result.high_table),
                ("lowTable", &mut result.low_table),
            ],
        )?;
        result
            .validate()
            .map_err(|message| invalid_modifier(node, message))?;
        Ok(result)
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.open("mask", &[]);
        writer.leaf("highTableEnabled", self.high_table_enabled);
        writer.leaf("lowTableEnabled", self.low_table_enabled);
        writer.leaf("low", double(self.low));
        writer.leaf("high", double(self.high));
        writer.leaf("mapValue", double(self.map_value));
        writer.leaf("enabled", self.enabled);
        self.high_table.write(writer, Some("highTable"));
        self.low_table.write(writer, Some("lowTable"));
        writer.close("mask");
    }

    pub(super) fn validate(&self) -> std::result::Result<(), &'static str> {
        validate_bounds(self.low, self.high)?;
        if !self.map_value.is_finite() {
            return Err("JMask mask mapping exponent must be finite.");
        }
        self.high_table.validate()?;
        self.low_table.validate()
    }

    pub(super) fn value(&self, time: f64, duration: f64, input: f64) -> f64 {
        if !self.enabled {
            return input;
        }
        let time = normalized_time(time, duration);
        let low = table_or_constant(time, self.low_table_enabled, &self.low_table, self.low);
        let high = table_or_constant(time, self.high_table_enabled, &self.high_table, self.high);
        let mapped = if self.map_value == 0. {
            input
        } else {
            input.powf(self.map_value)
        };
        low + (high - low) * mapped
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskQuantizer {
    pub grid_size: f64,
    pub strength: f64,
    pub offset: f64,
    pub grid_size_table_enabled: bool,
    pub strength_table_enabled: bool,
    pub offset_table_enabled: bool,
    #[serde(deserialize_with = "named")]
    pub grid_size_table: JMaskTable,
    #[serde(deserialize_with = "named")]
    pub strength_table: JMaskTable,
    #[serde(deserialize_with = "named")]
    pub offset_table: JMaskTable,
    pub enabled: bool,
}

impl Default for JMaskQuantizer {
    fn default() -> Self {
        Self {
            grid_size: 1.,
            strength: 1.,
            offset: 0.,
            grid_size_table_enabled: false,
            strength_table_enabled: false,
            offset_table_enabled: false,
            grid_size_table: JMaskTable::with_endpoints(5e-324, 1., 1., 0.5),
            strength_table: JMaskTable::with_endpoints(0., 1., 1., 0.5),
            offset_table: JMaskTable::with_endpoints(0., 1., 0., 0.5),
            enabled: false,
        }
    }
}

impl JMaskQuantizer {
    pub(super) fn read(node: &Element) -> Result<Self> {
        modifier_shape(
            node,
            "quantizer",
            &[
                "gridSize",
                "strength",
                "offset",
                "gridSizeTableEnabled",
                "strengthTableEnabled",
                "offsetTableEnabled",
                "enabled",
                "table",
            ],
        )?;
        let mut result = Self {
            grid_size: optional_number(node, "gridSize", 1.)?,
            strength: optional_number(node, "strength", 1.)?,
            offset: optional_number(node, "offset", 0.)?,
            grid_size_table_enabled: node.bool_or("gridSizeTableEnabled", false)?,
            strength_table_enabled: node.bool_or("strengthTableEnabled", false)?,
            offset_table_enabled: node.bool_or("offsetTableEnabled", false)?,
            enabled: node.bool_or("enabled", false)?,
            ..Self::default()
        };
        read_tables(
            node,
            [
                ("gridSizeTable", &mut result.grid_size_table),
                ("strengthTable", &mut result.strength_table),
                ("offsetTable", &mut result.offset_table),
            ],
        )?;
        result
            .validate()
            .map_err(|message| invalid_modifier(node, message))?;
        Ok(result)
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.open("quantizer", &[]);
        writer.leaf("gridSize", double(self.grid_size));
        writer.leaf("strength", double(self.strength));
        writer.leaf("offset", double(self.offset));
        writer.leaf("gridSizeTableEnabled", self.grid_size_table_enabled);
        writer.leaf("strengthTableEnabled", self.strength_table_enabled);
        writer.leaf("offsetTableEnabled", self.offset_table_enabled);
        writer.leaf("enabled", self.enabled);
        self.grid_size_table.write(writer, Some("gridSizeTable"));
        self.strength_table.write(writer, Some("strengthTable"));
        self.offset_table.write(writer, Some("offsetTable"));
        writer.close("quantizer");
    }

    pub(super) fn validate(&self) -> std::result::Result<(), &'static str> {
        if ![self.grid_size, self.strength, self.offset]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err("JMask quantizer settings must be finite.");
        }
        if self.enabled && self.grid_size <= 0. {
            return Err("An enabled JMask quantizer requires a positive grid size.");
        }
        self.grid_size_table.validate()?;
        self.strength_table.validate()?;
        self.offset_table.validate()
    }

    pub(super) fn value(&self, time: f64, duration: f64, input: f64) -> f64 {
        if !self.enabled {
            return input;
        }
        let time = normalized_time(time, duration);
        let grid = table_or_constant(
            time,
            self.grid_size_table_enabled,
            &self.grid_size_table,
            self.grid_size,
        );
        if grid == 0. {
            return input;
        }
        let strength = table_or_constant(
            time,
            self.strength_table_enabled,
            &self.strength_table,
            self.strength,
        );
        let offset = table_or_constant(
            time,
            self.offset_table_enabled,
            &self.offset_table,
            self.offset,
        );
        let shifted = input - offset;
        let nearest = ((shifted + grid / 2.) / grid).floor();
        let error = shifted / grid - nearest;
        offset + (nearest + error * (1. - strength)) * grid
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskAccumulator {
    #[serde(deserialize_with = "named")]
    pub high_table: JMaskTable,
    #[serde(deserialize_with = "named")]
    pub low_table: JMaskTable,
    pub high_table_enabled: bool,
    pub low_table_enabled: bool,
    /// 0 accumulates freely, 1 limits, 2 mirrors, and 3 wraps.
    pub mode: u8,
    pub low: f64,
    pub high: f64,
    pub initial_value: f64,
    pub enabled: bool,
}

impl Default for JMaskAccumulator {
    fn default() -> Self {
        Self {
            high_table: JMaskTable::default(),
            low_table: JMaskTable::default(),
            high_table_enabled: false,
            low_table_enabled: false,
            mode: 0,
            low: 0.,
            high: 1.,
            initial_value: 0.,
            enabled: false,
        }
    }
}

impl JMaskAccumulator {
    pub(super) fn read(node: &Element) -> Result<Self> {
        modifier_shape(
            node,
            "accumulator",
            &[
                "highTableEnabled",
                "lowTableEnabled",
                "mode",
                "low",
                "high",
                "initialValue",
                "enabled",
                "table",
            ],
        )?;
        let mut result = Self {
            high_table_enabled: node.bool_or("highTableEnabled", false)?,
            low_table_enabled: node.bool_or("lowTableEnabled", false)?,
            mode: node
                .one("mode")
                .map(|f| f.integer(0, 3))
                .transpose()?
                .unwrap_or(0) as u8,
            low: optional_number(node, "low", 0.)?,
            high: optional_number(node, "high", 1.)?,
            initial_value: optional_number(node, "initialValue", 0.)?,
            enabled: node.bool_or("enabled", false)?,
            ..Self::default()
        };
        read_tables(
            node,
            [
                ("highTable", &mut result.high_table),
                ("lowTable", &mut result.low_table),
            ],
        )?;
        result
            .validate()
            .map_err(|message| invalid_modifier(node, message))?;
        Ok(result)
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.open("accumulator", &[]);
        self.high_table.write(writer, Some("highTable"));
        self.low_table.write(writer, Some("lowTable"));
        writer.leaf("highTableEnabled", self.high_table_enabled);
        writer.leaf("lowTableEnabled", self.low_table_enabled);
        writer.leaf("mode", self.mode);
        writer.leaf("low", double(self.low));
        writer.leaf("high", double(self.high));
        writer.leaf("initialValue", double(self.initial_value));
        writer.leaf("enabled", self.enabled);
        writer.close("accumulator");
    }

    pub(super) fn validate(&self) -> std::result::Result<(), &'static str> {
        validate_bounds(self.low, self.high)?;
        if self.mode > 3 || !self.initial_value.is_finite() {
            return Err("Invalid JMask accumulator mode or initial value.");
        }
        self.high_table.validate()?;
        self.low_table.validate()
    }

    /// Use a fresh state for each parameter on each render.
    pub(super) fn value(
        &self,
        time: f64,
        duration: f64,
        input: f64,
        state: &mut Option<f64>,
    ) -> f64 {
        if !self.enabled {
            return input;
        }
        let mut value = state.unwrap_or(self.initial_value) + input;
        if self.mode != 0 {
            let time = normalized_time(time, duration);
            let low = table_or_constant(time, self.low_table_enabled, &self.low_table, self.low);
            let high =
                table_or_constant(time, self.high_table_enabled, &self.high_table, self.high);
            value = match self.mode {
                1 if value.is_nan() || low.is_nan() || high.is_nan() => f64::NAN,
                1 => value.max(low).min(high),
                2 => circle_bounds(value, low, high, true),
                3 => circle_bounds(value, low, high, false),
                _ => value,
            };
        }
        *state = Some(value);
        value
    }
}

fn modifier_shape(node: &Element, expected: &str, children: &[&str]) -> Result<()> {
    if node.name != expected {
        return Err(invalid_modifier(node, "Unexpected JMask modifier owner."));
    }
    node.shape(&[], children, &["table"])
}

fn invalid_modifier(node: &Element, message: &str) -> Box<crate::project::Issue> {
    node.issue(
        "value",
        None,
        None,
        message,
        "Supply valid JMask modifier settings.",
    )
}

fn read_tables<const N: usize>(node: &Element, tables: [(&str, &mut JMaskTable); N]) -> Result<()> {
    let mut read = [false; N];
    for table in node.many("table") {
        let id = table.require_attr("tableId")?;
        let index = tables
            .iter()
            .position(|(name, _)| *name == id)
            .filter(|index| !read[*index])
            .ok_or_else(|| {
                table.issue(
                    "value",
                    Some("@tableId"),
                    Some(id),
                    "Unknown or duplicate JMask table selector.",
                    "Use each declared contextual table selector at most once.",
                )
            })?;
        *tables[index].1 = JMaskTable::read(table, Some(id))?;
        read[index] = true;
    }
    Ok(())
}

fn validate_bounds(low: f64, high: f64) -> std::result::Result<(), &'static str> {
    if !low.is_finite() || !high.is_finite() || low > high {
        return Err("JMask modifier bounds must be finite and ordered.");
    }
    Ok(())
}

fn normalized_time(time: f64, duration: f64) -> f64 {
    if duration == 0. { 0. } else { time / duration }
}

fn table_or_constant(time: f64, enabled: bool, table: &JMaskTable, constant: f64) -> f64 {
    if enabled { table.value(time) } else { constant }
}

fn circle_bounds(value: f64, low: f64, high: f64, mirror: bool) -> f64 {
    let width = high - low;
    if width == 0. {
        return low;
    }
    let period = if mirror { width * 2. } else { width };
    let mut shifted = (value - low) % period;
    if shifted < 0. {
        shifted += period;
    }
    low + if mirror && shifted > width {
        period - shifted
    } else {
        shifted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_shapes_with_normalized_table_time() {
        let mask = JMaskMask {
            map_value: 2.,
            enabled: true,
            high_table_enabled: true,
            high_table: JMaskTable::with_endpoints(0., 4., 2., 4.),
            ..JMaskMask::default()
        };
        assert_eq!(mask.value(2., 4., 0.5), 0.75);
        assert_eq!(mask.value(2., 0., 0.5), 0.5);

        let mut writer = Writer::default();
        mask.write(&mut writer);
        assert_eq!(
            JMaskMask::read(&Element::parse(&writer.finish()).unwrap()).unwrap(),
            mask
        );
    }

    #[test]
    fn quantizer_uses_grid_strength_and_offset_tables_and_skips_zero_grid() {
        let quantizer = JMaskQuantizer {
            enabled: true,
            grid_size_table_enabled: true,
            grid_size_table: JMaskTable::with_endpoints(0., 2., 0., 2.),
            strength_table_enabled: true,
            strength_table: JMaskTable::with_endpoints(0., 1., 0., 1.),
            offset_table_enabled: true,
            offset_table: JMaskTable::with_endpoints(0., 1., 0., 0.5),
            ..JMaskQuantizer::default()
        };
        assert_eq!(quantizer.value(0., 4., 1.5), 1.5);
        assert_eq!(quantizer.value(2., 4., 1.75), 2.);
        assert_eq!(quantizer.value(2., 4., -1.25), -1.);
        let mut writer = Writer::default();
        quantizer.write(&mut writer);
        assert_eq!(
            JMaskQuantizer::read(&Element::parse(&writer.finish()).unwrap()).unwrap(),
            quantizer
        );
    }

    #[test]
    fn each_accumulation_mode_retains_only_its_own_render_state() {
        for (mode, first, second) in [(0, 1.5, 1.75), (1, 1., 1.), (2, 0.5, 0.75), (3, 0.5, 0.75)] {
            let accumulator = JMaskAccumulator {
                enabled: true,
                initial_value: 0.75,
                mode,
                ..JMaskAccumulator::default()
            };
            let mut state = None;
            assert_eq!(accumulator.value(0., 2., 0.75, &mut state), first);
            assert_eq!(accumulator.value(1., 2., 0.25, &mut state), second);
            assert_eq!(accumulator.value(0., 2., 0.75, &mut None), first);
            let mut writer = Writer::default();
            accumulator.write(&mut writer);
            assert_eq!(
                JMaskAccumulator::read(&Element::parse(&writer.finish()).unwrap()).unwrap(),
                accumulator
            );
        }
        let mirrored = JMaskAccumulator {
            enabled: true,
            mode: 2,
            ..JMaskAccumulator::default()
        };
        let wrapped = JMaskAccumulator {
            mode: 3,
            ..mirrored.clone()
        };
        assert_eq!(mirrored.value(0., 2., -0.25, &mut None), 0.25);
        assert_eq!(wrapped.value(0., 2., -0.25, &mut None), 0.75);
    }

    #[test]
    fn table_selectors_and_required_editor_fields_are_explicit() {
        for xml in [
            "<mask><table/></mask>",
            r#"<mask><table tableId="other"/></mask>"#,
            r#"<mask><table tableId="highTable"/><table tableId="highTable"/></mask>"#,
            r#"<mask><table tableId="highTable"><min>2</min></table></mask>"#,
        ] {
            assert!(
                JMaskMask::read(&Element::parse(xml).unwrap()).is_err(),
                "{xml}"
            );
        }
        assert!(
            JMaskQuantizer::read(
                &Element::parse(
                    "<quantizer><enabled>true</enabled><gridSize>0</gridSize></quantizer>"
                )
                .unwrap(),
            )
            .is_err()
        );
        let mut wire = serde_json::to_value(JMaskAccumulator::default()).unwrap();
        wire.as_object_mut().unwrap().remove("initialValue");
        assert!(serde_json::from_value::<JMaskAccumulator>(wire).is_err());
    }
}
