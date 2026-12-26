use super::{
    Element, ReadState, Resolution, Result, WidgetMetadata, Writer, dimension, number, scalar,
};
use std::collections::HashSet;

const CHILD_FIELDS: &[&str] = &[
    "automationAllowed",
    "minimum",
    "maximum",
    "value",
    "resolution",
    "bdresolution",
    "randomizable",
    "valueDisplayEnabled",
];

pub(super) struct Control<'a> {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub resolution: Option<&'a Resolution>,
}

#[derive(Retained, Clone, Copy, Debug)]
pub(super) enum Orientation {
    Horizontal,
    Vertical,
}

impl Orientation {
    fn size_field(self) -> &'static str {
        match self {
            Self::Horizontal => "sliderWidth",
            Self::Vertical => "sliderHeight",
        }
    }

    fn slider_type(self) -> &'static str {
        match self {
            Self::Horizontal => "blue.orchestra.blueSynthBuilder.BSBHSlider",
            Self::Vertical => "blue.orchestra.blueSynthBuilder.BSBVSlider",
        }
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct SliderBank {
    pub(super) orientation: Orientation,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) resolution: Resolution,
    pub(super) length: i64,
    pub(super) gap: i64,
    pub(super) random: bool,
    pub(super) display: bool,
    pub(super) sliders: Vec<BankSlider>,
}

#[derive(Retained, Clone, Debug)]
pub(super) struct BankSlider {
    pub(super) meta: WidgetMetadata,
    pub(super) value: f64,
    pub(super) length: i64,
    pub(super) random: bool,
    pub(super) display: bool,
}

impl SliderBank {
    pub(super) const FIELDS: &[&str] = &[
        "automationAllowed",
        "minimum",
        "maximum",
        "resolution",
        "bdresolution",
        "gap",
        "randomizable",
        "valueDisplayEnabled",
        "sliderWidth",
        "sliderHeight",
        "bsbObject",
    ];

    pub(super) fn read(n: &Element, state: &mut ReadState<'_>, horizontal: bool) -> Result<Self> {
        let (orientation, other_size) = if horizontal {
            (Orientation::Horizontal, Orientation::Vertical.size_field())
        } else {
            (Orientation::Vertical, Orientation::Horizontal.size_field())
        };
        if let Some(other) = n.one(other_size) {
            return Err(other.unsupported("opposing slider bank dimension"));
        }
        let (min, max) = range(n, "minimum", "maximum")?;
        let mut bank = Self {
            orientation,
            min,
            max,
            resolution: Resolution::for_slider(n)?,
            length: dimension(n, orientation.size_field(), 150)?,
            gap: n
                .one("gap")
                .map(|gap| gap.integer(0, i32::MAX.into()))
                .transpose()?
                .unwrap_or(5),
            random: n.bool_or("randomizable", true)?,
            display: n.bool_or("valueDisplayEnabled", true)?,
            sliders: Vec::new(),
        };
        bank.sliders = n
            .many("bsbObject")
            .map(|child| bank.read_slider(n, child, state))
            .collect::<Result<_>>()?;
        if bank.sliders.is_empty() {
            bank.sliders.push(BankSlider {
                meta: WidgetMetadata {
                    automate: true,
                    ..WidgetMetadata::default()
                },
                value: bank.snap(n, 0.)?,
                length: 150,
                random: true,
                display: true,
            });
        }
        Ok(bank)
    }

    fn read_slider(
        &self,
        bank: &Element,
        n: &Element,
        state: &mut ReadState<'_>,
    ) -> Result<BankSlider> {
        if n.attr("type") != Some(self.orientation.slider_type()) {
            return Err(bank.issue(
                "value",
                Some("bsbObject"),
                None,
                "Slider bank contains an unsupported child type.",
                "Supply supported, unambiguous widget data.",
            ));
        }
        let mut fields = WidgetMetadata::FIELDS.to_vec();
        fields.extend(CHILD_FIELDS.iter().copied());
        fields.push(self.orientation.size_field());
        n.shape(&["type", "uniqueId", "id", "version"], &fields, &[])?;
        if n.attr("version").is_some() {
            n.attr_int("version", 1, 2)?;
        }
        // An authored value bypasses member snapping. An omitted value
        // inherits the member's initialized default before bank snapping.
        let (min, max) = range(n, "minimum", "maximum")?;
        let resolution = Resolution::for_slider(n)?;
        let raw = match n.one("value") {
            Some(v) => v.number()?,
            None => slider_value(0., min, max, &resolution)
                .ok_or_else(|| n.unsupported("slider default outside quantization range"))?,
        };
        Ok(BankSlider {
            meta: WidgetMetadata::read(n, state, false)?,
            value: self.snap(n, raw)?,
            length: dimension(n, self.orientation.size_field(), 150)?,
            random: n.bool_or("randomizable", true)?,
            display: n.bool_or("valueDisplayEnabled", true)?,
        })
    }

    fn snap(&self, node: &Element, raw: f64) -> Result<f64> {
        stable_slider_value(node, raw, self.min, self.max, &self.resolution)
    }

    pub(super) fn assign_child_ids(&mut self, ids: &mut HashSet<String>, next: &mut usize) {
        for slider in &mut self.sliders {
            slider.meta.assign_id(ids, next);
        }
    }

    pub(super) fn expanded_key_bytes(&self, name_bytes: usize) -> usize {
        let count = self.sliders.len();
        let index_digits = count.saturating_sub(1).max(1).ilog10() as usize + 1;
        name_bytes
            .saturating_add(1 + index_digits)
            .saturating_mul(count)
    }

    pub(super) fn controls<'a>(&'a self, name: &'a str) -> impl Iterator<Item = Control<'a>> {
        self.sliders
            .iter()
            .enumerate()
            .map(move |(index, slider)| Control {
                name: format!("{name}_{index}"),
                min: self.min,
                max: self.max,
                value: slider.value,
                resolution: Some(&self.resolution),
            })
    }

    pub(super) fn write(&self, w: &mut Writer, meta: &WidgetMetadata) {
        let size = self.orientation.size_field();
        w.leaf("automationAllowed", meta.automate);
        w.leaf("minimum", number(self.min));
        w.leaf("maximum", number(self.max));
        w.leaf("bdresolution", &self.resolution.text);
        meta.write_parameter_name(w);
        w.leaf("gap", self.gap);
        w.leaf("randomizable", self.random);
        w.leaf("valueDisplayEnabled", self.display);
        w.leaf(size, self.length);
        for slider in &self.sliders {
            slider.meta.start(w, self.orientation.slider_type(), true);
            w.leaf("automationAllowed", slider.meta.automate);
            w.leaf("minimum", number(self.min));
            w.leaf("maximum", number(self.max));
            w.leaf("value", number(slider.value));
            w.leaf("bdresolution", &self.resolution.text);
            slider.meta.write_parameter_name(w);
            w.leaf("randomizable", slider.random);
            w.leaf("valueDisplayEnabled", slider.display);
            w.leaf(size, slider.length);
            w.close("bsbObject");
        }
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct XyController {
    pub(super) x: Axis,
    pub(super) y: Axis,
    pub(super) width: i64,
    pub(super) height: i64,
    pub(super) display: bool,
    pub(super) random: bool,
}

#[derive(Retained, Clone, Debug)]
pub(super) struct Axis {
    pub(super) value: f64,
    pub(super) min: f64,
    pub(super) max: f64,
}

impl Axis {
    fn read(n: &Element, value: &str, min: &str, max: &str) -> Result<Self> {
        let (min, max) = range(n, min, max)?;
        let raw = scalar(n, value, 0.5)?;
        let absolute = if n.attr("version").is_some() && n.attr_int("version", 1, 2)? == 2 {
            raw
        } else {
            (max - min) * raw + min
        };
        if !absolute.is_finite() {
            return Err(n.issue(
                "value",
                Some(value),
                None,
                "Historical value conversion is not finite.",
                "Supply supported, unambiguous widget data.",
            ));
        }
        Ok(Self {
            value: absolute,
            min,
            max,
        })
    }

    fn control(&self, name: String) -> Control<'_> {
        Control {
            name,
            min: self.min,
            max: self.max,
            value: self.value,
            resolution: None,
        }
    }
}

impl XyController {
    pub(super) const FIELDS: &[&str] = &[
        "automationAllowed",
        "xValue",
        "yValue",
        "xMin",
        "xMax",
        "yMin",
        "yMax",
        "width",
        "height",
        "valueDisplayEnabled",
        "randomizable",
    ];

    pub(super) fn read(n: &Element) -> Result<Self> {
        Ok(Self {
            x: Axis::read(n, "xValue", "xMin", "xMax")?,
            y: Axis::read(n, "yValue", "yMin", "yMax")?,
            width: dimension(n, "width", 100)?,
            height: dimension(n, "height", 80)?,
            display: n.bool_or("valueDisplayEnabled", true)?,
            random: n.bool_or("randomizable", true)?,
        })
    }

    pub(super) fn controls(&self, name: &str) -> [Control<'_>; 2] {
        [
            self.x.control(format!("{name}X")),
            self.y.control(format!("{name}Y")),
        ]
    }

    pub(super) fn write(&self, w: &mut Writer, meta: &WidgetMetadata) {
        w.leaf("automationAllowed", meta.automate);
        meta.write_parameter_name(w);
        w.leaf("xValue", number(self.x.value));
        w.leaf("yValue", number(self.y.value));
        w.leaf("xMin", number(self.x.min));
        w.leaf("xMax", number(self.x.max));
        w.leaf("yMin", number(self.y.min));
        w.leaf("yMax", number(self.y.max));
        w.leaf("width", self.width);
        w.leaf("height", self.height);
        w.leaf("valueDisplayEnabled", self.display);
        w.leaf("randomizable", self.random);
    }
}

/// A quantized result beyond the range can be clamped on a second load.
/// Check it before publishing an ordinary slider or a bank member.
pub(super) fn stable_slider_value(
    node: &Element,
    raw: f64,
    min: f64,
    max: f64,
    resolution: &Resolution,
) -> Result<f64> {
    let snap = |value| slider_value(value, min, max, resolution);
    let value =
        snap(raw).ok_or_else(|| node.unsupported("slider value outside quantization range"))?;
    if snap(value) != Some(value) {
        return Err(node.one("value").unwrap_or(node).issue(
            "value",
            Some("value"),
            Some(&number(raw)),
            "Slider value does not snap to a stable value within its range.",
            "Supply a value and resolution that survive saving and reloading.",
        ));
    }
    Ok(value)
}

pub(super) fn slider_value(value: f64, min: f64, max: f64, resolution: &Resolution) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let result = if value <= min || value >= max {
        value.clamp(min, max)
    } else if resolution.value > 0. {
        min + resolution.checked_quantize(value - min, false)?
    } else {
        value
    };
    result.is_finite().then_some(result)
}

fn range(n: &Element, minimum: &str, maximum: &str) -> Result<(f64, f64)> {
    let min = scalar(n, minimum, 0.)?;
    let max = scalar(n, maximum, 1.)?;
    if min > max {
        return Err(n.issue(
            "value",
            Some(minimum),
            None,
            "Minimum exceeds maximum.",
            "Supply supported, unambiguous widget data.",
        ));
    }
    Ok((min, max))
}
