use super::{Element, Issue, Replacements, Result, Writer, dimension, number, scalar};
use crate::project::{bsb::Line, format::blue_number};

#[derive(Retained, Clone, Debug)]
pub(super) struct Lines {
    pub(super) width: i64,
    pub(super) height: i64,
    pub(super) x_max: f64,
    pub(super) relative: bool,
    pub(super) zero: bool,
    pub(super) locked: bool,
    pub(super) separator: Separator,
    pub(super) lines: Vec<Line>,
}

#[derive(Retained, Clone, Debug)]
pub(super) enum Separator {
    Space,
    Comma,
    Quote,
}

impl Lines {
    pub fn read(n: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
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
                if let Some(pair) = line.points.windows(2).find(|p| p[1].0 < p[0].0) {
                    warnings.push(child.issue(
                        "BSB-LINE-ORDER", Some("linePoint"), Some(&number(pair[1].0)),
                        "The envelope moves backwards in x. Blue retained the Java point order.",
                        "Review the descending segment before playback. Older Electron builds may reject this envelope.",
                    ).warning());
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
    pub(super) fn expanded_key_bytes(&self, name_bytes: usize) -> usize {
        let prefix_bytes = name_bytes.saturating_add(1);
        self.lines.iter().fold(0, |bytes, line| {
            bytes
                .saturating_add(prefix_bytes)
                .saturating_add(line.name.len())
        })
    }

    pub(super) fn collect_replacements(
        &self,
        replacements: &mut Replacements,
        name: &str,
        kind: &'static str,
    ) {
        let sep = match self.separator {
            Separator::Space => " ",
            Separator::Comma => ", ",
            Separator::Quote => "' ",
        };
        for line in &self.lines {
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
            replacements.record(format!("{name}_{}", line.name), values.join(sep), kind);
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
