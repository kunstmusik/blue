//! Scoped authoring of existing project definitions. Embedded lists remain with their owners.
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{identity::NodeId, target_key},
    operation::named,
    valid_text,
};
use serde::{Deserialize, Deserializer, Serialize};

use super::{OpcodeList, ProjectOpcodeStyle, outputs, render_source, signatures};

pub(super) const PREFIX: &str = "project-opcode:";

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOpcodeSnapshot {
    pub id: String,
    pub name: String,
    pub style: &'static str,
    pub out_types: String,
    /// In types for CLASSIC, input arguments for MODERN.
    pub inputs: String,
    pub code: String,
    pub comments: String,
}

impl ProjectOpcodeSnapshot {
    /// Canonical input and output types for comparing overloads across styles.
    /// Legacy and partially entered signatures can be displayed without inferring their types.
    pub fn normalized_callable_types(
        style: ProjectOpcodeStyle,
        inputs: &str,
        outputs: &str,
    ) -> Option<(String, String)> {
        fn format(types: signatures::Types) -> String {
            types
                .into_iter()
                .map(|(rate, array)| {
                    let mut kind = rate.to_string();
                    if array {
                        kind.push_str("[]");
                    }
                    kind
                })
                .collect::<Vec<_>>()
                .join(", ")
        }

        let modern = style == ProjectOpcodeStyle::Modern;
        Some((
            format(signatures::input_types(modern, inputs)?),
            format(signatures::output_types(modern, outputs)?),
        ))
    }

    /// The selected definition as an isolated Csound declaration.
    pub fn source(&self) -> String {
        let style = if self.style == "MODERN" {
            ProjectOpcodeStyle::Modern
        } else {
            ProjectOpcodeStyle::Classic
        };
        Self::format_source(&self.name, style, &self.out_types, &self.inputs, &self.code)
    }

    /// Formats a selected definition, including an unsubmitted draft.
    pub fn format_source(
        name: &str,
        style: ProjectOpcodeStyle,
        out_types: &str,
        inputs: &str,
        code: &str,
    ) -> String {
        let modern = style == ProjectOpcodeStyle::Modern;
        render_source(name, modern, &outputs(modern, out_types), inputs, code)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ProjectOpcodeState {
    pub document: String,
    pub revision: u32,
    pub opcodes: Vec<ProjectOpcodeSnapshot>,
}

#[derive(Retained, Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ProjectOpcodePatch {
    pub document: String,
    pub revision: u32,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<String>,
}

impl ProjectOpcodePatch {
    pub fn label(&self) -> &'static str {
        "Edit Project UDO"
    }
}

pub(super) fn present_text<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

impl<'de> Deserialize<'de> for ProjectOpcodePatch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            document: String,
            revision: u32,
            id: String,
            #[serde(default, deserialize_with = "present_text")]
            code: Option<String>,
            #[serde(default, deserialize_with = "present_text")]
            comments: Option<String>,
        }

        let Fields {
            document,
            revision,
            id,
            code,
            comments,
        } = named(d)?;
        if code.is_none() && comments.is_none() {
            return Err(serde::de::Error::custom(EditError::EmptyProjectOpcodePatch));
        }
        Ok(Self {
            document,
            revision,
            id,
            code,
            comments,
        })
    }
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct ProjectOpcodeText {
    pub code: Option<String>,
    pub comments: Option<String>,
}

impl ProjectDocument {
    pub fn project_opcode_state(&self) -> Option<ProjectOpcodeState> {
        let project = self.project()?;
        Some(self.opcode_state(&project.opcodes, self.identities.project_opcodes(), PREFIX))
    }

    pub(in crate::project) fn opcode_state(
        &self,
        list: &OpcodeList,
        keys: &[NodeId],
        prefix: &str,
    ) -> ProjectOpcodeState {
        let opcodes = keys
            .iter()
            .zip(&list.0)
            .map(|(&key, opcode)| ProjectOpcodeSnapshot {
                id: format!("{prefix}{}", self.target_id(key)),
                name: opcode.name.clone(),
                style: if opcode.modern { "MODERN" } else { "CLASSIC" },
                // Canonical XML and render source still use "void".
                out_types: if opcode.modern && opcode.outputs == "void" {
                    String::new()
                } else {
                    opcode.outputs.clone()
                },
                inputs: opcode.inputs.clone(),
                code: opcode.code.clone(),
                comments: opcode.comments.clone(),
            })
            .collect();
        ProjectOpcodeState {
            document: self.document.clone(),
            revision: self.revision,
            opcodes,
        }
    }

    pub(in crate::project) fn swap_project_opcode(
        &mut self,
        id: &str,
        text: &mut ProjectOpcodeText,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let key = id
            .strip_prefix(PREFIX)
            .and_then(|target| target_key(&self.document, target))
            .ok_or(EditError::InvalidProjectOpcodeTarget)?;
        let opcode = self
            .identities
            .project_opcode_slot(key)
            .and_then(|slot| project.opcodes.0.get_mut(slot))
            .ok_or(EditError::MissingProjectOpcodeTarget)?;
        if text.code.is_none() && text.comments.is_none() {
            return Err(EditError::EmptyProjectOpcodePatch);
        }
        if [&text.code, &text.comments]
            .into_iter()
            .flatten()
            .any(|value| !valid_text(value))
        {
            return Err(EditError::InvalidProjectText);
        }

        text.code = swap_changed(&mut opcode.code, text.code.take());
        text.comments = swap_changed(&mut opcode.comments, text.comments.take());
        Ok((text.code.is_some() || text.comments.is_some()).then_some(ChangeKind::ProjectOpcode))
    }
}

fn swap_changed(current: &mut String, replacement: Option<String>) -> Option<String> {
    replacement
        .filter(|value| value != current)
        .map(|value| std::mem::replace(current, value))
}
