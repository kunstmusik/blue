//! Pattern-layer rows place a whole object on each selected step. The XML
//! writer keeps 16-step blocks up to and including the last selected step.
mod editing;
pub(in crate::project) use editing::CellSwap;
pub(super) use editing::swap_pattern;
pub use editing::{MAX_PATTERN_CELL_INDEX, MAX_PATTERN_CELL_WRITES, PatternCellUpdate};

use super::{Chain, Element, Object, PROCESSORS, Result, Writer};

#[derive(Retained, Clone, Debug)]
pub(super) struct Patterns {
    pub(super) name: String,
    pub length: i64,
    pub rows: Vec<Row>,
    pub chain: Chain,
}
#[derive(Retained, Clone, Debug)]
pub(super) struct Row {
    pub(super) name: String,
    pub solo: bool,
    pub muted: bool,
    pub(super) color: i64,
    pub object: Object,
    pub steps: String,
}

impl Patterns {
    pub fn read(
        n: &Element,
        context: &super::TimeContext,
        warnings: &mut Vec<super::Issue>,
    ) -> Result<Self> {
        n.shape(
            &["name"],
            &["patternBeatsLength", "patternLayers", PROCESSORS],
            &[],
        )?;
        let mut rows = vec![];
        if let Some(layers) = n.one("patternLayers") {
            layers.shape(&[], &["patternLayer"], &["patternLayer"])?;
            for layer in &layers.children {
                layer.shape(
                    &["name", "solo", "muted"],
                    &["soundObject", "patternData", "backgroundColor"],
                    &[],
                )?;
                let mut steps = layer.string_or("patternData", "")?;
                if !steps.bytes().all(|b| matches!(b, b'0' | b'1')) {
                    return Err(layer.required("patternData")?.issue(
                        "value",
                        None,
                        Some(&steps),
                        "Pattern data must be a binary vector.",
                        "Supply only 0 and 1 characters.",
                    ));
                }
                let size = (steps.rfind('1').unwrap_or(0) / 16 + 1) * 16;
                steps.truncate(size);
                steps.extend(std::iter::repeat_n('0', size - steps.len()));
                let object = if let Some(o) = layer.one("soundObject") {
                    Object::read(o, false, false, context, warnings)?
                } else {
                    Object::read(
                        &Element::parse(
                            r#"<soundObject type="GenericScore"><backgroundColor>-12566464</backgroundColor><timeBehavior>2</timeBehavior></soundObject>"#,
                        )?,
                        false,
                        false,
                        context,
                        warnings,
                    )?
                };
                rows.push(Row {
                    name: layer.attr("name").unwrap_or_default().into(),
                    solo: layer.attr("solo").is_some() && layer.attr_bool("solo")?,
                    muted: layer.attr("muted").is_some() && layer.attr_bool("muted")?,
                    color: layer
                        .one("backgroundColor")
                        .map(|c| c.integer(i32::MIN.into(), i32::MAX.into()))
                        .transpose()?
                        .unwrap_or(-12566464),
                    object,
                    steps,
                });
            }
        }
        Ok(Self {
            name: n
                .attr("name")
                .filter(|s| !s.is_empty())
                .unwrap_or("Patterns Layer Group")
                .into(),
            length: n
                .one("patternBeatsLength")
                .map(|v| v.integer(1, i32::MAX.into()))
                .transpose()?
                .unwrap_or(4),
            rows,
            chain: Chain::read(n)?,
        })
    }
    pub fn write(&self, w: &mut Writer) {
        w.open("patternsLayerGroup", &[("name", &self.name)]);
        w.leaf("patternBeatsLength", self.length);
        if self.rows.is_empty() {
            w.empty("patternLayers", &[]);
        } else {
            w.open("patternLayers", &[]);
            for row in &self.rows {
                w.open(
                    "patternLayer",
                    &[
                        ("name", &row.name),
                        ("muted", &row.muted.to_string()),
                        ("solo", &row.solo.to_string()),
                    ],
                );
                w.leaf("backgroundColor", row.color);
                row.object.write(w, None);
                w.leaf("patternData", &row.steps);
                w.close("patternLayer");
            }
            w.close("patternLayers");
        }
        self.chain.write(w);
        w.close("patternsLayerGroup");
    }
}
