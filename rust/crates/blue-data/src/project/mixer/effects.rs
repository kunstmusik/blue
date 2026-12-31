//! Effects and sends share a single ordered chain for each fader tap.
use super::{
    Automation, Control, Element, Issue, MASTER, Parameter, ParameterDefault, Result, Writer,
};
use crate::project::{bsb::Interface, opcode::OpcodeList, xml::number};

const SEND: ParameterDefault = ParameterDefault::pan("Send Amount", "level", 1.0);
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Send {
    pub target: String,
    pub level: f64,
    pub enabled: bool,
    pub id: String,
    pub(super) label: Box<str>,
    pub automation: Automation,
}
#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum Entry {
    Effect(Box<Effect>),
    Send(Box<Send>),
}
impl Entry {
    pub(super) fn read(node: &Element, early: bool, warnings: &mut Vec<Issue>) -> Result<Self> {
        if node.name == "effect" {
            return Ok(Self::Effect(Box::new(Effect::decode(node, warnings)?)));
        }
        node.shape(&[], &["sendChannel", "level", "enabled", "parameter"], &[])?;
        let mut target = node.string_or("sendChannel", MASTER)?;
        if target == "master" {
            target = MASTER.into();
        }
        let mut id = String::new();
        let mut label = Box::<str>::default();
        let mut automation = Automation::default();
        if let Some(p) = node.one("parameter") {
            if p.attr("name") != Some(SEND.name) {
                return Err(p.unsupported("send parameter name"));
            }
            label = p.attr("label").unwrap_or_default().into();
            automation = Send::parameter(&label).read_mixer(p, node, early, warnings)?;
            if let Some(value) = p.attr("uniqueId") {
                if value.trim().is_empty() {
                    return Err(p.unsupported("empty send identity"));
                }
                id = value.into();
            }
        }
        let level = node
            .one("level")
            .map(Element::number)
            .transpose()?
            .unwrap_or(1.0);
        if !automation.enabled {
            automation.fixed = level;
        }
        Ok(Self::Send(Box::new(Send {
            target,
            level,
            enabled: node.bool_or("enabled", true)?,
            id,
            label,
            automation,
        })))
    }
    pub(super) fn write(&self, w: &mut Writer) {
        match self {
            Self::Effect(effect) => effect.write(w),
            Self::Send(send) => send.write(w),
        }
    }
}

impl Send {
    fn parameter(label: &str) -> ParameterDefault<'_> {
        ParameterDefault { label, ..SEND }
    }

    pub(super) fn control(&self) -> Control<'_> {
        Self::parameter(&self.label).control(&self.id, &self.automation, Some(self.level))
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open("send", &[]);
        w.leaf("sendChannel", &self.target);
        w.leaf("level", number(self.level));
        w.leaf("enabled", self.enabled);
        Self::parameter(&self.label).write(w, &self.id, &self.automation);
        w.close("send");
    }
}
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Effect {
    pub parameters: Vec<Parameter>,
    pub name: String,
    pub enabled: bool,
    pub code: String,
    pub modern: bool,
    pub inputs: i64,
    pub outputs: i64,
    pub opcodes: OpcodeList,
    pub(super) comments: String,
    pub interface: Interface,
}
impl Effect {
    pub(in crate::project) fn comments(&self) -> &str {
        &self.comments
    }

    pub(super) fn new_project_effect() -> Self {
        Self {
            parameters: vec![],
            name: "New Effect".into(),
            enabled: true,
            code: String::new(),
            modern: true,
            inputs: 2,
            outputs: 2,
            opcodes: OpcodeList::default(),
            comments: String::new(),
            interface: Interface::read(None, &mut vec![]).expect("the default interface is valid"),
        }
    }

    pub(in crate::project) fn read(
        node: &Element,
        warnings: &mut Vec<Issue>,
        prefix: &str,
    ) -> Result<Self> {
        let mut effect = Self::decode(node, warnings)?;
        let mut ids = std::collections::BTreeSet::new();
        for (i, p) in effect.parameters.iter_mut().enumerate() {
            if p.id.is_empty() {
                if prefix.trim().is_empty() || !super::valid_text(prefix) {
                    return Err(node.unsupported("missing effect parameter ID prefix"));
                }
                p.id = format!("{prefix}-{i}");
            }
            if !ids.insert(&p.id) {
                return Err(node.unsupported("duplicate effect parameter ID"));
            }
        }
        Ok(effect)
    }
    // Embedded effect identities share the enclosing mixer's allocation pass.
    fn decode(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        node.shape(
            &[],
            &[
                "style",
                "name",
                "enabled",
                "numIns",
                "numOuts",
                "code",
                "comments",
                "opcodeList",
                "graphicInterface",
                "parameterList",
                "bsbParameterList",
            ],
            &[],
        )?;
        let modern = match node.string_or("style", "CLASSIC")?.trim() {
            "CLASSIC" => false,
            "MODERN" => true,
            _ => return Err(node.unsupported("effect style")),
        };
        let count = |key| {
            node.one(key)
                .map(|n| n.integer(0, i32::MAX.into()))
                .transpose()
                .map(|n| n.unwrap_or(2))
        };
        let mut parameters = Vec::new();
        let mut lists = node
            .children
            .iter()
            .filter(|child| matches!(child.name.as_str(), "parameterList" | "bsbParameterList"));
        if let Some(list) = lists.next() {
            // Match the first authored representation in Electron's diagnostic.
            // Duplicate spellings were already rejected by the shape check.
            if lists.next().is_some() {
                return Err(list.issue(
                    "conflict",
                    None,
                    None,
                    "Competing parameter list representations.",
                    "Keep one supported parameter list.",
                ));
            }
            list.shape(&[], &["parameter"], &["parameter"])?;
            for item in list.many("parameter") {
                parameters.push(Parameter::read(item, "")?);
            }
        }
        let interface = Interface::read(node.one("graphicInterface"), warnings)?;
        Ok(Self {
            interface,
            parameters,
            name: node.string_or("name", "New Effect")?,
            enabled: node.bool_or("enabled", true)?,
            code: node.string_or("code", "")?,
            modern,
            inputs: count("numIns")?,
            outputs: count("numOuts")?,
            opcodes: OpcodeList::read(node.one("opcodeList"), warnings)?,
            comments: node.string_or("comments", "")?,
        })
    }
    pub(in crate::project) fn write(&self, w: &mut Writer) {
        w.open("effect", &[]);
        w.leaf("style", if self.modern { "MODERN" } else { "CLASSIC" });
        w.leaf("name", &self.name);
        w.leaf("enabled", self.enabled);
        w.leaf("numIns", self.inputs);
        w.leaf("numOuts", self.outputs);
        if !self.code.is_empty() {
            w.leaf("code", &self.code);
        }
        w.leaf("comments", &self.comments);
        self.opcodes.write(w);
        self.interface.write(w);
        if self.parameters.is_empty() {
            w.empty("parameterList", &[]);
        } else {
            w.open("parameterList", &[]);
            for p in &self.parameters {
                p.write(w);
            }
            w.close("parameterList");
        }
        w.close("effect");
    }
}
