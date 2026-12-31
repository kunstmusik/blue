mod capture;
mod choices;
mod design;
mod label;
mod lines;
mod multi_value;
mod performance;
pub(in crate::project) mod projection;
#[cfg(test)]
mod tests;
use super::{Element, Issue, Result, Writer};
use crate::project::format::blue_number;
use crate::project::mixer::{Parameter, Resolution};
use crate::project::xml::{double, number};
use choices::Dropdown;
use lines::Lines;
use multi_value::{Control, SliderBank, XyController};
use std::collections::{HashMap, HashSet};

const PREFIX: &str = "blue.orchestra.blueSynthBuilder.BSB";

// Match the XML path budget for names replicated by a single interface.
const MAX_EXPANDED_KEY_BYTES: usize = 24 * 1024 * 1024;

struct ReadState<'a> {
    warnings: &'a mut Vec<Issue>,
    ids: HashSet<String>,
    remaining_key_bytes: usize,
}

impl ReadState<'_> {
    fn charge_keys(&mut self, node: &Element, bytes: usize) -> Result<()> {
        self.remaining_key_bytes =
            self.remaining_key_bytes.checked_sub(bytes).ok_or_else(|| {
                node.issue(
                    "value",
                    Some("objectName"),
                    None,
                    "Expanded widget keys exceed the graphic interface size limit.",
                    "Shorten the widget name or reduce the number of controls.",
                )
            })?;
        Ok(())
    }
}

#[derive(Retained, Clone, Debug)]
struct Font {
    name: String,
    size: f64,
    style: i64,
}

impl Font {
    fn read(node: &Element) -> Result<Self> {
        let default = Element::container("font", String::new());
        let font = node.one("font").unwrap_or(&default);
        font.shape(&[], &["name", "size", "style"], &[])?;
        let size = scalar(font, "size", 12.0)?;
        if size <= 0.0 {
            return Err(font.unsupported("font size"));
        }
        Ok(Self {
            name: font.string_or("name", "Roboto")?,
            size,
            style: font
                .one("style")
                .map(|n| n.integer(0, 3))
                .transpose()?
                .unwrap_or_default(),
        })
    }
    fn write(&self, w: &mut Writer) {
        w.open("font", &[]);
        w.leaf("name", &self.name);
        // Keep integral project sizes where possible. Rounding an accepted
        // positive size to zero would make the saved project unreadable.
        let size = if w.preserve_font_size || self.size < 0.5 {
            self.size
        } else {
            self.size.round()
        };
        w.leaf("size", double(size));
        w.leaf("style", self.style);
        w.close("font");
    }
}

fn dimension(n: &Element, key: &str, default: i64) -> Result<i64> {
    Ok(n.one(key)
        .map(|v| v.integer(1, i32::MAX.into()))
        .transpose()?
        .unwrap_or(default))
}
fn integer(node: &Element, name: &str, default: i64) -> Result<i64> {
    Ok(node
        .one(name)
        .map(|n| n.integer(i32::MIN.into(), i32::MAX.into()))
        .transpose()?
        .unwrap_or(default))
}
fn scalar(node: &Element, name: &str, default: f64) -> Result<f64> {
    Ok(node
        .one(name)
        .map(Element::number)
        .transpose()?
        .unwrap_or(default))
}
fn color(node: &Element, name: &str, default: &str) -> Result<String> {
    let value = node.string_or(name, default)?;
    if value.len() != 10
        || !value.starts_with("0x")
        || !value[2..].bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(node.unsupported("BSB color format"));
    }
    Ok(value.to_ascii_lowercase())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsbReplacementKey {
    pub key: String,
    pub widget_kind: &'static str,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Widget {
    kind: String,
    meta: WidgetMetadata,
    settings: Settings,
}

#[derive(Retained, Clone, Debug, Default)]
struct WidgetMetadata {
    automate: bool,
    id: Option<String>,
    name: String,
    x: i64,
    y: i64,
    comment: String,
    parameter_name: String,
}

impl WidgetMetadata {
    const FIELDS: &[&str] = &["objectName", "x", "y", "comment", "id", "parameterName"];

    fn read(n: &Element, state: &mut ReadState<'_>, root: bool) -> Result<Self> {
        let mut id = n.attr("uniqueId");
        let child_id = n.one("id").map(Element::text).transpose()?;
        for alias in [n.attr("id"), child_id].into_iter().flatten() {
            if id.is_some_and(|id| id != alias) {
                return Err(n.issue(
                    "value",
                    Some(if n.attr("uniqueId").is_some() {
                        "@uniqueId"
                    } else {
                        "@id"
                    }),
                    None,
                    "Conflicting widget identity aliases.",
                    "Supply supported, unambiguous widget data.",
                ));
            }
            id = Some(alias);
        }
        if let Some(value) = id {
            if value.trim().is_empty() {
                return Err(n.unsupported("empty widget identity"));
            }
            if !root && !state.ids.insert(value.to_owned()) {
                let (source, member) = match n.one("id") {
                    Some(child) => (child, "#text"),
                    None if n.attr("uniqueId").is_some() => (n, "@uniqueId"),
                    None => (n, "@id"),
                };
                state.warnings.push(
                    source
                        .issue(
                            "R-BSB-IDENTITY",
                            Some(member),
                            Some(value),
                            "Duplicate widget identity was replaced with a unique identity.",
                            "Save canonical widget identities; musical content is unchanged.",
                        )
                        .warning(),
                );
                // Only editor identity is duplicated. Keep the name and parameter
                // bindings and wait for later siblings to reserve their IDs.
                id = None;
            }
        }
        Ok(Self {
            automate: n.bool_or("automationAllowed", false)?,
            id: id.map(str::to_owned),
            name: n.string_or("objectName", "")?,
            x: integer(n, "x", 0)?,
            y: integer(n, "y", 0)?,
            comment: n.string_or("comment", "")?,
            parameter_name: n.string_or("parameterName", "")?,
        })
    }

    fn assign_id(&mut self, ids: &mut HashSet<String>, next: &mut usize) {
        if self.id.is_none() {
            loop {
                let candidate = format!("bsb-{next}");
                *next += 1;
                if ids.insert(candidate.clone()) {
                    self.id = Some(candidate);
                    break;
                }
            }
        }
    }

    fn start(&self, w: &mut Writer, kind: &str, versioned: bool) {
        let mut attrs = vec![("type", kind)];
        if versioned {
            attrs.push(("version", "2"));
        }
        if let Some(id) = &self.id {
            attrs.push(("uniqueId", id));
        }
        w.open("bsbObject", &attrs);
        w.leaf("objectName", &self.name);
        w.leaf("x", self.x);
        w.leaf("y", self.y);
        if !self.comment.is_empty() {
            w.leaf("comment", &self.comment);
        }
    }

    fn write_parameter_name(&self, w: &mut Writer) {
        if !self.parameter_name.is_empty() {
            w.leaf("parameterName", &self.parameter_name);
        }
    }
}

fn group_name(n: &Element) -> Result<String> {
    let alias = n.attr("groupName");
    if let Some(child) = n.one("groupName") {
        let title = child.text()?;
        if alias.is_some_and(|name| name != title) {
            return Err(n.issue(
                "value",
                Some("@groupName"),
                None,
                "Conflicting group name aliases.",
                "Supply supported, unambiguous widget data.",
            ));
        }
        return Ok(title.to_owned());
    }
    Ok(alias
        .filter(|name| !name.is_empty())
        .unwrap_or("Group")
        .to_owned())
}

#[derive(Retained, Clone, Debug)]
enum Settings {
    Group {
        title: String,
        show: bool,
        width: i64,
        height: i64,
        colors: [String; 3],
        font: Font,
        children: Vec<Widget>,
    },
    Dropdown(Dropdown),
    SliderBank(SliderBank),
    XyController(XyController),
    Channel(String),
    File {
        // A selector retaining its authored ID after recreation is a new live owner.
        incarnation: std::sync::Arc<()>,
        path: String,
        width: i64,
        channel: bool,
    },
    Lines(Lines),
    Label(String, Font),
    Text(String, i64),
    Number {
        min: f64,
        max: f64,
        value: f64,
    },
    Dial {
        min: f64,
        max: f64,
        value: f64,
        random: bool,
        display: bool,
        style: Dial,
    },

    Check {
        label: String,
        selected: bool,
        randomizable: bool,
    },
}

#[derive(Retained, Clone, Debug)]
enum Dial {
    Knob {
        // Clones and history retain this allocation. Reading XML and adding
        // or copying a knob must never inherit a live writer by authored ID.
        incarnation: std::sync::Arc<()>,
        width: i64,
        label: String,
        show: bool,
        font: Font,
    },
    Slider {
        incarnation: std::sync::Arc<()>,
        axis: &'static str,
        length: i64,
        resolution: Resolution,
    },
}

impl Widget {
    #[cfg(test)]
    fn root(node: &Element) -> Result<Self> {
        Self::load_interface(node, &mut Vec::new())
    }

    pub(super) fn load_interface(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let mut state = ReadState {
            warnings,
            ids: HashSet::new(),
            remaining_key_bytes: MAX_EXPANDED_KEY_BYTES,
        };
        let mut root = Self::read_root(node, &mut state)?;
        // Java's basic widget writer omitted IDs. Reserve all authored IDs
        // first, including later siblings. The interface root is not a control.
        state.ids.extend(root.meta.id.iter().cloned());
        root.assign_child_ids(&mut state.ids, &mut 0);
        Ok(root)
    }

    fn assign_child_ids(&mut self, ids: &mut HashSet<String>, next: &mut usize) {
        match &mut self.settings {
            Settings::Group { children, .. } => {
                for child in children {
                    child.meta.assign_id(ids, next);
                    child.assign_child_ids(ids, next);
                }
            }
            Settings::SliderBank(bank) => bank.assign_child_ids(ids, next),
            _ => {}
        }
    }

    fn read_root(node: &Element, state: &mut ReadState) -> Result<Self> {
        if node.many("bsbObject").count() > 1
            && node
                .many("bsbObject")
                .any(|n| n.attr("type") == Some("blue.orchestra.blueSynthBuilder.BSBGroup"))
        {
            return Err(node.issue(
                "conflict",
                None,
                None,
                "Graphic interface has competing root representations.",
                "Keep one root group or the historical direct widgets.",
            ));
        }
        let mut children = node.many("bsbObject");
        if let Some(root) = children.next()
            && root.attr("type") == Some("blue.orchestra.blueSynthBuilder.BSBGroup")
            && children.next().is_none()
        {
            return Self::read(root, state, true);
        }
        let root = Element::container("bsbObject", node.path.clone());
        let mut out = Self::read(&root, state, true)?;
        if let Settings::Group { children, .. } = &mut out.settings {
            for n in node.many("bsbObject") {
                children.push(Self::read(n, state, false)?)
            }
        }
        Ok(out)
    }
    fn read(n: &Element, state: &mut ReadState<'_>, root: bool) -> Result<Self> {
        let kind = n
            .attr("type")
            .unwrap_or("blue.orchestra.blueSynthBuilder.BSBGroup");
        if !root && n.attr("type").is_none() {
            return Err(n.unsupported("missing widget type"));
        }
        let Some(tag) = kind.strip_prefix(PREFIX) else {
            return Err(n.unsupported("widget type"));
        };
        let mut fields = WidgetMetadata::FIELDS.to_vec();
        let extra: &[&str] = match tag {
            "Group" => &[
                "groupName",
                "titleEnabled",
                "width",
                "height",
                "backgroundColor",
                "borderColor",
                "labelTextColor",
                "font",
                "bsbObject",
            ],
            "Dropdown" => &[
                "automationAllowed",
                "selectedIndex",
                "fontSize",
                "randomizable",
                "bsbDropdownItemList",
            ],
            "SubChannelDropdown" => &["channelOutput"],
            "FileSelector" => &["fileName", "textFieldWidth", "stringChannelEnabled"],
            "LineObject" => &[
                "canvasWidth",
                "canvasHeight",
                "xMax",
                "relativeXValues",
                "separatorType",
                "commaSeparated",
                "leadingZero",
                "locked",
                "lines",
            ],
            "Label" => &["label", "font"],
            "TextField" => &["value", "textFieldWidth"],
            "Value" => &["automationAllowed", "minimum", "maximum", "defaultValue"],
            "Knob" => &[
                "automationAllowed",
                "minimum",
                "maximum",
                "value",
                "knobWidth",
                "randomizable",
                "valueDisplayEnabled",
                "label",
                "labelEnabled",
                "font",
            ],
            "HSlider" | "VSlider" => &[
                "automationAllowed",
                "minimum",
                "maximum",
                "value",
                "resolution",
                "bdresolution",
                "randomizable",
                "valueDisplayEnabled",
                "sliderWidth",
                "sliderHeight",
            ],
            "HSliderBank" | "VSliderBank" => SliderBank::FIELDS,
            "XYController" => XyController::FIELDS,
            "CheckBox" => &["automationAllowed", "label", "selected", "randomizable"],
            _ => {
                return Err(n.issue(
                    "unsupported",
                    Some("@type"),
                    Some(kind),
                    "Unsupported Blue Synth Builder widget family.",
                    "Keep the original project and open it in the full Blue editor.",
                ));
            }
        };
        fields.extend(extra);
        let attrs = if tag == "Group" {
            &["type", "uniqueId", "id", "groupName"][..]
        } else {
            &["type", "uniqueId", "id", "version"][..]
        };
        n.shape(attrs, &fields, &["bsbObject"])?;
        if tag == "XYController" && n.attr("version").is_some() {
            n.attr_int("version", 1, 2)?;
        } else if n.attr("version").is_some_and(|v| {
            !matches!(v, "1" | "2")
                || !matches!(
                    tag,
                    "Dropdown" | "Label" | "HSlider" | "VSlider" | "Knob" | "XYController"
                )
        }) {
            return Err(n.unsupported("widget version"));
        }
        let meta = WidgetMetadata::read(n, state, root)?;
        let settings = match tag {
            "Group" => Settings::Group {
                title: group_name(n)?,
                show: n.bool_or("titleEnabled", true)?,
                width: dimension(n, "width", 20)?,
                height: dimension(n, "height", 20)?,
                colors: [
                    color(n, "backgroundColor", "0x00000033")?,
                    color(n, "borderColor", "0x000000ff")?,
                    color(n, "labelTextColor", "0xffffffff")?,
                ],
                font: Font::read(n)?,
                children: n
                    .many("bsbObject")
                    .map(|c| Self::read(c, state, false))
                    .collect::<Result<Vec<_>>>()?,
            },
            "Dropdown" => Settings::Dropdown(Dropdown::read(n)?),
            "SubChannelDropdown" => {
                let output = n.string_or("channelOutput", "")?;
                Settings::Channel(if output.is_empty() {
                    "Master".into()
                } else {
                    output
                })
            }
            "FileSelector" => Settings::File {
                incarnation: Default::default(),
                path: n.string_or("fileName", "")?,
                width: dimension(n, "textFieldWidth", 100)?,
                channel: n.bool_or("stringChannelEnabled", false)?,
            },
            "LineObject" => Settings::Lines(Lines::read(n, state.warnings)?),
            "Label" => label::read(n)?,
            "TextField" => Settings::Text(
                n.string_or("value", "")?,
                dimension(n, "textFieldWidth", 100)?,
            ),
            "Value" => {
                let min = scalar(n, "minimum", 0.)?;
                let max = scalar(n, "maximum", 1.)?;
                if min > max {
                    return Err(n.issue(
                        "value",
                        Some("minimum"),
                        None,
                        "Minimum exceeds maximum.",
                        "Supply supported, unambiguous widget data.",
                    ));
                }
                Settings::Number {
                    min,
                    max,
                    value: scalar(n, "defaultValue", 0.)?,
                }
            }
            "HSlider" | "VSlider" | "Knob" => {
                let min = scalar(n, "minimum", 0.)?;
                let max = scalar(n, "maximum", 1.)?;
                let mut value = scalar(n, "value", 0.)?;
                if min > max {
                    return Err(n.unsupported("inverted widget range"));
                }
                let style = if tag == "Knob" {
                    if n.attr("version") != Some("2") {
                        value = value * (max - min) + min;
                    }
                    Dial::Knob {
                        incarnation: Default::default(),
                        width: dimension(n, "knobWidth", 60)?,
                        label: n.string_or("label", "label")?,
                        show: n.bool_or("labelEnabled", false)?,
                        font: Font::read(n)?,
                    }
                } else {
                    let (axis, other) = if tag == "HSlider" {
                        ("sliderWidth", "sliderHeight")
                    } else {
                        ("sliderHeight", "sliderWidth")
                    };
                    if n.one(other).is_some() {
                        return Err(n.unsupported("opposing slider dimension"));
                    }
                    let resolution = Resolution::for_slider(n)?;
                    value = multi_value::stable_slider_value(n, value, min, max, &resolution)?;
                    Dial::Slider {
                        incarnation: Default::default(),
                        axis,
                        length: dimension(n, axis, 150)?,
                        resolution,
                    }
                };
                if !value.is_finite() {
                    return Err(n.unsupported("nonfinite widget value"));
                }
                Settings::Dial {
                    min,
                    max,
                    value,
                    random: n.bool_or("randomizable", true)?,
                    display: n.bool_or("valueDisplayEnabled", true)?,
                    style,
                }
            }
            "HSliderBank" => Settings::SliderBank(SliderBank::read(n, state, true)?),
            "VSliderBank" => Settings::SliderBank(SliderBank::read(n, state, false)?),
            "XYController" => Settings::XyController(XyController::read(n)?),
            "CheckBox" => Settings::Check {
                label: n.string_or("label", "label")?,
                selected: n.bool_or("selected", false)?,
                randomizable: n.bool_or("randomizable", true)?,
            },
            _ => unreachable!(),
        };
        let name_bytes = meta.name.len();
        let expanded_key_bytes = match &settings {
            Settings::SliderBank(bank) => bank.expanded_key_bytes(name_bytes),
            Settings::XyController(_) => name_bytes.saturating_add(1).saturating_mul(2),
            Settings::Lines(lines) => lines.expanded_key_bytes(name_bytes),
            _ => 0,
        };
        state.charge_keys(n, expanded_key_bytes)?;
        Ok(Self {
            kind: kind.to_owned(),
            meta,
            settings,
        })
    }
    pub(super) fn requires_string_channels(&self) -> bool {
        match &self.settings {
            Settings::Group { children, .. } => children.iter().any(Self::requires_string_channels),
            Settings::File { channel, .. } => *channel,
            _ => false,
        }
    }
    pub(super) fn collect_string_channels(&self, out: &mut Vec<(String, String)>) {
        match &self.settings {
            Settings::Group { children, .. } => {
                for child in children {
                    child.collect_string_channels(out);
                }
            }
            Settings::File {
                path,
                channel: true,
                ..
            } => out.push((self.meta.name.clone(), path.replace('\\', "/"))),
            _ => {}
        }
    }
    pub(in crate::project) fn has_name(&self, name: &str) -> bool {
        self.meta.name == name
            || matches!(&self.settings, Settings::Group { children, .. }
                if children.iter().any(|child| child.has_name(name)))
    }

    /// Enabling a retained parameter must not implicitly change the interface on reload.
    pub(in crate::project) fn blocks_automation(&self, name: &str) -> bool {
        if let Settings::Group { children, .. } = &self.settings {
            return children.iter().any(|child| child.blocks_automation(name));
        }
        let key = binding_name(&self.meta.name);
        if key.is_empty() || self.meta.automate {
            return false;
        }
        match &self.settings {
            Settings::SliderBank(bank) => bank.controls(key).any(|c| c.name == name),
            Settings::XyController(xy) => xy.controls(key).iter().any(|c| c.name == name),
            Settings::Number { .. }
            | Settings::Dial { .. }
            | Settings::Check { .. }
            | Settings::Dropdown(_) => key == name,
            _ => false,
        }
    }

    pub(super) fn sync(&mut self, parameters: &mut Vec<Parameter>, prefix: &str) {
        // Electron indexes the last parameter by name when syncing.
        let mut existing: HashMap<_, _> = parameters
            .iter()
            .map(|p| (p.name.clone(), p.automation.enabled))
            .collect();
        self.sync_tree(parameters, prefix, &mut existing);
    }

    fn sync_tree(
        &mut self,
        parameters: &mut Vec<Parameter>,
        prefix: &str,
        existing: &mut HashMap<String, bool>,
    ) {
        if let Settings::Group { children, .. } = &mut self.settings {
            for c in children {
                c.sync_tree(parameters, prefix, existing);
            }
            return;
        }
        // TypeScript trims parameter specs only. XML and compilation use the authored key.
        let key = binding_name(&self.meta.name);
        if key.is_empty() {
            return;
        }
        let (min, max, value, resolution) = match &self.settings {
            Settings::SliderBank(bank) => {
                sync_multi(
                    bank.controls(key),
                    parameters,
                    existing,
                    prefix,
                    &mut self.meta.automate,
                );
                return;
            }
            Settings::XyController(xy) => {
                sync_multi(
                    xy.controls(key),
                    parameters,
                    existing,
                    prefix,
                    &mut self.meta.automate,
                );
                return;
            }
            Settings::Number { min, max, value } => (*min, *max, *value, Resolution::default()),
            Settings::Dial {
                min,
                max,
                value,
                style,
                ..
            } => (
                *min,
                *max,
                *value,
                match style {
                    Dial::Slider { resolution, .. } => resolution.clone(),
                    _ => Resolution::default(),
                },
            ),
            Settings::Check { selected, .. } => {
                (0., 1., f64::from(*selected), Resolution::default())
            }
            Settings::Dropdown(d) => (
                0.,
                d.items.len().saturating_sub(1) as f64,
                d.selected as f64,
                Resolution::unit(),
            ),
            _ => return,
        };
        if let Some(enabled) = existing.get(key) {
            self.meta.automate |= *enabled;
        } else if self.meta.automate {
            existing.insert(key.to_owned(), false);
            parameters.push(Parameter::from_control(
                format!("{prefix}-parameter-{}", parameters.len()),
                key.to_owned(),
                min,
                max,
                value,
                resolution,
            ));
        }
    }
    pub(super) fn substitute(
        &self,
        text: &mut String,
        parameters: &[Parameter],
        base: usize,
        string_base: usize,
    ) {
        if text.contains('<') {
            apply_replacements(
                text,
                self.control_replacements(parameters, base, string_base),
            );
        }
    }

    pub(in crate::project) fn control_replacements(
        &self,
        parameters: &[Parameter],
        base: usize,
        string_base: usize,
    ) -> Vec<(String, String)> {
        // Compilation references the first match, even in older projects
        // with multiple parameters sharing a name.
        let mut bindings = HashMap::new();
        for (i, p) in parameters.iter().enumerate() {
            bindings.entry(p.name.as_str()).or_insert(base + i);
        }
        self.replacements_with(
            &|key| bindings.get(key).map(|i| format!("gk_blue_auto{i}")),
            Some(string_base),
        )
    }

    pub(in crate::project) fn substitute_with(
        &self,
        text: &mut String,
        binding: &impl Fn(&str) -> Option<String>,
    ) {
        if text.contains('<') {
            apply_replacements(text, self.replacements_with(binding, None));
        }
    }

    fn replacements_with(
        &self,
        binding: &impl Fn(&str) -> Option<String>,
        mut string_base: Option<usize>,
    ) -> Vec<(String, String)> {
        let mut replacements = Replacements::default();
        self.collect_replacements(&mut replacements, binding, string_base.as_mut());
        replacements.entries
    }

    pub(in crate::project) fn replacement_keys(&self) -> Vec<BsbReplacementKey> {
        let mut replacements = Replacements::default();
        self.collect_replacements(&mut replacements, &|_| None, Some(&mut 0));
        replacements
            .entries
            .into_iter()
            .zip(replacements.kinds)
            .map(|((key, _), widget_kind)| BsbReplacementKey { key, widget_kind })
            .collect()
    }

    fn widget_kind(&self) -> &'static str {
        match self.kind.strip_prefix(PREFIX).unwrap_or(&self.kind) {
            "Knob" => "Knob",
            "HSlider" => "HSlider",
            "VSlider" => "VSlider",
            "HSliderBank" => "HSliderBank",
            "VSliderBank" => "VSliderBank",
            "XYController" => "XYController",
            "CheckBox" => "CheckBox",
            "Dropdown" => "Dropdown",
            "TextField" => "TextField",
            "Value" => "ValueDisplay",
            "LineObject" => "LineObject",
            "FileSelector" => "FileSelector",
            "SubChannelDropdown" => "SubChannelDropdown",
            _ => "Widget",
        }
    }

    fn collect_replacements(
        &self,
        replacements: &mut Replacements,
        binding: &impl Fn(&str) -> Option<String>,
        mut next_string_channel: Option<&mut usize>,
    ) {
        let name = &self.meta.name;
        let kind = self.widget_kind();
        let replacement = match &self.settings {
            Settings::Group { children, .. } => {
                for c in children {
                    c.collect_replacements(
                        replacements,
                        binding,
                        next_string_channel.as_deref_mut(),
                    );
                }
                return;
            }
            Settings::SliderBank(bank) => {
                replacements.multi(bank.controls(name), binding, kind);
                return;
            }
            Settings::XyController(xy) => {
                replacements.multi(xy.controls(name), binding, kind);
                return;
            }
            Settings::Number { value, .. } | Settings::Dial { value, .. } => number(*value),
            Settings::Text(s, _) => s.clone(),
            Settings::Check { selected, .. } => u8::from(*selected).to_string(),
            Settings::Dropdown(d) => d.value(self.meta.automate),
            Settings::Lines(lines) => {
                lines.collect_replacements(replacements, name, kind);
                return;
            }
            Settings::File { path, channel, .. } => {
                if *channel && let Some(next) = next_string_channel {
                    let channel_name = format!("gS_blue_str{}", *next);
                    *next += 1;
                    if !name.is_empty() {
                        replacements.record(name.clone(), channel_name, kind);
                    }
                    return;
                }
                path.replace('\\', "/").replace('"', r#"\""#)
            }
            Settings::Channel(channel) => channel.clone(),
            Settings::Label(..) => return,
        };
        if !name.is_empty() {
            let value = if matches!(
                self.settings,
                Settings::File { .. } | Settings::Channel(..) | Settings::Text(..)
            ) {
                replacement
            } else {
                binding(name).unwrap_or(replacement)
            };
            replacements.record(name.clone(), value, kind);
        }
    }
    pub(super) fn write(&self, w: &mut Writer) {
        let versioned = matches!(
            self.settings,
            Settings::Dropdown(..)
                | Settings::Label(..)
                | Settings::Dial { .. }
                | Settings::XyController(..)
        );
        self.meta.start(w, &self.kind, versioned);
        match &self.settings {
            Settings::Group {
                title,
                show,
                width,
                height,
                colors,
                font,
                children,
            } => {
                self.meta.write_parameter_name(w);
                w.leaf("groupName", title);
                w.leaf("titleEnabled", show);
                w.leaf("width", width);
                w.leaf("height", height);
                for (name, value) in ["backgroundColor", "borderColor", "labelTextColor"]
                    .into_iter()
                    .zip(colors)
                {
                    w.leaf(name, value);
                }
                font.write(w);
                for c in children {
                    c.write(w);
                }
            }
            Settings::Dial {
                min,
                max,
                value,
                style,
                random,
                display,
            } => {
                w.leaf("automationAllowed", self.meta.automate);
                w.leaf("minimum", number(*min));
                w.leaf("maximum", number(*max));
                w.leaf("value", number(*value));
                if let Dial::Slider { resolution, .. } = style {
                    w.leaf("bdresolution", &resolution.text);
                }
                self.meta.write_parameter_name(w);
                if let Dial::Knob { width, .. } = style {
                    w.leaf("knobWidth", width);
                }
                w.leaf("randomizable", random);
                w.leaf("valueDisplayEnabled", display);
                match style {
                    Dial::Slider { axis, length, .. } => w.leaf(axis, length),
                    Dial::Knob {
                        label, show, font, ..
                    } => {
                        w.leaf("label", label);
                        w.leaf("labelEnabled", show);
                        font.write(w);
                    }
                }
            }
            Settings::SliderBank(bank) => bank.write(w, &self.meta),
            Settings::XyController(xy) => xy.write(w, &self.meta),
            Settings::Number { min, max, value } => {
                w.leaf("automationAllowed", self.meta.automate);
                w.leaf("minimum", number(*min));
                w.leaf("maximum", number(*max));
                w.leaf("defaultValue", number(*value));
                self.meta.write_parameter_name(w);
            }
            Settings::Check {
                label,
                selected,
                randomizable,
            } => {
                w.leaf("automationAllowed", self.meta.automate);
                self.meta.write_parameter_name(w);
                w.leaf("label", label);
                w.leaf("selected", selected);
                w.leaf("randomizable", randomizable);
            }
            Settings::Dropdown(d) => d.write(w, &self.meta),
            Settings::Channel(channel) => {
                self.meta.write_parameter_name(w);
                w.leaf("channelOutput", channel);
            }
            Settings::Lines(lines) => {
                self.meta.write_parameter_name(w);
                lines.write(w);
            }
            Settings::File {
                path,
                width,
                channel,
                ..
            } => {
                self.meta.write_parameter_name(w);
                w.leaf("fileName", path);
                w.leaf("textFieldWidth", width);
                w.leaf("stringChannelEnabled", channel);
            }
            Settings::Text(value, width) => {
                w.leaf("value", value);
                self.meta.write_parameter_name(w);
                w.leaf("textFieldWidth", width);
            }
            Settings::Label(label, font) => {
                self.meta.write_parameter_name(w);
                w.leaf("label", label);
                font.write(w);
            }
        }
        w.close("bsbObject");
    }
}

fn binding_name(name: &str) -> &str {
    name.trim_matches(crate::project::format::is_ecmascript_whitespace)
}

fn sync_multi<'a>(
    controls: impl IntoIterator<Item = Control<'a>>,
    parameters: &mut Vec<Parameter>,
    existing: &mut HashMap<String, bool>,
    prefix: &str,
    automate: &mut bool,
) {
    if !*automate && parameters.is_empty() {
        return;
    }
    let controls: Vec<_> = controls.into_iter().collect();
    *automate |= controls
        .iter()
        .any(|control| existing.get(&control.name) == Some(&true));
    if !*automate {
        return;
    }
    for control in controls {
        if !existing.contains_key(&control.name) {
            existing.insert(control.name.clone(), false);
            parameters.push(Parameter::from_control(
                format!("{prefix}-parameter-{}", parameters.len()),
                control.name,
                control.min,
                control.max,
                control.value,
                control.resolution.cloned().unwrap_or_default(),
            ));
        }
    }
}

fn apply_replacements(text: &mut String, replacements: Vec<(String, String)>) {
    for (key, value) in replacements {
        *text = text.replace(&format!("<{key}>"), &value);
    }
}

#[derive(Default)]
struct Replacements {
    entries: Vec<(String, String)>,
    kinds: Vec<&'static str>,
    positions: HashMap<String, usize>,
}

impl Replacements {
    fn record(&mut self, key: String, value: String, kind: &'static str) {
        // TypeScript's compilation unit keeps the final value at the key's
        // original insertion position.
        if let Some(&index) = self.positions.get(&key) {
            self.entries[index].1 = value;
            self.kinds[index] = kind;
        } else {
            self.positions.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
            self.kinds.push(kind);
        }
    }

    fn multi<'a>(
        &mut self,
        controls: impl IntoIterator<Item = Control<'a>>,
        binding: &impl Fn(&str) -> Option<String>,
        kind: &'static str,
    ) {
        for control in controls {
            let value = binding(&control.name).unwrap_or_else(|| blue_number(control.value));
            self.record(control.name, value, kind);
        }
    }
}
