//! Interpret a staged field against the projection that supplied its base value.
use super::grid_edit;
use blue_data::project::{
    BsbDropdownItemEdit, BsbEdit, BsbGrid, BsbLineEdit, BsbPosition, BsbProperty,
};

#[derive(Clone)]
pub(in crate::workbench::bsb) struct SheetEntry {
    pub id: String,
    pub value: String,
    target: Target,
}

#[derive(Clone)]
enum Target {
    Grid(BsbGrid, GridField),
    Widget(String, WidgetField),
}

#[derive(Clone, Copy)]
pub(super) enum GridField {
    Width,
    Height,
}

#[derive(Clone)]
pub(super) enum WidgetField {
    Name,
    X(i64),
    Y(i64),
    Width,
    Height,
    Content,
    Text(fn(String) -> BsbProperty),
    Color(fn(String) -> BsbProperty),
    Value {
        min: f64,
        max: f64,
    },
    Min(f64),
    Max(f64),
    XMin(f64),
    XMax(f64),
    YMin(f64),
    YMax(f64),
    LineXMax,
    Gap,
    SliderCount,
    ItemIndex(Vec<String>),
    FontSize,
    ItemName(String),
    ItemValue(String),
    LineName {
        index: usize,
        expected: String,
    },
    LineMin {
        index: usize,
        expected: String,
        maximum: f64,
    },
    LineMax {
        index: usize,
        expected: String,
        minimum: f64,
    },
}

impl SheetEntry {
    pub(super) fn grid(id: &str, value: i64, grid: BsbGrid, field: GridField) -> Self {
        Self {
            id: id.into(),
            value: value.to_string(),
            target: Target::Grid(grid, field),
        }
    }

    pub(super) fn widget(
        id: String,
        value: impl ToString,
        widget: &str,
        field: WidgetField,
    ) -> Self {
        Self {
            id,
            value: value.to_string(),
            target: Target::Widget(widget.into(), field),
        }
    }

    pub fn edit(&self, text: &str) -> Result<Option<BsbEdit>, &'static str> {
        if text == self.value {
            return Ok(None);
        }
        let edit = match &self.target {
            Target::Grid(grid, field) => {
                let value = integer(text, 1, i64::from(i32::MAX))?;
                grid_edit(match field {
                    GridField::Width => BsbGrid {
                        width: value,
                        ..*grid
                    },
                    GridField::Height => BsbGrid {
                        height: value,
                        ..*grid
                    },
                })
            }
            Target::Widget(widget, field) => field.edit(widget.clone(), text)?,
        };
        Ok(Some(edit))
    }
}

impl WidgetField {
    fn edit(&self, widget: String, text: &str) -> Result<BsbEdit, &'static str> {
        use BsbProperty as Prop;
        let limit = i64::from(i32::MAX);
        let property = match *self {
            Self::Name => {
                if text.is_empty()
                    || text.trim() != text
                    || text.contains(['<', '>', '\t', '\r', '\n'])
                {
                    return Err(
                        "Enter a nonempty object name without surrounding spaces or angle brackets.",
                    );
                }
                return Ok(BsbEdit::RenameWidget {
                    widget,
                    name: text.into(),
                });
            }
            Self::X(y) => {
                return Ok(position(widget, integer(text, 0, limit)?, y));
            }
            Self::Y(x) => {
                return Ok(position(widget, x, integer(text, 0, limit)?));
            }
            Self::Width | Self::Height => {
                let value = integer(text, 1, limit)?;
                let horizontal = matches!(self, Self::Width);
                return Ok(BsbEdit::Resize {
                    widget,
                    width: horizontal.then_some(value),
                    height: (!horizontal).then_some(value),
                });
            }
            Self::Content => {
                return Ok(BsbEdit::SetText {
                    widget,
                    value: text.into(),
                });
            }
            Self::Text(property) => property(text.into()),
            Self::Color(property) => {
                property(color_edit(text).ok_or("Enter a valid hex, RGB or RGBA color.")?)
            }
            Self::Value { min, max } => {
                let value = number(text)?;
                if !(min..=max).contains(&value) {
                    return Err("Enter a value within the control's range.");
                }
                return Ok(BsbEdit::SetValue { widget, value });
            }
            Self::Min(maximum) => Prop::Range {
                minimum: number(text)?,
                maximum,
            },
            Self::Max(minimum) => Prop::Range {
                minimum,
                maximum: number(text)?,
            },
            Self::XMin(maximum) => Prop::XRange {
                minimum: number(text)?,
                maximum,
            },
            Self::XMax(minimum) => Prop::XRange {
                minimum,
                maximum: number(text)?,
            },
            Self::YMin(maximum) => Prop::YRange {
                minimum: number(text)?,
                maximum,
            },
            Self::YMax(minimum) => Prop::YRange {
                minimum,
                maximum: number(text)?,
            },
            Self::LineXMax => Prop::XMax {
                value: number(text)?,
            },
            Self::SliderCount => Prop::SliderCount {
                value: integer(text, 1, 1024)?,
            },
            Self::Gap => Prop::Gap {
                value: integer(text, 0, limit)?,
            },
            Self::ItemIndex(ref items) => {
                let item = text.trim().parse::<usize>().ok().and_then(|i| items.get(i));
                return Ok(BsbEdit::SelectItem {
                    widget,
                    item: item
                        .ok_or("Enter the index of an existing dropdown item.")?
                        .clone(),
                });
            }
            Self::FontSize => Prop::FontSize {
                value: integer(text, 8, 36)?,
            },
            Self::ItemName(ref item) => {
                return Ok(BsbEdit::DropdownItem {
                    widget,
                    edit: BsbDropdownItemEdit::SetName {
                        item: item.clone(),
                        name: text.into(),
                    },
                });
            }
            Self::ItemValue(ref item) => {
                return Ok(BsbEdit::DropdownItem {
                    widget,
                    edit: BsbDropdownItemEdit::SetValue {
                        item: item.clone(),
                        value: text.into(),
                    },
                });
            }
            Self::LineName {
                index,
                ref expected,
            } => {
                return Ok(BsbEdit::LineDefinition {
                    widget,
                    edit: BsbLineEdit::SetName {
                        index,
                        expected: expected.clone(),
                        name: text.into(),
                    },
                });
            }
            Self::LineMin {
                index,
                ref expected,
                maximum,
            } => return line_range(widget, index, expected, number(text)?, maximum),
            Self::LineMax {
                index,
                ref expected,
                minimum,
            } => return line_range(widget, index, expected, minimum, number(text)?),
        };
        if let Prop::Range { minimum, maximum }
        | Prop::XRange { minimum, maximum }
        | Prop::YRange { minimum, maximum } = property
            && (minimum >= maximum || !(maximum - minimum).is_finite())
        {
            return Err("Enter an increasing range with a finite span.");
        }
        Ok(BsbEdit::SetProperty { widget, property })
    }
}

fn line_range(
    widget: String,
    index: usize,
    expected: &str,
    minimum: f64,
    maximum: f64,
) -> Result<BsbEdit, &'static str> {
    if minimum >= maximum || !(maximum - minimum).is_finite() {
        return Err("Enter an increasing range with a finite span.");
    }
    Ok(BsbEdit::LineDefinition {
        widget,
        edit: BsbLineEdit::SetRange {
            index,
            expected: expected.into(),
            minimum,
            maximum,
        },
    })
}

fn position(widget: String, x: i64, y: i64) -> BsbEdit {
    BsbEdit::MoveWidgets {
        positions: vec![BsbPosition { widget, x, y }],
    }
}

fn integer(text: &str, min: i64, max: i64) -> Result<i64, &'static str> {
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|value| (min..=max).contains(value))
        .ok_or("Enter a whole number within the field's range.")
}

fn number(text: &str) -> Result<f64, &'static str> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or("Enter a finite number.")
}

pub(super) fn color_display(text: &str) -> String {
    let Some(bytes) = hex_color(text) else {
        return text.into();
    };
    let [r, g, b, a] = bytes;
    if a == u8::MAX {
        return format!("#{r:02X}{g:02X}{b:02X}");
    }
    // Three decimal places preserve all 256 authored alpha levels.
    let alpha = (f64::from(a) * 1000. / 255.).round() / 1000.;
    format!("rgba({r},{g},{b},{alpha})")
}

fn color_edit(text: &str) -> Option<String> {
    let text = text.trim();
    let [r, g, b, a] = hex_color(text).or_else(|| rgb_color(text))?;
    Some(format!("0x{r:02x}{g:02x}{b:02x}{a:02x}"))
}

fn hex_color(text: &str) -> Option<[u8; 4]> {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix('#'))?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(((value << 8) | 0xff).to_be_bytes()),
        8 => Some(value.to_be_bytes()),
        _ => None,
    }
}

fn rgb_color(text: &str) -> Option<[u8; 4]> {
    let (name, parts) = text.strip_suffix(')')?.split_once('(')?;
    let mut parts = parts.split(',').map(str::trim);
    let rgb = [
        parts.next()?.parse::<u8>().ok()?,
        parts.next()?.parse::<u8>().ok()?,
        parts.next()?.parse::<u8>().ok()?,
    ];
    let alpha = match name {
        "rgb" => 1.,
        "rgba" => number(parts.next()?).ok()?,
        _ => return None,
    };
    if parts.next().is_some() || !(0. ..=1.).contains(&alpha) {
        return None;
    }
    Some([rgb[0], rgb[1], rgb[2], (alpha * 255.).round() as u8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::BsbGridStyle;

    #[test]
    fn grid_needs_positive_whole_dimensions_and_keeps_other_settings() {
        let grid = BsbGrid {
            style: BsbGridStyle::Line,
            width: 10,
            height: 12,
            snap: true,
        };
        let entry = SheetEntry::grid("bsb-grid-width", grid.width, grid, GridField::Width);
        assert!(entry.edit("10").unwrap().is_none());
        for invalid in ["", "-1", "0", "1.5", "2147483648", "NaN"] {
            assert!(entry.edit(invalid).is_err(), "{invalid}");
        }
        assert!(matches!(
            entry.edit(" 21 ").unwrap(),
            Some(BsbEdit::SetGrid {
                style: BsbGridStyle::Line,
                width: 21,
                height: 12,
                snap: true
            })
        ));
    }

    #[test]
    fn position_and_resize_use_stable_widget_key_and_only_targeted_axis() {
        let x = SheetEntry::widget(
            "bsb-property-x".into(),
            10,
            "nested-knob",
            WidgetField::X(18),
        );
        let Some(BsbEdit::MoveWidgets { positions }) = x.edit("20").unwrap() else {
            panic!("expected move");
        };
        assert_eq!(positions.len(), 1);
        assert_eq!(
            (&*positions[0].widget, positions[0].x, positions[0].y),
            ("nested-knob", 20, 18)
        );
        let width = SheetEntry::widget(
            "bsb-property-knob-width".into(),
            60,
            "nested-knob",
            WidgetField::Width,
        );
        assert!(matches!(
            width.edit("72").unwrap(),
            Some(BsbEdit::Resize { widget, width: Some(72), height: None }) if widget == "nested-knob"
        ));
    }

    #[test]
    fn validates_numeric_range_and_resolves_dropdown_indices_by_id() {
        let min = SheetEntry::widget(
            "bsb-property-x-min".into(),
            -1,
            "pad",
            WidgetField::XMin(0.5),
        );
        for invalid in ["NaN", "inf", "0.5", "1"] {
            assert!(min.edit(invalid).is_err());
        }
        assert!(matches!(
            min.edit("-0.5").unwrap(),
            Some(BsbEdit::SetProperty {
                property: BsbProperty::XRange {
                    minimum: -0.5,
                    maximum: 0.5
                },
                ..
            })
        ));
        let index = SheetEntry::widget(
            "bsb-property-selected-index".into(),
            0,
            "choice",
            WidgetField::ItemIndex(vec!["sine".into(), "square".into()]),
        );
        assert!(index.edit("2").is_err());
        assert!(
            matches!(index.edit("1").unwrap(), Some(BsbEdit::SelectItem { item, .. }) if item == "square")
        );
    }

    #[test]
    fn group_colors_round_trip_every_authored_alpha() {
        for alpha in 0..=255 {
            let authored = format!("0x1234a0{alpha:02x}");
            assert_eq!(
                color_edit(&color_display(&authored)).as_deref(),
                Some(authored.as_str())
            );
        }
        assert_eq!(color_display("0x00000033"), "rgba(0,0,0,0.2)");
        assert_eq!(color_edit("#ff0000").as_deref(), Some("0xff0000ff"));
        assert_eq!(
            color_edit("rgb(255, 0, 128)").as_deref(),
            Some("0xff0080ff")
        );
        for invalid in [
            "#f",
            "0x+ff0000",
            "rgba(0,0,0,NaN)",
            "rgba(0,0,0,1.1)",
            "rgb(0,0,0,1)",
            "rgb(256,0,0)",
        ] {
            assert!(color_edit(invalid).is_none(), "{invalid}");
        }
    }
}
