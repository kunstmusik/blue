use super::{Element, Result, Writer, dimension, number, scalar};
use crate::project::{bsb::Line, format::blue_number};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(super) struct Lines {
    width: i64,
    height: i64,
    x_max: f64,
    relative: bool,
    zero: bool,
    locked: bool,
    separator: Separator,
    lines: Vec<Line>,
}

#[derive(Clone, Debug)]
enum Separator {
    Space,
    Comma,
    Quote,
}

impl Lines {
    pub fn read(n: &Element) -> Result<Self> {
        let separator = match (n.one("separatorType"), n.one("commaSeparated")) {
            (Some(_), Some(_)) => return Err(n.unsupported("competing line separators")),
            (Some(v), None) => match v.text()? {
                "None" | "NONE" => Separator::Space,
                "Comma" | "COMMA" => Separator::Comma,
                "Single Quote" | "SINGLE_QUOTE" => Separator::Quote,
                _ => return Err(v.unsupported("line separator")),
            },
            _ if n.bool_or("commaSeparated", false)? => Separator::Comma,
            _ => Separator::Space,
        };
        let x_max = scalar(n, "xMax", 1.)?;
        let relative = n.bool_or("relativeXValues", true)?;
        let mut lines = Vec::new();
        if let Some(list) = n.one("lines") {
            list.shape(&[], &["line"], &["line"])?;
            for child in list.many("line") {
                let line = Line::widget(child)?;
                if line.points.iter().any(|(x, _)| !(x * x_max).is_finite())
                    || (relative
                        && line
                            .points
                            .windows(2)
                            .any(|p| !(p[1].0 * x_max - p[0].0 * x_max).is_finite()))
                {
                    return Err(child.unsupported("nonfinite line abscissa"));
                }
                lines.push(line);
            }
        }
        Ok(Self {
            width: dimension(n, "canvasWidth", 200)?,
            height: dimension(n, "canvasHeight", 160)?,
            x_max,
            relative,
            zero: n.bool_or("leadingZero", true)?,
            locked: n.bool_or("locked", false)?,
            separator,
            lines,
        })
    }
    pub fn substitute(&self, text: &mut String, name: &str) {
        let sep = match self.separator {
            Separator::Space => " ",
            Separator::Comma => ", ",
            Separator::Quote => "' ",
        };
        // A compilation unit keeps the last value at the first insertion position.
        // Preserve every original line for editing and canonical serialization.
        let mut positions = HashMap::new();
        let mut distinct = Vec::new();
        for line in &self.lines {
            let index = *positions.entry(&line.name).or_insert_with(|| {
                distinct.push(line);
                distinct.len() - 1
            });
            distinct[index] = line;
        }
        for line in distinct {
            let mut values = Vec::new();
            if let Some((_, y)) = line.points.first() {
                if self.zero {
                    values.push("0.0".into());
                }
                values.push(number(*y));
            }
            for pair in line.points.windows(2) {
                let x = pair[1].0 * self.x_max;
                values.push(blue_number(if self.relative {
                    x - pair[0].0 * self.x_max
                } else {
                    x
                }));
                values.push(blue_number(pair[1].1));
            }
            *text = text.replace(&format!("<{name}_{}>", line.name), &values.join(sep));
        }
    }
    pub fn write(&self, w: &mut Writer) {
        w.leaf("canvasWidth", self.width);
        w.leaf("canvasHeight", self.height);
        w.leaf("xMax", number(self.x_max));
        w.leaf("relativeXValues", self.relative);
        w.leaf("leadingZero", self.zero);
        w.leaf("locked", self.locked);
        w.leaf(
            "separatorType",
            match self.separator {
                Separator::Comma => "COMMA",
                Separator::Space => "NONE",
                Separator::Quote => "SINGLE_QUOTE",
            },
        );
        if self.lines.is_empty() {
            w.empty("lines", &[]);
        } else {
            w.open("lines", &[]);
            for line in &self.lines {
                line.write_widget(w);
            }
            w.close("lines");
        }
    }
}
