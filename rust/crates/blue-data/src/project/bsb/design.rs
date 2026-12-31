//! Public commands and detached settings for the BSB interface designer.
use super::BsbLineSeparator;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BsbWidgetType {
    Group,
    Knob,
    HSlider,
    HSliderBank,
    VSlider,
    VSliderBank,
    CheckBox,
    Label,
    Dropdown,
    SubChannelDropdown,
    FileSelector,
    XyController,
    LineObject,
    TextField,
    Value,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BsbGridStyle {
    None,
    Dot,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct BsbGrid {
    pub style: BsbGridStyle,
    pub width: i64,
    pub height: i64,
    pub snap: bool,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct BsbPosition {
    pub widget: String,
    pub x: i64,
    pub y: i64,
}

impl<'de> Deserialize<'de> for BsbPosition {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            widget: String,
            x: i64,
            y: i64,
        }
        let Fields { widget, x, y } = crate::project::operation::named(d)?;
        Ok(Self { widget, x, y })
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbProperty {
    Comment {
        value: String,
    },
    Label {
        value: String,
    },
    GroupName {
        value: String,
    },
    Resolution {
        value: String,
    },
    BackgroundColor {
        value: String,
    },
    BorderColor {
        value: String,
    },
    LabelTextColor {
        value: String,
    },
    TitleEnabled {
        value: bool,
    },
    LabelEnabled {
        value: bool,
    },
    ValueDisplayEnabled {
        value: bool,
    },
    Randomizable {
        value: bool,
    },
    StringChannelEnabled {
        value: bool,
    },
    LeadingZero {
        value: bool,
    },
    RelativeXValues {
        value: bool,
    },
    Locked {
        value: bool,
    },
    AutomationAllowed {
        value: bool,
    },
    Separator {
        value: BsbLineSeparator,
    },
    SliderCount {
        value: i64,
    },
    Gap {
        value: i64,
    },
    FontSize {
        value: i64,
    },
    XMax {
        value: f64,
    },
    Range {
        minimum: f64,
        maximum: f64,
    },
    XRange {
        minimum: f64,
        maximum: f64,
    },
    YRange {
        minimum: f64,
        maximum: f64,
    },
    Font {
        family: String,
        size: i64,
        style: i64,
    },
}
