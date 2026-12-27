//! Detached validation and read projections for project effect instances.
use super::{Effect, MixerChannelSlot};
use crate::project::{
    BlueData, BsbEdit, BsbInterface, EditError, ProjectOpcodeEdit,
    bsb::editing::{
        removes_assigned_binding, replacement_keys, reserve_new_bindings, subchannels,
        validate_design_depth, verify_design_links, verify_removed_replacements,
    },
    editing::identity::{MixerEntryLocation, NodeId},
    opcode::{
        EFFECT_OPCODE_PREFIX, OpcodeListAction, OpcodeOwner, guard_effect_aliases,
        guard_retired_effect_opcodes,
    },
    operation::named,
    xml::{Writer, valid_text},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// CSD generation supports at most 256 mixer channels. The reader keeps
// legacy port counts so editing a comment can preserve authored projects.
pub(super) const MAX_PORTS: i64 = 256;

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    tag = "type",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum EffectEdit {
    Definition {
        name: String,
        inputs: i64,
        outputs: i64,
        modern: bool,
        code: String,
        comments: String,
    },
    Widget {
        #[serde(deserialize_with = "named")]
        edit: BsbEdit,
    },
    Opcode {
        #[serde(deserialize_with = "named")]
        edit: ProjectOpcodeEdit,
    },
}

impl Serialize for EffectEdit {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EffectEdit::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for EffectEdit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // The internally tagged decoder also accepts positional arrays. Require
        // a map even when the command arrives inside the effect edit batch.
        #[derive(Deserialize)]
        #[serde(transparent)]
        struct Fields(#[serde(with = "EffectEdit")] EffectEdit);
        named(deserializer).map(|Fields(edit)| edit)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectSnapshot {
    pub name: String,
    pub inputs: i64,
    pub outputs: i64,
    pub modern: bool,
    pub code: String,
    pub comments: String,
    pub interface: BsbInterface,
    /// A read-only projection. The instance owns the typed opcode list.
    pub udo_code: String,
}

pub(super) struct PreparedEffect {
    pub effect: Effect,
    /// Only a local list operation needs to publish keys alongside the effect.
    pub opcode_keys: Option<Vec<NodeId>>,
}

const BATCH_ALIAS_PREFIX: &str = "effect-opcode@";

#[derive(Default)]
struct OpcodeBatch {
    keys: Vec<NodeId>,
    aliases: HashMap<(usize, Option<usize>), NodeId>,
    retired: Vec<String>,
}

impl OpcodeBatch {
    fn target(&self, document: &str, id: &str) -> Result<String, EditError> {
        let Some(alias) = id.strip_prefix(BATCH_ALIAS_PREFIX) else {
            return Ok(id.into());
        };
        let invalid = EditError::InvalidEffectOpcodeBatchTarget;
        let (step, row) = match alias.split_once(':') {
            Some((step, row)) => (batch_index(step)?, Some(batch_index(row)?)),
            None => (batch_index(alias)?, None),
        };
        let key = self
            .aliases
            .get(&(step, row))
            .filter(|key| self.keys.contains(key))
            .ok_or(invalid)?;
        Ok(format!(
            "{EFFECT_OPCODE_PREFIX}{}",
            key.score_target_id(document)
        ))
    }

    fn remember_insertion(&mut self, step: usize, operation: &OpcodeListAction) {
        match operation {
            OpcodeListAction::Insert { key, .. } => {
                self.aliases.insert((step, None), *key);
            }
            OpcodeListAction::InsertMany { keys, .. } => {
                for (row, &key) in keys.iter().enumerate() {
                    self.aliases.insert((step, Some(row)), key);
                }
            }
            _ => {}
        }
    }
}

fn batch_index(text: &str) -> Result<usize, EditError> {
    let invalid = EditError::InvalidEffectOpcodeBatchTarget;
    let index = text.parse::<usize>().map_err(|_| invalid)?;
    (index.to_string() == text).then_some(index).ok_or(invalid)
}

impl Effect {
    pub(in crate::project) fn control_interface(
        &self,
        channels: Vec<String>,
    ) -> Result<BsbInterface, EditError> {
        self.interface
            .root
            .projection(&self.parameters, None, channels, self.interface.grid())
    }

    pub(super) fn snapshot(&self, project: &BlueData) -> Result<EffectSnapshot, EditError> {
        Ok(EffectSnapshot {
            name: self.name.clone(),
            inputs: self.inputs,
            outputs: self.outputs,
            modern: self.modern,
            code: self.code.clone(),
            comments: self.comments.clone(),
            interface: self.control_interface(subchannels(project))?,
            udo_code: self.opcodes.render(),
        })
    }

    pub(super) fn prepare_edit(
        &self,
        project: &BlueData,
        location: MixerEntryLocation,
        edits: &[EffectEdit],
        document: &str,
        opcode_keys: &[NodeId],
        mut allocate: impl FnMut() -> Result<NodeId, EditError>,
    ) -> Result<Option<PreparedEffect>, EditError> {
        let mut prepared = None::<Self>;
        let mut changed_any = false;
        let mut previous_replacements = std::collections::HashSet::new();
        let channels = subchannels(project);
        let mut opcode_batch = None;
        for (step, edit) in edits.iter().enumerate() {
            let before = prepared.as_ref().unwrap_or(self);
            match edit {
                EffectEdit::Definition {
                    name,
                    inputs,
                    outputs,
                    modern,
                    code,
                    comments,
                } => {
                    if ![name, code, comments]
                        .into_iter()
                        .all(|text| valid_text(text))
                    {
                        return Err(EditError::InvalidProjectText);
                    }
                    if [(*inputs, before.inputs), (*outputs, before.outputs)]
                        .into_iter()
                        .any(|(next, old)| next < 0 || (next != old && next > MAX_PORTS))
                    {
                        return Err(EditError::InvalidEffectPortCount);
                    }
                    if *name == before.name
                        && *code == before.code
                        && *comments == before.comments
                        && *inputs == before.inputs
                        && *outputs == before.outputs
                        && *modern == before.modern
                    {
                        continue;
                    }
                    let next = prepared.get_or_insert_with(|| self.clone());
                    next.name.clone_from(name);
                    next.code.clone_from(code);
                    next.comments.clone_from(comments);
                    next.inputs = *inputs;
                    next.outputs = *outputs;
                    next.modern = *modern;
                }
                EffectEdit::Opcode { edit } => {
                    let batch = opcode_batch.get_or_insert_with(|| OpcodeBatch {
                        keys: opcode_keys.to_vec(),
                        ..OpcodeBatch::default()
                    });
                    let mut edit = edit.clone();
                    edit.map_target(|id| batch.target(document, id))?;
                    let Some(mut operation) = (OpcodeOwner::Effect {
                        project,
                        effect: before,
                        initial: self,
                        location,
                    })
                    .prepare(document, &batch.keys, &edit, &mut allocate)?
                    else {
                        continue;
                    };
                    batch.remember_insertion(step, &operation);
                    batch.retired.extend(
                        operation
                            .retired_names(&before.opcodes, &batch.keys)
                            .into_iter()
                            .map(str::to_owned),
                    );
                    let next = prepared.get_or_insert_with(|| self.clone());
                    operation.swap(&mut next.opcodes, &mut batch.keys)?;
                }
                EffectEdit::Widget { edit } => {
                    if matches!(edit, BsbEdit::Presets { .. } | BsbEdit::Recall { .. }) {
                        return Err(EditError::EffectPresetsUnsupported);
                    }
                    // Value edits cannot alter widget identities, replacement
                    // keys or parameter membership. Reuse the detached effect
                    // even if a later validation error discards the batch.
                    if matches!(
                        edit,
                        BsbEdit::SetValue { .. }
                            | BsbEdit::SetChecked { .. }
                            | BsbEdit::SelectItem { .. }
                            | BsbEdit::SetText { .. }
                            | BsbEdit::SetChannel { .. }
                            | BsbEdit::SetSlider { .. }
                            | BsbEdit::SetX { .. }
                            | BsbEdit::SetY { .. }
                            | BsbEdit::SetXy { .. }
                            | BsbEdit::SetLine { .. }
                    ) {
                        let next = prepared.get_or_insert_with(|| self.clone());
                        changed_any |= next.interface.edit(
                            &mut next.parameters,
                            &mut None,
                            &channels,
                            edit,
                        )?;
                        continue;
                    }
                    // Design validation can compare the prior topology and
                    // parameter assignments, so keep this step detached too.
                    let mut next = before.clone();
                    if !next
                        .interface
                        .edit(&mut next.parameters, &mut None, &channels, edit)?
                    {
                        continue;
                    }
                    reserve_new_bindings(project, &before.parameters, &mut next.parameters);
                    if matches!(
                        edit,
                        BsbEdit::AddWidget { .. }
                            | BsbEdit::MakeGroup { .. }
                            | BsbEdit::PasteWidgets { .. }
                            | BsbEdit::DropdownItem { .. }
                            | BsbEdit::LineDefinition { .. }
                            | BsbEdit::SetProperty {
                                property: crate::project::BsbProperty::SliderCount { .. },
                                ..
                            }
                    ) {
                        validate_design_depth(
                            &next.interface,
                            None,
                            &effect_xml_path(project, location.channel),
                        )?;
                    }
                    verify_design_links(
                        &before.interface,
                        &next.interface,
                        edit,
                        &channels,
                        [next.code.as_str()],
                    )?;
                    if matches!(
                        edit,
                        BsbEdit::RemoveWidgets { .. } | BsbEdit::SetProperty { .. }
                    ) && removes_assigned_binding(project, &before.parameters, &next.parameters)
                    {
                        return Err(EditError::MixerAutomationReference);
                    }
                    if matches!(
                        edit,
                        BsbEdit::RemoveWidgets { .. }
                            | BsbEdit::RenameWidget { .. }
                            | BsbEdit::LineDefinition { .. }
                            | BsbEdit::SetProperty { .. }
                    ) {
                        // A key may be created and removed within one draft.
                        // The original interface alone cannot identify it.
                        previous_replacements
                            .extend(replacement_keys(&before.interface, &before.parameters));
                    }
                    prepared = Some(next);
                }
            }
            changed_any = true;
        }
        if !changed_any {
            return Ok(None);
        }
        if !previous_replacements.is_empty()
            && let Some(next) = &prepared
        {
            // Later steps can restore code or introduce widget text after a
            // deletion. Validate against what CSD generation gets on commit.
            verify_removed_replacements(
                &previous_replacements,
                &next.interface,
                &next.parameters,
                [next.code.as_str()],
            )?;
        }
        if let (Some(next), Some(batch)) = (&prepared, &opcode_batch) {
            guard_retired_effect_opcodes(next, &batch.retired)?;
        }
        if let Some(next) = &prepared
            && (opcode_batch.is_some() || self.code.is_empty() != next.code.is_empty())
            && (self.opcodes.len() != 0 || next.opcodes.len() != 0)
        {
            guard_effect_aliases(project, location, next)?;
        }
        // Individually meaningful steps can cancel out. Compare the projection
        // as well as XML, which can round authored values such as font sizes.
        if edits.len() > 1
            && let Some(next) = &prepared
            && opcode_batch
                .as_ref()
                .is_none_or(|batch| batch.keys == opcode_keys)
            && next.canonical_xml() == self.canonical_xml()
            && next.snapshot(project)? == self.snapshot(project)?
        {
            return Ok(None);
        }
        Ok(prepared.map(|effect| PreparedEffect {
            effect,
            opcode_keys: opcode_batch
                .and_then(|batch| (batch.keys != opcode_keys).then_some(batch.keys)),
        }))
    }

    pub(super) fn canonical_xml(&self) -> String {
        let mut writer = Writer::default();
        self.write(&mut writer);
        writer.finish()
    }
}

pub(super) fn effect_xml_path(project: &BlueData, channel: MixerChannelSlot) -> Vec<&'static str> {
    let mut path = vec!["blueData", "mixer"];
    if matches!(channel, MixerChannelSlot::Source(index)
        if project.mixer.groups.last().is_some_and(|group| index < group.end))
    {
        path.push("channelListGroups");
    }
    if channel != MixerChannelSlot::Master {
        path.push("channelList");
    }
    path.extend(["channel", "effectsChain", "effect"]);
    path
}
