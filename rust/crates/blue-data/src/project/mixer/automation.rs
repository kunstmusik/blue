//! Automation lane metadata, current and historical line formats, and
//! rendering-time evaluation shared by mixer channels, sends and effects.
use super::{Element, Issue, Result, Writer, double, fixed_attr, resolution::Resolution};
const LINE_COLOR: i64 = -8355712;
pub(super) struct ParameterDefault<'a> {
    pub(super) name: &'a str,
    pub(super) field: &'static str,
    pub(super) label: &'a str,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) value: f64,
}

pub(super) const PARAMETERS: [ParameterDefault; 5] = [
    ParameterDefault {
        name: "Volume",
        field: "level",
        label: "dB",
        min: -96.0,
        max: 12.0,
        value: 0.0,
    },
    ParameterDefault::pan("Pan", "pan", 0.5),
    ParameterDefault::pan("Width", "panWidth", 1.0),
    ParameterDefault::pan("Dual Left", "dualPanLeft", 0.0),
    ParameterDefault::pan("Dual Right", "dualPanRight", 1.0),
];

#[derive(Retained, Clone, Debug, Default)]
pub(in crate::project) struct Automation {
    pub enabled: bool,
    pub points: Vec<(f64, f64)>,
    pub fixed: f64,
    // Render-only bounds on a private Machine voice.
    pub(in crate::project) evaluation_bounds: Option<(f64, f64)>,
    color: Option<i64>,
    resolution: Resolution,
    curve: Curve,
}

#[derive(Retained, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::project) enum Curve {
    #[default]
    Linear,
    Step,
    Exponential,
}
impl Curve {
    fn read(node: &Element, key: &str) -> Result<Option<Self>> {
        let Some(raw) = node.attr(key) else {
            return Ok(None);
        };
        match raw {
            "LINEAR" => Ok(Some(Self::Linear)),
            "EXPONENTIAL" => Ok(Some(Self::Exponential)),
            "STEP" if key == "curve" => Ok(Some(Self::Step)),
            "CONSTANT" if key == "curveType" => Ok(Some(Self::Step)),
            _ => Err(node.unsupported("automation curve")),
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "LINEAR" => Some(Self::Linear),
            "STEP" => Some(Self::Step),
            "EXPONENTIAL" => Some(Self::Exponential),
            _ => None,
        }
    }

    pub fn interpolate(self, time: f64, (x, y): (f64, f64), (end, value): (f64, f64)) -> f64 {
        match self {
            Self::Linear => (value - y) / (end - x) * (time - x) + y,
            Self::Step => y,
            Self::Exponential => {
                let base = y.max(0.0001);
                base * (value.max(0.0001) / base).powf((time - x) / (end - x))
            }
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Linear => "LINEAR",
            Self::Step => "STEP",
            Self::Exponential => "EXPONENTIAL",
        }
    }
}
/// Curve metadata used by the stored automation and by its Score projection.
#[derive(Clone, Debug)]
pub struct AutomationCurve {
    curve: Curve,
    resolution: Resolution,
}

impl AutomationCurve {
    /// Reconstruct interpolation from stored curve and decimal resolution text.
    pub fn from_snapshot(curve: &str, resolution: &str) -> Self {
        Self {
            curve: Curve::from_name(curve).unwrap_or_default(),
            resolution: Resolution::decimal(resolution).unwrap_or_default(),
        }
    }

    /// Sample authored points in ascending time order. At an exact point,
    /// return the stored value rather than the segment's one-sided limit.
    pub fn value_at(&self, points: &[(f64, f64)], time: f64) -> f64 {
        evaluate_points(points, self.curve, &self.resolution, time)
    }

    pub fn is_step(&self) -> bool {
        self.curve == Curve::Step
    }

    pub fn requires_sampling(&self) -> bool {
        self.curve == Curve::Exponential || self.is_quantized()
    }

    pub fn is_quantized(&self) -> bool {
        self.resolution.value > 0.
    }

    /// Evaluate the interior of an authored segment. At either endpoint this
    /// gives the segment's one-sided limit. The exact stored point value may
    /// differ at a step, repeated beat or quantization boundary.
    pub fn between(&self, from: (f64, f64), to: (f64, f64), time: f64) -> f64 {
        self.curve.between(&self.resolution, from, to, time)
    }
}

impl Curve {
    fn between(
        self,
        resolution: &Resolution,
        (x, y): (f64, f64),
        (end, value): (f64, f64),
        time: f64,
    ) -> f64 {
        if end == x {
            return y;
        }
        let mut result = self.interpolate(time, (x, y), (end, value));
        if resolution.value > 0.0 && value < y {
            result += resolution.value * 0.99;
        }
        resolution.quantize(result, true)
    }
}

impl Automation {
    pub(in crate::project) fn swap_line_metadata(
        &mut self,
        enabled: &mut bool,
        curve: &mut Curve,
        resolution: &mut Resolution,
    ) {
        std::mem::swap(&mut self.enabled, enabled);
        std::mem::swap(&mut self.curve, curve);
        std::mem::swap(&mut self.resolution, resolution);
    }

    pub(in crate::project) fn stored_curve(&self) -> (Curve, &Resolution) {
        (self.curve, &self.resolution)
    }

    pub fn curve_name(&self) -> &'static str {
        self.curve.name()
    }
    pub fn resolution(&self) -> f64 {
        self.resolution.value
    }
    pub(in crate::project) fn resolution_text(&self) -> &str {
        &self.resolution.text
    }

    pub(in crate::project) fn color(&self) -> i64 {
        self.color.unwrap_or(LINE_COLOR)
    }

    pub(in crate::project) fn set_color(&mut self, color: Option<i64>) {
        self.color = color.filter(|&value| value != LINE_COLOR);
    }

    pub fn value_at(&self, time: f64) -> f64 {
        let time = self
            .evaluation_bounds
            .map_or(time, |(start, end)| time.clamp(start, end));
        evaluate_points(&self.points, self.curve, &self.resolution, time)
    }
}

fn evaluate_points(points: &[(f64, f64)], curve: Curve, resolution: &Resolution, time: f64) -> f64 {
    if time == 0.0 || points.len() < 2 {
        return points.first().map_or(0.0, |p| p.1);
    }
    let n = points.partition_point(|&(x, _)| x <= time).max(1);
    let (x, y) = points[n - 1];
    if n == points.len() || (n > 1 && time == x) {
        return y;
    }
    curve.between(resolution, (x, y), points[n], time)
}

pub(in crate::project) struct Control<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub label: &'a str,
    pub bounds: (f64, f64),
    pub automation: &'a Automation,
    pub manual: Option<f64>,
}

impl<'p> ParameterDefault<'p> {
    pub(super) fn control<'a>(
        &self,
        id: &'a str,
        automation: &'a Automation,
        manual: Option<f64>,
    ) -> Control<'a>
    where
        'p: 'a,
    {
        Control {
            id,
            name: self.name,
            label: self.label,
            bounds: (self.min, self.max),
            automation,
            manual,
        }
    }

    pub(super) const fn pan(name: &'static str, field: &'static str, value: f64) -> Self {
        Self {
            name,
            field,
            label: "",
            min: 0.0,
            max: 1.0,
            value,
        }
    }

    // Electron 0ecaf5ad3 omitted parameter bounds, IDs and fixed values.
    // Only channel Volume and Send Amount have independent level owners.
    pub(super) fn read_mixer(
        &self,
        parameter: &Element,
        owner: &Element,
        early: bool,
        warnings: &mut Vec<Issue>,
    ) -> Result<Automation> {
        if !early
            || self.field != "level"
            || owner.one("level").is_none()
            || parameter.one("resolution").is_none()
        {
            return self.read(parameter);
        }
        parameter.shape(
            &["name", "curve", "enabled"],
            &["resolution", "resolutionScale", "highPrecision", "points"],
            &[],
        )?;
        let level = owner.required("level")?;
        let manual = level.number()?;
        if !(self.min..=self.max).contains(&manual) {
            return Err(level.unsupported("historical mixer level"));
        }
        if owner.name == "send" {
            let enabled = owner.required("enabled")?;
            if !matches!(enabled.text()?, "true" | "false") {
                return Err(enabled.unsupported("historical Send switch"));
            }
            if owner.required("sendChannel")?.text()?.trim().is_empty() {
                return Err(owner.unsupported("missing historical Send target"));
            }
        } else if owner.many("parameter").count() != 1 {
            return Err(parameter.unsupported("mixed historical channel controls"));
        }

        // A positive step selects one of two retired quantizers. Neither
        // is equivalent to the current decimal grid on every segment.
        let step = parameter.required("resolution")?;
        let text = step.text()?;
        if !matches!(text, "-1" | "0") {
            return Err(step.unsupported("historical automation resolution"));
        }
        for (key, expected) in [("resolutionScale", "1"), ("highPrecision", "false")] {
            let selector = parameter.required(key)?;
            if selector.text()? != expected {
                return Err(selector.unsupported("historical precision selector"));
            }
        }
        let enabled = parameter.require_attr("enabled")?;
        fixed_attr(parameter, "enabled", matches!(enabled, "true" | "false"))?;
        let mut automation = Automation {
            enabled: enabled == "true",
            curve: Curve::read(parameter, "curve")?
                .ok_or_else(|| parameter.unsupported("missing historical curve"))?,
            resolution: Resolution::decimal(text)
                .ok_or_else(|| step.unsupported("historical resolution"))?,
            fixed: manual,
            ..Automation::default()
        };
        let points = parameter.required("points")?;
        self.read_points(points, &mut automation)?;
        if automation.points.first().is_some_and(|p| p.0 != 0.0)
            || automation
                .points
                .windows(2)
                .any(|pair| pair[0].0 == pair[1].0)
            || (automation.points.len() > 1 && automation.curve != Curve::Linear)
        {
            return Err(points.unsupported("historical automation segment"));
        }
        if automation.enabled {
            // The early bridge sent one point as a fixed value, with the
            // separate manual level retained for disabling automation.
            let [(_, value)] = automation.points.as_slice() else {
                return Err(points.unsupported("active historical automation curve"));
            };
            automation.fixed = *value;
        }
        warnings.push(
            parameter
                .issue(
                    "P-MIXER-PRECISION",
                    None,
                    None,
                    "Recovered a historical mixer parameter using its owner's level and bounds.",
                    "Saving writes the current parameter and line format.",
                )
                .warning(),
        );
        Ok(automation)
    }

    fn read_points(&self, points: &Element, automation: &mut Automation) -> Result<()> {
        points.shape(&[], &["point"], &["point"])?;
        for point in points.many("point") {
            point.shape(&["time", "value"], &[], &[])?;
            let x = point.attr_number("time")?;
            let y = point.attr_number("value")?;
            if automation.points.last().is_some_and(|p| p.0 > x)
                    || !(self.min..=self.max).contains(&y)
                    // Legacy points are absolute and unsnapped. A v2 Line
                    // normalizes on reload, so only migrate a lossless value.
                    || !automation.resolution.is_stable_line_value(y, self.min, self.max)
            {
                return Err(point.unsupported("historical point"));
            }
            automation.points.push((x, y));
        }
        Ok(())
    }

    pub(super) fn read(&self, parameter: &Element) -> Result<Automation> {
        let mut automation = Automation::default();
        parameter.shape(
            &[
                "uniqueId",
                "name",
                "label",
                "min",
                "max",
                "resolution",
                "bdresolution",
                "curve",
                "automationEnabled",
                "enabled",
                "value",
            ],
            &["line", "points"],
            &[],
        )?;
        let label = parameter.attr("label").unwrap_or("");
        fixed_attr(parameter, "label", label == self.label)?;
        default_number_attr(parameter, "min", 0.0, self.min)?;
        default_number_attr(parameter, "max", 1.0, self.max)?;
        if parameter.attr("value").is_some() {
            automation.fixed = parameter.attr_number("value")?;
        }
        automation.enabled = parameter.attr("automationEnabled").is_some()
            && parameter.attr_bool("automationEnabled")?;
        if parameter.attr("enabled").is_some() {
            let enabled = parameter.attr_bool("enabled")?;
            if parameter.attr("automationEnabled").is_some() && enabled != automation.enabled {
                return Err(parameter.unsupported("conflicting enabled flags"));
            }
            automation.enabled = enabled;
        }
        automation.resolution = Resolution::read(parameter)?;
        if let Some(points) = parameter.one("points") {
            if parameter.one("line").is_some() {
                return Err(points.unsupported("competing point containers"));
            }
            self.read_points(points, &mut automation)?;
        }
        let current = Curve::read(parameter, "curve")?;
        automation.curve = current.unwrap_or_default();
        if let Some(line) = parameter.one("line") {
            line.shape(
                &[
                    "name",
                    "version",
                    "max",
                    "min",
                    "resolution",
                    "bdresolution",
                    "color",
                    "rightBound",
                    "endPointsLinked",
                    "curveType",
                    "varName",
                ],
                &["linePoint", "points"],
                &["linePoint"],
            )?;
            if let Some(historical) = Curve::read(line, "curveType")? {
                if current.is_some_and(|curve| curve != historical) {
                    return Err(line.unsupported("competing curve aliases"));
                }
                automation.curve = historical;
            }
            if line.attr("varName").is_some_and(|name| !name.is_empty()) {
                return Err(line.unsupported("named automation Line"));
            }
            let relative = line.attr("version").is_none() || line.attr_int("version", 1, 2)? == 1;
            let mut append = |source: &Element, x: f64, mut y: f64| -> Result<()> {
                if !x.is_finite()
                    || !y.is_finite()
                    || automation.points.last().is_some_and(|p| p.0 > x)
                {
                    return Err(line.unsupported("unordered or nonfinite automation points"));
                }
                if relative {
                    if !(0.0..=1.0).contains(&y) {
                        return Err(line.unsupported("relative point outside unit range"));
                    }
                    y = self.min + y * (self.max - self.min);
                }
                let resolution = &automation.resolution;
                y = resolution.normalize_line_value(y, self.min, self.max);
                if !y.is_finite() {
                    return Err(line.unsupported("nonfinite resolution snap"));
                }
                if !resolution.is_stable_line_value(y, self.min, self.max) {
                    return Err(source.unsupported("automation point that changes on reload"));
                }
                automation.points.push((x, y));
                Ok(())
            };
            if let Some(points) = line.one("points") {
                if line.one("linePoint").is_some() {
                    return Err(points.unsupported("competing line point representations"));
                }
                for token in points.text()?.split_whitespace() {
                    let (x, y) = token
                        .split_once(',')
                        .ok_or_else(|| points.unsupported("coordinate pair"))?;
                    append(
                        points,
                        x.parse().map_err(|_| points.unsupported("x coordinate"))?,
                        y.parse().map_err(|_| points.unsupported("y coordinate"))?,
                    )?;
                }
            }
            for point in line.many("linePoint") {
                point.shape(&["x", "y"], &[], &[])?;
                append(point, point.attr_number("x")?, point.attr_number("y")?)?;
            }
            // Historical BSB parameters could repeat their control name on a
            // right-bounded v2 Line. The parameter owns the binding. Blue 3
            // stores only the curve, points and color of this nested Line.
            let right_bound = line.attr("rightBound").is_some() && line.attr_bool("rightBound")?;
            let historical =
                self.field.is_empty() && right_bound && line.attr("version") == Some("2");
            fixed_attr(line, "rightBound", !right_bound || historical)?;
            if let Some(name) = line.attr("name") {
                fixed_attr(
                    line,
                    "name",
                    name.is_empty() || (historical && name == self.name),
                )?;
            }
            if line.attr("version").is_some() {
                line.attr_int("version", 1, 2)?;
            }
            for (key, expected) in [("min", self.min), ("max", self.max)] {
                line.require_attr(key)?;
                default_number_attr(line, key, expected, expected)?;
            }
            Resolution::read(line)?;
            if line.attr("color").is_some() {
                let color = line.attr_int("color", i64::from(i32::MIN), i64::from(i32::MAX))?;
                automation.color = Some(color);
            }
            default_bool_attr(line, "endPointsLinked")?;
        }
        if parameter.attr("value").is_none() {
            automation.fixed = automation.points.first().map_or(0.0, |p| p.1);
        }
        Ok(automation)
    }

    pub(super) fn write(&self, w: &mut Writer, id: &str, a: &Automation) {
        let min = double(self.min);
        let max = double(self.max);
        w.open(
            "parameter",
            &[
                ("uniqueId", id),
                ("name", self.name),
                ("label", self.label),
                ("min", &min),
                ("max", &max),
                ("bdresolution", &a.resolution.text),
                ("curve", a.curve_name()),
                ("automationEnabled", &a.enabled.to_string()),
                ("value", &double(a.fixed)),
            ],
        );
        let color = a.color().to_string();
        let attrs: &[(&str, &str)] = &[
            ("name", ""),
            ("version", "2"),
            ("max", &max),
            ("min", &min),
            ("bdresolution", &a.resolution.text),
            ("color", &color),
            ("rightBound", "false"),
            ("endPointsLinked", "false"),
        ];
        if a.points.is_empty() {
            w.empty("line", attrs);
        } else {
            w.open("line", attrs);
            for &(x, y) in &a.points {
                w.empty("linePoint", &[("x", &double(x)), ("y", &double(y))]);
            }
            w.close("line");
        }
        w.close("parameter");
    }
}

fn default_bool_attr(element: &Element, name: &str) -> Result<()> {
    if element.attr(name).is_some() {
        fixed_attr(element, name, !element.attr_bool(name)?)?;
    }
    Ok(())
}

fn default_number_attr(element: &Element, name: &str, default: f64, expected: f64) -> Result<()> {
    let value = element.attr(name);
    let actual = if value.is_some() {
        element.attr_number(name)?
    } else {
        default
    };
    fixed_attr(element, name, actual == expected)
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Parameter {
    pub id: String,
    pub name: String,
    pub automation: Automation,
    label: String,
    min: f64,
    max: f64,
}
impl Parameter {
    pub(in crate::project) fn from_control(
        id: String,
        name: String,
        min: f64,
        max: f64,
        fixed: f64,
        resolution: Resolution,
    ) -> Self {
        Self {
            id,
            name,
            label: String::new(),
            min,
            max,
            automation: Automation {
                fixed,
                resolution,
                ..Automation::default()
            },
        }
    }
    pub(in crate::project) fn set_label(&mut self, label: String) {
        self.label = label;
    }

    pub(in crate::project) fn set_control_bounds(&mut self, min: f64, max: f64, fixed: f64) {
        self.min = min;
        self.max = max;
        self.automation.fixed = fixed;
    }

    pub(in crate::project) fn set_control_resolution(
        &mut self,
        resolution: Resolution,
        fixed: Option<f64>,
    ) {
        self.automation.resolution = resolution;
        if let Some(fixed) = fixed {
            self.automation.fixed = fixed;
        }
    }

    pub(in crate::project) fn control(&self) -> Control<'_> {
        Control {
            id: &self.id,
            name: &self.name,
            label: &self.label,
            bounds: (self.min, self.max),
            automation: &self.automation,
            manual: None,
        }
    }

    fn descriptor(&self) -> ParameterDefault<'_> {
        ParameterDefault {
            name: &self.name,
            label: &self.label,
            field: "",
            min: self.min,
            max: self.max,
            value: self.automation.fixed,
        }
    }
    pub(in crate::project) fn write(&self, w: &mut Writer) {
        self.descriptor().write(w, &self.id, &self.automation);
    }
    pub(in crate::project) fn read(node: &Element, fallback_id: &str) -> Result<Self> {
        let bound = |name, default| {
            if node.attr(name).is_some() {
                node.attr_number(name)
            } else {
                Ok(default)
            }
        };
        let mut p = Self {
            id: node.attr("uniqueId").unwrap_or(fallback_id).into(),
            name: node.attr("name").unwrap_or("").into(),
            label: node.attr("label").unwrap_or("").into(),
            min: bound("min", 0.0)?,
            max: bound("max", 1.0)?,
            automation: Default::default(),
        };
        if (node.attr("uniqueId").is_some() && p.id.trim().is_empty())
            || !super::valid_text(&p.id)
            || p.min > p.max
        {
            return Err(node.unsupported("parameter bounds or identity"));
        }
        p.automation = p.descriptor().read(node)?;
        Ok(p)
    }
}
