//! Atomic edits of placed phrases and shared SoundObject definitions.
mod clipboard;
mod machines;
mod replacement;
mod transform;
pub use transform::SelectionTransform;

use super::{
    Content, Object, Score,
    library::edit as library,
    nodes::{ScoreNode, ScoreNodeKind},
    placement::{
        Coordinate,
        edit::{checked_end, coordinate_at},
    },
    structure::{LayerPosition, edit_layer},
};
use crate::project::{
    ChangeKind, CompileHost, EditError, HistoryState, HostRequest, PlacementKey, ProjectDocument,
    ProjectOperation,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
    host::Session,
    operation::{named, named_patch},
};
pub use clipboard::{ScoreClipboard, ScoreClipboardEntry};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

macro_rules! clipboard_fields {
    ($name:ident { $($field:ident : $type:ty),+ $(,)? }) => {
        #[derive(Retained, Clone, Debug, PartialEq, serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(pub $field: $type),+
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                struct Fields {
                    $($field: $type),+
                }
                let Fields { $($field),+ } = named(deserializer)?;
                Ok(Self { $($field),+ })
            }
        }
    };
}
pub(super) use clipboard_fields;

clipboard_fields!(SelectionMove {
    target: String,
    layer: String
});

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SelectionEdit {
    SetSubjectiveDurationToObjective {
        targets: Vec<String>,
    },
    ConvertToMachine {
        target: String,
    },
    PasteBsbAsMachine {
        layer: String,
        start: f64,
        clipboard: crate::project::InstrumentClipboard,
    },
    PasteAsPolyObject {
        layer: String,
        start: f64,
        clipboard: ScoreClipboard,
    },
    ReplaceWithBuffer {
        targets: Vec<String>,
        clipboard: ScoreClipboard,
    },
    /// Import one detached audioClip XML payload. Hosts own the clipboard
    /// provenance check and all authorization to read referenced media.
    ReplaceTrackAudio {
        targets: Vec<String>,
        xml: String,
    },
    Transform {
        targets: Vec<String>,
        #[serde(deserialize_with = "named")]
        transform: SelectionTransform,
    },
    ConvertToPolyObject {
        targets: Vec<String>,
        layer: String,
    },
    Move {
        moves: Vec<SelectionMove>,
        delta: f64,
    },
    Remove {
        targets: Vec<String>,
    },
    Paste {
        clipboard: ScoreClipboard,
        layer: String,
        start: f64,
    },
    AddShared {
        xml: String,
    },
    ReplaceShared {
        id: String,
        xml: String,
    },
    RemoveShared {
        id: String,
    },
    InsertShared {
        id: String,
        layer: String,
        start: f64,
        linked: bool,
    },
    InsertSoundObject {
        xml: String,
        layer: String,
        start: f64,
    },
}

impl SelectionEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Transform { transform, .. } => transform.label(),
            Self::SetSubjectiveDurationToObjective { .. } => {
                "Set Subjective Time to Objective Time"
            }
            Self::ConvertToMachine { .. } => "Convert to Machine",
            Self::PasteBsbAsMachine { .. } => "Paste BSB As Machine",
            Self::PasteAsPolyObject { .. } => "Paste as PolyObject",
            Self::ReplaceTrackAudio { .. } => "Replace Track Audio from Buffer",
            Self::ReplaceWithBuffer { .. } => "Replace with SoundObject in Buffer",
            Self::ConvertToPolyObject { .. } => "Convert to PolyObject",
            Self::Move { .. } => "Move Score Objects",
            Self::Remove { .. } => "Remove Score Objects",
            Self::Paste { .. } => "Paste Score Objects",
            Self::AddShared { .. } => "Add Project SoundObject",
            Self::ReplaceShared { .. } => "Edit Project SoundObject",
            Self::RemoveShared { .. } => "Remove Project SoundObject",
            Self::InsertShared { linked: true, .. } => "Insert Shared SoundObject",
            Self::InsertShared { linked: false, .. } | Self::InsertSoundObject { .. } => {
                "Insert Library SoundObject"
            }
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct SelectionPatch {
    pub document: String,
    pub revision: u32,
    pub op: SelectionEdit,
}

named_patch! { SelectionPatch {
    #[serde(deserialize_with = "named")]
    op: SelectionEdit,
} }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SelectionChange {
    Moved { targets: Vec<String> },
    Added { targets: Vec<String> },
    Removed { targets: Vec<String> },
    SharedDefinition { id: String },
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum SelectionAction {
    Edit(SelectionEdit),
    History(SelectionHistory),
}

/// A private duration swap bound to the exact snapshot used for generation.
/// No wire patch can supply measured values.
#[derive(Retained, Clone, Debug)]
pub struct ObjectiveDurationsPatch {
    pub(in crate::project) document: String,
    pub(in crate::project) revision: u32,
    pub(in crate::project) history_state: HistoryState,
    pub(in crate::project) values: SelectionHistory,
}

/// Only the originating snapshot or its linear history may apply these values.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct SelectionHistory(Inverse);

#[derive(Retained, Clone, Debug)]
enum Inverse {
    Replace {
        remove: Arc<[NodeId]>,
        restore: Arc<[Detached]>,
    },
    Duration(Arc<[transform::DurationEdit]>),
    Audio(Arc<[replacement::AudioSwap]>),
    Transform(Arc<[transform::StartEdit]>),
    Move(Arc<[Relocation]>),
    Remove(Arc<[NodeId]>),
    Restore(Arc<[Detached]>),
    Definition(library::DefinitionHistory),
}

#[derive(Retained, Clone, Copy, Debug)]
struct Relocation {
    key: NodeId,
    layer: NodeId,
    start: Coordinate,
    // A new command retains its current slot on the same layer and appends
    // across layers. History carries the exact slot and clip boundary.
    position: Option<LayerPosition>,
}

#[derive(Retained, Clone, Debug)]
struct Detached {
    keys: DetachedKeys,
    object: Object,
    layer: NodeId,
    position: LayerPosition,
}

struct Source {
    key: NodeId,
    layer: NodeId,
    path: Vec<usize>,
    input: usize,
}

pub(super) struct Surface {
    layers: Vec<NodeId>,
    rows: HashMap<NodeId, usize>,
}

impl Surface {
    pub(super) fn for_layer(index: &IdentityIndex, layer: NodeId) -> Result<Self, EditError> {
        let path = layer_path(index, layer)?;
        let layers: Vec<_> = if path.len() == 2 {
            index
                .groups()
                .iter()
                .flat_map(|key| index.children(*key))
                .copied()
                .collect()
        } else {
            let mut parent = index.groups()[path[0]];
            for &slot in &path[1..path.len() - 1] {
                parent = index.children(parent)[slot];
            }
            index.children(parent).to_vec()
        };
        let rows = layers
            .iter()
            .enumerate()
            .map(|(row, &key)| (key, row))
            .collect();
        Ok(Self { layers, rows })
    }

    pub(super) fn row(&self, layer: NodeId) -> Result<usize, EditError> {
        self.rows
            .get(&layer)
            .copied()
            .ok_or(EditError::MixedScoreSurfaces)
    }
}

impl ProjectDocument {
    pub fn score_selection_placement_key(&self, target: &str) -> Option<PlacementKey> {
        let key = target_key(
            &self.document,
            target.strip_prefix("placement:").unwrap_or(target),
        )?;
        let path = self.identities.score_path(key, Kind::Placement)?;
        let object = selection_object(&self.current.as_ref()?.score, &path).ok()?;
        (placement_target_id(&self.document, key, object) == target)
            .then(|| PlacementKey::new(&Arc::from(self.document.as_str()), key))
    }

    pub fn selection_patch(&self, op: SelectionEdit) -> SelectionPatch {
        SelectionPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    /// Explicit worker-only alternative to the host-free selection edit.
    /// The caller authorizes each request, bounds and cancels active host work,
    /// and rechecks grants and selection before submitting the returned command.
    /// Neither the callback nor the cancellation flag enters project history.
    pub fn prepare_objective_durations_with_host(
        &self,
        targets: &[String],
        host: &mut CompileHost<'_>,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Option<ProjectOperation>, EditError> {
        let score = &self
            .compilable()
            .map_err(|_| EditError::ObjectiveDurationUnavailable)?
            .score;
        let (mut sources, _) = resolve_selection(
            score,
            &self.identities,
            &self.document,
            targets.iter().map(String::as_str),
        )?;
        // Host requests must follow the captured order, even across rows.
        sources.sort_by_key(|source| source.input);
        let mut request = |input| {
            if cancelled.load(Ordering::Acquire) {
                return Err("Measurement cancelled.".into());
            }
            // A Machine carries its command line as script input even for
            // Python and Clojure. Only the language selects an executable.
            if let HostRequest::Script { language, .. } = &input
                && !matches!(language.as_str(), "javascript" | "python" | "clojure")
            {
                return Err("External commands are unavailable for measurement.".into());
            }
            host(input)
        };
        let mut session = Session {
            callback: Some(&mut request),
            python_processor: true,
            cancelled: Some(cancelled.clone()),
            ..Session::default()
        };
        let plan = transform::prepare_objective_durations(score, &sources, &mut session)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(EditError::ObjectiveDurationUnavailable);
        }
        Ok((!plan.is_empty()).then(|| {
            ProjectOperation::ObjectiveDurations(ObjectiveDurationsPatch {
                document: self.document.clone(),
                revision: self.revision,
                history_state: self.history_state(),
                values: SelectionHistory(Inverse::Duration(plan.into())),
            })
        }))
    }

    pub(in crate::project) fn swap_selection(
        &mut self,
        action: &mut SelectionAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let score = &mut project.score;
        let index = &mut self.identities;
        let document = &self.document;
        let (inverse, change) = match action {
            SelectionAction::Edit(SelectionEdit::SetSubjectiveDurationToObjective { targets }) => {
                let (sources, _) =
                    resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
                let plan = transform::prepare_objective_durations(
                    score,
                    &sources,
                    &mut Session::default(),
                )?;
                if plan.is_empty() {
                    return Ok(None);
                }
                duration_change(score, index, document, &plan)
            }
            SelectionAction::Edit(SelectionEdit::ConvertToMachine { target }) => {
                machines::convert(score, index, document, target)?
            }
            SelectionAction::Edit(SelectionEdit::PasteBsbAsMachine {
                layer,
                start,
                clipboard,
            }) => machines::paste_bsb(project, index, document, layer, *start, clipboard)?,
            SelectionAction::Edit(SelectionEdit::PasteAsPolyObject {
                layer,
                start,
                clipboard,
            }) => replacement::paste_group(score, index, document, layer, *start, clipboard)?,
            SelectionAction::Edit(SelectionEdit::ReplaceWithBuffer { targets, clipboard }) => {
                replacement::replace_selection(score, index, document, targets, clipboard)?
            }
            SelectionAction::Edit(SelectionEdit::ReplaceTrackAudio { targets, xml }) => {
                let plan = replacement::prepare_audio(project, index, document, targets, xml)?;
                let branches =
                    index.allocate_score_branches(plan.iter().map(|(source, clip)| {
                        ScoreNode(ScoreNodeKind::Clip {
                            clip,
                            slot: source.path[2],
                        })
                    }))?;
                let swaps = plan
                    .into_iter()
                    .zip(branches)
                    .map(|((source, clip), keys)| replacement::AudioSwap {
                        layer: source.layer,
                        slot: source.path[2],
                        keys,
                        clip,
                    });
                replacement::swap_audio(&mut project.score, index, document, swaps)
            }
            SelectionAction::Edit(SelectionEdit::Transform { targets, transform }) => {
                let (sources, _) = resolve_targets(
                    score,
                    index,
                    document,
                    targets.iter().map(String::as_str),
                    true,
                )?;
                let plan = transform.plan(project, &sources)?;
                let score = &mut project.score;
                if plan.is_empty() {
                    return Ok(None);
                }
                transform::apply_starts(score, index, document, &plan)
            }
            SelectionAction::Edit(SelectionEdit::ConvertToPolyObject { targets, layer }) => {
                transform::group(score, index, document, targets, layer)?
            }
            SelectionAction::Edit(SelectionEdit::Move { moves, delta }) => {
                let (source, surface) = resolve_selection(
                    score,
                    index,
                    document,
                    moves.iter().map(|movement| movement.target.as_str()),
                )?;
                let plan = prepare_move(score, index, document, &source, &surface, moves, *delta)?;
                if plan.is_empty() {
                    return Ok(None);
                }
                let inverse = relocate(score, index, &plan);
                let targets =
                    target_ids(score, index, document, source.iter().map(|item| item.key));
                (
                    Inverse::Move(inverse.into()),
                    SelectionChange::Moved { targets },
                )
            }
            SelectionAction::Edit(SelectionEdit::Remove { targets }) => {
                let (source, _) =
                    resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
                for item in &source {
                    require_removable(selection_object(score, &item.path)?)?;
                }
                let keys = source.iter().map(|item| item.key).collect::<Vec<_>>();
                remove(score, index, document, &keys)
            }
            SelectionAction::Edit(SelectionEdit::Paste {
                clipboard,
                layer,
                start,
            }) => {
                let layer = parse_layer(document, layer)?;
                let copies = clipboard.prepare_paste(score, index, document, layer, *start)?;
                let keys = index.allocate_score_branches(
                    copies
                        .iter()
                        .map(|(_, object)| ScoreNode(ScoreNodeKind::Placement(object))),
                )?;
                let mut added = Vec::with_capacity(copies.len());
                for ((layer, object), keys) in copies.into_iter().zip(keys) {
                    added.push(keys.id());
                    let position = current_layer(score, index, layer).append_position();
                    attach(
                        score,
                        index,
                        Detached {
                            keys,
                            object,
                            layer,
                            position,
                        },
                    );
                }
                let targets = target_ids(score, index, document, added.iter().copied());
                (
                    Inverse::Remove(added.into()),
                    SelectionChange::Added { targets },
                )
            }
            SelectionAction::Edit(SelectionEdit::AddShared { xml }) => {
                let (inverse, id) = library::add_definition(score, index, xml)?;
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::ReplaceShared { id, xml }) => {
                let Some((inverse, id)) = library::replace_definition(project, id, xml)? else {
                    return Ok(None);
                };
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::RemoveShared { id }) => {
                let (inverse, id) = library::remove_definition(project, id)?;
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::InsertShared {
                id,
                layer,
                start,
                linked,
            }) => {
                let layer = parse_layer(document, layer)?;
                let path = layer_path(index, layer)?;
                let object = library::prepare_shared_placement(score, id, &path, *start, *linked)?;
                append_object(score, index, document, layer, object)?
            }
            SelectionAction::Edit(SelectionEdit::InsertSoundObject { xml, layer, start }) => {
                let layer = parse_layer(document, layer)?;
                let path = layer_path(index, layer)?;
                let object = library::prepare_standalone_placement(score, xml, &path, *start)?;
                append_object(score, index, document, layer, object)?
            }
            SelectionAction::History(SelectionHistory(inverse)) => match inverse {
                Inverse::Replace { remove, restore } => {
                    transform::replace(score, index, document, remove, restore)
                }
                Inverse::Audio(plan) => {
                    replacement::swap_audio(score, index, document, plan.iter().cloned())
                }
                Inverse::Duration(plan) => duration_change(score, index, document, plan),
                Inverse::Transform(plan) => transform::apply_starts(score, index, document, plan),
                Inverse::Move(plan) => {
                    let inverse = relocate(score, index, plan);
                    let targets =
                        target_ids(score, index, document, plan.iter().map(|step| step.key));
                    (
                        Inverse::Move(inverse.into()),
                        SelectionChange::Moved { targets },
                    )
                }
                Inverse::Remove(keys) => remove(score, index, document, keys),
                Inverse::Restore(detached) => {
                    let keys = detached
                        .iter()
                        .map(|item| item.keys.id())
                        .collect::<Vec<_>>();
                    for item in detached.iter() {
                        attach(score, index, item.clone());
                    }
                    let targets = detached
                        .iter()
                        .map(|item| placement_target_id(document, item.keys.id(), &item.object))
                        .collect();
                    (
                        Inverse::Remove(keys.into()),
                        SelectionChange::Added { targets },
                    )
                }
                Inverse::Definition(history) => {
                    let (inverse, id) = history.replay(score);
                    (
                        Inverse::Definition(inverse),
                        SelectionChange::SharedDefinition { id },
                    )
                }
            },
        };
        // Per-resource checks cannot see the remaining document-wide XML
        // and diagnostic-path budgets. Roll back an oversized splice before
        // publishing its history entry. Allocated identities never rewind.
        if matches!(
            action,
            SelectionAction::Edit(
                SelectionEdit::ReplaceWithBuffer { .. }
                    | SelectionEdit::ReplaceTrackAudio { .. }
                    | SelectionEdit::PasteAsPolyObject { .. }
                    | SelectionEdit::Paste { .. }
                    | SelectionEdit::ConvertToPolyObject { .. }
                    | SelectionEdit::PasteBsbAsMachine { .. }
                    | SelectionEdit::ConvertToMachine { .. }
            )
        ) && project.checked_save_xml().is_err()
        {
            match &inverse {
                Inverse::Replace { remove, restore } => {
                    transform::replace(&mut project.score, index, document, remove, restore);
                }
                Inverse::Audio(plan) => {
                    replacement::swap_audio(
                        &mut project.score,
                        index,
                        document,
                        plan.iter().cloned(),
                    );
                }
                Inverse::Remove(keys) => {
                    remove(&mut project.score, index, document, keys);
                }
                _ => unreachable!("creation and replacement always record the added keys"),
            }
            index.debug_validate(project);
            return Err(EditError::LayerXmlLimit);
        }
        index.debug_validate(project);
        *action = SelectionAction::History(SelectionHistory(inverse));
        Ok(Some(ChangeKind::Selection(change)))
    }
}

fn append_object(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    layer: NodeId,
    object: Object,
) -> Result<(Inverse, SelectionChange), EditError> {
    let keys = index.allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))?;
    let id = keys.id();
    let target = placement_target_id(document, id, &object);
    let position = current_layer(score, index, layer).append_position();
    attach(
        score,
        index,
        Detached {
            keys,
            object,
            layer,
            position,
        },
    );
    Ok((
        Inverse::Remove(Arc::from([id])),
        SelectionChange::Added {
            targets: vec![target],
        },
    ))
}

fn placement_target_id(document: &str, key: NodeId, object: &Object) -> String {
    if matches!(object.content, Content::Generic(_)) {
        key.score_target_id(document)
    } else {
        PlacementKey::new(&Arc::from(document), key).to_opaque_id()
    }
}

fn target_ids(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    keys: impl Iterator<Item = NodeId>,
) -> Vec<String> {
    keys.map(|key| {
        let path = index
            .score_path(key, Kind::Placement)
            .expect("attached selection key");
        placement_target_id(
            document,
            key,
            score
                .placed_object(&path)
                .expect("attached selection object"),
        )
    })
    .collect()
}

fn duration_change(
    score: &mut Score,
    index: &IdentityIndex,
    document: &str,
    plan: &[transform::DurationEdit],
) -> (Inverse, SelectionChange) {
    let inverse = transform::swap_durations(score, index, plan);
    let targets = target_ids(score, index, document, plan.iter().map(|change| change.key));
    (
        Inverse::Duration(inverse.into()),
        SelectionChange::Moved { targets },
    )
}

pub(super) fn selection_object<'a>(
    score: &'a Score,
    path: &[usize],
) -> Result<&'a Object, EditError> {
    if score.in_pattern_group(path) {
        return Err(EditError::PatternPlacement);
    }
    score
        .placed_object(path)
        .ok_or(EditError::MissingScoreTarget)
}

pub(super) fn parse_layer(document: &str, layer: &str) -> Result<NodeId, EditError> {
    layer
        .strip_prefix("layer:")
        .and_then(|id| target_key(document, id))
        .ok_or(EditError::InvalidLayerTarget)
}

pub(super) fn layer_path(index: &IdentityIndex, layer: NodeId) -> Result<Vec<usize>, EditError> {
    index
        .score_path(layer, Kind::Layer)
        .ok_or(EditError::MissingLayerTarget)
}

fn require_destination(score: &Score, path: &[usize]) -> Result<(), EditError> {
    if score.in_pattern_group(path) {
        return Err(EditError::PatternPlacement);
    }
    if !score.accepts_new_phrase(path) {
        return Err(EditError::LayerXmlLimit);
    }
    Ok(())
}

fn resolve_selection<'a>(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    targets: impl Iterator<Item = &'a str>,
) -> Result<(Vec<Source>, Surface), EditError> {
    resolve_targets(score, index, document, targets, false)
}

// Clip-aware commands validate the accepted kinds after resolving the entire selection.
fn resolve_targets<'a>(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    targets: impl Iterator<Item = &'a str>,
    allow_clips: bool,
) -> Result<(Vec<Source>, Surface), EditError> {
    let mut selection = Vec::new();
    let mut seen = HashSet::new();
    for (input, target) in targets.enumerate() {
        if allow_clips && let Some(id) = target.strip_prefix("clip:") {
            let key = target_key(document, id).ok_or(EditError::InvalidClipTarget)?;
            if !seen.insert(key) {
                return Err(EditError::DuplicateScoreTarget);
            }
            let path = index
                .score_path(key, Kind::Clip)
                .ok_or(EditError::MissingClipTarget)?;
            let [group, row, _] = path.as_slice() else {
                return Err(EditError::MissingClipTarget);
            };
            let layer = index.children(index.groups()[*group])[*row];
            selection.push(Source {
                key,
                layer,
                path,
                input,
            });
            continue;
        }
        let key = target_key(
            document,
            target.strip_prefix("placement:").unwrap_or(target),
        )
        .ok_or(EditError::InvalidScoreTarget)?;
        if !seen.insert(key) {
            return Err(EditError::DuplicateScoreTarget);
        }
        let (layer, _) = index
            .placement_slot(key)
            .ok_or(EditError::MissingScoreTarget)?;
        let path = index
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingScoreTarget)?;
        let object = selection_object(score, &path)?;
        if placement_target_id(document, key, object) != target {
            return Err(EditError::InvalidScoreTarget);
        }
        selection.push(Source {
            key,
            layer,
            path,
            input,
        });
    }
    let first = selection.first().ok_or(EditError::EmptyScoreSelection)?;
    let surface = Surface::for_layer(index, first.layer)?;
    for item in &selection {
        surface.row(item.layer)?;
    }
    selection.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((selection, surface))
}

fn require_removable(object: &Object) -> Result<(), EditError> {
    if matches!(object.content, Content::Generic(_)) || object.can_remove_structure() {
        Ok(())
    } else {
        Err(EditError::LinkedScoreStructure)
    }
}

fn prepare_move(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    sources: &[Source],
    surface: &Surface,
    moves: &[SelectionMove],
    delta: f64,
) -> Result<Vec<Relocation>, EditError> {
    let mut row_offset = None;
    let mut plan = Vec::with_capacity(sources.len());
    let mut changed = false;
    let context = &score.context;
    for source in sources {
        let layer = parse_layer(document, &moves[source.input].layer)?;
        let path = layer_path(index, layer)?;
        let offset = surface.row(layer)? as i64 - surface.row(source.layer)? as i64;
        if row_offset
            .replace(offset)
            .is_some_and(|previous| previous != offset)
        {
            return Err(EditError::InconsistentSelectionMove);
        }
        if layer != source.layer {
            require_destination(score, &path)?;
        }
        let object = selection_object(score, &source.path)?;
        if layer != source.layer {
            library::validate_placement_references(score, &path, object)?;
        }
        let fields = &object.basic;
        let start = coordinate_at(fields.start, fields.start.beats + delta, false, context)?;
        checked_end(start.beats, fields.duration.beats, context)?;
        changed |= layer != source.layer || start != fields.start;
        plan.push(Relocation {
            key: source.key,
            layer,
            start,
            position: None,
        });
    }
    Ok(if changed { plan } else { vec![] })
}

fn current_layer<'a>(
    score: &'a mut Score,
    index: &IdentityIndex,
    layer: NodeId,
) -> &'a mut super::SoundLayer {
    edit_layer(score, index, layer).expect("validated score layer")
}

fn detach(score: &mut Score, index: &mut IdentityIndex, key: NodeId) -> Detached {
    let (layer, slot) = index.placement_slot(key).expect("validated score target");
    let (position, object) = current_layer(score, index, layer).remove_placement(slot);
    let keys = index.remove(key).expect("validated score placement key");
    Detached {
        keys,
        object,
        layer,
        position,
    }
}

fn attach(score: &mut Score, index: &mut IdentityIndex, item: Detached) {
    let layer = current_layer(score, index, item.layer);
    layer.insert_placement(item.position, item.object);
    index.insert(Some(item.layer), item.position.slot, item.keys);
}

fn remove(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    keys: &[NodeId],
) -> (Inverse, SelectionChange) {
    let mut detached = keys
        .iter()
        .rev()
        .map(|&key| detach(score, index, key))
        .collect::<Vec<_>>();
    detached.reverse();
    let targets = detached
        .iter()
        .map(|item| placement_target_id(document, item.keys.id(), &item.object))
        .collect();
    (
        Inverse::Restore(detached.into()),
        SelectionChange::Removed { targets },
    )
}

fn relocate(score: &mut Score, index: &mut IdentityIndex, plan: &[Relocation]) -> Vec<Relocation> {
    // A uniform row offset preserves order both before and after the move.
    // Detaching in reverse authored order preserves the saved slots and the
    // corresponding clip gaps, even after contiguous removals.
    let mut detached = plan
        .iter()
        .rev()
        .map(|step| detach(score, index, step.key))
        .collect::<Vec<_>>();
    detached.reverse();
    let mut inverse = Vec::with_capacity(plan.len());
    for (step, mut item) in plan.iter().zip(detached) {
        let original_start = std::mem::replace(&mut item.object.basic.start, step.start);
        inverse.push(Relocation {
            key: step.key,
            layer: item.layer,
            start: original_start,
            position: Some(item.position),
        });
        if let Some(position) = step.position {
            item.position = position;
        } else if item.layer != step.layer {
            item.position = current_layer(score, index, step.layer).append_position();
        }
        item.layer = step.layer;
        attach(score, index, item);
    }
    inverse
}
