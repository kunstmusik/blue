//! Authored arrangement changes and their private history inverses.
mod references;

pub(in crate::project) use references::check_always_on;

use super::{Assignment, Builder, GENERIC, GenericInstrument};
use crate::project::{
    AssignmentKey, BlueData, ChangeKind, EditError, ProjectDocument,
    bsb::validate_preset_paths,
    editing::{
        identity::{DetachedKeys, IdentityIndex, NodeId},
        target_key,
    },
    operation::{named, named_patch},
    xml::{Element, Writer, valid_text},
};
use crate::project::{BsbEdit, BsbInterface};
use references::{
    ChannelIdentity, next_assignment, prepare_enable, prepare_removal, prepare_renumber,
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    mem,
    sync::Arc,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ArrangementEdit {
    Add {},
    Bsb {
        target: String,
        #[serde(deserialize_with = "named")]
        edit: BsbEdit,
    },
    Paste {
        insert_after: Option<String>,
        clipboard: InstrumentClipboard,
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
            Self::Add {} => "Add Instrument",
            Self::Paste { .. } => "Paste Instrument",
            Self::SetEnabled { enabled: true, .. } => "Enable Instrument",
            Self::SetEnabled { enabled: false, .. } => "Disable Instrument",
            Self::Renumber { .. } => "Renumber Instrument",
            Self::Rename { .. } => "Rename Instrument",
            Self::Remove { .. } => "Remove Instrument",
        }
    }
}

/// Standalone instrument contents detached from the originating document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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

impl InstrumentClipboard {
    fn read(&self) -> Result<GenericInstrument, EditError> {
        let invalid = EditError::InvalidInstrumentClipboard;
        let item = Element::parse(&self.instrument_xml).map_err(|_| invalid)?;
        if item.name != "instrument" || item.attr("type") != Some(GENERIC) {
            return Err(invalid);
        }
        let mut warnings = vec![];
        let instrument = GenericInstrument::read(&item, &mut warnings, "").map_err(|_| invalid)?;
        if !warnings.is_empty() {
            return Err(invalid);
        }
        Ok(instrument)
    }
}

#[derive(Clone, Debug, Serialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrangementActionKind {
    Add,
    Bsb,
    Paste,
    Enable,
    Disable,
    Renumber,
    Rename,
    Remove,
}

#[derive(Clone, Debug)]
pub(in crate::project) enum ArrangementAction {
    Edit(ArrangementEdit),
    Restore(ArrangementInverse),
}

/// Only a trusted history step can carry detached keys or mixer positions.
#[derive(Clone, Debug)]
pub(in crate::project) struct ArrangementInverse {
    restore: Restore,
    order: Option<Arc<[NodeId]>>,
}

#[derive(Clone, Debug)]
enum Restore {
    Bsb {
        key: NodeId,
        state: Arc<Builder>,
    },
    Attach(Arc<DetachedAssignment>),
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
        channel: Option<ChannelIdentity>,
    },
    Name {
        key: NodeId,
        name: String,
    },
}

#[derive(Debug)]
struct DetachedAssignment {
    assignment: Assignment,
    keys: DetachedKeys,
    slot: usize,
    restore_as: ArrangementActionKind,
}

fn subchannels(project: &BlueData) -> Vec<String> {
    // Routing stores only a name. Neither the picker nor a direct write
    // can distinguish two destinations with the same name.
    let channels = std::iter::once(&project.mixer.master).chain(&project.mixer.subs);
    let mut counts = HashMap::new();
    for channel in channels.clone() {
        *counts.entry(channel.name.as_str()).or_insert(0usize) += 1;
    }
    channels
        .filter(|c| !c.name.is_empty() && counts[c.name.as_str()] == 1)
        .map(|c| c.name.clone())
        .collect()
}

fn reserve_new_bindings(project: &BlueData, slot: usize, next: &mut Builder) {
    let existing = project.assignment.0[slot].instrument.parameters();
    let old: HashSet<_> = existing.iter().map(|p| p.id.as_str()).collect();
    if next.parameters.iter().all(|p| old.contains(p.id.as_str())) {
        return;
    }
    let mut used = HashSet::new();
    for owner in &project.assignment.0 {
        let instrument = &owner.instrument;
        used.extend(instrument.parameters().iter().map(|p| p.id.clone()));
        if let Some(voice) = &instrument.blue_x7 {
            used.extend(voice.parameters(0.).into_iter().map(|(id, _, _)| id));
        }
    }
    let mixer = &project.mixer;
    for channel in mixer
        .sources
        .iter()
        .chain(&mixer.subs)
        .chain([&mixer.master])
    {
        channel.visit_controls(true, |id, _, _, _| {
            used.insert(id.to_owned());
        });
    }
    // Legacy files can retain lanes whose original owner is missing. New
    // controls must not silently take ownership of those lanes.
    used.extend(
        project
            .score
            .automation_ids()
            .into_iter()
            .map(str::to_owned),
    );
    let mut suffix = 0;
    for p in &mut next.parameters {
        if old.contains(p.id.as_str()) {
            continue;
        }
        loop {
            if !p.id.is_empty() && used.insert(p.id.clone()) {
                break;
            }
            suffix += 1;
            p.id = format!("bsb-design-{suffix}");
        }
    }
}

fn validate_design_depth(next: &Builder) -> Result<(), EditError> {
    // Match the real nesting depth when adding descendants. Keep the writer's
    // project-wide byte and node check at the existing file boundary.
    let mut w = Writer::default();
    let path = [
        "blueData",
        "arrangement",
        "instrumentAssignment",
        "instrument",
    ];
    for name in path {
        w.open(name, &[]);
    }
    next.interface.write(&mut w);
    if let Some(presets) = &next.presets {
        presets.write(&mut w);
    }
    for name in path.into_iter().rev() {
        w.close(name);
    }
    Element::parse(&w.finish()).map_err(|_| EditError::InvalidBsbDesign)?;
    Ok(())
}

/// A design edit may remove bindings. Keep code and score references valid
/// without rewriting arbitrary code or discarding an automation lane.
fn verify_design_links(
    project: &BlueData,
    slot: usize,
    next: &Builder,
    edit: &BsbEdit,
) -> Result<(), EditError> {
    let voice = &project.assignment.0[slot].instrument;
    if matches!(edit, BsbEdit::PasteWidgets { .. }) {
        voice
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?
            .interface
            .root
            .validate_paste(
                &next.interface.root,
                &subchannels(project),
                [
                    &voice.text,
                    &voice.always_on,
                    &voice.global_orc,
                    &voice.global_sco,
                ],
            )?;
    }
    if matches!(edit, BsbEdit::MakeGroup { .. } | BsbEdit::BreakGroup { .. })
        && !voice
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?
            .interface
            .root
            .preserves_substitution_order(&next.interface.root)
    {
        return Err(EditError::BsbDesignConflict);
    }
    if matches!(
        edit,
        BsbEdit::RemoveWidgets { .. } | BsbEdit::RenameWidget { .. }
    ) {
        let before = voice
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?
            .interface
            .root
            .design_replacement_keys();
        let after = next.interface.root.design_replacement_keys();
        let buffers = [
            &voice.text,
            &voice.always_on,
            &voice.global_orc,
            &voice.global_sco,
        ];
        let values = next.interface.root.design_replacement_values();
        for key in before.difference(&after) {
            let token = format!("<{key}>");
            if buffers
                .into_iter()
                .chain(&values)
                .any(|s| s.contains(&token))
            {
                return Err(EditError::BsbDesignConflict);
            }
        }
    }
    if matches!(
        edit,
        BsbEdit::RemoveWidgets { .. } | BsbEdit::SetProperty { .. }
    ) {
        let live: std::collections::HashSet<_> =
            next.parameters.iter().map(|p| p.id.as_str()).collect();
        let removed: std::collections::HashSet<_> = voice
            .parameters()
            .iter()
            .map(|p| p.id.as_str())
            .filter(|id| !live.contains(id))
            .collect();
        if !removed.is_empty() && project.score.references_automation(&removed) {
            return Err(EditError::ArrangementAutomationReference);
        }
    }
    Ok(())
}

impl ProjectDocument {
    /// Return only the requested interface. A hidden Orchestra never needs a
    /// complete set of widget trees for every assignment in the project.
    pub fn bsb_interface(&self, target: &str) -> Result<BsbInterface, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, slot) = resolve(&self.document, &self.identities, target)?;
        let builder = project.assignment.0[slot]
            .instrument
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        builder.interface.root.projection(
            &builder.parameters,
            builder.presets.as_ref(),
            subchannels(project),
            builder.interface.grid(),
        )
    }

    /// Export one node using the canonical preset serializer and tree order.
    pub fn export_bsb_preset(&self, target: &str, path: &[usize]) -> Result<String, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, slot) = resolve(&self.document, &self.identities, target)?;
        let builder = project.assignment.0[slot]
            .instrument
            .builder
            .as_ref()
            .ok_or(EditError::MissingBsbInstrument)?;
        crate::project::bsb::export_preset(builder.presets.as_ref(), path)
    }

    /// A clipboard snapshot has no reference to the document or its history.
    pub fn copy_bsb_widgets(&self, target: &str, widgets: &[String]) -> Result<String, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, slot) = resolve(&self.document, &self.identities, target)?;
        let builder = project.assignment.0[slot]
            .instrument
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
        let (_, slot) = resolve(&self.document, &self.identities, target)?;
        let instrument = &project.assignment.0[slot].instrument;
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
        let (restore, sort, order) = match action {
            ArrangementAction::Edit(edit) => {
                let Some(restore) = prepare(project, index, &self.document, edit)? else {
                    return Ok(None);
                };
                let sort = matches!(
                    edit,
                    ArrangementEdit::Add {} | ArrangementEdit::Renumber { .. }
                );
                (restore, sort, None)
            }
            ArrangementAction::Restore(inverse) => {
                (inverse.restore.clone(), false, inverse.order.clone())
            }
        };
        let previous_order = (sort || order.is_some()).then(|| Arc::from(index.assignments()));
        let (restore, key, kind) = restore.swap(project, index)?;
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
        });
        index.debug_validate(project);
        let target = AssignmentKey::new(&Arc::from(self.document.as_str()), key).to_opaque_id();
        Ok(Some(ChangeKind::Arrangement(ArrangementChange {
            target,
            action: kind,
        })))
    }
}

fn compare(a: &Assignment, b: &Assignment) -> Ordering {
    match (a.number(), b.number()) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => {
            a.id.bytes()
                .map(name_sort_weight)
                .cmp(b.id.bytes().map(name_sort_weight))
                .then_with(|| b.id.cmp(&a.id))
        }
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

fn prepare(
    project: &BlueData,
    index: &IdentityIndex,
    document: &str,
    edit: &ArrangementEdit,
) -> Result<Option<Restore>, EditError> {
    let assignments = &project.assignment.0;
    let restore = match edit {
        ArrangementEdit::Bsb { target, edit } => {
            let (key, slot) = resolve(document, index, target)?;
            // A preset can update several bindings before encountering an
            // invalid one. Only publish the complete, prepared instrument.
            let mut state = assignments[slot]
                .instrument
                .builder
                .clone()
                .ok_or(EditError::MissingBsbInstrument)?;
            let next = Arc::make_mut(&mut state);
            if !next.interface.edit(
                &mut next.parameters,
                &mut next.presets,
                &subchannels(project),
                edit,
            )? {
                return Ok(None);
            }
            if matches!(
                edit,
                BsbEdit::AddWidget { .. }
                    | BsbEdit::PasteWidgets { .. }
                    | BsbEdit::SetProperty { .. }
                    | BsbEdit::RenameWidget { .. }
            ) {
                reserve_new_bindings(project, slot, next);
            }
            if matches!(
                edit,
                BsbEdit::AddWidget { .. }
                    | BsbEdit::Presets { .. }
                    | BsbEdit::MakeGroup { .. }
                    | BsbEdit::PasteWidgets { .. }
            ) {
                validate_design_depth(next)?;
            }
            if matches!(edit, BsbEdit::Presets { .. }) {
                validate_preset_paths(next.presets.as_ref())?;
            }
            verify_design_links(project, slot, next, edit)?;
            let code = &assignments[slot].instrument.always_on;
            if code.contains('<') {
                references::check_builder(project, slot, next, code, false)?;
            }
            Restore::Bsb { key, state }
        }
        ArrangementEdit::Add {} => attach_new(
            project,
            index,
            assignments.len(),
            GenericInstrument::audio("untitled", String::new()),
            ArrangementActionKind::Add,
        )?,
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
            let channel = prepare_renumber(project, slot, id)?;
            Restore::Id {
                key,
                id: id.to_owned(),
                channel,
            }
        }
        ArrangementEdit::Rename { target, name } => {
            let (key, slot) = resolve(document, index, target)?;
            let instrument = &assignments[slot].instrument;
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
            prepare_removal(project, &assignments[slot])?;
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
    let id = next_assignment(project, slot)?;
    let assignment = Assignment {
        id,
        enabled: true,
        private: false,
        track: None,
        instrument,
    };
    Ok(Restore::Attach(Arc::new(DetachedAssignment {
        assignment,
        keys: index.allocate_assignment()?,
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
        let assignments = &mut project.assignment.0;
        Ok(match self {
            Self::Bsb { key, state } => {
                let active = assignments[assignment_slot(index, key)?]
                    .instrument
                    .builder
                    .as_mut()
                    .ok_or(EditError::HistoryStateMismatch)?;
                let state = mem::replace(active, state);
                (Self::Bsb { key, state }, key, Kind::Bsb)
            }
            Self::Attach(detached) => {
                let key = detached.keys.id();
                if index.assignment_slot(key).is_some() || detached.slot > assignments.len() {
                    return Err(EditError::HistoryStateMismatch);
                }
                assignments.insert(detached.slot, detached.assignment.clone());
                index.insert(None, detached.slot, detached.keys.clone());
                let restore_as = detached.restore_as;
                (Self::Detach { key, restore_as }, key, restore_as)
            }
            Self::Detach { key, restore_as } => {
                let slot = assignment_slot(index, key)?;
                let keys = index.remove(key).ok_or(EditError::HistoryStateMismatch)?;
                let assignment = assignments.remove(slot);
                let detached = DetachedAssignment {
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
            Self::Id { key, id, channel } => {
                let slot = assignment_slot(index, key)?;
                // The saved mixer position is trusted only at this history state.
                let channel = channel
                    .map(|channel| channel.swap(&mut project.mixer))
                    .transpose()?;
                let id = mem::replace(&mut assignments[slot].id, id);
                (Self::Id { key, id, channel }, key, Kind::Renumber)
            }
            Self::Name { key, name } => {
                let instrument = &mut assignments[assignment_slot(index, key)?].instrument;
                // BlueX7 serializes the name on the voice itself as well.
                if let Some(voice) = &mut instrument.blue_x7 {
                    voice.name.clone_from(&name);
                }
                let name = mem::replace(&mut instrument.name, name);
                (Self::Name { key, name }, key, Kind::Rename)
            }
        })
    }
}
