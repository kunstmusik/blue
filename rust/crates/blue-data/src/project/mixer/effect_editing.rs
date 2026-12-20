//! Detached validation and read projections for project effect instances.
use super::{Effect, MixerChannelSlot};
use crate::project::{
    BlueData, BsbEdit, BsbInterface, EditError,
    bsb::editing::{
        removes_assigned_binding, replacement_keys, reserve_new_bindings, subchannels,
        validate_design_depth, verify_design_links, verify_removed_replacements,
    },
    operation::named,
    xml::{Writer, valid_text},
};
use serde::{Deserialize, Serialize};

// CSD generation supports at most 256 mixer channels. The reader keeps
// legacy port counts so editing a comment can preserve authored projects.
pub(super) const MAX_PORTS: i64 = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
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

impl Effect {
    pub(super) fn snapshot(&self, project: &BlueData) -> Result<EffectSnapshot, EditError> {
        Ok(EffectSnapshot {
            name: self.name.clone(),
            inputs: self.inputs,
            outputs: self.outputs,
            modern: self.modern,
            code: self.code.clone(),
            comments: self.comments.clone(),
            interface: self.interface.root.projection(
                &self.parameters,
                None,
                subchannels(project),
                self.interface.grid(),
            )?,
            udo_code: self.opcodes.render(),
        })
    }

    pub(super) fn prepare_edit(
        &self,
        project: &BlueData,
        channel: MixerChannelSlot,
        edits: &[EffectEdit],
    ) -> Result<Option<Self>, EditError> {
        let mut prepared = None::<Self>;
        let mut changed_any = false;
        let mut previous_replacements = std::collections::HashSet::new();
        let channels = subchannels(project);
        for edit in edits {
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
                    ) {
                        validate_design_depth(
                            &next.interface,
                            None,
                            &effect_xml_path(project, channel),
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
        // Individually meaningful steps can cancel out. Compare the projection
        // as well as XML, which can round authored values such as font sizes.
        if edits.len() > 1
            && let Some(next) = &prepared
            && next.canonical_xml() == self.canonical_xml()
            && next.snapshot(project)? == self.snapshot(project)?
        {
            return Ok(None);
        }
        Ok(prepared)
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
