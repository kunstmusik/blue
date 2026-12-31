//! Authored arrangement changes and their private history inverses.
mod channels;
mod library;
pub(in crate::project) use library::{new_track_instrument, track_instrument_copy};
mod site;
use site::Site;
pub(in crate::project) use site::locate_instrument;
mod references;

pub(in crate::project) use references::check_always_on;

use super::{Assignment, BSB, Builder, GENERIC, GenericInstrument, arrangement_number};
use crate::project::{
    AssignmentKey, BlueData, BlueX7Edit, BlueX7View, ChangeKind, EditError, LayerKey,
    ProjectDocument,
    blue_x7::{BLUE_X7, VoiceChange},
    bsb::{
        editing::{
            removes_assigned_binding, reserve_new_bindings, subchannels, validate_design_depth,
            verify_design_links,
        },
        validate_preset_paths,
    },
    editing::{
        identity::{DetachedKeys, IdentityIndex, NodeId, allocate_id},
        target_key,
    },
    mixer::linked::{self, ChannelChange},
    opcode::{
        INSTRUMENT_OPCODE_PREFIX, OpcodeListAction, OpcodeOwner, guard_inserted_instrument_opcodes,
        guard_renumbered_opcodes,
    },
    operation::{named, named_patch},
    xml::{Writer, valid_text},
};
use crate::project::{
    BsbEdit, BsbInterface, BsbReplacementKey, ProjectOpcodeEdit, ProjectOpcodeState,
};
use references::{
    next_assignment, prepare_discard_instrument, prepare_enable, prepare_new_id, prepare_removal,
    prepare_renumber,
};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, mem, sync::Arc};

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ArrangementEdit {
    Add {},
    /// Add a generic instrument under a chosen ID.
    AddAt {
        id: String,
    },
    AddBsb {},
    AddPython {},
    AddJavaScript {},
    #[serde(rename = "addBlueX7")]
    AddBlueX7 {},
    #[serde(rename = "blueX7")]
    BlueX7 {
        target: String,
        #[serde(deserialize_with = "named")]
        edit: BlueX7Edit,
    },
    ConvertGenericToBsb {
        target: String,
    },
    Bsb {
        target: String,
        #[serde(deserialize_with = "named")]
        edit: BsbEdit,
    },
    Opcode {
        target: String,
        #[serde(deserialize_with = "named")]
        edit: ProjectOpcodeEdit,
    },
    Paste {
        insert_after: Option<String>,
        clipboard: InstrumentClipboard,
    },
    ImportInstrument {
        insert_after: String,
        xml: String,
    },
    ReplaceWithGeneric {
        target: String,
    },
    SetEnabled {
        target: String,
        enabled: bool,
    },
    Renumber {
        target: String,
        id: String,
    },
    Rename {
        target: String,
        name: String,
    },
    Remove {
        target: String,
    },
}

impl ArrangementEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Bsb { edit, .. } => edit.label(),
            Self::BlueX7 { edit, .. } => edit.label(),
            Self::Opcode { edit, .. } => edit.instrument_label(),
            Self::Add {} | Self::AddAt { .. } => "Add Instrument",
            Self::AddBsb {} => "Add BlueSynthBuilder Instrument",
            Self::AddPython {} => "Add Python Instrument",
            Self::AddJavaScript {} => "Add JavaScript Instrument",
            Self::AddBlueX7 {} => "Add BlueX7 Instrument",
            Self::ConvertGenericToBsb { .. } => "Convert Instrument to Blue Synth Builder",
            Self::Paste { .. } => "Paste Instrument",
            Self::ImportInstrument { .. } => "Import Instrument",
            Self::ReplaceWithGeneric { .. } => "Replace with Generic Instrument",
            Self::SetEnabled { enabled: true, .. } => "Enable Instrument",
            Self::SetEnabled { enabled: false, .. } => "Disable Instrument",
            Self::Renumber { .. } => "Renumber Instrument",
            Self::Rename { .. } => "Rename Instrument",
            Self::Remove { .. } => "Remove Instrument",
        }
    }
}

/// Standalone instrument contents detached from the originating document.
#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentClipboard {
    instrument_xml: String,
}

impl<'de> Deserialize<'de> for InstrumentClipboard {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            instrument_xml: String,
        }
        let Fields { instrument_xml } = named(d)?;
        Ok(Self { instrument_xml })
    }
}

#[derive(Retained, Clone, Debug, Serialize)]
pub struct ArrangementPatch {
    pub document: String,
    pub revision: u32,
    pub op: ArrangementEdit,
}

named_patch! { ArrangementPatch {
    #[serde(deserialize_with = "named")]
    op: ArrangementEdit,
} }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArrangementChange {
    pub target: String,
    pub action: ArrangementActionKind,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrangementActionKind {
    Add,
    Convert,
    Bsb,
    #[serde(rename = "blueX7")]
    BlueX7,
    Opcode,
    Paste,
    Import,
    Replace,
    Enable,
    Disable,
    Renumber,
    Rename,
    Remove,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ArrangementAction {
    Edit(ArrangementEdit),
    Restore(ArrangementInverse),
}

/// Only a trusted history step can carry detached keys or mixer positions.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct ArrangementInverse {
    restore: Restore,
    order: Option<Arc<[NodeId]>>,
    channels: Vec<ChannelChange>,
}

#[derive(Retained, Clone, Debug)]
enum Restore {
    Convert {
        key: NodeId,
        mark: Option<NodeId>,
        builder: Option<Arc<Builder>>,
    },
    Bsb {
        key: NodeId,
        state: Arc<Builder>,
    },
    BlueX7 {
        key: NodeId,
        change: VoiceChange,
    },
    Opcode {
        key: NodeId,
        action: OpcodeListAction,
    },
    Attach(Arc<DetachedAssignment>),
    Replace {
        key: NodeId,
        contents: Arc<InstrumentContents>,
    },
    Detach {
        key: NodeId,
        restore_as: ArrangementActionKind,
    },
    Enable {
        key: NodeId,
        enabled: bool,
    },
    Id {
        key: NodeId,
        id: String,
    },
    Name {
        key: NodeId,
        name: String,
    },
}

#[derive(Retained, Clone, Debug)]
struct InstrumentContents {
    mark: Option<NodeId>,
    instrument: GenericInstrument,
    opcode_keys: Vec<NodeId>,
}

#[derive(Retained, Debug)]
struct DetachedAssignment {
    mark: Option<NodeId>,
    assignment: Assignment,
    keys: DetachedKeys,
    slot: usize,
    restore_as: ArrangementActionKind,
}

impl GenericInstrument {
    pub(in crate::project) fn control_interface(
        &self,
        channels: Vec<String>,
    ) -> Result<BsbInterface, EditError> {
        let builder = self
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        builder.interface.root.projection(
            &builder.parameters,
            builder.presets.as_ref(),
            channels,
            builder.interface.grid(),
        )
    }

    /// Only called on the unpublished library candidate. No project channels,
    /// live parameters or Machine phase participate in this edit.
    pub(in crate::project) fn apply_library_knob(
        &mut self,
        widget: &str,
        value: f64,
    ) -> Result<(), EditError> {
        let builder = Arc::make_mut(
            self.builder
                .as_mut()
                .ok_or(EditError::MissingBsbInstrument)?,
        );
        builder.interface.root.edit_controls(
            &mut builder.parameters,
            &mut builder.presets,
            &[],
            &BsbEdit::SetValue {
                widget: widget.into(),
                value,
            },
        )?;
        Ok(())
    }
}

impl ProjectDocument {
    /// Replacement keys for one instrument's graphic interface, in code-generation order.
    pub fn instrument_replacement_keys(
        &self,
        target: &str,
    ) -> Result<Vec<BsbReplacementKey>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, voice) = locate_instrument(project, &self.document, &self.identities, target)?;
        Ok(voice
            .builder
            .as_ref()
            .map_or_else(Vec::new, |builder| builder.interface.replacement_keys()))
    }

    /// Return only the requested interface. A hidden Orchestra never needs a
    /// complete set of widget trees for every assignment in the project.
    pub fn bsb_interface(&self, target: &str) -> Result<BsbInterface, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, voice) = locate_instrument(project, &self.document, &self.identities, target)?;
        voice.control_interface(subchannels(project))
    }

    /// Current controls for one BlueX7 instrument.
    pub fn blue_x7(&self, target: &str) -> Result<BlueX7View, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, voice) = locate_instrument(project, &self.document, &self.identities, target)?;
        let voice = voice
            .blue_x7
            .as_ref()
            .ok_or(EditError::MissingBlueX7Instrument)?;
        Ok(voice.view())
    }

    pub(in crate::project) fn blue_x7_has_default_post(&self, target: &str) -> bool {
        self.project().is_some_and(|project| {
            locate_instrument(project, &self.document, &self.identities, target).is_ok_and(
                |(_, _, voice)| {
                    voice
                        .blue_x7
                        .as_ref()
                        .is_some_and(|voice| voice.has_default_post())
                },
            )
        })
    }

    /// Project UDO fields for one supported instrument.
    pub fn instrument_opcode_state(&self, target: &str) -> Result<ProjectOpcodeState, EditError> {
        let (key, owner) = self.instrument_opcode_owner(target)?;
        Ok(self.opcode_state(
            owner.opcodes(),
            self.identities.assignment_opcodes(key),
            INSTRUMENT_OPCODE_PREFIX,
        ))
    }

    pub(in crate::project) fn instrument_opcode_owner(
        &self,
        target: &str,
    ) -> Result<(NodeId, OpcodeOwner<'_>), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (key, site, voice) =
            locate_instrument(project, &self.document, &self.identities, target)?;
        check_opcode_owner(voice)?;
        Ok((key, site.opcode_owner(project)))
    }

    /// Export one node using the canonical preset serializer and tree order.
    pub fn export_bsb_preset(&self, target: &str, path: &[usize]) -> Result<String, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, voice) = locate_instrument(project, &self.document, &self.identities, target)?;
        let builder = voice
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        crate::project::bsb::export_preset(builder.presets.as_ref(), path)
    }

    /// A clipboard snapshot has no reference to the document or its history.
    pub fn copy_bsb_widgets(&self, target: &str, widgets: &[String]) -> Result<String, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, voice) = locate_instrument(project, &self.document, &self.identities, target)?;
        let builder = voice
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        builder.interface.root.copy_widgets(widgets)
    }

    pub fn arrangement_patch(&self, op: ArrangementEdit) -> ArrangementPatch {
        ArrangementPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    /// Share slot availability with the menu. The operation rechecks it on
    /// submission, including mixer and Track reservations in this revision.
    pub fn can_insert_instrument_after(&self, target: Option<&str>) -> bool {
        let Some(project) = self.project() else {
            return false;
        };
        let slot = match target {
            Some(target) => {
                let Ok((_, row)) = resolve(&self.document, &self.identities, target) else {
                    return false;
                };
                row + 1
            }
            None => project.assignment.0.len(),
        };
        next_assignment(project, slot).is_ok()
    }

    pub fn copy_instrument(&self, target: &str) -> Result<InstrumentClipboard, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, instrument) =
            locate_instrument(project, &self.document, &self.identities, target)?;
        if instrument.kind == BLUE_X7 || instrument.scripted() {
            return InstrumentClipboard::capture(instrument);
        }
        if instrument.kind != GENERIC {
            return Err(EditError::UnsupportedInstrumentClipboard);
        }
        let mut writer = Writer::default();
        instrument.write(&mut writer);
        Ok(InstrumentClipboard {
            instrument_xml: writer.finish(),
        })
    }

    pub(in crate::project) fn swap_arrangement(
        &mut self,
        action: &mut ArrangementAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let index = &mut self.identities;
        let (restore, sort, order, changes) = match action {
            ArrangementAction::Edit(edit) => {
                let Some(restore) = prepare(project, index, &self.document, edit)? else {
                    return Ok(None);
                };
                let sort = matches!(
                    edit,
                    ArrangementEdit::Add {}
                        | ArrangementEdit::AddAt { .. }
                        | ArrangementEdit::AddBsb {}
                        | ArrangementEdit::AddPython {}
                        | ArrangementEdit::AddJavaScript {}
                        | ArrangementEdit::AddBlueX7 {}
                        | ArrangementEdit::Renumber { .. }
                );
                let changes = channels::follow(project, index, &restore, sort)?;
                if let Restore::Id { key, id } = &restore {
                    let slot = assignment_slot(index, *key)?;
                    let proposed_id = |i: usize| {
                        if i == slot {
                            id.as_str()
                        } else {
                            project.assignment.0[i].id.as_str()
                        }
                    };
                    let mut order: Vec<_> = (0..project.assignment.0.len()).collect();
                    order.sort_by(|&a, &b| compare_ids(proposed_id(a), proposed_id(b)));
                    let mut sources: Vec<_> = (0..project.mixer.sources.len()).map(Some).collect();
                    for change in &changes {
                        match *change {
                            ChannelChange::Move { from, to } => {
                                let moved = sources.remove(from);
                                sources.insert(to, moved);
                            }
                            ChannelChange::Insert { slot, .. } => sources.insert(slot, None),
                            ChannelChange::Link { .. } => {}
                            _ => return Err(EditError::HistoryStateMismatch),
                        }
                    }
                    guard_renumbered_opcodes(project, &order, &sources)?;
                }
                (restore, sort, None, changes)
            }
            ArrangementAction::Restore(inverse) => (
                inverse.restore.clone(),
                false,
                inverse.order.clone(),
                inverse.channels.clone(),
            ),
        };
        let previous_order = (sort || order.is_some()).then(|| Arc::from(index.assignments()));
        let ((restore, key, kind), channels) = if changes.is_empty() {
            (restore.swap(project, index)?, Vec::new())
        } else {
            linked::atomic(project, index, |project, index| {
                let assignment = restore.swap(project, index)?;
                let channels = linked::swap(changes, project, index)?;
                Ok((assignment, channels))
            })?
        };
        if sort {
            let mut slots: Vec<_> = (0..project.assignment.0.len()).collect();
            slots.sort_by(|&a, &b| compare(&project.assignment.0[a], &project.assignment.0[b]));
            let sorted: Vec<_> = slots
                .into_iter()
                .map(|slot| index.assignments()[slot])
                .collect();
            index.reorder_assignments(&sorted, |a, b| project.assignment.0.swap(a, b));
        } else if let Some(order) = order {
            index.reorder_assignments(&order, |a, b| project.assignment.0.swap(a, b));
        }
        *action = ArrangementAction::Restore(ArrangementInverse {
            restore,
            order: previous_order,
            channels,
        });
        index.debug_validate(project);
        let document = Arc::from(self.document.as_str());
        // A removed assignment has no slot, so ask whether this is a Track.
        let target = if index
            .score_path(key, super::super::editing::identity::Kind::Layer)
            .is_some()
        {
            LayerKey::new(&document, key).to_opaque_id()
        } else {
            AssignmentKey::new(&document, key).to_opaque_id()
        };
        Ok(Some(ChangeKind::Arrangement(ArrangementChange {
            target,
            action: kind,
        })))
    }
}

fn compare(a: &Assignment, b: &Assignment) -> Ordering {
    compare_ids(&a.id, &b.id)
}

fn compare_ids(a: &str, b: &str) -> Ordering {
    match (arrangement_number(a), arrangement_number(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a
            .bytes()
            .map(name_sort_weight)
            .cmp(b.bytes().map(name_sort_weight))
            .then_with(|| b.cmp(a)),
    }
}

fn name_sort_weight(b: u8) -> u8 {
    match b {
        b'_' => 1,
        b => b.to_ascii_lowercase(),
    }
}

fn resolve(
    document: &str,
    index: &IdentityIndex,
    target: &str,
) -> Result<(NodeId, usize), EditError> {
    let key = target
        .strip_prefix("instrument:")
        .and_then(|target| target_key(document, target))
        .ok_or(EditError::InvalidInstrumentTarget)?;
    Ok((key, assignment_slot(index, key)?))
}

fn assignment_slot(index: &IdentityIndex, key: NodeId) -> Result<usize, EditError> {
    index
        .assignment_slot(key)
        .ok_or(EditError::MissingAssignmentTarget)
}

fn check_opcode_owner(instrument: &GenericInstrument) -> Result<(), EditError> {
    if instrument.supports_code_editing() {
        Ok(())
    } else {
        Err(EditError::UnsupportedInstrumentOpcodeOwner)
    }
}

fn prepare(
    project: &BlueData,
    index: &IdentityIndex,
    document: &str,
    edit: &ArrangementEdit,
) -> Result<Option<Restore>, EditError> {
    let assignments = &project.assignment.0;
    let restore = match edit {
        ArrangementEdit::Bsb { target, edit } => {
            let (key, site, voice) = locate_instrument(project, document, index, target)?;
            // A preset can update several bindings before encountering an
            // invalid one. Only publish the complete, prepared instrument.
            let mut state = voice
                .builder
                .clone()
                .ok_or(EditError::MissingBsbInstrument)?;
            let original = voice
                .builder
                .as_ref()
                .ok_or(EditError::MissingBsbInstrument)?;
            let channels = subchannels(project);
            let next = Arc::make_mut(&mut state);
            if !next
                .interface
                .edit(&mut next.parameters, &mut next.presets, &channels, edit)?
            {
                return Ok(None);
            }
            if matches!(
                edit,
                BsbEdit::AddWidget { .. }
                    | BsbEdit::PasteWidgets { .. }
                    | BsbEdit::SetProperty { .. }
                    | BsbEdit::RenameWidget { .. }
            ) {
                reserve_new_bindings(project, &original.parameters, &mut next.parameters);
            }
            if matches!(
                edit,
                BsbEdit::AddWidget { .. }
                    | BsbEdit::Presets { .. }
                    | BsbEdit::MakeGroup { .. }
                    | BsbEdit::PasteWidgets { .. }
                    | BsbEdit::DropdownItem { .. }
                    | BsbEdit::LineDefinition { .. }
                    | BsbEdit::SetProperty {
                        property: crate::project::BsbProperty::SliderCount { .. },
                        ..
                    }
            ) {
                validate_design_depth(&next.interface, next.presets.as_ref(), site.xml_path())?;
            }
            if matches!(edit, BsbEdit::Presets { .. }) {
                validate_preset_paths(next.presets.as_ref())?;
            }
            verify_design_links(
                &original.interface,
                &next.interface,
                edit,
                &channels,
                [
                    &voice.text,
                    &voice.always_on,
                    &voice.global_orc,
                    &voice.global_sco,
                ]
                .map(String::as_str),
            )?;
            if matches!(
                edit,
                BsbEdit::RemoveWidgets { .. } | BsbEdit::SetProperty { .. }
            ) && removes_assigned_binding(project, &original.parameters, &next.parameters)
            {
                return Err(EditError::ArrangementAutomationReference);
            }
            let code = &voice.always_on;
            // Only assignments share the named always-on helpers.
            if let Site::Assignment(slot) = site
                && code.contains('<')
            {
                references::check_builder(project, slot, next, code, false)?;
            }
            Restore::Bsb { key, state }
        }
        ArrangementEdit::BlueX7 { target, edit } => {
            let (key, _, voice) = locate_instrument(project, document, index, target)?;
            let voice = voice
                .blue_x7
                .as_ref()
                .ok_or(EditError::MissingBlueX7Instrument)?;
            let Some(change) = voice.prepare_edit(edit)? else {
                return Ok(None);
            };
            Restore::BlueX7 { key, change }
        }
        ArrangementEdit::Opcode { target, edit } => {
            let (key, site, voice) = locate_instrument(project, document, index, target)?;
            check_opcode_owner(voice)?;
            let Some(action) = index.allocate(|next| {
                site.opcode_owner(project).prepare(
                    document,
                    index.assignment_opcodes(key),
                    edit,
                    || allocate_id(next),
                )
            })?
            else {
                return Ok(None);
            };
            Restore::Opcode { key, action }
        }
        ArrangementEdit::Add {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::blank_generic(),
            ArrangementActionKind::Add,
        )?,
        ArrangementEdit::AddAt { id } => {
            if !valid_text(id) {
                return Err(EditError::InvalidArrangementId);
            }
            let mut restore = attach_new(
                project,
                index,
                assignments.len(),
                GenericInstrument::blank_generic(),
                ArrangementActionKind::Add,
            )?;
            if let Restore::Attach(detached) = &mut restore
                && let Some(detached) = Arc::get_mut(detached)
            {
                detached.assignment.id = id.trim().to_owned();
                prepare_new_id(project, &detached.assignment)?;
            }
            restore
        }
        ArrangementEdit::AddBsb {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::blue_synth_builder(),
            ArrangementActionKind::Add,
        )?,
        ArrangementEdit::AddPython {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::python(),
            ArrangementActionKind::Add,
        )?,
        ArrangementEdit::AddJavaScript {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::javascript(),
            ArrangementActionKind::Add,
        )?,
        ArrangementEdit::AddBlueX7 {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::blue_x7(),
            ArrangementActionKind::Add,
        )?,
        ArrangementEdit::ConvertGenericToBsb { target } => {
            let (key, slot) = resolve(document, index, target)?;
            if assignments[slot].instrument.kind != GENERIC {
                return Err(EditError::UnsupportedInstrumentConversion);
            }
            Restore::Convert {
                key,
                mark: Some(index.allocate(allocate_id)?),
                builder: Some(Arc::new(Builder::default())),
            }
        }
        ArrangementEdit::Paste {
            insert_after,
            clipboard,
        } => {
            let slot = match insert_after {
                Some(target) => resolve(document, index, target)?.1 + 1,
                None => assignments.len(),
            };
            attach_new(
                project,
                index,
                slot,
                clipboard.read()?,
                ArrangementActionKind::Paste,
            )?
        }
        ArrangementEdit::ImportInstrument { insert_after, xml } => {
            let (_, slot) = resolve(document, index, insert_after)?;
            attach_new(
                project,
                index,
                slot + 1,
                library::read_import(xml)?,
                ArrangementActionKind::Import,
            )?
        }
        ArrangementEdit::ReplaceWithGeneric { target } => {
            let (key, slot) = resolve(document, index, target)?;
            let active = &assignments[slot].instrument;
            if !matches!(active.kind, GENERIC | BSB) {
                return Err(EditError::UnsupportedInstrumentReplacement);
            }
            if active.is_blank_generic() {
                return Ok(None);
            }
            prepare_discard_instrument(project, slot)?;
            Restore::Replace {
                key,
                contents: Arc::new(InstrumentContents {
                    mark: Some(index.allocate(allocate_id)?),
                    instrument: GenericInstrument::blank_generic(),
                    opcode_keys: Vec::new(),
                }),
            }
        }
        ArrangementEdit::SetEnabled { target, enabled } => {
            let (key, slot) = resolve(document, index, target)?;
            if assignments[slot].enabled == *enabled {
                return Ok(None);
            }
            if *enabled {
                prepare_enable(project, slot)?;
            }
            Restore::Enable {
                key,
                enabled: *enabled,
            }
        }
        ArrangementEdit::Renumber { target, id } => {
            let (key, slot) = resolve(document, index, target)?;
            if !valid_text(id) {
                return Err(EditError::InvalidArrangementId);
            }
            let id = id.trim();
            let old = &assignments[slot].id;
            if old == id {
                return Ok(None);
            }
            prepare_renumber(project, slot, id)?;
            Restore::Id {
                key,
                id: id.to_owned(),
            }
        }
        ArrangementEdit::Rename { target, name } => {
            let (key, _, instrument) = locate_instrument(project, document, index, target)?;
            if !valid_text(name) {
                return Err(EditError::InvalidInstrumentName);
            }
            let name = name.trim();
            if instrument.name == name {
                return Ok(None);
            }
            Restore::Name {
                key,
                name: name.to_owned(),
            }
        }
        ArrangementEdit::Remove { target } => {
            let (key, slot) = resolve(document, index, target)?;
            prepare_removal(project, slot)?;
            Restore::Detach {
                key,
                restore_as: ArrangementActionKind::Add,
            }
        }
    };
    Ok(Some(restore))
}

fn attach_new(
    project: &BlueData,
    index: &IdentityIndex,
    slot: usize,
    instrument: GenericInstrument,
    restore_as: ArrangementActionKind,
) -> Result<Restore, EditError> {
    let id_slot = if restore_as == ArrangementActionKind::Import {
        project.assignment.0.len()
    } else {
        slot
    };
    let id = next_assignment(project, id_slot)?;
    let mut assignment = Assignment {
        id,
        enabled: true,
        private: false,
        voice: None,
        track: None,
        instrument,
    };
    if matches!(
        restore_as,
        ArrangementActionKind::Paste | ArrangementActionKind::Import
    ) {
        guard_inserted_instrument_opcodes(project, slot, &assignment)?;
    }
    if matches!(
        restore_as,
        ArrangementActionKind::Paste | ArrangementActionKind::Import
    ) || assignment.instrument.kind == BLUE_X7
    {
        library::prepare_assignment(project, &mut assignment)?;
    }
    let keys = index.allocate_assignment(assignment.instrument.opcodes.len())?;
    Ok(Restore::Attach(Arc::new(DetachedAssignment {
        mark: None,
        assignment,
        keys,
        slot,
        restore_as,
    })))
}

impl Restore {
    fn swap(
        self,
        project: &mut BlueData,
        index: &mut IdentityIndex,
    ) -> Result<(Self, NodeId, ArrangementActionKind), EditError> {
        use ArrangementActionKind as Kind;
        if let Self::Bsb { key, .. }
        | Self::BlueX7 { key, .. }
        | Self::Opcode { key, .. }
        | Self::Name { key, .. } = &self
        {
            let key = *key;
            let voice = Site::of(index, key)?
                .instrument_mut(project)
                .ok_or(EditError::HistoryStateMismatch)?;
            return self.swap_inside(voice, index.assignment_opcodes_mut(key));
        }
        let assignments = &mut project.assignment.0;
        Ok(match self {
            Self::Convert { key, mark, builder } => {
                let instrument = &mut assignments[assignment_slot(index, key)?].instrument;
                // Only the class and its interface change. The assignment and
                // its keyed local opcode list are shared by both classes.
                instrument.kind = if builder.is_some() { BSB } else { GENERIC };
                let builder = mem::replace(&mut instrument.builder, builder);
                let mark = index.swap_assignment_mark(key, mark);
                (Self::Convert { key, mark, builder }, key, Kind::Convert)
            }
            Self::Attach(detached) => {
                let key = detached.keys.id();
                if index.assignment_slot(key).is_some() || detached.slot > assignments.len() {
                    return Err(EditError::HistoryStateMismatch);
                }
                assignments.insert(detached.slot, detached.assignment.clone());
                index.insert(None, detached.slot, detached.keys.clone());
                index.swap_assignment_mark(key, detached.mark);
                let restore_as = detached.restore_as;
                (Self::Detach { key, restore_as }, key, restore_as)
            }
            Self::Replace { key, contents } => {
                let slot = assignment_slot(index, key)?;
                let InstrumentContents {
                    mark,
                    instrument,
                    opcode_keys,
                } = Arc::unwrap_or_clone(contents);
                let instrument = mem::replace(&mut assignments[slot].instrument, instrument);
                let opcode_keys = mem::replace(index.assignment_opcodes_mut(key), opcode_keys);
                let contents = Arc::new(InstrumentContents {
                    mark: index.swap_assignment_mark(key, mark),
                    instrument,
                    opcode_keys,
                });
                (Self::Replace { key, contents }, key, Kind::Replace)
            }
            Self::Detach { key, restore_as } => {
                let slot = assignment_slot(index, key)?;
                let keys = index.remove(key).ok_or(EditError::HistoryStateMismatch)?;
                let assignment = assignments.remove(slot);
                let detached = DetachedAssignment {
                    mark: index.swap_assignment_mark(key, None),
                    assignment,
                    keys,
                    slot,
                    restore_as,
                };
                (Self::Attach(Arc::new(detached)), key, Kind::Remove)
            }
            Self::Enable { key, enabled } => {
                let voice = &mut assignments[assignment_slot(index, key)?];
                let previous = mem::replace(&mut voice.enabled, enabled);
                let kind = if enabled { Kind::Enable } else { Kind::Disable };
                (
                    Self::Enable {
                        key,
                        enabled: previous,
                    },
                    key,
                    kind,
                )
            }
            Self::Id { key, id } => {
                let slot = assignment_slot(index, key)?;
                let id = mem::replace(&mut assignments[slot].id, id);
                (Self::Id { key, id }, key, Kind::Renumber)
            }
            Self::Bsb { .. } | Self::BlueX7 { .. } | Self::Opcode { .. } | Self::Name { .. } => {
                unreachable!("edits inside one instrument were applied above")
            }
        })
    }

    /// Edits that stay inside one instrument, whichever owns it.
    fn swap_inside(
        self,
        instrument: &mut GenericInstrument,
        keys: &mut Vec<NodeId>,
    ) -> Result<(Self, NodeId, ArrangementActionKind), EditError> {
        use ArrangementActionKind as Kind;
        Ok(match self {
            Self::Bsb { key, state } => {
                let active = instrument
                    .builder
                    .as_mut()
                    .ok_or(EditError::HistoryStateMismatch)?;
                let state = mem::replace(active, state);
                (Self::Bsb { key, state }, key, Kind::Bsb)
            }
            Self::BlueX7 { key, mut change } => {
                let voice = instrument
                    .blue_x7
                    .as_mut()
                    .ok_or(EditError::HistoryStateMismatch)?;
                change.swap(voice);
                (Self::BlueX7 { key, change }, key, Kind::BlueX7)
            }
            Self::Opcode { key, mut action } => {
                action.swap(&mut instrument.opcodes, keys)?;
                (Self::Opcode { key, action }, key, Kind::Opcode)
            }
            Self::Name { key, name } => {
                // BlueX7 serializes the name on the voice itself as well.
                if let Some(voice) = &mut instrument.blue_x7 {
                    voice.name.clone_from(&name);
                }
                let name = mem::replace(&mut instrument.name, name);
                (Self::Name { key, name }, key, Kind::Rename)
            }
            _ => return Err(EditError::HistoryStateMismatch),
        })
    }
}
