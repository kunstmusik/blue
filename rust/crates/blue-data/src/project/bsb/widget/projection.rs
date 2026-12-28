//! Detached BlueSynthBuilder controls and preset choices for performance editors.
use super::{
    Dial, Font, Settings, Widget, WidgetMetadata, binding_name, lines::Separator,
    multi_value::Orientation, performance::Bindings,
};
use crate::project::{
    EditError,
    bsb::Preset,
    mixer::{Parameter, Resolution},
};
use serde::Serialize;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BsbInterface {
    pub grid: crate::project::BsbGrid,
    pub widgets: Vec<BsbWidget>,
    pub channels: Vec<String>,
    pub presets: Vec<BsbPreset>,
    /// Unlike the flat recall list this includes empty and same-name folders.
    pub preset_tree: Option<BsbPresetNode>,
    pub selected_preset_id: Option<String>,
    pub preset_modified: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BsbPresetNode {
    pub name: String,
    pub preset_id: Option<String>,
    pub children: Vec<Self>,
}

impl From<&Preset> for BsbPresetNode {
    fn from(entry: &Preset) -> Self {
        match entry {
            Preset::Group { name, children, .. } => Self {
                name: name.clone(),
                preset_id: None,
                children: children.iter().map(Self::from).collect(),
            },
            Preset::Value { name, id, .. } => Self {
                name: name.clone(),
                preset_id: Some(id.clone()),
                children: Vec::new(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbPreset {
    pub id: String,
    pub name: String,
    /// Folder labels followed by the preset name, in interface order.
    pub path: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbWidget {
    pub id: String,
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub comment: String,
    pub kind: BsbKind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BsbKind {
    Group {
        title: String,
        title_enabled: bool,
        width: i64,
        height: i64,
        background_color: String,
        border_color: String,
        label_text_color: String,
        font: BsbFont,
        children: Vec<BsbWidget>,
    },
    Label {
        label: String,
        font: BsbFont,
    },
    Knob {
        min: f64,
        max: f64,
        value: f64,
        width: i64,
        label: String,
        label_enabled: bool,
        font: BsbFont,
        randomizable: bool,
        value_display_enabled: bool,
        binding: BsbBinding,
    },
    Slider {
        min: f64,
        max: f64,
        value: f64,
        orientation: BsbOrientation,
        length: i64,
        resolution: BsbResolution,
        randomizable: bool,
        value_display_enabled: bool,
        binding: BsbBinding,
    },
    SliderBank {
        min: f64,
        max: f64,
        orientation: BsbOrientation,
        length: i64,
        gap: i64,
        resolution: BsbResolution,
        randomizable: bool,
        value_display_enabled: bool,
        automation_allowed: bool,
        parameter_name: String,
        sliders: Vec<BsbBankSlider>,
    },
    XyController {
        x_axis: BsbAxis,
        y_axis: BsbAxis,
        width: i64,
        height: i64,
        randomizable: bool,
        value_display_enabled: bool,
        parameter_name: String,
    },
    Dropdown {
        selected_index: usize,
        font_size: i64,
        randomizable: bool,
        items: Vec<BsbDropdownItem>,
        binding: BsbBinding,
    },
    CheckBox {
        label: String,
        selected: bool,
        randomizable: bool,
        binding: BsbBinding,
    },
    Value {
        min: f64,
        max: f64,
        value: f64,
        binding: BsbBinding,
    },
    TextField {
        value: String,
        width: i64,
        lock: Option<BsbBindingLock>,
    },
    FileSelector {
        path: String,
        width: i64,
        string_channel_enabled: bool,
        lock: Option<BsbBindingLock>,
    },
    SubChannelDropdown {
        channel_output: String,
        lock: Option<BsbBindingLock>,
    },
    LineObject {
        width: i64,
        height: i64,
        x_max: f64,
        relative_x_values: bool,
        leading_zero: bool,
        locked: bool,
        separator: BsbLineSeparator,
        lines: Vec<BsbLine>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbFont {
    pub name: String,
    pub size: f64,
    /// Java style bits (1 for bold and 2 for italic).
    pub style: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BsbOrientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbResolution {
    pub text: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BsbBinding {
    /// Resolved parameter name, or the candidate name when there is no binding.
    pub name: String,
    pub parameter_id: Option<String>,
    pub automation_allowed: bool,
    pub automation_enabled: bool,
    pub fixed_value: Option<f64>,
    pub parameter_resolution: Option<f64>,
    pub lock: Option<BsbBindingLock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BsbBindingLock {
    Ambiguous,
    Automated,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbAxis {
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub binding: BsbBinding,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BsbBankSlider {
    pub id: String,
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub comment: String,
    pub length: i64,
    pub value: f64,
    pub randomizable: bool,
    pub value_display_enabled: bool,
    pub automation_allowed: bool,
    pub parameter_name: String,
    pub binding: BsbBinding,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BsbDropdownItem {
    pub id: String,
    pub name: String,
    pub value: String,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BsbLineSeparator {
    Space,
    Comma,
    Quote,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BsbLine {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub color: i32,
    pub right_bound: bool,
    pub end_points_linked: bool,
    pub resolution: BsbResolution,
    pub points: Vec<(f64, f64)>,
    pub lock: Option<BsbBindingLock>,
}

/// The serialized widget ID alone can be reused by a replacement in the same document.
#[derive(Clone, Debug)]
pub(in crate::project) struct WidgetIdentity {
    id: String,
    incarnation: Arc<()>,
}

pub(in crate::project) type KnobIdentity = WidgetIdentity;

impl PartialEq for WidgetIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.incarnation, &other.incarnation)
    }
}

impl Widget {
    /// The selector comparison qualifies both controls via the full binding
    /// projection. Only these top-level widgets can own its private ports.
    pub(in crate::project) fn selector_control_identity(&self, id: &str) -> Option<WidgetIdentity> {
        let Settings::Group { children, .. } = &self.settings else {
            return None;
        };
        let control = children
            .iter()
            .find(|child| child.meta.id.as_deref() == Some(id))?;
        let incarnation = match &control.settings {
            Settings::File {
                incarnation,
                channel: true,
                ..
            }
            | Settings::Dial {
                style:
                    Dial::Slider {
                        axis: "sliderWidth",
                        incarnation,
                        ..
                    },
                ..
            } => incarnation,
            _ => return None,
        };
        Some(WidgetIdentity {
            id: id.to_owned(),
            incarnation: Arc::clone(incarnation),
        })
    }

    /// For a qualified single-parameter voice or gain.
    pub(in crate::project) fn bound_knob(
        &self,
        parameter: &Parameter,
        id: &str,
    ) -> Option<KnobIdentity> {
        let mut result = None;
        self.visit_knob_bindings(std::slice::from_ref(parameter), |_, widget| {
            if widget.id == id {
                result = Some(widget);
            }
        });
        result
    }

    /// Record the same unambiguous knob bindings as the editor without
    /// allocating a complete interface during each live projection. A curve
    /// changes who writes the channel, not which widget owns it.
    pub(in crate::project) fn visit_knob_bindings(
        &self,
        parameters: &[Parameter],
        mut visit: impl FnMut(&str, KnobIdentity),
    ) {
        let bindings = Bindings::new(self, parameters);
        let mut pending = vec![self];
        while let Some(widget) = pending.pop() {
            match &widget.settings {
                Settings::Group { children, .. } => pending.extend(children),
                Settings::Dial {
                    style: Dial::Knob { incarnation, .. },
                    ..
                } if widget.meta.automate => {
                    if let Ok(Some(index)) = bindings.resolve(&widget.meta.name, "", true)
                        && let Some(id) = &widget.meta.id
                    {
                        visit(
                            &parameters[index].id,
                            KnobIdentity {
                                id: id.clone(),
                                incarnation: Arc::clone(incarnation),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }

    pub(in crate::project) fn projection(
        &self,
        parameters: &[Parameter],
        presets: Option<&Preset>,
        channels: Vec<String>,
        grid: crate::project::BsbGrid,
    ) -> Result<BsbInterface, EditError> {
        let Settings::Group { children, .. } = &self.settings else {
            unreachable!("the interface root is a group");
        };
        let projection = Projection {
            bindings: Bindings::new(self, parameters),
            parameters,
        };
        let widgets = projection.widgets(children);
        let mut choices = Vec::new();
        let mut selected_preset_id = None;
        let mut preset_modified = false;
        if let Some(Preset::Group {
            selected,
            modified,
            children,
            ..
        }) = presets
        {
            selected_preset_id = (!selected.is_empty()).then(|| selected.clone());
            preset_modified = *modified;
            visit_preset_paths(children, |name, id, path| {
                choices.push(BsbPreset {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    path: path.iter().map(|part| (*part).to_owned()).collect(),
                });
            })?;
        }
        Ok(BsbInterface {
            grid,
            widgets,
            channels,
            presets: choices,
            preset_tree: presets.map(BsbPresetNode::from),
            selected_preset_id,
            preset_modified,
        })
    }
}

pub(in crate::project) fn validate_preset_paths(presets: Option<&Preset>) -> Result<(), EditError> {
    if let Some(Preset::Group { children, .. }) = presets {
        visit_preset_paths(children, |_, _, _| ())?;
    }
    Ok(())
}

fn visit_preset_paths(
    nodes: &[Preset],
    mut visit: impl FnMut(&str, &str, &[&str]),
) -> Result<(), EditError> {
    let mut remaining = super::MAX_EXPANDED_KEY_BYTES;
    walk_preset_paths(nodes, &mut Vec::new(), &mut remaining, &mut visit)
}

fn walk_preset_paths<'a>(
    nodes: &'a [Preset],
    path: &mut Vec<&'a str>,
    remaining: &mut usize,
    visit: &mut impl FnMut(&str, &str, &[&str]),
) -> Result<(), EditError> {
    for node in nodes {
        match node {
            Preset::Value { name, id, .. } => {
                path.push(name);
                // Repeated paths in the detached menu can be much larger
                // than the single copy of each folder name in XML.
                for component in path.iter() {
                    *remaining = remaining
                        .checked_sub(component.len() + size_of::<String>())
                        .ok_or(EditError::BsbPresetPathsTooLarge)?;
                }
                visit(name, id, path);
                path.pop();
            }
            Preset::Group { name, children, .. } => {
                path.push(name);
                walk_preset_paths(children, path, remaining, visit)?;
                path.pop();
            }
        }
    }
    Ok(())
}

struct Projection<'a> {
    bindings: Bindings,
    parameters: &'a [Parameter],
}

impl Projection<'_> {
    fn widgets(&self, children: &[Widget]) -> Vec<BsbWidget> {
        children.iter().map(|child| self.widget(child)).collect()
    }

    fn widget(&self, widget: &Widget) -> BsbWidget {
        let meta = &widget.meta;
        let binding = || self.binding(meta, "");
        let lock = || self.replacement_lock(meta, "");
        let kind = match &widget.settings {
            Settings::Group {
                title,
                show,
                width,
                height,
                colors: [background, border, label_text],
                font,
                children,
            } => BsbKind::Group {
                title: title.clone(),
                title_enabled: *show,
                width: *width,
                height: *height,
                background_color: background.clone(),
                border_color: border.clone(),
                label_text_color: label_text.clone(),
                font: font.into(),
                children: self.widgets(children),
            },
            Settings::Label(label, font) => BsbKind::Label {
                label: label.clone(),
                font: font.into(),
            },
            Settings::Number { min, max, value } => BsbKind::Value {
                min: *min,
                max: *max,
                value: *value,
                binding: binding(),
            },
            Settings::Dial {
                min,
                max,
                value,
                style,
                random,
                display,
            } => match style {
                Dial::Knob {
                    width,
                    label,
                    show,
                    font,
                    ..
                } => BsbKind::Knob {
                    min: *min,
                    max: *max,
                    value: *value,
                    width: *width,
                    label: label.clone(),
                    label_enabled: *show,
                    font: font.into(),
                    randomizable: *random,
                    value_display_enabled: *display,
                    binding: binding(),
                },
                Dial::Slider {
                    axis,
                    length,
                    resolution,
                    ..
                } => BsbKind::Slider {
                    min: *min,
                    max: *max,
                    value: *value,
                    orientation: if *axis == "sliderWidth" {
                        BsbOrientation::Horizontal
                    } else {
                        BsbOrientation::Vertical
                    },
                    length: *length,
                    resolution: resolution.into(),
                    randomizable: *random,
                    value_display_enabled: *display,
                    binding: binding(),
                },
            },
            Settings::SliderBank(bank) => BsbKind::SliderBank {
                min: bank.min,
                max: bank.max,
                orientation: match bank.orientation {
                    Orientation::Horizontal => BsbOrientation::Horizontal,
                    Orientation::Vertical => BsbOrientation::Vertical,
                },
                length: bank.length,
                gap: bank.gap,
                resolution: (&bank.resolution).into(),
                randomizable: bank.random,
                value_display_enabled: bank.display,
                automation_allowed: meta.automate,
                parameter_name: meta.parameter_name.clone(),
                sliders: bank
                    .sliders
                    .iter()
                    .enumerate()
                    .map(|(index, slider)| BsbBankSlider {
                        id: widget_id(&slider.meta),
                        name: slider.meta.name.clone(),
                        x: slider.meta.x,
                        y: slider.meta.y,
                        comment: slider.meta.comment.clone(),
                        length: slider.length,
                        value: slider.value,
                        randomizable: slider.random,
                        value_display_enabled: slider.display,
                        automation_allowed: slider.meta.automate,
                        parameter_name: slider.meta.parameter_name.clone(),
                        binding: self.binding(meta, &format!("_{index}")),
                    })
                    .collect(),
            },
            Settings::XyController(xy) => BsbKind::XyController {
                x_axis: BsbAxis {
                    min: xy.x.min,
                    max: xy.x.max,
                    value: xy.x.value,
                    binding: self.binding(meta, "X"),
                },
                y_axis: BsbAxis {
                    min: xy.y.min,
                    max: xy.y.max,
                    value: xy.y.value,
                    binding: self.binding(meta, "Y"),
                },
                width: xy.width,
                height: xy.height,
                randomizable: xy.random,
                value_display_enabled: xy.display,
                parameter_name: meta.parameter_name.clone(),
            },
            Settings::Dropdown(dropdown) => BsbKind::Dropdown {
                selected_index: dropdown.selected,
                font_size: dropdown.size,
                randomizable: dropdown.random,
                items: dropdown
                    .items
                    .iter()
                    .map(|item| BsbDropdownItem {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        value: item.value.clone(),
                    })
                    .collect(),
                binding: binding(),
            },
            Settings::Check {
                label,
                selected,
                randomizable,
            } => BsbKind::CheckBox {
                label: label.clone(),
                selected: *selected,
                randomizable: *randomizable,
                binding: binding(),
            },
            Settings::Text(value, width) => BsbKind::TextField {
                value: value.clone(),
                width: *width,
                lock: lock(),
            },
            Settings::File {
                path,
                width,
                channel,
                ..
            } => BsbKind::FileSelector {
                path: path.clone(),
                width: *width,
                string_channel_enabled: *channel,
                lock: lock(),
            },
            Settings::Channel(channel_output) => BsbKind::SubChannelDropdown {
                channel_output: channel_output.clone(),
                lock: lock(),
            },
            Settings::Lines(lines) => BsbKind::LineObject {
                width: lines.width,
                height: lines.height,
                x_max: lines.x_max,
                relative_x_values: lines.relative,
                leading_zero: lines.zero,
                locked: lines.locked,
                separator: match lines.separator {
                    Separator::Space => BsbLineSeparator::Space,
                    Separator::Comma => BsbLineSeparator::Comma,
                    Separator::Quote => BsbLineSeparator::Quote,
                },
                lines: lines
                    .lines
                    .iter()
                    .map(|line| BsbLine {
                        name: line.name.clone(),
                        min: line.min,
                        max: line.max,
                        color: line.color,
                        right_bound: line.right_bound,
                        end_points_linked: line.linked,
                        resolution: (&line.resolution).into(),
                        points: line.points.clone(),
                        lock: self.replacement_lock(meta, &format!("_{}", line.name)),
                    })
                    .collect(),
            },
        };
        BsbWidget {
            id: widget_id(meta),
            name: meta.name.clone(),
            x: meta.x,
            y: meta.y,
            comment: meta.comment.clone(),
            kind,
        }
    }

    fn binding(&self, meta: &WidgetMetadata, suffix: &str) -> BsbBinding {
        let (parameter, lock) = match self.bindings.resolve(&meta.name, suffix, true) {
            Ok(Some(index)) => {
                let parameter = &self.parameters[index];
                let lock = parameter
                    .automation
                    .enabled
                    .then_some(BsbBindingLock::Automated);
                (Some(parameter), lock)
            }
            Ok(None) => (None, None),
            Err(_) => (None, Some(BsbBindingLock::Ambiguous)),
        };
        let normalized_name = binding_name(&meta.name);
        let candidate_name = if normalized_name.is_empty() {
            &meta.name
        } else {
            normalized_name
        };
        let name =
            parameter.map_or_else(|| format!("{candidate_name}{suffix}"), |p| p.name.clone());
        BsbBinding {
            name,
            parameter_id: parameter.map(|p| p.id.clone()),
            automation_allowed: meta.automate,
            automation_enabled: parameter.is_some_and(|p| p.automation.enabled),
            fixed_value: parameter.map(|p| p.automation.fixed),
            parameter_resolution: parameter.map(|p| p.automation.resolution()),
            lock,
        }
    }

    fn replacement_lock(&self, meta: &WidgetMetadata, suffix: &str) -> Option<BsbBindingLock> {
        self.bindings
            .resolve(&meta.name, suffix, false)
            .err()
            .map(|_| BsbBindingLock::Ambiguous)
    }
}

fn widget_id(meta: &WidgetMetadata) -> String {
    meta.id
        .clone()
        .expect("the interface loader assigns child identities")
}

impl From<&Font> for BsbFont {
    fn from(font: &Font) -> Self {
        Self {
            name: font.name.clone(),
            size: font.size,
            style: font.style,
        }
    }
}

impl BsbResolution {
    /// Validate a pointer or keyboard preview on the exact same decimal
    /// grid as a committed slider edit, including any anchored endpoints.
    pub fn snap_slider(&self, value: f64, min: f64, max: f64) -> Option<f64> {
        if !value.is_finite() || !min.is_finite() || !max.is_finite() || min > max {
            return None;
        }
        let resolution = Resolution::decimal(&self.text)?;
        if resolution.value != self.value {
            return None;
        }
        super::performance::slider(value.clamp(min, max), min, max, &resolution).ok()
    }
}

impl From<&Resolution> for BsbResolution {
    fn from(resolution: &Resolution) -> Self {
        Self {
            text: resolution.text.clone(),
            value: resolution.value,
        }
    }
}

impl BsbInterface {
    pub(in crate::project) fn validate_knob(&self, id: &str, next: f64) -> Result<f64, EditError> {
        let widget = find_widget(&self.widgets, id).ok_or(EditError::MissingBsbWidget)?;
        let BsbKind::Knob {
            min,
            max,
            value,
            binding,
            ..
        } = &widget.kind
        else {
            return Err(EditError::InvalidBsbValue);
        };
        match binding.lock {
            Some(BsbBindingLock::Ambiguous) => return Err(EditError::AmbiguousBsbBinding),
            Some(BsbBindingLock::Automated) => return Err(EditError::BsbAutomation),
            None if binding.manual_id().is_none() => return Err(EditError::InvalidBsbValue),
            None => {}
        }
        super::performance::bounded(next, *min, *max).map(|_| *value)
    }

    /// Resolve every scalar of a numeric gesture in widget order. An unbound,
    /// ambiguous, automated or nonnumeric component makes the edit ineligible.
    pub fn numeric_parameter_ids(&self, edit: &crate::project::BsbEdit) -> Option<Vec<&str>> {
        self.value_bindings(edit)?
            .into_iter()
            .map(BsbBinding::manual_id)
            .collect()
    }

    /// Whether a value edit only sets parameters, automated ones included.
    pub(in crate::project) fn sets_parameters(&self, edit: &crate::project::BsbEdit) -> bool {
        self.value_bindings(edit).is_some_and(|bindings| {
            bindings.iter().all(|b| {
                b.automation_allowed
                    && b.parameter_id.is_some()
                    && matches!(b.lock, None | Some(BsbBindingLock::Automated))
            })
        })
    }

    fn value_bindings(&self, edit: &crate::project::BsbEdit) -> Option<Vec<&BsbBinding>> {
        use crate::project::BsbEdit;
        let id = match edit {
            BsbEdit::SetValue { widget, .. }
            | BsbEdit::SetChecked { widget, .. }
            | BsbEdit::SelectItem { widget, .. }
            | BsbEdit::SetSlider { widget, .. }
            | BsbEdit::SetX { widget, .. }
            | BsbEdit::SetY { widget, .. }
            | BsbEdit::SetXy { widget, .. } => widget,
            _ => return None,
        };
        use BsbKind::*;
        let bindings = match (&find_widget(&self.widgets, id)?.kind, edit) {
            (
                Knob { binding, .. } | Slider { binding, .. } | Value { binding, .. },
                BsbEdit::SetValue { .. },
            )
            | (CheckBox { binding, .. }, BsbEdit::SetChecked { .. })
            | (Dropdown { binding, .. }, BsbEdit::SelectItem { .. }) => vec![binding],
            (SliderBank { sliders, .. }, BsbEdit::SetSlider { index, .. }) => {
                vec![&sliders.get(*index)?.binding]
            }
            (XyController { x_axis, .. }, BsbEdit::SetX { .. }) => vec![&x_axis.binding],
            (XyController { y_axis, .. }, BsbEdit::SetY { .. }) => vec![&y_axis.binding],
            (XyController { x_axis, y_axis, .. }, BsbEdit::SetXy { .. }) => {
                vec![&x_axis.binding, &y_axis.binding]
            }
            _ => return None,
        };
        Some(bindings)
    }

    pub(in crate::project) fn matches_except_bound_values(mut self, mut other: Self) -> bool {
        mask_bound_values(&mut self.widgets);
        mask_bound_values(&mut other.widgets);
        self.widgets == other.widgets
    }
}

impl BsbBinding {
    /// A uniquely bound parameter that accepts manual control changes.
    pub fn manual_id(&self) -> Option<&str> {
        (self.automation_allowed && !self.automation_enabled && self.lock.is_none())
            .then_some(self.parameter_id.as_deref())
            .flatten()
    }
}

fn find_widget<'a>(widgets: &'a [BsbWidget], id: &str) -> Option<&'a BsbWidget> {
    for widget in widgets {
        if widget.id == id {
            return Some(widget);
        }
        if let BsbKind::Group { children, .. } = &widget.kind
            && let Some(child) = find_widget(children, id)
        {
            return Some(child);
        }
    }
    None
}

fn mask_bound_values(widgets: &mut [BsbWidget]) {
    fn mask<T: Default>(value: &mut T, binding: &mut BsbBinding) {
        if binding.manual_id().is_some() {
            *value = T::default();
            binding.fixed_value = None;
        }
    }
    use BsbKind::*;
    for widget in widgets {
        match &mut widget.kind {
            Group { children, .. } => mask_bound_values(children),
            Knob { value, binding, .. }
            | Slider { value, binding, .. }
            | Value { value, binding, .. } => mask(value, binding),
            CheckBox {
                selected, binding, ..
            } => mask(selected, binding),
            Dropdown {
                selected_index,
                binding,
                ..
            } => mask(selected_index, binding),
            XyController { x_axis, y_axis, .. } => {
                mask(&mut x_axis.value, &mut x_axis.binding);
                mask(&mut y_axis.value, &mut y_axis.binding);
            }
            SliderBank { sliders, .. } => {
                for slider in sliders {
                    mask(&mut slider.value, &mut slider.binding);
                }
            }
            _ => {}
        }
    }
}
