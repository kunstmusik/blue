//! Changes to stored widget geometry and scalar properties.
mod numeric;

use super::super::{
    Dial,
    choices::Dropdown,
    lines::{Lines, Separator as StoredSeparator},
    multi_value::{Orientation, SliderBank, XyController},
};
use super::{
    BsbEdit, BsbLineSeparator, BsbProperty, EditError, Parameter, Preset, Settings, Widget,
    find_mut,
};
use crate::project::xml::valid_text;
use std::ops::RangeInclusive;

const DIMENSION: RangeInclusive<i64> = 1..=i32::MAX as i64;
const INVALID: EditError = EditError::InvalidBsbDesign;

pub(super) fn apply(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    edit: &BsbEdit,
) -> Result<bool, EditError> {
    match edit {
        BsbEdit::ResizeFrom {
            widget,
            width,
            height,
            x,
            y,
        } => {
            let item = find_mut(root, widget).ok_or(EditError::MissingBsbWidget)?;
            // A top or left handle may leave the other legacy coordinate untouched.
            if (*x != item.meta.x && !super::valid_coord(*x))
                || (*y != item.meta.y && !super::valid_coord(*y))
                || (width.is_none() && height.is_none())
            {
                return Err(INVALID);
            }
            let resized = resize(item, *width, *height)?;
            let moved = (item.meta.x, item.meta.y) != (*x, *y);
            (item.meta.x, item.meta.y) = (*x, *y);
            Ok(resized || moved)
        }
        BsbEdit::Resize {
            widget,
            width,
            height,
        } => resize(
            find_mut(root, widget).ok_or(EditError::MissingBsbWidget)?,
            *width,
            *height,
        ),
        BsbEdit::SetProperty { widget, property } => match property {
            BsbProperty::Range { .. }
            | BsbProperty::XRange { .. }
            | BsbProperty::YRange { .. }
            | BsbProperty::Resolution { .. }
            | BsbProperty::AutomationAllowed { .. } => {
                numeric::apply(root, parameters, presets, widget, property)
            }
            _ => set_property(
                find_mut(root, widget).ok_or(EditError::MissingBsbWidget)?,
                property,
            ),
        },
        _ => Err(INVALID),
    }
}

fn resize(widget: &mut Widget, width: Option<i64>, height: Option<i64>) -> Result<bool, EditError> {
    if !width
        .into_iter()
        .chain(height)
        .all(|value| DIMENSION.contains(&value))
    {
        return Err(INVALID);
    }
    match (&mut widget.settings, width, height) {
        (
            Settings::Group { width, height, .. }
            | Settings::XyController(XyController { width, height, .. })
            | Settings::Lines(Lines { width, height, .. }),
            next_width,
            next_height,
        ) => {
            let width_changed = next_width.is_some_and(|next| replace(width, next));
            let height_changed = next_height.is_some_and(|next| replace(height, next));
            Ok(width_changed || height_changed)
        }
        (
            Settings::Dial {
                style: Dial::Knob { width, .. },
                ..
            },
            a,
            b,
        ) if a.is_none() || b.is_none() || a == b => {
            Ok(a.or(b).is_some_and(|next| replace(width, next)))
        }
        (
            Settings::Dial {
                style:
                    Dial::Slider {
                        axis: "sliderWidth",
                        length,
                        ..
                    },
                ..
            }
            | Settings::SliderBank(SliderBank {
                orientation: Orientation::Horizontal,
                length,
                ..
            })
            | Settings::Text(_, length)
            | Settings::File { width: length, .. },
            Some(next),
            None,
        )
        | (
            Settings::Dial {
                style:
                    Dial::Slider {
                        axis: "sliderHeight",
                        length,
                        ..
                    },
                ..
            }
            | Settings::SliderBank(SliderBank {
                orientation: Orientation::Vertical,
                length,
                ..
            }),
            None,
            Some(next),
        ) => Ok(replace(length, next)),
        _ => Err(INVALID),
    }
}

fn set_property(widget: &mut Widget, property: &BsbProperty) -> Result<bool, EditError> {
    use BsbProperty::*;
    let changed = match (&mut widget.settings, property) {
        (_, Comment { value }) => set_text(&mut widget.meta.comment, value)?,
        (
            Settings::Label(label, _)
            | Settings::Check { label, .. }
            | Settings::Dial {
                style: Dial::Knob { label, .. },
                ..
            },
            Label { value },
        ) => set_text(label, value)?,
        (Settings::Group { title, .. }, GroupName { value }) => set_text(title, value)?,
        (Settings::Group { show, .. }, TitleEnabled { value })
        | (
            Settings::Dial {
                style: Dial::Knob { show, .. },
                ..
            },
            LabelEnabled { value },
        )
        | (Settings::File { channel: show, .. }, StringChannelEnabled { value }) => {
            replace(show, *value)
        }
        (
            Settings::Dial { display, .. }
            | Settings::SliderBank(SliderBank { display, .. })
            | Settings::XyController(XyController { display, .. }),
            ValueDisplayEnabled { value },
        ) => replace(display, *value),
        (
            Settings::Dial { random, .. }
            | Settings::Check {
                randomizable: random,
                ..
            }
            | Settings::Dropdown(Dropdown { random, .. })
            | Settings::SliderBank(SliderBank { random, .. })
            | Settings::XyController(XyController { random, .. }),
            Randomizable { value },
        ) => replace(random, *value),
        (Settings::SliderBank(bank), Gap { value }) if (0..=i32::MAX as i64).contains(value) => {
            replace(&mut bank.gap, *value)
        }
        (Settings::Dropdown(dropdown), FontSize { value }) if (8..=36).contains(value) => {
            replace(&mut dropdown.size, *value)
        }
        (
            Settings::Label(_, font)
            | Settings::Dial {
                style: Dial::Knob { font, .. },
                ..
            }
            | Settings::Group { font, .. },
            Font {
                family,
                size,
                style,
            },
        ) if DIMENSION.contains(size) && (0..=3).contains(style) => {
            let mut changed = set_text(&mut font.name, family)?;
            changed |= replace(&mut font.size, *size as f64);
            changed |= replace(&mut font.style, *style);
            changed
        }
        (Settings::Group { colors, .. }, BackgroundColor { value }) => {
            set_color(&mut colors[0], value)?
        }
        (Settings::Group { colors, .. }, BorderColor { value }) => {
            set_color(&mut colors[1], value)?
        }
        (Settings::Group { colors, .. }, LabelTextColor { value }) => {
            set_color(&mut colors[2], value)?
        }
        (Settings::Lines(lines), LeadingZero { value }) => replace(&mut lines.zero, *value),
        (Settings::Lines(lines), Locked { value }) => replace(&mut lines.locked, *value),
        (Settings::Lines(lines), Separator { value }) => {
            let next = match value {
                BsbLineSeparator::Space => StoredSeparator::Space,
                BsbLineSeparator::Comma => StoredSeparator::Comma,
                BsbLineSeparator::Quote => StoredSeparator::Quote,
            };
            let changed = std::mem::discriminant(&lines.separator) != std::mem::discriminant(&next);
            lines.separator = next;
            changed
        }
        (Settings::Lines(lines), RelativeXValues { value }) => {
            check_line_abscissae(lines, lines.x_max, *value)?;
            replace(&mut lines.relative, *value)
        }
        (Settings::Lines(lines), XMax { value }) => {
            check_line_abscissae(lines, *value, lines.relative)?;
            replace(&mut lines.x_max, *value)
        }
        _ => return Err(INVALID),
    };
    Ok(changed)
}

fn check_line_abscissae(lines: &Lines, maximum: f64, relative: bool) -> Result<(), EditError> {
    if maximum.is_finite()
        && lines.lines.iter().all(|line| {
            line.points.iter().all(|(x, _)| (x * maximum).is_finite())
                && (!relative
                    || line
                        .points
                        .windows(2)
                        .all(|p| (p[1].0 * maximum - p[0].0 * maximum).is_finite()))
        })
    {
        Ok(())
    } else {
        Err(INVALID)
    }
}

fn set_text(current: &mut String, value: &str) -> Result<bool, EditError> {
    if current == value {
        return Ok(false);
    }
    if !valid_text(value) {
        return Err(INVALID);
    }
    value.clone_into(current);
    Ok(true)
}

fn set_color(current: &mut String, value: &str) -> Result<bool, EditError> {
    // JavaFX stores group colors as 0xrrggbbaa. The chooser keeps alpha.
    let digits = value.strip_prefix("0x").ok_or(INVALID)?;
    if digits.len() != 8 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(INVALID);
    }
    Ok(replace(current, value.to_ascii_lowercase()))
}

fn replace<T: PartialEq>(current: &mut T, next: T) -> bool {
    if *current == next {
        return false;
    }
    *current = next;
    true
}
