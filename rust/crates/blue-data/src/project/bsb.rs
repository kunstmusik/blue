//! Graphic interfaces are shared by instruments, effects, and Machine templates.
mod line;
pub(super) use line::Line;
mod preset;
mod widget;
pub use widget::BsbReplacementKey;
pub use widget::projection::*;
mod controls;
mod design;
pub(super) mod editing;
use super::mixer::Parameter;
use super::xml::{Element, Issue, Result, Writer};
pub use controls::{BsbDropdownItemEdit, BsbEdit, BsbLineEdit};
pub use design::*;
pub(super) use preset::Preset;
pub use preset::author::BsbPresetEdit;
pub(in crate::project) use preset::author::export as export_preset;
use widget::Widget;

#[derive(Retained, Clone, Debug)]
pub(super) struct Interface {
    pub(super) editable: bool,
    width: i64,
    height: i64,
    style: String,
    snap: bool,
    pub(super) root: Widget,
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            editable: true,
            width: 10,
            height: 10,
            style: "DOT".into(),
            snap: true,
            root: Widget::empty_root(),
        }
    }
}

impl Interface {
    pub(in crate::project) fn grid(&self) -> BsbGrid {
        BsbGrid {
            style: match self.style.as_str() {
                "LINE" => BsbGridStyle::Line,
                "DOT" => BsbGridStyle::Dot,
                _ => BsbGridStyle::None,
            },
            width: self.width,
            height: self.height,
            snap: self.snap,
        }
    }

    pub(in crate::project) fn edit(
        &mut self,
        parameters: &mut Vec<Parameter>,
        presets: &mut Option<Preset>,
        channels: &[String],
        edit: &BsbEdit,
    ) -> std::result::Result<bool, super::EditError> {
        match edit {
            BsbEdit::Presets { edit } => {
                preset::author::apply(&self.root, parameters, presets, edit)
            }
            BsbEdit::SetGrid {
                style,
                width,
                height,
                snap,
            } => {
                if [*width, *height]
                    .iter()
                    .any(|n| !(1..=i64::from(i32::MAX)).contains(n))
                {
                    return Err(super::EditError::InvalidBsbDesign);
                }
                let old = self.grid();
                self.width = *width;
                self.height = *height;
                self.snap = *snap;
                self.style = match style {
                    BsbGridStyle::None => "NONE",
                    BsbGridStyle::Dot => "DOT",
                    BsbGridStyle::Line => "LINE",
                }
                .into();
                Ok(old != self.grid())
            }
            BsbEdit::MakeGroup { .. }
            | BsbEdit::BreakGroup { .. }
            | BsbEdit::PasteWidgets { .. }
            | BsbEdit::AddWidget { .. }
            | BsbEdit::RenameWidget { .. }
            | BsbEdit::RemoveWidgets { .. }
            | BsbEdit::MoveWidgets { .. }
            | BsbEdit::ResizeFrom { .. }
            | BsbEdit::Resize { .. }
            | BsbEdit::SetProperty { .. }
            | BsbEdit::DropdownItem { .. }
            | BsbEdit::LineDefinition { .. } => self.root.edit_design(parameters, presets, edit),
            _ => self.root.edit_controls(parameters, presets, channels, edit),
        }
    }

    pub(super) fn requires_string_channels(&self) -> bool {
        self.root.requires_string_channels()
    }
    pub(super) fn string_channels(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        self.root.collect_string_channels(&mut out);
        out
    }
    pub(super) fn string_channel_count(&self) -> usize {
        self.string_channels().len()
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
            root: Widget::load_interface(node, warnings)?,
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

    pub(in crate::project) fn replacement_keys(&self) -> Vec<BsbReplacementKey> {
        self.root.replacement_keys()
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
        self.expand_controls_with(text, parameters, base, 0)
    }

    pub(super) fn expand_controls_with(
        &self,
        text: &str,
        parameters: &[Parameter],
        base: usize,
        string_base: usize,
    ) -> String {
        let mut value = text.to_owned();
        self.root
            .substitute(&mut value, parameters, base, string_base);
        value
    }
}
