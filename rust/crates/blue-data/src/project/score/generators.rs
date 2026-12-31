use super::{Element, Result, Writer};

#[derive(Retained, Clone, Debug)]
pub(super) struct PatternGrid {
    pub beats: usize,
    pub subdivisions: usize,
    pub rows: Vec<Row>,
}
#[derive(Retained, Clone, Debug)]
pub(super) struct Row {
    pub name: String,
    pub score: String,
    pub muted: bool,
    pub solo: bool,
    pub steps: String,
}
impl PatternGrid {
    pub fn read(n: &Element) -> Result<Self> {
        let count = |name| {
            n.one(name)
                .map(|f| f.integer(1, 65535))
                .transpose()
                .map(|v| v.unwrap_or(4) as usize)
        };
        let beats = count("beats")?;
        let subdivisions = count("subDivisions")?;
        let mut rows = vec![];
        if let Some(rows_node) = n.one("patterns") {
            rows_node.shape(&[], &["pattern"], &["pattern"])?;
            for p in &rows_node.children {
                p.shape(
                    &[],
                    &["patternName", "patternScore", "muted", "solo", "values"],
                    &[],
                )?;
                let steps = p.string_or("values", "0000000000000000")?;
                if steps.len() != beats * subdivisions
                    || !steps.bytes().all(|v| matches!(v, b'0' | b'1'))
                {
                    return Err(p.unsupported("non-binary or incomplete pattern grid"));
                }
                rows.push(Row {
                    name: p.string_or("patternName", "")?,
                    score: p.string_or("patternScore", "")?,
                    muted: p.bool_or("muted", false)?,
                    solo: p.bool_or("solo", false)?,
                    steps,
                });
            }
        }
        Ok(Self {
            beats,
            subdivisions,
            rows,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.leaf("beats", self.beats);
        w.leaf("subDivisions", self.subdivisions);
        if self.rows.is_empty() {
            w.empty("patterns", &[]);
            return;
        }
        w.open("patterns", &[]);
        for r in &self.rows {
            w.open("pattern", &[]);
            w.leaf("patternName", &r.name);
            w.leaf("patternScore", &r.score);
            w.leaf("muted", r.muted);
            w.leaf("solo", r.solo);
            w.leaf("values", &r.steps);
            w.close("pattern");
        }
        w.close("patterns");
    }
}
