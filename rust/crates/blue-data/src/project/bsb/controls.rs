//! Public instrument control and design commands. The wire never accepts a history snapshot.
use super::{BsbGridStyle, BsbPosition, BsbProperty, BsbWidgetType};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    DropdownItem {
        widget: String,
        #[serde(deserialize_with = "crate::project::operation::named")]
        edit: BsbDropdownItemEdit,
    },
    LineDefinition {
        widget: String,
        #[serde(deserialize_with = "crate::project::operation::named")]
        edit: BsbLineEdit,
    },
}

/// Dropdown choices are addressed by their stable identity.
#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbDropdownItemEdit {
    Add { item: String },
    SetName { item: String, name: String },
    SetValue { item: String, value: String },
    Move { item: String, to: usize },
    Remove { item: String },
}

/// Lines have no stored identity. `expected` is the name the author saw, so
/// that a stale index cannot change another line.
#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbLineEdit {
    // Braces, not a unit variant: unit variants ignore unknown fields.
    Add {},
    SetName {
        index: usize,
        expected: String,
        name: String,
    },
    SetRange {
        index: usize,
        expected: String,
        minimum: f64,
        maximum: f64,
    },
    SetColor {
        index: usize,
        expected: String,
        color: i32,
    },
    SetLinked {
        index: usize,
        expected: String,
        linked: bool,
    },
    Move {
        index: usize,
        expected: String,
        to: usize,
    },
    Remove {
        index: usize,
        expected: String,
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
            Self::DropdownItem { edit, .. } => match edit {
                BsbDropdownItemEdit::Add { .. } => "Add dropdown item",
                BsbDropdownItemEdit::SetName { .. } => "Rename dropdown item",
                BsbDropdownItemEdit::SetValue { .. } => "Change dropdown item value",
                BsbDropdownItemEdit::Move { .. } => "Move dropdown item",
                BsbDropdownItemEdit::Remove { .. } => "Remove dropdown item",
            },
            Self::LineDefinition { edit, .. } => match edit {
                BsbLineEdit::Add {} => "Add line",
                BsbLineEdit::SetName { .. } => "Rename line",
                BsbLineEdit::SetRange { .. } => "Change line range",
                BsbLineEdit::SetColor { .. } => "Change line color",
                BsbLineEdit::SetLinked { .. } => "Link line end points",
                BsbLineEdit::Move { .. } => "Move line",
                BsbLineEdit::Remove { .. } => "Remove line",
            },
            _ => "Change BlueSynthBuilder control",
        }
    }
}
