//! Revision-bound authoring for the project list. Keys and exact inverse
//! coordinates belong to the document, independently of the serialized UDOs.
use super::{
    Opcode, OpcodeDefinition, OpcodeList, conversion, editing::PREFIX, editing::present_text,
    names, outputs, references, signatures,
};
use crate::project::{
    BlueData, ChangeKind, EditError, ProjectDocument,
    editing::{
        identity::{MixerEntryLocation, NodeId, allocate_id},
        target_key,
    },
    instrument::GenericInstrument,
    mixer::Effect,
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    mem,
};

#[derive(Retained, Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Retained, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum ProjectOpcodeMoveDirection {
    Up,
    Down,
}

impl TryFrom<String> for ProjectOpcodeMoveDirection {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            _ => Err("Expected up or down for moving UDOs"),
        }
    }
}

#[derive(Retained, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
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
    Insert {
        #[serde(
            default,
            deserialize_with = "present_text",
            skip_serializing_if = "Option::is_none"
        )]
        after: Option<String>,
        definitions: Vec<OpcodeDefinition>,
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
    MoveMany {
        ids: Vec<String>,
        direction: ProjectOpcodeMoveDirection,
    },
    RemoveMany {
        ids: Vec<String>,
    },
}

impl ProjectOpcodeEdit {
    pub fn label(&self) -> &'static str {
        self.labels().0
    }

    /// Remap an authored row ID or insertion anchor. Add without an
    /// anchor does not carry a target.
    pub fn map_target<E>(
        &mut self,
        mut map: impl FnMut(&str) -> Result<String, E>,
    ) -> Result<(), E> {
        let target = match self {
            Self::Add {
                after: Some(after), ..
            }
            | Self::Insert {
                after: Some(after), ..
            } => after,
            Self::Add { after: None, .. } | Self::Insert { after: None, .. } => return Ok(()),
            Self::MoveMany { ids, .. } | Self::RemoveMany { ids } => {
                *ids = ids.iter().map(|id| map(id)).collect::<Result<_, _>>()?;
                return Ok(());
            }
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
            Self::Insert { .. } => ("Insert Project UDOs", "Insert Instrument UDOs"),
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
            Self::MoveMany { .. } => ("Move Project UDOs", "Move Instrument UDOs"),
            Self::RemoveMany { .. } => ("Remove Project UDOs", "Remove Instrument UDOs"),
        }
    }
}

#[derive(Retained, Clone, Debug, Eq, PartialEq, Serialize)]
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

pub(in crate::project) const MACHINE_OPCODE_PREFIX: &str = "machine-opcode:";

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ProjectOpcodeAction {
    Edit(ProjectOpcodeEdit),
    History(OpcodeListAction),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum OpcodeListAction {
    Insert {
        key: NodeId,
        slot: usize,
        definition: Opcode,
    },
    InsertMany {
        slot: usize,
        keys: Vec<NodeId>,
        definitions: Vec<Opcode>,
    },
    RemoveMany(Vec<NodeId>),
    RestoreMany(Vec<(usize, NodeId, Opcode)>),
    Reorder(Vec<NodeId>),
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
    Machine {
        project: &'a BlueData,
        instrument: &'a GenericInstrument,
    },
    /// An instrument outside the arrangement. `slot` is its position among
    /// the Track instruments.
    Track {
        project: &'a BlueData,
        instrument: &'a GenericInstrument,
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
    pub(in crate::project) fn opcodes(&self) -> &OpcodeList {
        match self {
            Self::Project(project) => &project.opcodes,
            Self::Instrument { project, slot } => {
                &project.assignment.iter().as_slice()[*slot]
                    .instrument
                    .opcodes
            }
            Self::Machine { instrument, .. } | Self::Track { instrument, .. } => {
                &instrument.opcodes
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
        let (key, missing) = self.resolve_key(document, id)?;
        let slot = keys.iter().position(|&id| id == key).ok_or(missing)?;
        Ok((key, slot))
    }

    fn resolve_key(&self, document: &str, id: &str) -> Result<(NodeId, EditError), EditError> {
        let (prefix, invalid, missing) = match self {
            Self::Project(_) => (
                PREFIX,
                EditError::InvalidProjectOpcodeTarget,
                EditError::MissingProjectOpcodeTarget,
            ),
            Self::Instrument { .. } | Self::Track { .. } => (
                INSTRUMENT_OPCODE_PREFIX,
                EditError::InvalidInstrumentOpcodeTarget,
                EditError::MissingInstrumentOpcodeTarget,
            ),
            Self::Machine { .. } => (
                MACHINE_OPCODE_PREFIX,
                EditError::InvalidMachineOpcodeTarget,
                EditError::MissingMachineOpcodeTarget,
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
        Ok((key, missing))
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
            Self::Machine {
                project,
                instrument,
            }
            | Self::Track {
                project,
                instrument,
                ..
            } => references::guard_machine(project, instrument, slot, replacement, renamed_to),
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
            Self::Machine {
                project,
                instrument,
            }
            | Self::Track {
                project,
                instrument,
                ..
            } => {
                let reserved = references::reserved_machine_names(project, instrument, base);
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
        match self {
            Self::Instrument { project, slot }
                if project.assignment.iter().as_slice()[*slot].enabled =>
            {
                let mut candidate = self.opcodes().clone();
                prepare(&mut candidate.0);
                references::guard_instrument_aliases(project, *slot, &candidate)
            }
            Self::Track {
                project,
                instrument,
                slot,
            } if instrument.enabled() => {
                let mut candidate = instrument.opcodes.clone();
                prepare(&mut candidate.0);
                references::guard_track_aliases(project, instrument, *slot, &candidate)
            }
            Self::Machine {
                project,
                instrument,
            } => {
                let mut candidate = instrument.opcodes.clone();
                prepare(&mut candidate.0);
                references::guard_machine_aliases(project, &instrument.opcodes, &candidate)
            }
            _ => Ok(()),
        }
    }

    fn group_slots(
        &self,
        document: &str,
        keys: &[NodeId],
        ids: &[String],
    ) -> Result<Vec<usize>, EditError> {
        if ids.is_empty() || ids.len() > keys.len() {
            return Err(EditError::InvalidProjectOpcodePosition);
        }
        let positions: HashMap<_, _> = keys
            .iter()
            .copied()
            .enumerate()
            .map(|(slot, key)| (key, slot))
            .collect();
        let mut slots = ids
            .iter()
            .map(|id| {
                let (key, missing) = self.resolve_key(document, id)?;
                positions.get(&key).copied().ok_or(missing)
            })
            .collect::<Result<Vec<_>, _>>()?;
        slots.sort_unstable();
        if slots.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(EditError::InvalidProjectOpcodePosition);
        }
        Ok(slots)
    }

    fn group_aliases(&self, candidate: &OpcodeList) -> Result<(), EditError> {
        match self {
            Self::Project(project) => references::guard_project_insert_aliases(project, candidate),
            Self::Instrument { project, slot }
                if project.assignment.iter().as_slice()[*slot].enabled =>
            {
                references::guard_instrument_aliases(project, *slot, candidate)
            }
            Self::Track {
                project,
                instrument,
                slot,
            } if instrument.enabled() => {
                references::guard_track_aliases(project, instrument, *slot, candidate)
            }
            Self::Machine {
                project,
                instrument,
            } => references::guard_machine_aliases(project, &instrument.opcodes, candidate),
            _ => Ok(()),
        }
    }

    fn prepare_group_move(
        &self,
        keys: &[NodeId],
        mut slots: Vec<usize>,
        direction: ProjectOpcodeMoveDirection,
    ) -> Result<Option<OpcodeListAction>, EditError> {
        use ProjectOpcodeMoveDirection::{Down, Up};
        if (direction == Up && slots[0] == 0)
            || (direction == Down && slots.last() == Some(&(keys.len() - 1)))
        {
            return Ok(None);
        }
        if direction == Down {
            slots.reverse();
        }
        let rows = &self.opcodes().0;
        let mut order: Vec<_> = (0..rows.len()).collect();
        for slot in slots {
            let left = if direction == Up { slot - 1 } else { slot };
            let right = left + 1;
            let before = order[left];
            let after = order[right];
            references::guard_order_inversion(&rows[before], &rows[after])?;
            if matches!(
                self,
                Self::Instrument { .. } | Self::Machine { .. } | Self::Track { .. }
            ) && rows[before].name.trim() == rows[after].name.trim()
            {
                self.guard(before, Some(&rows[before]), None)?;
            }
            order.swap(left, right);
        }
        let candidate = OpcodeList(order.iter().map(|&index| rows[index].clone()).collect());
        self.group_aliases(&candidate)?;
        Ok(Some(OpcodeListAction::Reorder(
            order.into_iter().map(|index| keys[index]).collect(),
        )))
    }

    fn guard_insert_name(&self, name: &str) -> Result<(), EditError> {
        match self {
            Self::Project(project) => references::guard_project_insert(project, name),
            Self::Instrument { project, slot } => {
                references::guard_instrument_insert(project, *slot, name)
            }
            Self::Machine {
                project,
                instrument,
            }
            | Self::Track {
                project,
                instrument,
                ..
            } => references::guard_machine_insert(project, instrument, name),
            Self::Effect { initial, .. } => references::guard_effect_insert(initial, name),
        }
    }

    fn name_conflict<'a>(
        &self,
        definition: &Opcode,
        others: impl Iterator<Item = &'a Opcode>,
    ) -> Option<EditError> {
        let name = definition.name.trim();
        for other in others {
            if other.name.trim() == name {
                if matches!(self, Self::Effect { .. }) {
                    return Some(EditError::DuplicateEffectOpcodeName);
                }
                if matches!(self, Self::Machine { .. }) {
                    return Some(EditError::DuplicateMachineOpcodeName);
                }
                if signatures::same_callable(other, definition) {
                    return Some(EditError::DuplicateProjectOpcodeSignature);
                }
            }
        }
        None
    }

    pub(in crate::project) fn prepare_copy(
        &self,
        definition: &OpcodeDefinition,
    ) -> Result<OpcodeDefinition, EditError> {
        definition.validate()?;
        let mut copy = definition.clone();
        let name = definition.name.trim();
        if self
            .name_conflict(&definition.authored_opcode(), self.opcodes().0.iter())
            .is_some()
            || self.guard_insert_name(name).is_err()
            || (!matches!(self, Self::Project(_)) && names::is_generated_alias(name))
        {
            let base = format!("{name}Copy");
            copy.name = first_available(&base, |name| {
                self.opcodes()
                    .0
                    .iter()
                    .all(|other| other.name.trim() != name)
                    && self.guard_insert_name(name).is_ok()
            });
        }
        Ok(copy)
    }

    pub(in crate::project) fn prepare(
        &self,
        document: &str,
        keys: &[NodeId],
        edit: &ProjectOpcodeEdit,
        mut allocate: impl FnMut() -> Result<NodeId, EditError>,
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
            ProjectOpcodeEdit::Insert { after, definitions } => {
                if definitions.is_empty() {
                    return Err(EditError::EmptyOpcodeInsertion);
                }
                let slot = match after {
                    Some(anchor) => self.resolve(document, keys, anchor)?.1 + 1,
                    None => rows.len(),
                };
                let mut prepared = Vec::with_capacity(definitions.len());
                let mut checked = HashSet::new();
                for definition in definitions {
                    definition.validate()?;
                    let definition = definition.authored_opcode();
                    let name = definition.name.trim();
                    if !matches!(self, Self::Project(_)) && names::is_generated_alias(name) {
                        return Err(EditError::InvalidProjectOpcodeName);
                    }
                    if let Some(conflict) =
                        self.name_conflict(&definition, rows.iter().chain(&prepared))
                    {
                        return Err(conflict);
                    }
                    if checked.insert(name.to_owned()) {
                        self.guard_insert_name(name)?;
                    }
                    prepared.push(definition);
                }
                let insert = |rows: &mut Vec<Opcode>| {
                    rows.splice(slot..slot, prepared.iter().cloned());
                };
                if let Self::Project(project) = self {
                    let mut candidate = project.opcodes.clone();
                    insert(&mut candidate.0);
                    references::guard_project_insert_aliases(project, &candidate)?;
                } else {
                    self.guard_aliases(insert)?;
                }
                let keys = (0..prepared.len())
                    .map(|_| allocate())
                    .collect::<Result<_, _>>()?;
                OpcodeListAction::InsertMany {
                    slot,
                    keys,
                    definitions: prepared,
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
                if matches!(self, Self::Machine { .. })
                    && rows.iter().enumerate().any(|(other, opcode)| {
                        other != slot && opcode.name.trim() == current.name.trim()
                    })
                {
                    return Err(EditError::DuplicateMachineOpcodeName);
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
                if matches!(
                    self,
                    Self::Instrument { .. } | Self::Machine { .. } | Self::Track { .. }
                ) && rows[slot.min(*to)..=slot.max(*to)].iter().any(|crossed| {
                    crossed != &rows[slot] && crossed.name.trim() == rows[slot].name.trim()
                }) {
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
            ProjectOpcodeEdit::MoveMany { ids, direction } => {
                return self.prepare_group_move(
                    keys,
                    self.group_slots(document, keys, ids)?,
                    *direction,
                );
            }
            ProjectOpcodeEdit::RemoveMany { ids } => {
                let slots = self.group_slots(document, keys, ids)?;
                let names: HashSet<_> = slots.iter().map(|&slot| rows[slot].name.trim()).collect();
                let candidate = OpcodeList(
                    rows.iter()
                        .enumerate()
                        .filter(|(slot, _)| slots.binary_search(slot).is_err())
                        .map(|(_, row)| row.clone())
                        .collect(),
                );
                references::guard_group_removal(self, &candidate, names)?;
                self.group_aliases(&candidate)?;
                OpcodeListAction::RemoveMany(slots.into_iter().map(|slot| keys[slot]).collect())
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
                            || (matches!(
                                self,
                                Self::Instrument { .. } | Self::Machine { .. } | Self::Track { .. }
                            ) && names::is_generated_alias(value))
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
                // Private aliases are name-based. Preserve loaded overloads
                // for display and comments, but do not create or edit an
                // ambiguous callable by name within a Machine.
                if matches!(self, Self::Machine { .. })
                    && (renamed || signature_changed || current.code != definition.code)
                    && rows.iter().enumerate().any(|(other, opcode)| {
                        other != slot && opcode.name.trim() == definition.name.trim()
                    })
                {
                    return Err(EditError::DuplicateMachineOpcodeName);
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
            let Some(prepared) = index.allocate(|next| {
                OpcodeOwner::Project(project).prepare(
                    &self.document,
                    index.project_opcodes(),
                    edit,
                    || allocate_id(next),
                )
            })?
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
    /// Keep a removed spelling to detect uses introduced by later batch steps.
    pub(in crate::project) fn retired_names<'a>(
        &self,
        list: &'a OpcodeList,
        keys: &[NodeId],
    ) -> Vec<&'a str> {
        let get = |key| {
            keys.iter()
                .position(|&id| id == key)
                .and_then(|slot| list.0.get(slot))
        };
        match self {
            Self::RemoveMany(removed) => {
                let removed: HashSet<_> = removed.iter().copied().collect();
                keys.iter()
                    .zip(&list.0)
                    .filter(|(key, _)| removed.contains(*key))
                    .map(|(_, before)| before.name.trim())
                    .collect()
            }
            Self::Remove(key) => get(*key)
                .map(|before| before.name.trim())
                .into_iter()
                .collect(),
            Self::Replace { key, definition } => get(*key)
                .filter(|before| before.name != definition.name)
                .map(|before| before.name.trim())
                .into_iter()
                .collect(),
            _ => Vec::new(),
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
            Self::InsertMany {
                slot,
                keys: inserted,
                definitions,
            } => {
                keys.splice(*slot..*slot, inserted.iter().copied());
                rows.splice(*slot..*slot, definitions.iter().cloned());
                Self::RemoveMany(inserted.clone())
            }
            Self::RemoveMany(removed) => {
                let removed_len = removed.len();
                let removed: HashSet<_> = removed.iter().copied().collect();
                if removed.is_empty()
                    || removed.len() != removed_len
                    || keys.iter().filter(|key| removed.contains(*key)).count() != removed_len
                {
                    return Err(EditError::HistoryStateMismatch);
                }
                let mut detached = Vec::with_capacity(removed_len);
                for (slot, (key, row)) in
                    mem::take(keys).into_iter().zip(mem::take(rows)).enumerate()
                {
                    if removed.contains(&key) {
                        detached.push((slot, key, row));
                    } else {
                        keys.push(key);
                        rows.push(row);
                    }
                }
                Self::RestoreMany(detached)
            }
            Self::RestoreMany(detached) => {
                let mut present: HashSet<_> = keys.iter().copied().collect();
                if detached.is_empty()
                    || detached.windows(2).any(|pair| pair[0].0 >= pair[1].0)
                    || detached.iter().enumerate().any(|(index, (slot, key, _))| {
                        *slot > keys.len() + index || !present.insert(*key)
                    })
                {
                    return Err(EditError::HistoryStateMismatch);
                }
                let restored = detached.iter().map(|(_, key, _)| *key).collect();
                let mut surviving = mem::take(keys).into_iter().zip(mem::take(rows));
                let mut detached = mem::take(detached).into_iter().peekable();
                for slot in 0..present.len() {
                    let (key, row) = if detached.peek().is_some_and(|(at, ..)| *at == slot) {
                        let (_, key, row) = detached.next().expect("validated removal slot");
                        (key, row)
                    } else {
                        surviving.next().expect("validated survivor slot")
                    };
                    keys.push(key);
                    rows.push(row);
                }
                Self::RemoveMany(restored)
            }
            Self::Reorder(order) => {
                let expected: HashSet<_> = keys.iter().copied().collect();
                let next: HashSet<_> = order.iter().copied().collect();
                if keys.len() != order.len() || order.len() != next.len() || expected != next {
                    return Err(EditError::HistoryStateMismatch);
                }
                let mut pending: HashMap<_, _> =
                    keys.iter().copied().zip(mem::take(rows)).collect();
                rows.extend(
                    order
                        .iter()
                        .map(|key| pending.remove(key).expect("validated UDO permutation")),
                );
                mem::swap(keys, order);
                return Ok(());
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
