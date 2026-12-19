//! Graphic interfaces are shared by instruments, effects, and Machine templates.
mod line;
pub(super) use line::Line;
mod preset;
mod widget;
pub use widget::projection::*;
mod controls;
use super::mixer::Parameter;
use super::xml::{Element, Issue, Result, Writer};
pub use controls::BsbEdit;
pub(super) use preset::Preset;
use widget::Widget;

#[derive(Clone, Debug)]
pub(super) struct Interface {
    editable: bool,
    width: i64,
    height: i64,
    style: String,
    snap: bool,
    pub(super) root: Widget,
}

impl Interface {
    pub(super) fn requires_string_channels(&self) -> bool {
        self.root.requires_string_channels()
    }
    pub(super) fn read(node: Option<&Element>, warnings: &mut Vec<Issue>) -> Result<Self> {
        let default = Element::container("graphicInterface", String::new());
        let supplied = node.is_some();
        let node = node.unwrap_or(&default);
        node.shape(
            &["editEnabled"],
            &["gridSettings", "uniqueNameManager", "bsbObject"],
            &["bsbObject"],
        )?;
        let editable = node.attr("editEnabled").is_none() || node.attr_bool("editEnabled")?;
        if let Some(helper) = node.one("uniqueNameManager") {
            helper.shape(&["defaultPrefix", "nameIndex"], &[], &[])?;
            if helper.attr("defaultPrefix") != Some("bsbObj") || helper.attr("nameIndex").is_none()
            {
                return Err(helper.issue(
                    "value",
                    Some("uniqueNameManager"),
                    None,
                    "Unsupported retired widget naming state.",
                    "Keep only the recognized empty bsbObj naming helper.",
                ));
            }
            helper.attr_int("nameIndex", -1, i32::MAX.into())?;
            warnings.push(helper.issue(
                "R-BSB-UNIQUE-NAME-STATE",
                Some("uniqueNameManager"), helper.attr("nameIndex"),
                "Retired widget naming state is rebuilt from the loaded widget names.",
                "The empty helper is omitted on save; loaded widget names remain unchanged.",
            ).warning());
        }
        let grid = node.one("gridSettings");
        let missing = supplied && grid.is_none();
        let mut width = 10;
        let mut height = 10;
        let mut style = if missing { "NONE" } else { "DOT" }.to_owned();
        let mut snap = !missing;
        if let Some(g) = grid {
            g.shape(
                &[],
                &["gridStyle", "width", "height", "snapGridEnabled"],
                &[],
            )?;
            let dimension = |name| {
                g.one(name)
                    .map(|n| n.integer(1, i32::MAX.into()))
                    .transpose()
                    .map(|n| n.unwrap_or(10))
            };
            width = dimension("width")?;
            height = dimension("height")?;
            style = g.string_or("gridStyle", "DOT")?;
            if !matches!(style.as_str(), "NONE" | "DOT" | "LINE") {
                return Err(g.unsupported("grid style"));
            }
            snap = g.bool_or("snapGridEnabled", true)?;
        }
        Ok(Self {
            editable,
            width,
            height,
            style,
            snap,
            root: Widget::root(node)?,
        })
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open(
            "graphicInterface",
            &[("editEnabled", &self.editable.to_string())],
        );
        w.open("gridSettings", &[]);
        w.leaf("width", self.width);
        w.leaf("height", self.height);
        w.leaf("gridStyle", &self.style);
        w.leaf("snapGridEnabled", self.snap);
        w.close("gridSettings");
        self.root.write(w);
        w.close("graphicInterface");
    }

    pub(super) fn expand(&self, text: &str) -> String {
        self.expand_controls(text, &[], 0)
    }

    pub(super) fn expand_bound(
        &self,
        text: &str,
        binding: impl Fn(&str) -> Option<String>,
    ) -> String {
        let mut value = text.to_owned();
        self.root.substitute_with(&mut value, &binding);
        value
    }

    pub(super) fn sync(&mut self, parameters: &mut Vec<Parameter>, prefix: &str) {
        self.root.sync(parameters, prefix);
    }

    pub(super) fn expand_controls(
        &self,
        text: &str,
        parameters: &[Parameter],
        base: usize,
    ) -> String {
        let mut value = text.to_owned();
        self.root.substitute(&mut value, parameters, base);
        value
    }
}
