//! Revision-bound authoring for the project list. Keys and exact inverse
//! coordinates belong to the document, independently of the serialized UDOs.
use super::{
    Opcode, conversion, editing::PREFIX, editing::present_text, outputs, references, signatures,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{identity::NodeId, target_key},
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, mem};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE", try_from = "String")]
pub enum ProjectOpcodeStyle {
    Classic,
    #[default]
    Modern,
}

impl TryFrom<String> for ProjectOpcodeStyle {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "CLASSIC" => Ok(Self::Classic),
            "MODERN" => Ok(Self::Modern),
            _ => Err("Expected CLASSIC or MODERN project UDO style"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProjectOpcodeEdit {
    Add {
        #[serde(default)]
        style: ProjectOpcodeStyle,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        after: Option<String>,
    },
    Edit {
        id: String,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        name: Option<String>,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        inputs: Option<String>,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        out_types: Option<String>,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        code: Option<String>,
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        comments: Option<String>,
    },
    Convert {
        id: String,
        style: ProjectOpcodeStyle,
    },
    Duplicate {
        id: String,
    },
    Move {
        id: String,
        /// Zero-based final slot in the authored list.
        to: usize,
    },
    Remove {
        id: String,
    },
}

impl ProjectOpcodeEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Add { .. } => "Add Project UDO",
            Self::Edit {
                name: Some(_),
                inputs: None,
                out_types: None,
                code: None,
                comments: None,
                ..
            } => "Rename Project UDO",
            Self::Edit { .. } => "Edit Project UDO",
            Self::Convert { .. } => "Convert Project UDO Style",
            Self::Duplicate { .. } => "Duplicate Project UDO",
            Self::Move { .. } => "Move Project UDO",
            Self::Remove { .. } => "Remove Project UDO",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ProjectOpcodeDefinitionPatch {
    pub document: String,
    pub revision: u32,
    pub edit: ProjectOpcodeEdit,
}

named_patch! { ProjectOpcodeDefinitionPatch {
    #[serde(deserialize_with = "named")]
    edit: ProjectOpcodeEdit,
} }

impl ProjectOpcodeDefinitionPatch {
    pub fn label(&self) -> &'static str {
        self.edit.label()
    }
}

#[derive(Clone, Debug)]
pub(in crate::project) enum ProjectOpcodeAction {
    Edit(ProjectOpcodeEdit),
    Insert {
        key: NodeId,
        slot: usize,
        definition: Opcode,
    },
    Remove(NodeId),
    Move {
        key: NodeId,
        to: usize,
    },
    Replace {
        key: NodeId,
        definition: Opcode,
    },
}

impl ProjectDocument {
    fn opcode_key(&self, id: &str) -> Result<NodeId, EditError> {
        id.strip_prefix(PREFIX)
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidProjectOpcodeTarget)
    }

    fn opcode_slot(&self, key: NodeId) -> Result<usize, EditError> {
        self.identities
            .project_opcode_slot(key)
            .ok_or(EditError::MissingProjectOpcodeTarget)
    }

    fn opcode_key_and_slot(&self, id: &str) -> Result<(NodeId, usize), EditError> {
        let key = self.opcode_key(id)?;
        Ok((key, self.opcode_slot(key)?))
    }

    fn prepare_project_opcode(
        &self,
        edit: &ProjectOpcodeEdit,
    ) -> Result<Option<ProjectOpcodeAction>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let rows = &project.opcodes.0;
        let action = match edit {
            ProjectOpcodeEdit::Add { style, after } => {
                let slot = if let Some(id) = after {
                    self.opcode_key_and_slot(id)?.1 + 1
                } else {
                    rows.len()
                };
                let modern = *style == ProjectOpcodeStyle::Modern;
                ProjectOpcodeAction::Insert {
                    slot,
                    key: self.identities.allocate_project_opcode()?,
                    definition: Opcode {
                        modern,
                        name: unique_name(rows, "newOpcode"),
                        inputs: if modern { "" } else { "0" }.into(),
                        outputs: outputs(modern, ""),
                        code: String::new(),
                        comments: String::new(),
                    },
                }
            }
            ProjectOpcodeEdit::Duplicate { id } => {
                let (_, slot) = self.opcode_key_and_slot(id)?;
                let mut definition = rows[slot].clone();
                let name = definition.name.trim();
                let base = if signatures::identifier(name) {
                    format!("{name}Copy")
                } else {
                    "newOpcodeCopy".into()
                };
                definition.name = unique_name(rows, &base);
                ProjectOpcodeAction::Insert {
                    key: self.identities.allocate_project_opcode()?,
                    slot: slot + 1,
                    definition,
                }
            }
            ProjectOpcodeEdit::Convert { id, style } => {
                let (key, slot) = self.opcode_key_and_slot(id)?;
                let current = &rows[slot];
                let modern = *style == ProjectOpcodeStyle::Modern;
                if current.modern == modern {
                    return Ok(None);
                }
                let definition = conversion::convert(current)?;
                ProjectOpcodeAction::Replace { key, definition }
            }
            ProjectOpcodeEdit::Move { id, to } => {
                let (key, slot) = self.opcode_key_and_slot(id)?;
                if *to >= rows.len() {
                    return Err(EditError::InvalidProjectOpcodePosition);
                }
                if slot == *to {
                    return Ok(None);
                }
                references::guard_move(rows, slot, *to)?;
                ProjectOpcodeAction::Move { key, to: *to }
            }
            ProjectOpcodeEdit::Remove { id } => {
                let (key, slot) = self.opcode_key_and_slot(id)?;
                references::guard(project, slot, None, None)?;
                ProjectOpcodeAction::Remove(key)
            }
            ProjectOpcodeEdit::Edit {
                id,
                name,
                inputs,
                out_types,
                code,
                comments,
            } => {
                let (key, slot) = self.opcode_key_and_slot(id)?;
                let fields = [name, inputs, out_types, code, comments];
                if fields.iter().all(|field| field.is_none()) {
                    return Err(EditError::EmptyProjectOpcodeDefinitionEdit);
                }
                if fields.into_iter().flatten().any(|text| !valid_text(text)) {
                    return Err(EditError::InvalidProjectText);
                }
                let current = &rows[slot];
                let mut definition = current.clone();
                if let Some(value) = name {
                    let value = value.trim();
                    if value != current.name.trim() {
                        if !signatures::opcode_name(value) {
                            return Err(EditError::InvalidProjectOpcodeName);
                        }
                        definition.name = value.into();
                    }
                }
                if let Some(value) = inputs
                    && value != &current.inputs
                {
                    definition.inputs = signatures::prepare_inputs(current.modern, value)
                        .ok_or(EditError::InvalidProjectOpcodeSignature)?;
                }
                if let Some(value) = out_types {
                    let value = outputs(current.modern, value);
                    if value != current.outputs
                        && signatures::output_types(current.modern, &value).is_none()
                    {
                        return Err(EditError::InvalidProjectOpcodeSignature);
                    }
                    definition.outputs = value;
                }
                if let Some(value) = code {
                    definition.code.clone_from(value);
                }
                if let Some(value) = comments {
                    definition.comments.clone_from(value);
                }
                if definition == *current {
                    return Ok(None);
                }
                let renamed = definition.name != current.name;
                let signature_changed = signatures::callable_changed(current, &definition);
                if (renamed || signature_changed)
                    && rows.iter().enumerate().any(|(other, opcode)| {
                        other != slot
                            && opcode.name.trim() == definition.name.trim()
                            && signatures::same_callable(opcode, &definition)
                    })
                {
                    return Err(EditError::DuplicateProjectOpcodeSignature);
                }
                if renamed || signature_changed || signatures::removed_default(current, &definition)
                {
                    references::guard(
                        project,
                        slot,
                        Some(&definition),
                        renamed.then_some(definition.name.as_str()),
                    )?;
                }
                ProjectOpcodeAction::Replace { key, definition }
            }
        };
        Ok(Some(action))
    }

    pub(in crate::project) fn swap_project_opcode_definition(
        &mut self,
        action: &mut ProjectOpcodeAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        if let ProjectOpcodeAction::Edit(edit) = action {
            let Some(prepared) = self.prepare_project_opcode(edit)? else {
                return Ok(None);
            };
            *action = prepared;
        }
        let inverse = match action {
            ProjectOpcodeAction::Insert {
                key,
                slot,
                definition,
            } => {
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                // Prepared inserts and history replay have the same validated slot.
                self.identities.insert_project_opcode(*slot, *key);
                project.opcodes.0.insert(*slot, definition.clone());
                ProjectOpcodeAction::Remove(*key)
            }
            ProjectOpcodeAction::Remove(key) => {
                let slot = self.opcode_slot(*key)?;
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                let key = self.identities.remove_project_opcode(slot);
                let definition = project.opcodes.0.remove(slot);
                ProjectOpcodeAction::Insert {
                    key,
                    slot,
                    definition,
                }
            }
            ProjectOpcodeAction::Move { key, to } => {
                let slot = self.opcode_slot(*key)?;
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                let definition = project.opcodes.0.remove(slot);
                let key = self.identities.remove_project_opcode(slot);
                self.identities.insert_project_opcode(*to, key);
                project.opcodes.0.insert(*to, definition);
                ProjectOpcodeAction::Move { key, to: slot }
            }
            ProjectOpcodeAction::Replace { key, definition } => {
                let slot = self.opcode_slot(*key)?;
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                mem::swap(&mut project.opcodes.0[slot], definition);
                return Ok(Some(ChangeKind::ProjectOpcode));
            }
            ProjectOpcodeAction::Edit(_) => unreachable!("public UDO edits are prepared above"),
        };
        *action = inverse;
        Ok(Some(ChangeKind::ProjectOpcode))
    }
}

fn unique_name(rows: &[Opcode], base: &str) -> String {
    let names: HashSet<_> = rows.iter().map(|row| row.name.trim()).collect();
    if !names.contains(base) {
        return base.into();
    }
    (2..)
        .map(|suffix| format!("{base}{suffix}"))
        .find(|name| !names.contains(name.as_str()))
        .expect("a finite UDO list cannot occupy all names")
}
