//! Shared Line payload for named and channel-addressed score objects and BSB editors. The widget writer
//! also emits the varName alias and accepts historical color encodings.
use super::{Element, Result, Writer};
use crate::project::{mixer::Resolution, xml::number};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Line {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub resolution: Resolution,
    pub color: i32,
    pub right_bound: bool,
    pub linked: bool,
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Score,
    Widget,
    Zak,
}

impl Line {
    pub fn read(n: &Element) -> Result<Self> {
        Self::parse(n, Format::Score)
    }
    pub(super) fn widget(n: &Element) -> Result<Self> {
        Self::parse(n, Format::Widget)
    }
    pub fn read_zak(n: &Element) -> Result<(i64, Self)> {
        let raw = n.attr("channel").ok_or_else(|| {
            n.issue(
                "cardinality",
                Some("@channel"),
                None,
                "Zak line requires a channel.",
                "Supply an integral channel.",
            )
        })?;
        let channel = n.parse_int(raw, "@channel", 0, i32::MAX.into())?;
        let line = Self::parse(n, Format::Zak)?;
        if n.attr("name").is_some() || n.attr("varName").is_some() {
            return Err(n.issue(
                "member",
                Some("@name"),
                None,
                "Zak line uses channel identity rather than a name.",
                "Remove the unsupported name.",
            ));
        }
        Ok((channel, line))
    }

    fn parse(n: &Element, format: Format) -> Result<Self> {
        let widget = format == Format::Widget;
        // Channel identity is local to Zak lines. Keep it out of the
        // accepted attributes for ordinary score and widget lines.
        let attributes = [
            "channel",
            "name",
            "varName",
            "version",
            "min",
            "max",
            "resolution",
            "bdresolution",
            "color",
            "rightBound",
            "endPointsLinked",
        ];
        let attributes = if format == Format::Zak {
            &attributes[..]
        } else {
            &attributes[1..]
        };
        n.shape(attributes, &["linePoint", "points"], &["linePoint"])?;
        let name = n.attr("name");
        let alias = n.attr("varName");
        if name.zip(alias).is_some_and(|(a, b)| a != b) {
            return Err(n.issue(
                "conflict",
                Some("@varName"),
                alias,
                "Conflicting Line name aliases.",
                "Keep one consistent name.",
            ));
        }
        let bound = |key| {
            let raw = n.attr(key).ok_or_else(|| {
                n.issue(
                    "cardinality",
                    Some(&format!("@{key}")),
                    None,
                    &format!("Line requires {key}."),
                    "Supply complete Line bounds.",
                )
            })?;
            n.parse_number(raw, &format!("@{key}"))
        };
        let min = bound("min")?;
        let max = bound("max")?;
        if min > max {
            return Err(n.issue(
                "value",
                None,
                None,
                "Line min exceeds max.",
                "Correct the Line bounds.",
            ));
        }
        let relative = n.parse_int(n.attr("version").unwrap_or("1"), "@version", 1, 2)? == 1;
        // Java BSBLineObject emits explicit v2 points in traversal order,
        // including signed x deltas. Lines::read reports the compatibility warning.
        let preserve_order = widget && !relative && n.one("points").is_none();
        let mut points = Vec::new();
        let mut append = |x: f64, mut y: f64| -> Result<()> {
            if !preserve_order && points.last().is_some_and(|&(prev, _)| x < prev) {
                return Err(n.issue(
                    "conflict",
                    None,
                    None,
                    "Line points are not ordered by x.",
                    "Correct the point order; equal x discontinuities are supported.",
                ));
            }
            if relative {
                if !(0.0..=1.0).contains(&y) {
                    return Err(n.issue(
                        "value",
                        None,
                        Some(&number(y)),
                        "Historical relative Line y is outside 0–1.",
                        "Correct the normalized coordinate.",
                    ));
                }
                y = min + y * (max - min);
                if !y.is_finite() {
                    return Err(n.issue(
                        "value",
                        None,
                        None,
                        "Line range conversion is not finite.",
                        "Use finite convertible bounds.",
                    ));
                }
            }
            points.push((x, y));
            Ok(())
        };
        if let Some(old) = n.one("points") {
            if n.one("linePoint").is_some() {
                return Err(old.issue(
                    "conflict",
                    None,
                    None,
                    "Legacy and current Line points coexist.",
                    "Keep one point representation.",
                ));
            }
            for pair in old.text()?.split_whitespace() {
                let (x, y) = pair
                    .split_once(',')
                    .ok_or_else(|| old.unsupported("line pair"))?;
                append(old.parse_number(x, "x")?, old.parse_number(y, "y")?)?;
            }
        }
        for p in n.many("linePoint") {
            p.shape(&["x", "y"], &[], &[])?;
            append(p.attr_number("x")?, p.attr_number("y")?)?;
        }
        let color = match n.attr("color") {
            None => -8355712,
            Some(raw) if widget && (raw.starts_with('#') || raw.starts_with("0x")) => {
                let digits = raw.strip_prefix('#').unwrap_or_else(|| &raw[2..]);
                if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(n.unsupported("line color"));
                }
                let value =
                    u32::from_str_radix(digits, 16).map_err(|_| n.unsupported("line color"))?;
                match digits.len() {
                    6 => (value | 0xff000000) as i32,
                    8 => value.rotate_right(8) as i32,
                    _ => return Err(n.unsupported("line color")),
                }
            }
            Some(_) => n.attr_int(
                "color",
                i32::MIN.into(),
                if widget {
                    u32::MAX.into()
                } else {
                    i32::MAX.into()
                },
            )? as i32,
        };
        Ok(Self {
            name: name
                .or(alias)
                .unwrap_or(if format == Format::Zak { "" } else { "line0" })
                .into(),
            min,
            max,
            resolution: Resolution::read(n)?,
            color,
            right_bound: n.attr("rightBound").is_some() && n.attr_bool("rightBound")?,
            linked: n.attr("endPointsLinked").is_some() && n.attr_bool("endPointsLinked")?,
            points,
        })
    }
    pub fn write(&self, w: &mut Writer, index: usize) {
        let fallback;
        let name = if self.name.is_empty() {
            fallback = format!("line{index}");
            &fallback
        } else {
            &self.name
        };
        self.emit(w, "line", &[("name", name), ("version", "2")]);
    }
    pub(super) fn write_widget(&self, w: &mut Writer) {
        self.emit(
            w,
            "line",
            &[
                ("name", &self.name),
                ("varName", &self.name),
                ("version", "2"),
            ],
        );
    }
    pub fn write_zak(&self, w: &mut Writer, channel: i64) {
        self.emit(
            w,
            "zakline",
            &[("version", "2"), ("channel", &channel.to_string())],
        );
    }
    fn emit(&self, w: &mut Writer, tag: &str, identity: &[(&str, &str)]) {
        let mut attrs = identity.to_vec();
        let max = number(self.max);
        let min = number(self.min);
        let color = self.color.to_string();
        let right = self.right_bound.to_string();
        let linked = self.linked.to_string();
        attrs.extend([
            ("max", max.as_str()),
            ("min", &min),
            ("bdresolution", &self.resolution.text),
            ("color", &color),
            ("rightBound", &right),
            ("endPointsLinked", &linked),
        ]);
        if self.points.is_empty() {
            w.empty(tag, &attrs);
            return;
        }
        w.open(tag, &attrs);
        for &(x, y) in &self.points {
            w.empty("linePoint", &[("x", &number(x)), ("y", &number(y))]);
        }
        w.close(tag);
    }
}
