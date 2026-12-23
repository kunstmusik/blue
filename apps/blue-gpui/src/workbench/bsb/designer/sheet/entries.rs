//! Electron's field order, projected from the authored portable widget data.
use super::edit::{GridField, WidgetField};
use super::{Choice, Control, Row, SheetEntry, grid_edit};
use blue_data::project::{
    BsbEdit, BsbFont, BsbGrid, BsbGridStyle, BsbKind, BsbLineSeparator, BsbOrientation,
    BsbProperty, BsbWidget,
};

type TextProperty = fn(String) -> BsbProperty;

pub(super) fn grid_rows(grid: BsbGrid) -> Vec<Row> {
    use BsbGridStyle::*;
    let styles = [
        (Dot, "Dot", "dot"),
        (Line, "Line", "line"),
        (None, "None", "none"),
    ];
    let choices = styles
        .into_iter()
        .map(|(style, label, id)| Choice {
            label,
            id: format!("bsb-grid-style-{id}"),
            selected: style == grid.style,
            edit: grid_edit(BsbGrid { style, ..grid }),
        })
        .collect();
    vec![
        Row::new("bsb-grid-style", "Grid Style", Control::Choice(choices)),
        Row::new(
            "bsb-grid-snap",
            "Snap",
            Control::Check(
                grid.snap,
                grid_edit(BsbGrid {
                    snap: !grid.snap,
                    ..grid
                }),
            ),
        ),
        grid_row(
            "bsb-grid-width",
            "Width",
            grid.width,
            grid,
            GridField::Width,
        ),
        grid_row(
            "bsb-grid-height",
            "Height",
            grid.height,
            grid,
            GridField::Height,
        ),
    ]
}

fn grid_row(
    id: &'static str,
    label: &'static str,
    value: i64,
    grid: BsbGrid,
    field: GridField,
) -> Row {
    Row::new(
        id,
        label,
        Control::Text(SheetEntry::grid(id, value, grid, field)),
    )
}

pub(super) fn widget_rows(widget: &BsbWidget) -> (&'static str, &'static str, Vec<Row>) {
    use WidgetField::*;
    let mut r = WidgetRows {
        widget,
        rows: Vec::new(),
    };
    if !matches!(widget.kind, BsbKind::Group { .. } | BsbKind::Label { .. }) {
        r.field("object-name", "Object Name", &widget.name, Name);
    }
    r.field("x", "X", widget.x, X(widget.y));
    r.field("y", "Y", widget.y, Y(widget.x));
    let (title, class) = match &widget.kind {
        BsbKind::Group {
            title,
            title_enabled,
            background_color,
            border_color,
            label_text_color,
            font,
            ..
        } => {
            // Group size is authored through resize handles. The inspector
            // follows Electron's group metadata and local, parent-relative X/Y.
            r.text("group-name", "Group Name", title, |value| {
                BsbProperty::GroupName { value }
            });
            r.check("title-enabled", "Title Enabled", *title_enabled, |value| {
                BsbProperty::TitleEnabled { value }
            });
            r.comment();
            r.color(
                "background-color",
                "Background Color",
                background_color,
                |value| BsbProperty::BackgroundColor { value },
            );
            r.color("border-color", "Border Color", border_color, |value| {
                BsbProperty::BorderColor { value }
            });
            r.color(
                "label-text-color",
                "Label Text Color",
                label_text_color,
                |value| BsbProperty::LabelTextColor { value },
            );
            r.font("font", "Font", font);
            ("Group", "BSBGroup")
        }
        BsbKind::Label { label, font } => {
            r.label(label);
            r.font("font", "Font", font);
            ("Label", "BSBLabel")
        }
        BsbKind::Knob {
            min,
            max,
            value,
            width,
            label,
            label_enabled,
            font,
            randomizable,
            value_display_enabled,
            binding,
        } => {
            r.value(
                "value",
                "Value",
                *value,
                (*min, *max),
                binding.lock.is_some(),
            );
            r.range(*min, *max);
            r.field("knob-width", "Knob Width", width, Width);
            r.label(label);
            r.check("label-enabled", "Label Enabled", *label_enabled, |value| {
                BsbProperty::LabelEnabled { value }
            });
            r.display(*value_display_enabled);
            r.automation(binding.automation_allowed);
            r.randomizable(*randomizable);
            r.comment();
            r.font("label-font", "Label Font", font);
            ("Knob", "BSBKnob")
        }
        BsbKind::Slider {
            min,
            max,
            value,
            orientation,
            length,
            resolution,
            randomizable,
            value_display_enabled,
            binding,
        } => {
            r.value(
                "value",
                "Value",
                *value,
                (*min, *max),
                binding.lock.is_some(),
            );
            r.range(*min, *max);
            r.slider_length(*orientation, *length);
            r.text("resolution", "Resolution", &resolution.text, |value| {
                BsbProperty::Resolution { value }
            });
            r.display(*value_display_enabled);
            r.automation(binding.automation_allowed);
            r.randomizable(*randomizable);
            r.comment();
            match orientation {
                BsbOrientation::Horizontal => ("HSlider", "BSBHSlider"),
                BsbOrientation::Vertical => ("VSlider", "BSBVSlider"),
            }
        }
        BsbKind::SliderBank {
            min,
            max,
            orientation,
            length,
            gap,
            resolution,
            randomizable,
            value_display_enabled,
            automation_allowed,
            sliders,
            ..
        } => {
            r.range(*min, *max);
            r.slider_length(*orientation, *length);
            r.text("resolution", "Resolution", &resolution.text, |value| {
                BsbProperty::Resolution { value }
            });
            r.field("gap", "Gap", gap, Gap);
            r.field(
                "number-of-sliders",
                "Num Sliders",
                sliders.len(),
                SliderCount,
            );
            r.display(*value_display_enabled);
            r.automation(*automation_allowed);
            r.randomizable(*randomizable);
            r.comment();
            match orientation {
                BsbOrientation::Horizontal => ("HSlider Bank", "BSBHSliderBank"),
                BsbOrientation::Vertical => ("VSlider Bank", "BSBVSliderBank"),
            }
        }
        BsbKind::XyController {
            x_axis,
            y_axis,
            width,
            height,
            randomizable,
            value_display_enabled,
            ..
        } => {
            r.field("width", "Width", width, Width);
            r.field("height", "Height", height, Height);
            r.display(*value_display_enabled);
            r.automation(x_axis.binding.automation_allowed && y_axis.binding.automation_allowed);
            r.randomizable(*randomizable);
            r.field("x-min", "X Min", x_axis.min, XMin(x_axis.max));
            r.field("x-max", "X Max", x_axis.max, XMax(x_axis.min));
            r.field("y-min", "Y Min", y_axis.min, YMin(y_axis.max));
            r.field("y-max", "Y Max", y_axis.max, YMax(y_axis.min));
            r.comment();
            ("XY Controller", "BSBXYController")
        }
        BsbKind::Dropdown {
            selected_index,
            font_size,
            randomizable,
            items,
            binding,
        } => {
            if items.is_empty() || binding.lock.is_some() {
                r.readonly("selected-index", "Selected Index", selected_index);
            } else {
                let ids = items.iter().map(|item| item.id.clone()).collect();
                r.field(
                    "selected-index",
                    "Selected Index",
                    selected_index,
                    ItemIndex(ids),
                );
            }
            r.field("font-size", "Font Size", font_size, FontSize);
            r.automation(binding.automation_allowed);
            r.randomizable(*randomizable);
            r.comment();
            ("Dropdown", "BSBDropdown")
        }
        BsbKind::CheckBox {
            label,
            randomizable,
            binding,
            ..
        } => {
            r.label(label);
            r.automation(binding.automation_allowed);
            r.randomizable(*randomizable);
            r.comment();
            ("CheckBox", "BSBCheckBox")
        }
        BsbKind::Value {
            min,
            max,
            value,
            binding,
        } => {
            r.range(*min, *max);
            r.automation(binding.automation_allowed);
            r.value(
                "default",
                "Default",
                *value,
                (*min, *max),
                binding.lock.is_some(),
            );
            ("Value", "BSBValue")
        }
        BsbKind::TextField { value, width, lock } => {
            r.content("value", "Value", value, lock.is_some());
            r.field("field-width", "Field Width", width, Width);
            r.comment();
            ("TextField", "BSBTextField")
        }
        BsbKind::FileSelector {
            path,
            width,
            string_channel_enabled,
            lock,
        } => {
            r.field("field-width", "Field Width", width, Width);
            r.check(
                "string-channel",
                "String Channel",
                *string_channel_enabled,
                |value| BsbProperty::StringChannelEnabled { value },
            );
            r.content("file-name", "File Name", path, lock.is_some());
            r.comment();
            ("File Selector", "BSBFileSelector")
        }
        BsbKind::SubChannelDropdown { .. } => {
            r.comment();
            ("SubChannel Dropdown", "BSBSubChannelDropdown")
        }
        BsbKind::LineObject {
            width,
            height,
            x_max,
            relative_x_values,
            leading_zero,
            locked,
            separator,
            ..
        } => {
            r.field("canvas-width", "Canvas Width", width, Width);
            r.field("canvas-height", "Canvas Height", height, Height);
            r.check("leading-zero", "Leading Zero", *leading_zero, |value| {
                BsbProperty::LeadingZero { value }
            });
            r.check("relative-x", "Relative X", *relative_x_values, |value| {
                BsbProperty::RelativeXValues { value }
            });
            r.check("locked", "Locked", *locked, |value| BsbProperty::Locked {
                value,
            });
            r.separator(*separator);
            r.field("x-max", "X Max", x_max, LineXMax);
            r.comment();
            ("Line Object", "BSBLineObject")
        }
    };
    (title, class, r.rows)
}

struct WidgetRows<'a> {
    widget: &'a BsbWidget,
    rows: Vec<Row>,
}

impl WidgetRows<'_> {
    fn row(&mut self, key: &str, label: &'static str, control: Control) {
        self.rows
            .push(Row::new(format!("bsb-property-{key}"), label, control));
    }

    fn field(&mut self, key: &str, label: &'static str, value: impl ToString, field: WidgetField) {
        let entry =
            SheetEntry::widget(format!("bsb-property-{key}"), value, &self.widget.id, field);
        self.rows
            .push(Row::new(entry.id.clone(), label, Control::Text(entry)));
    }

    fn text(&mut self, key: &str, label: &'static str, value: &str, property: TextProperty) {
        self.field(key, label, value, WidgetField::Text(property));
    }

    fn color(&mut self, key: &str, label: &'static str, value: &str, property: TextProperty) {
        self.field(
            key,
            label,
            super::edit::color_display(value),
            WidgetField::Color(property),
        );
    }

    fn check(
        &mut self,
        key: &str,
        label: &'static str,
        checked: bool,
        property: impl FnOnce(bool) -> BsbProperty,
    ) {
        let edit = self.property(property(!checked));
        self.row(key, label, Control::Check(checked, edit));
    }

    fn property(&self, property: BsbProperty) -> BsbEdit {
        BsbEdit::SetProperty {
            widget: self.widget.id.clone(),
            property,
        }
    }

    fn separator(&mut self, current: BsbLineSeparator) {
        use BsbLineSeparator::*;
        let values = [
            (Space, "None", "space"),
            (Comma, "Comma", "comma"),
            (Quote, "Single Quote", "quote"),
        ];
        let choices = values
            .into_iter()
            .map(|(value, label, key)| Choice {
                id: format!("bsb-property-separator-{key}"),
                label,
                selected: current == value,
                edit: self.property(BsbProperty::Separator { value }),
            })
            .collect();
        self.row("separator", "Separator", Control::Choice(choices));
    }

    fn value(
        &mut self,
        key: &str,
        label: &'static str,
        value: f64,
        (min, max): (f64, f64),
        locked: bool,
    ) {
        if locked {
            self.readonly(key, label, value);
        } else {
            self.field(key, label, value, WidgetField::Value { min, max });
        }
    }

    fn content(&mut self, key: &str, label: &'static str, value: &str, locked: bool) {
        if locked {
            self.readonly(key, label, value);
        } else {
            self.field(key, label, value, WidgetField::Content);
        }
    }

    fn readonly(&mut self, key: &str, label: &'static str, value: impl ToString) {
        self.row(key, label, Control::ReadOnly(value.to_string()));
    }

    fn range(&mut self, min: f64, max: f64) {
        self.field("minimum", "Minimum", min, WidgetField::Min(max));
        self.field("maximum", "Maximum", max, WidgetField::Max(min));
    }

    fn slider_length(&mut self, orientation: BsbOrientation, length: i64) {
        match orientation {
            BsbOrientation::Horizontal => {
                self.field("slider-width", "Slider Width", length, WidgetField::Width)
            }
            BsbOrientation::Vertical => self.field(
                "slider-height",
                "Slider Height",
                length,
                WidgetField::Height,
            ),
        }
    }

    fn label(&mut self, label: &str) {
        self.text("label", "Label", label, |value| BsbProperty::Label {
            value,
        });
    }

    fn comment(&mut self) {
        self.text("comment", "Comment", &self.widget.comment, |value| {
            BsbProperty::Comment { value }
        });
    }

    fn display(&mut self, value: bool) {
        self.check("value-display", "Value Display", value, |value| {
            BsbProperty::ValueDisplayEnabled { value }
        });
    }

    fn automation(&mut self, value: bool) {
        self.check("automation", "Automation", value, |value| {
            BsbProperty::AutomationAllowed { value }
        });
    }

    fn randomizable(&mut self, value: bool) {
        self.check("randomizable", "Randomizable", value, |value| {
            BsbProperty::Randomizable { value }
        });
    }

    fn font(&mut self, key: &str, label: &'static str, font: &BsbFont) {
        let style = match font.style {
            1 => "Bold",
            2 => "Italic",
            3 => "Bold Italic",
            _ => "Plain",
        };
        self.row(
            key,
            label,
            Control::Font(format!("{} {} {style}", font.name, font.size)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::ProjectDocument;

    #[test]
    fn group_and_nested_knob_use_authored_properties_and_local_coordinates() {
        let mut document = ProjectDocument::default();
        let xml = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../rust/fixtures/bsb-controls.blue",
        ));
        let report = document.load_xml(xml, "bsb-sheet.blue", "sheet-fixture");
        assert!(report.ok, "{report:?}");
        let target = document.instrument_targets().remove(0).id;
        let interface = document.bsb_interface(&target).unwrap();
        let group = &interface.widgets[0];
        let (title, class, rows) = widget_rows(group);
        assert_eq!((title, class), ("Group", "BSBGroup"));
        assert_eq!(
            rows.iter().map(|row| row.label).collect::<Vec<_>>(),
            [
                "X",
                "Y",
                "Group Name",
                "Title Enabled",
                "Comment",
                "Background Color",
                "Border Color",
                "Label Text Color",
                "Font"
            ]
        );
        assert!(matches!(&rows[0].control, Control::Text(entry) if entry.value == "12"));
        assert!(matches!(&rows[2].control, Control::Text(entry) if entry.value == "Oscillator"));

        let BsbKind::Group { children, .. } = &group.kind else {
            panic!("expected Oscillator group");
        };
        let knob = children
            .iter()
            .find(|widget| widget.name == "gain")
            .unwrap();
        let (_, class, rows) = widget_rows(knob);
        assert_eq!(class, "BSBKnob");
        assert!(matches!(&rows[1].control, Control::Text(entry) if entry.value == "10"));
        assert!(matches!(&rows[2].control, Control::Text(entry) if entry.value == "10"));
        let Control::Text(entry) = &rows[6].control else {
            panic!("expected editable knob size");
        };
        assert_eq!(entry.value, "60");
        assert!(matches!(
            entry.edit("70").unwrap(),
            Some(BsbEdit::Resize { widget, width: Some(70), height: None }) if widget == knob.id
        ));

        let label = children
            .iter()
            .find(|widget| matches!(widget.kind, BsbKind::Label { .. }))
            .unwrap();
        let (_, _, rows) = widget_rows(label);
        assert!(matches!(
            &rows.last().unwrap().control,
            Control::Font(font) if font == "Missing Blue Font 14 Bold Italic"
        ));
    }
}
