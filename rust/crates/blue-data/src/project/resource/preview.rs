//! Read-only display data for a resource that passed its typed loader.
use super::{Payload, Preset, Resource};
use crate::project::{OpcodeDefinition, ProjectOpcodeStyle};
use serde::Serialize;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePreview {
    pub name: String,
    pub object_type: String,
    pub code: Option<String>,
    pub comments: Option<String>,
    pub fields: Vec<(String, String)>,
}

impl Resource {
    /// Inspect authored content from the accepted model without evaluating it.
    pub fn preview(&self) -> ResourcePreview {
        match &self.0 {
            Payload::Instrument(instrument) => {
                let has_code = instrument.blue_x7.is_none();
                ResourcePreview {
                    name: instrument.name.clone(),
                    object_type: instrument.kind.into(),
                    code: has_code.then(|| instrument.text.clone()),
                    comments: has_code.then(|| instrument.comment.clone()),
                    fields: vec![("Enabled".into(), instrument.enabled().to_string())],
                }
            }
            Payload::Effect(effect) => ResourcePreview {
                name: effect.name.clone(),
                object_type: "Effect".into(),
                code: Some(effect.code.clone()),
                comments: Some(effect.comments().to_owned()),
                fields: vec![
                    ("Style".into(), style(effect.modern).into()),
                    ("Inputs".into(), effect.inputs.to_string()),
                    ("Outputs".into(), effect.outputs.to_string()),
                ],
            },
            Payload::Sound(sound, _) => sound.preview(),
            Payload::Udo(opcode) => {
                let definition = OpcodeDefinition::from(opcode.clone());
                ResourcePreview {
                    name: definition.name,
                    object_type: "UDO".into(),
                    code: Some(definition.code),
                    comments: Some(definition.comments),
                    fields: vec![
                        (
                            "Style".into(),
                            style(definition.style == ProjectOpcodeStyle::Modern).into(),
                        ),
                        ("Inputs".into(), definition.inputs),
                        ("Outputs".into(), definition.out_types),
                    ],
                }
            }
            Payload::Preset(preset) => {
                let (name, object_type, label, count) = match preset {
                    Preset::Value { name, settings, .. } => {
                        (name, "Preset", "Settings", settings.len())
                    }
                    Preset::Group { name, children, .. } => {
                        (name, "Preset Group", "Entries", children.len())
                    }
                };
                ResourcePreview {
                    name: name.clone(),
                    object_type: object_type.into(),
                    code: None,
                    comments: None,
                    fields: vec![(label.into(), count.to_string())],
                }
            }
        }
    }
}

fn style(modern: bool) -> &'static str {
    if modern { "MODERN" } else { "CLASSIC" }
}
