//! Defaults for newly authored controls, separate from legacy XML defaults.

use super::super::super::{
    Dial, Font, PREFIX, Settings, Widget, WidgetMetadata,
    choices::Dropdown as Menu,
    lines::{Lines, Separator},
    multi_value::{Axis, BankSlider, Orientation, SliderBank, XyController as Pad},
};
use super::BsbWidgetType;
use crate::project::mixer::Resolution;

pub(super) fn widget(kind: BsbWidgetType, id: &str, x: i64, y: i64) -> Widget {
    use BsbWidgetType::*;

    let (tag, settings) = match kind {
        Group => ("Group", group()),
        Label => ("Label", Settings::Label("label".into(), font())),
        Knob => (
            "Knob",
            dial(Dial::Knob {
                incarnation: Default::default(),
                width: 60,
                label: "label".into(),
                show: true,
                font: font(),
            }),
        ),
        HSlider | VSlider => {
            let (tag, axis) = if kind == HSlider {
                ("HSlider", "sliderWidth")
            } else {
                ("VSlider", "sliderHeight")
            };
            (
                tag,
                dial(Dial::Slider {
                    incarnation: Default::default(),
                    axis,
                    length: 150,
                    resolution: slider_resolution(),
                }),
            )
        }
        HSliderBank | VSliderBank => {
            let (tag, orientation) = if kind == HSliderBank {
                ("HSliderBank", Orientation::Horizontal)
            } else {
                ("VSliderBank", Orientation::Vertical)
            };
            (
                tag,
                Settings::SliderBank(SliderBank {
                    orientation,
                    min: 0.0,
                    max: 1.0,
                    resolution: slider_resolution(),
                    length: 150,
                    gap: 5,
                    random: true,
                    display: true,
                    sliders: vec![BankSlider {
                        meta: WidgetMetadata {
                            automate: true,
                            ..WidgetMetadata::default()
                        },
                        value: 0.0,
                        length: 150,
                        random: true,
                        display: true,
                    }],
                }),
            )
        }
        CheckBox => (
            "CheckBox",
            Settings::Check {
                label: "label".into(),
                selected: false,
                randomizable: true,
            },
        ),
        Dropdown => (
            "Dropdown",
            Settings::Dropdown(Menu {
                selected: 0,
                size: 12,
                random: true,
                items: Vec::new(),
            }),
        ),
        SubChannelDropdown => ("SubChannelDropdown", Settings::Channel("Master".into())),
        TextField => ("TextField", Settings::Text(String::new(), 100)),
        FileSelector => (
            "FileSelector",
            Settings::File {
                incarnation: Default::default(),
                path: String::new(),
                width: 100,
                channel: true,
            },
        ),
        LineObject => (
            "LineObject",
            Settings::Lines(Lines {
                width: 200,
                height: 160,
                x_max: 1.0,
                relative: true,
                zero: true,
                locked: false,
                separator: Separator::Space,
                lines: Vec::new(),
            }),
        ),
        Value => (
            "Value",
            Settings::Number {
                min: 0.0,
                max: 1.0,
                value: 0.0,
            },
        ),
        XyController => (
            "XYController",
            Settings::XyController(Pad {
                x: default_axis(),
                y: default_axis(),
                width: 100,
                height: 80,
                display: true,
                random: true,
            }),
        ),
    };
    Widget {
        kind: format!("{PREFIX}{tag}"),
        meta: WidgetMetadata {
            automate: matches!(
                settings,
                Settings::Number { .. }
                    | Settings::Dial { .. }
                    | Settings::Check { .. }
                    | Settings::Dropdown(_)
                    | Settings::SliderBank(_)
                    | Settings::XyController(_)
            ),
            id: Some(id.to_owned()),
            x,
            y,
            ..WidgetMetadata::default()
        },
        settings,
    }
}

impl Widget {
    pub(in crate::project::bsb) fn empty_root() -> Self {
        Self {
            kind: format!("{PREFIX}Group"),
            meta: WidgetMetadata::default(),
            settings: group(),
        }
    }
}

fn group() -> Settings {
    Settings::Group {
        title: "Group".into(),
        show: true,
        width: 20,
        height: 20,
        colors: ["0x00000033", "0x000000ff", "0xffffffff"].map(str::to_owned),
        font: font(),
        children: Vec::new(),
    }
}

fn dial(style: Dial) -> Settings {
    Settings::Dial {
        min: 0.0,
        max: 1.0,
        value: 0.0,
        random: true,
        display: true,
        style,
    }
}

fn font() -> Font {
    Font {
        name: "Roboto".into(),
        size: 12.0,
        style: 0,
    }
}

fn default_axis() -> Axis {
    Axis {
        value: 0.5,
        min: 0.0,
        max: 1.0,
    }
}

fn slider_resolution() -> Resolution {
    Resolution::decimal("0.1").expect("fixed BSB slider resolution")
}
