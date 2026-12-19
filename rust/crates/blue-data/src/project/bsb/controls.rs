//! Public instrument performance commands. The wire never accepts a history snapshot.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbEdit {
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
            Self::Recall { .. } => "Recall BlueSynthBuilder preset",
            Self::SetLine { .. } => "Edit BlueSynthBuilder line",
            _ => "Change BlueSynthBuilder control",
        }
    }
}
