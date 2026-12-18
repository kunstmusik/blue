//! Shared Line payload for score objects and BSB editors. The widget writer
//! also emits the varName alias and accepts historical color encodings.
use super::{Element, Result, Writer};
use crate::project::{mixer::Resolution, xml::number};

#[derive(Clone, Debug)]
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

impl Line {
    pub fn read(n: &Element) -> Result<Self> {
        Self::parse(n, false)
    }
    pub(super) fn widget(n: &Element) -> Result<Self> {
        Self::parse(n, true)
    }
    fn parse(n: &Element, widget: bool) -> Result<Self> {
        n.shape(
            &[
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
            ],
            &["linePoint", "points"],
            &["linePoint"],
        )?;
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
        let min = n.attr_number("min")?;
        let max = n.attr_number("max")?;
        if min > max {
            return Err(n.unsupported("inverted line bounds"));
        }
        let relative = match n.attr("version") {
            None | Some("1") => true,
            Some("2") => false,
            _ => return Err(n.unsupported("line version")),
        };
        let mut points = Vec::new();
        let mut append = |p: &Element, x: f64, mut y: f64| -> Result<()> {
            if points.last().is_some_and(|&(prev, _)| x < prev) {
                return Err(p.unsupported("decreasing line coordinates"));
            }
            if relative {
                if !(0.0..=1.0).contains(&y) {
                    return Err(p.unsupported("relative line ordinate"));
                }
                y = min + y * (max - min);
                if !y.is_finite() {
                    return Err(p.unsupported("nonfinite line ordinate"));
                }
            }
            points.push((x, y));
            Ok(())
        };
        if let Some(old) = n.one("points") {
            if n.one("linePoint").is_some() {
                return Err(old.unsupported("competing line points"));
            }
            for pair in old.text()?.split_whitespace() {
                let (x, y) = pair
                    .split_once(',')
                    .ok_or_else(|| old.unsupported("line pair"))?;
                append(old, old.parse_number(x, "x")?, old.parse_number(y, "y")?)?;
            }
        }
        for p in n.many("linePoint") {
            p.shape(&["x", "y"], &[], &[])?;
            append(p, p.attr_number("x")?, p.attr_number("y")?)?;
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
            name: name.or(alias).unwrap_or("line0").into(),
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
        if self.name.is_empty() {
            self.emit(w, &format!("line{index}"), false)
        } else {
            self.emit(w, &self.name, false)
        }
    }
    pub(super) fn write_widget(&self, w: &mut Writer) {
        self.emit(w, &self.name, true)
    }
    fn emit(&self, w: &mut Writer, name: &str, widget: bool) {
        let mut attrs = vec![("name", name)];
        if widget {
            attrs.push(("varName", name));
        }
        let max = number(self.max);
        let min = number(self.min);
        let color = self.color.to_string();
        let right = self.right_bound.to_string();
        let linked = self.linked.to_string();
        attrs.extend([
            ("version", "2"),
            ("max", &max),
            ("min", &min),
            ("bdresolution", &self.resolution.text),
            ("color", &color),
            ("rightBound", &right),
            ("endPointsLinked", &linked),
        ]);
        if self.points.is_empty() {
            w.empty("line", &attrs);
            return;
        }
        w.open("line", &attrs);
        for &(x, y) in &self.points {
            w.empty("linePoint", &[("x", &number(x)), ("y", &number(y))]);
        }
        w.close("line");
    }
}
