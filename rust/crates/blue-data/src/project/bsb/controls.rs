//! Public instrument control and design commands. The wire never accepts a history snapshot.
use super::{BsbGridStyle, BsbPosition, BsbProperty, BsbWidgetType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbEdit {
    Presets {
        edit: super::BsbPresetEdit,
    },
    MakeGroup {
        widgets: Vec<String>,
        group: String,
    },
    BreakGroup {
        group: String,
    },
    PasteWidgets {
        parent: Option<String>,
        xml: String,
        seed: String,
        x: i64,
        y: i64,
    },
    AddWidget {
        parent: Option<String>,
        widget: String,
        kind: BsbWidgetType,
        x: i64,
        y: i64,
    },
    RemoveWidgets {
        widgets: Vec<String>,
    },
    RenameWidget {
        widget: String,
        name: String,
    },
    MoveWidgets {
        positions: Vec<BsbPosition>,
    },
    ResizeFrom {
        widget: String,
        width: Option<i64>,
        height: Option<i64>,
        x: i64,
        y: i64,
    },
    Resize {
        widget: String,
        width: Option<i64>,
        height: Option<i64>,
    },
    SetGrid {
        style: BsbGridStyle,
        width: i64,
        height: i64,
        snap: bool,
    },
    SetProperty {
        widget: String,
        #[serde(deserialize_with = "crate::project::operation::named")]
        property: BsbProperty,
    },
    SetValue {
        widget: String,
        value: f64,
    },
    SetChecked {
        widget: String,
        checked: bool,
    },
    SelectItem {
        widget: String,
        item: String,
    },
    SetText {
        widget: String,
        value: String,
    },
    SetChannel {
        widget: String,
        channel: String,
    },
    SetSlider {
        widget: String,
        index: usize,
        value: f64,
    },
    /// A keyboard or numeric edit must leave the other axis untouched.
    SetX {
        widget: String,
        value: f64,
    },
    SetY {
        widget: String,
        value: f64,
    },
    SetXy {
        widget: String,
        x: f64,
        y: f64,
    },
    SetLine {
        widget: String,
        index: usize,
        points: Vec<(f64, f64)>,
    },
    Recall {
        preset: String,
    },
}

impl BsbEdit {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::AddWidget { .. } => "Add BlueSynthBuilder widget",
            Self::MakeGroup { .. } => "Group BlueSynthBuilder widgets",
            Self::BreakGroup { .. } => "Ungroup BlueSynthBuilder widgets",
            Self::PasteWidgets { .. } => "Paste BlueSynthBuilder widgets",
            Self::RemoveWidgets { .. } => "Remove BlueSynthBuilder widgets",
            Self::MoveWidgets { .. } => "Move BlueSynthBuilder widgets",
            Self::RenameWidget { .. } => "Rename BlueSynthBuilder widget",
            Self::Resize { .. } | Self::ResizeFrom { .. } => "Resize BlueSynthBuilder widget",
            Self::SetGrid { .. } => "Change BlueSynthBuilder grid",
            Self::SetProperty { .. } => "Edit BlueSynthBuilder property",
            Self::Presets { edit } => edit.label(),
            Self::Recall { .. } => "Recall BlueSynthBuilder preset",
            Self::SetLine { .. } => "Edit BlueSynthBuilder line",
            _ => "Change BlueSynthBuilder control",
        }
    }
}
