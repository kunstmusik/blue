//! Revision-bound authoring for the project list. Keys and exact inverse
//! coordinates belong to the document, independently of the serialized UDOs.
use super::{
    Opcode, OpcodeList, conversion, editing::PREFIX, editing::present_text, names, outputs,
    references, signatures,
};
use crate::project::{
    BlueData, ChangeKind, EditError, ProjectDocument,
    editing::{
        identity::{MixerEntryLocation, NodeId},
        target_key,
    },
    mixer::Effect,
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
        self.labels().0
    }

    /// Remap an authored row ID or insertion anchor. Add without an
    /// anchor does not carry a target.
    pub fn map_target<E>(&mut self, map: impl FnOnce(&str) -> Result<String, E>) -> Result<(), E> {
        let target = match self {
            Self::Add {
                after: Some(after), ..
            } => after,
            Self::Add { after: None, .. } => return Ok(()),
            Self::Edit { id, .. }
            | Self::Convert { id, .. }
            | Self::Duplicate { id }
            | Self::Move { id, .. }
            | Self::Remove { id } => id,
        };
        *target = map(target)?;
        Ok(())
    }

    pub(in crate::project) fn instrument_label(&self) -> &'static str {
        self.labels().1
    }

    fn labels(&self) -> (&'static str, &'static str) {
        match self {
            Self::Add { .. } => ("Add Project UDO", "Add Instrument UDO"),
            Self::Edit {
                name: Some(_),
                inputs: None,
                out_types: None,
                code: None,
                comments: None,
                ..
            } => ("Rename Project UDO", "Rename Instrument UDO"),
            Self::Edit { .. } => ("Edit Project UDO", "Edit Instrument UDO"),
            Self::Convert { .. } => ("Convert Project UDO Style", "Convert Instrument UDO Style"),
            Self::Duplicate { .. } => ("Duplicate Project UDO", "Duplicate Instrument UDO"),
            Self::Move { .. } => ("Move Project UDO", "Move Instrument UDO"),
            Self::Remove { .. } => ("Remove Project UDO", "Remove Instrument UDO"),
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

pub(in crate::project) const INSTRUMENT_OPCODE_PREFIX: &str = "instrument-opcode:";
pub(in crate::project) const EFFECT_OPCODE_PREFIX: &str = "effect-opcode:";

#[derive(Clone, Debug)]
pub(in crate::project) enum ProjectOpcodeAction {
    Edit(ProjectOpcodeEdit),
    History(OpcodeListAction),
}

#[derive(Clone, Debug)]
pub(in crate::project) enum OpcodeListAction {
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

/// The same definition changes can be prepared for a different owner without
/// transferring its IDs or borrowing mutable authored state.
pub(in crate::project) enum OpcodeOwner<'a> {
    Project(&'a BlueData),
    Instrument {
        project: &'a BlueData,
        slot: usize,
    },
    Effect {
        project: &'a BlueData,
        effect: &'a Effect,
        initial: &'a Effect,
        location: MixerEntryLocation,
    },
}

impl OpcodeOwner<'_> {
    fn opcodes(&self) -> &OpcodeList {
        match self {
            Self::Project(project) => &project.opcodes,
            Self::Instrument { project, slot } => {
                &project.assignment.iter().as_slice()[*slot]
                    .instrument
                    .opcodes
            }
            Self::Effect { effect, .. } => &effect.opcodes,
        }
    }

    fn resolve(
        &self,
        document: &str,
        keys: &[NodeId],
        id: &str,
    ) -> Result<(NodeId, usize), EditError> {
        let (prefix, invalid, missing) = match self {
            Self::Project(_) => (
                PREFIX,
                EditError::InvalidProjectOpcodeTarget,
                EditError::MissingProjectOpcodeTarget,
            ),
            Self::Instrument { .. } => (
                INSTRUMENT_OPCODE_PREFIX,
                EditError::InvalidInstrumentOpcodeTarget,
                EditError::MissingInstrumentOpcodeTarget,
            ),
            Self::Effect { .. } => (
                EFFECT_OPCODE_PREFIX,
                EditError::InvalidEffectOpcodeTarget,
                EditError::MissingEffectOpcodeTarget,
            ),
        };
        let key = id
            .strip_prefix(prefix)
            .and_then(|id| target_key(document, id))
            .ok_or(invalid)?;
        let slot = keys.iter().position(|&id| id == key).ok_or(missing)?;
        Ok((key, slot))
    }

    fn guard(
        &self,
        slot: usize,
        replacement: Option<&Opcode>,
        renamed_to: Option<&str>,
    ) -> Result<(), EditError> {
        match self {
            Self::Project(project) => references::guard(project, slot, replacement, renamed_to),
            Self::Instrument {
                project,
                slot: owner,
            } => references::guard_instrument(project, *owner, slot, replacement, renamed_to),
            Self::Effect {
                effect, initial, ..
            } => references::guard_effect(effect, initial, slot, replacement, renamed_to),
        }
    }

    fn fresh_name(&self, base: &str) -> String {
        match self {
            Self::Project(project) => {
                let reserved: HashSet<_> = project
                    .opcodes
                    .0
                    .iter()
                    .map(|opcode| opcode.name.trim())
                    .collect();
                first_available(base, |name| !reserved.contains(name))
            }
            Self::Instrument { project, slot } => {
                let reserved = references::reserved_instrument_names(project, *slot, base);
                first_available(base, |name| !reserved.contains(name))
            }
            Self::Effect {
                project,
                effect,
                location,
                ..
            } => {
                let reserved = references::reserved_effect_names(project, effect, *location, base);
                first_available(base, |name| !reserved.contains(name))
            }
        }
    }

    fn guard_aliases(&self, prepare: impl FnOnce(&mut Vec<Opcode>)) -> Result<(), EditError> {
        if let Self::Instrument { project, slot } = self
            && project.assignment.iter().as_slice()[*slot].enabled
        {
            let mut candidate = self.opcodes().clone();
            prepare(&mut candidate.0);
            references::guard_instrument_aliases(project, *slot, &candidate)?;
        }
        Ok(())
    }

    pub(in crate::project) fn prepare(
        &self,
        document: &str,
        keys: &[NodeId],
        edit: &ProjectOpcodeEdit,
        allocate: impl FnOnce() -> Result<NodeId, EditError>,
    ) -> Result<Option<OpcodeListAction>, EditError> {
        let rows = &self.opcodes().0;
        let action = match edit {
            ProjectOpcodeEdit::Add { style, after } => {
                let slot = if let Some(id) = after {
                    self.resolve(document, keys, id)?.1 + 1
                } else {
                    rows.len()
                };
                let modern = *style == ProjectOpcodeStyle::Modern;
                let definition = Opcode {
                    modern,
                    name: self.fresh_name("newOpcode"),
                    inputs: if modern { "" } else { "0" }.into(),
                    outputs: outputs(modern, ""),
                    code: String::new(),
                    comments: String::new(),
                };
                self.guard_aliases(|rows| rows.insert(slot, definition.clone()))?;
                OpcodeListAction::Insert {
                    slot,
                    key: allocate()?,
                    definition,
                }
            }
            ProjectOpcodeEdit::Duplicate { id } => {
                let (_, slot) = self.resolve(document, keys, id)?;
                let mut definition = rows[slot].clone();
                let name = definition.name.trim();
                let base = if signatures::identifier(name) {
                    format!("{name}Copy")
                } else {
                    "newOpcodeCopy".into()
                };
                definition.name = self.fresh_name(&base);
                self.guard_aliases(|rows| rows.insert(slot + 1, definition.clone()))?;
                OpcodeListAction::Insert {
                    key: allocate()?,
                    slot: slot + 1,
                    definition,
                }
            }
            ProjectOpcodeEdit::Convert { id, style } => {
                let (key, slot) = self.resolve(document, keys, id)?;
                let current = &rows[slot];
                let modern = *style == ProjectOpcodeStyle::Modern;
                if current.modern == modern {
                    return Ok(None);
                }
                let definition = conversion::convert(current)?;
                self.guard_aliases(|rows| rows[slot] = definition.clone())?;
                OpcodeListAction::Replace { key, definition }
            }
            ProjectOpcodeEdit::Move { id, to } => {
                let (key, slot) = self.resolve(document, keys, id)?;
                if *to >= rows.len() {
                    return Err(EditError::InvalidProjectOpcodePosition);
                }
                if slot == *to {
                    return Ok(None);
                }
                references::guard_move(rows, slot, *to)?;
                if matches!(self, Self::Instrument { .. })
                    && rows[slot.min(*to)..=slot.max(*to)].iter().any(|crossed| {
                        crossed != &rows[slot] && crossed.name.trim() == rows[slot].name.trim()
                    })
                {
                    // Embedded alias application is name-based. Swapping
                    // same-name rows can retarget an otherwise valid caller.
                    self.guard(slot, Some(&rows[slot]), None)?;
                }
                self.guard_aliases(|rows| {
                    let definition = rows.remove(slot);
                    rows.insert(*to, definition);
                })?;
                OpcodeListAction::Move { key, to: *to }
            }
            ProjectOpcodeEdit::Remove { id } => {
                let (key, slot) = self.resolve(document, keys, id)?;
                self.guard(slot, None, None)?;
                self.guard_aliases(|rows| {
                    rows.remove(slot);
                })?;
                OpcodeListAction::Remove(key)
            }
            ProjectOpcodeEdit::Edit {
                id,
                name,
                inputs,
                out_types,
                code,
                comments,
            } => {
                let (key, slot) = self.resolve(document, keys, id)?;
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
                        if !signatures::opcode_name(value)
                            || (matches!(self, Self::Instrument { .. })
                                && names::is_generated_alias(value))
                        {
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
                if renamed
                    && matches!(self, Self::Effect { .. })
                    && rows.iter().enumerate().any(|(other, opcode)| {
                        other != slot && opcode.name.trim() == definition.name.trim()
                    })
                {
                    return Err(EditError::DuplicateEffectOpcodeName);
                }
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
                    self.guard(
                        slot,
                        Some(&definition),
                        renamed.then_some(definition.name.as_str()),
                    )?;
                }
                if renamed
                    || current.code != definition.code
                    || current.inputs != definition.inputs
                    || current.outputs != definition.outputs
                {
                    self.guard_aliases(|rows| rows[slot] = definition.clone())?;
                }
                OpcodeListAction::Replace { key, definition }
            }
        };
        Ok(Some(action))
    }
}

impl ProjectDocument {
    pub(in crate::project) fn swap_project_opcode_definition(
        &mut self,
        action: &mut ProjectOpcodeAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        if let ProjectOpcodeAction::Edit(edit) = action {
            let project = self.project().ok_or(EditError::NoProject)?;
            let index = &self.identities;
            let Some(prepared) = OpcodeOwner::Project(project).prepare(
                &self.document,
                index.project_opcodes(),
                edit,
                || index.allocate_opcode(),
            )?
            else {
                return Ok(None);
            };
            *action = ProjectOpcodeAction::History(prepared);
        }
        let ProjectOpcodeAction::History(prepared) = action else {
            unreachable!("public opcode edits are prepared above");
        };
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        prepared.swap(&mut project.opcodes, self.identities.project_opcodes_mut())?;
        Ok(Some(ChangeKind::ProjectOpcode))
    }
}

impl OpcodeListAction {
    pub(in crate::project) fn inserted_key(&self) -> Option<NodeId> {
        match self {
            Self::Insert { key, .. } => Some(*key),
            _ => None,
        }
    }

    /// Keep a removed spelling to detect uses introduced by later batch steps.
    pub(in crate::project) fn retired_name<'a>(
        &self,
        list: &'a OpcodeList,
        keys: &[NodeId],
    ) -> Option<&'a str> {
        let get = |key| {
            keys.iter()
                .position(|&id| id == key)
                .and_then(|slot| list.0.get(slot))
        };
        match self {
            Self::Remove(key) => get(*key).map(|before| before.name.trim()),
            Self::Replace { key, definition } => get(*key)
                .filter(|before| before.name != definition.name)
                .map(|before| before.name.trim()),
            _ => None,
        }
    }

    pub(in crate::project) fn swap(
        &mut self,
        list: &mut OpcodeList,
        keys: &mut Vec<NodeId>,
    ) -> Result<(), EditError> {
        let rows = &mut list.0;
        let slot_of = |key| {
            keys.iter()
                .position(|&id| id == key)
                .ok_or(EditError::HistoryStateMismatch)
        };
        let inverse = match self {
            Self::Insert {
                key,
                slot,
                definition,
            } => {
                keys.insert(*slot, *key);
                rows.insert(*slot, definition.clone());
                Self::Remove(*key)
            }
            Self::Remove(key) => {
                let slot = slot_of(*key)?;
                let key = keys.remove(slot);
                let definition = rows.remove(slot);
                Self::Insert {
                    key,
                    slot,
                    definition,
                }
            }
            Self::Move { key, to } => {
                let slot = slot_of(*key)?;
                let definition = rows.remove(slot);
                let key = keys.remove(slot);
                keys.insert(*to, key);
                rows.insert(*to, definition);
                Self::Move { key, to: slot }
            }
            Self::Replace { key, definition } => {
                let slot = slot_of(*key)?;
                mem::swap(&mut rows[slot], definition);
                return Ok(());
            }
        };
        *self = inverse;
        Ok(())
    }
}

fn first_available(base: &str, available: impl Fn(&str) -> bool) -> String {
    if available(base) {
        return base.into();
    }
    (2..)
        .map(|suffix| format!("{base}{suffix}"))
        .find(|name| available(name))
        .expect("a finite UDO list cannot occupy all names")
}
