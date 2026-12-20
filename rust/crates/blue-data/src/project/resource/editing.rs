//! Editable text and scalar fields of portable, detached library resources.
use super::{Payload, Resource, ResourceKind, ResourceOrigin, ResourceSource, Writer};
use crate::project::{
    EditError, OpcodeDefinition, ProjectOpcodeStyle,
    instrument::{BSB, GENERIC},
    xml::{MAX_NODES, valid_text},
};
use std::{collections::BTreeSet, ops::Range};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ResourceFieldKey {
    Name,
    Code,
    Comments,
    GlobalOrc,
    GlobalSco,
    AlwaysOnCode,
    UdoInputs,
    UdoOutputs,
    EffectInputs,
    EffectOutputs,
    EffectStyle,
}

impl ResourceFieldKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Code => "Code",
            Self::Comments => "Comments",
            Self::GlobalOrc => "Global Orc",
            Self::GlobalSco => "Global Sco",
            Self::AlwaysOnCode => "Always-On Code",
            Self::UdoInputs => "Inputs",
            Self::UdoOutputs => "Out Types",
            Self::EffectInputs => "In",
            Self::EffectOutputs => "Out",
            Self::EffectStyle => "Style",
        }
    }

    pub fn is_multiline(self) -> bool {
        matches!(
            self,
            Self::Code | Self::Comments | Self::GlobalOrc | Self::GlobalSco | Self::AlwaysOnCode
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResourceField {
    pub key: ResourceFieldKey,
    pub value: String,
}

struct EditableField {
    field: ResourceField,
    tag: &'static str,
}

impl EditableField {
    fn new(key: ResourceFieldKey, tag: &'static str, value: impl Into<String>) -> Self {
        Self {
            field: ResourceField {
                key,
                value: value.into(),
            },
            tag,
        }
    }
}

impl Resource {
    /// Project-independent authored fields, in display order.
    pub fn editor_fields(&self) -> Vec<ResourceField> {
        self.editable_fields()
            .into_iter()
            .map(|field| field.field)
            .collect()
    }

    /// Prepare a validated standalone replacement without changing this resource.
    /// Only fields offered by this exact resource can be edited.
    pub fn edited_xml(&self, edits: &[(ResourceFieldKey, String)]) -> Result<String, String> {
        let fields = self.editable_fields();
        let mut seen = BTreeSet::new();
        let mut changes = Vec::new();
        for (key, value) in edits {
            if !seen.insert(*key) {
                return Err(format!("{} was supplied more than once.", key.label()));
            }
            let field = fields
                .iter()
                .find(|field| field.field.key == *key)
                .ok_or_else(|| format!("{} is unavailable for this library item.", key.label()))?;
            if *value != field.field.value {
                let value = self.prepare_field_value(*key, value)?;
                if value != field.field.value {
                    changes.push((field.tag, value));
                }
            }
        }

        let mut xml = self.editor_xml();
        if changes.is_empty() {
            return Ok(xml);
        }

        // Only replace root leaves. Nested opcodes, presets, or widgets can
        // have identically named fields.
        for (range, replacement) in replacements(&xml, changes)? {
            xml.replace_range(range, &replacement);
        }
        let kind = match self.0 {
            Payload::Instrument(_) => ResourceKind::Instrument,
            Payload::Effect(_) => ResourceKind::Effect,
            Payload::Sound(_) => ResourceKind::SoundObject,
            Payload::Udo(_) => ResourceKind::Udo,
            Payload::Preset(_) => ResourceKind::Preset,
        };
        let source = ResourceSource {
            kind,
            origin: ResourceOrigin::Library,
            label: "library draft".into(),
            id_prefix: "library-draft".into(),
        };
        let candidate = Self::read(&xml, &source, &mut Vec::new())
            .map_err(|issue| format!("{} {}", issue.path, issue.message))?;
        if let Payload::Udo(opcode) = &candidate.0 {
            OpcodeDefinition::from(opcode.clone())
                .validate()
                .map_err(|error| error.to_string())?;
        }
        Ok(candidate.editor_xml())
    }

    fn prepare_field_value(&self, key: ResourceFieldKey, value: &str) -> Result<String, String> {
        if !valid_text(value) {
            return Err(format!(
                "{} contains a character forbidden in XML 1.0.",
                key.label()
            ));
        }
        match key {
            ResourceFieldKey::EffectInputs | ResourceFieldKey::EffectOutputs => value
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|count| *count <= 256)
                .map(|count| count.to_string())
                .ok_or_else(|| EditError::InvalidEffectPortCount.to_string()),
            ResourceFieldKey::EffectStyle => match value {
                "CLASSIC" | "MODERN" => Ok(value.into()),
                _ => Err("Expected CLASSIC or MODERN effect style.".into()),
            },
            ResourceFieldKey::Name if matches!(self.0, Payload::Udo(_)) => Ok(value.trim().into()),
            _ => Ok(value.into()),
        }
    }

    fn editor_xml(&self) -> String {
        // Use the detached effect transfer's lossless font serialization
        // for resources containing BSB interfaces.
        let mut writer = Writer::for_effect_transfer();
        match &self.0 {
            Payload::Instrument(instrument) => instrument.write(&mut writer),
            Payload::Effect(effect) => effect.write(&mut writer),
            _ => return self.save_xml(),
        }
        writer.finish()
    }

    fn editable_fields(&self) -> Vec<EditableField> {
        use EditableField as Field;
        use ResourceFieldKey::*;

        match &self.0 {
            Payload::Instrument(instrument) if matches!(instrument.kind, GENERIC | BSB) => {
                let mut fields = vec![
                    Field::new(Name, "name", &instrument.name),
                    Field::new(Code, "instrumentText", &instrument.text),
                    Field::new(Comments, "comment", &instrument.comment),
                    Field::new(GlobalOrc, "globalOrc", &instrument.global_orc),
                    Field::new(GlobalSco, "globalSco", &instrument.global_sco),
                ];
                if instrument.kind == BSB {
                    fields.push(Field::new(
                        AlwaysOnCode,
                        "alwaysOnInstrumentText",
                        &instrument.always_on,
                    ));
                }
                fields
            }
            Payload::Effect(effect) => vec![
                Field::new(Name, "name", &effect.name),
                Field::new(EffectInputs, "numIns", effect.inputs.to_string()),
                Field::new(EffectOutputs, "numOuts", effect.outputs.to_string()),
                Field::new(
                    EffectStyle,
                    "style",
                    if effect.modern { "MODERN" } else { "CLASSIC" },
                ),
                Field::new(Code, "code", &effect.code),
                Field::new(Comments, "comments", effect.comments()),
            ],
            Payload::Sound(sound) => {
                let preview = sound.preview();
                match preview.object_type.as_str() {
                    "blue.soundObject.GenericScore" => vec![
                        Field::new(Name, "name", preview.name),
                        Field::new(Code, "score", preview.code.unwrap_or_default()),
                    ],
                    "blue.soundObject.Comment" => vec![
                        Field::new(Name, "name", preview.name),
                        Field::new(
                            Comments,
                            "commentText",
                            preview.comments.unwrap_or_default(),
                        ),
                    ],
                    _ => Vec::new(),
                }
            }
            Payload::Udo(opcode) => {
                let definition = OpcodeDefinition::from(opcode.clone());
                let input_tag = match definition.style {
                    ProjectOpcodeStyle::Classic => "inTypes",
                    ProjectOpcodeStyle::Modern => "inputArguments",
                };
                vec![
                    Field::new(Name, "opcodeName", definition.name),
                    Field::new(UdoInputs, input_tag, definition.inputs),
                    Field::new(UdoOutputs, "outTypes", definition.out_types),
                    Field::new(Code, "codeBody", definition.code),
                    Field::new(Comments, "comments", definition.comments),
                ]
            }
            _ => Vec::new(),
        }
    }
}

fn replacements(
    xml: &str,
    changes: Vec<(&str, String)>,
) -> Result<Vec<(Range<usize>, String)>, String> {
    let document = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: MAX_NODES,
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())?;
    let root = document.root_element();
    let mut replacements = Vec::with_capacity(changes.len());
    for (tag, value) in changes {
        let mut leaf = Writer::default();
        leaf.leaf(tag, value);
        let mut replacement = leaf.finish();
        let range = if let Some(child) = root.children().find(|node| node.has_tag_name(tag)) {
            replacement.pop(); // The original line break is outside this element.
            child.range()
        } else {
            let close = xml[..root.range().end]
                .rfind("</")
                .ok_or_else(|| "Library resource has no closing element.".to_owned())?;
            replacement.insert_str(0, "  ");
            close..close
        };
        replacements.push((range, replacement));
    }
    replacements.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    Ok(replacements)
}
