mod label;
use super::{Element, Result, Writer};
use crate::project::mixer::{Parameter, Resolution};
use crate::project::xml::{double, number};
use std::collections::HashSet;

const PREFIX: &str = "blue.orchestra.blueSynthBuilder.BSB";

#[derive(Clone, Debug)]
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
        w.leaf("size", double(self.size.round()));
        w.leaf("style", self.style);
        w.close("font");
    }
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

#[derive(Clone, Debug)]
pub(super) struct Widget {
    automate: bool,
    kind: String,
    id: Option<String>,
    name: String,
    x: i64,
    y: i64,
    comment: String,
    settings: Settings,
}

#[derive(Clone, Debug)]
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

#[derive(Clone, Debug)]
enum Dial {
    Knob {
        width: i64,
        label: String,
        show: bool,
        font: Font,
    },
    Slider {
        axis: &'static str,
        length: i64,
        resolution: Resolution,
    },
}

impl Widget {
    pub(super) fn root(node: &Element) -> Result<Self> {
        let mut ids = HashSet::new();
        let mut root = Self::read_root(node, &mut ids)?;
        // Java's basic widget writer omitted IDs. Reserve all authored IDs
        // first, including later siblings. The interface root is not a control.
        root.assign_child_ids(&mut ids, &mut 0);
        Ok(root)
    }

    fn assign_child_ids(&mut self, ids: &mut HashSet<String>, next: &mut usize) {
        if let Settings::Group { children, .. } = &mut self.settings {
            for child in children {
                if child.id.is_none() {
                    loop {
                        let candidate = format!("bsb-{next}");
                        *next += 1;
                        if ids.insert(candidate.clone()) {
                            child.id = Some(candidate);
                            break;
                        }
                    }
                }
                child.assign_child_ids(ids, next);
            }
        }
    }

    fn read_root(node: &Element, ids: &mut HashSet<String>) -> Result<Self> {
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
            return Self::read(root, ids, true);
        }
        let root = Element::container("bsbObject", node.path.clone());
        let mut out = Self::read(&root, ids, true)?;
        if let Settings::Group { children, .. } = &mut out.settings {
            for n in node.many("bsbObject") {
                children.push(Self::read(n, ids, false)?)
            }
        }
        Ok(out)
    }
    fn read(n: &Element, ids: &mut HashSet<String>, root: bool) -> Result<Self> {
        let kind = n
            .attr("type")
            .unwrap_or("blue.orchestra.blueSynthBuilder.BSBGroup");
        if !root && n.attr("type").is_none() {
            return Err(n.unsupported("missing widget type"));
        }
        let Some(tag) = kind.strip_prefix(PREFIX) else {
            return Err(n.unsupported("widget type"));
        };
        let id = n.attr("uniqueId").map(str::to_owned);
        if let Some(id) = &id {
            if id.trim().is_empty() {
                return Err(n.unsupported("empty widget identity"));
            }
            if !ids.insert(id.clone()) {
                return Err(n.unsupported("duplicate widget identity"));
            }
        }
        let mut fields = vec!["objectName", "x", "y", "comment"];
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
        n.shape(&["type", "uniqueId", "version"], &fields, &["bsbObject"])?;
        if n.attr("version").is_some_and(|v| {
            !matches!(v, "1" | "2") || !matches!(tag, "Label" | "HSlider" | "VSlider" | "Knob")
        }) {
            return Err(n.unsupported("widget version"));
        }
        let automate = n.bool_or("automationAllowed", false)?;
        let settings = match tag {
            "Group" => Settings::Group {
                title: n.string_or("groupName", "Group")?,
                show: n.bool_or("titleEnabled", true)?,
                width: integer(n, "width", 20)?,
                height: integer(n, "height", 20)?,
                colors: [
                    color(n, "backgroundColor", "0x00000033")?,
                    color(n, "borderColor", "0x000000ff")?,
                    color(n, "labelTextColor", "0xffffffff")?,
                ],
                font: Font::read(n)?,
                children: n
                    .many("bsbObject")
                    .map(|c| Self::read(c, ids, false))
                    .collect::<Result<Vec<_>>>()?,
            },
            "Label" => label::read(n)?,
            "TextField" => Settings::Text(
                n.string_or("value", "")?,
                integer(n, "textFieldWidth", 100)?,
            ),
            "Value" => Settings::Number {
                min: scalar(n, "minimum", 0.)?,
                max: scalar(n, "maximum", 1.)?,
                value: scalar(n, "defaultValue", 0.)?,
            },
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
                        width: integer(n, "knobWidth", 60)?,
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
                    value = if value <= min {
                        min
                    } else if value >= max {
                        max
                    } else {
                        min + resolution.quantize(value - min, false)
                    };
                    Dial::Slider {
                        axis,
                        length: integer(n, axis, 150)?,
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
            "CheckBox" => Settings::Check {
                label: n.string_or("label", "label")?,
                selected: n.bool_or("selected", false)?,
                randomizable: n.bool_or("randomizable", true)?,
            },
            _ => unreachable!(),
        };
        Ok(Self {
            automate,
            kind: kind.to_owned(),
            id,
            name: n.string_or("objectName", "")?,
            x: integer(n, "x", 0)?,
            y: integer(n, "y", 0)?,
            comment: n.string_or("comment", "")?,
            settings,
        })
    }
    pub(super) fn sync(&mut self, parameters: &mut Vec<Parameter>, prefix: &str) {
        if let Settings::Group { children, .. } = &mut self.settings {
            for c in children {
                c.sync(parameters, prefix);
            }
            return;
        }
        if self.name.is_empty() {
            return;
        }
        let (min, max, value, resolution) = match &self.settings {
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
            _ => return,
        };
        if let Some(p) = parameters.iter().find(|p| p.name == self.name) {
            self.automate |= p.automation.enabled;
        } else if self.automate {
            parameters.push(Parameter::from_control(
                format!("{prefix}-parameter-{}", parameters.len()),
                self.name.clone(),
                min,
                max,
                value,
                resolution,
            ));
        }
    }
    pub(super) fn substitute(&self, text: &mut String, parameters: &[Parameter], base: usize) {
        let replacement = match &self.settings {
            Settings::Group { children, .. } => {
                for c in children {
                    c.substitute(text, parameters, base);
                }
                return;
            }
            Settings::Number { value, .. } | Settings::Dial { value, .. } => number(*value),
            Settings::Text(s, _) => s.clone(),
            Settings::Check { selected, .. } => u8::from(*selected).to_string(),
            Settings::Label(..) => return,
        };
        let replacement = parameters
            .iter()
            .position(|p| p.name == self.name)
            .map_or(replacement, |i| format!("gk_blue_auto{}", base + i));
        if !self.name.is_empty() {
            *text = text.replace(&format!("<{}>", self.name), &replacement);
        }
    }
    pub(super) fn write(&self, w: &mut Writer) {
        let mut attrs = vec![("type", self.kind.as_str())];
        if matches!(self.settings, Settings::Label(..) | Settings::Dial { .. }) {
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
                w.leaf("automationAllowed", self.automate);
                w.leaf("minimum", number(*min));
                w.leaf("maximum", number(*max));
                w.leaf("value", number(*value));
                match style {
                    Dial::Slider { resolution, .. } => w.leaf("bdresolution", &resolution.text),
                    Dial::Knob { width, .. } => w.leaf("knobWidth", width),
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
            Settings::Number { min, max, value } => {
                w.leaf("automationAllowed", self.automate);
                w.leaf("minimum", number(*min));
                w.leaf("maximum", number(*max));
                w.leaf("defaultValue", number(*value));
            }
            Settings::Check {
                label,
                selected,
                randomizable,
            } => {
                w.leaf("automationAllowed", self.automate);
                w.leaf("label", label);
                w.leaf("selected", selected);
                w.leaf("randomizable", randomizable);
            }
            Settings::Text(value, width) => {
                w.leaf("value", value);
                w.leaf("textFieldWidth", width);
            }
            Settings::Label(label, font) => {
                w.leaf("label", label);
                font.write(w);
            }
        }
        w.close("bsbObject");
    }
}
