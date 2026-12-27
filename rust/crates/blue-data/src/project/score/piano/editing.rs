//! Detached piano roll projections and reversible note edits in authored order.
mod clipboard;
mod fields;
mod groups;
mod note_details;
mod properties;
mod scale;

use super::{
    super::{Content, Object, nodes::ScoreNodeMut},
    Event, Piano,
};
use crate::project::{
    BlueLiveSlot, ChangeKind, ClipsSlot, EditError, PianoNoteKey, ProjectDocument,
    editing::identity::{NodeId, NoteAllocator},
    midi::Scale,
    operation::{named, named_patch},
    timing::{DISPLAYS, SNAP_VALUES, snap_step},
};
pub use clipboard::{PianoNoteClipboard, PianoNotePaste};
use fields::FieldHistory;
pub use fields::{PianoFieldDefinition, PianoFieldType};
use groups::GroupHistory;
pub use groups::{PianoNoteMove, PianoNoteResize};
use note_details::NoteDetailsHistory;
pub use note_details::{PianoFieldValue, PianoNoteDetails};
use properties::Properties;
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PianoRollTarget {
    pub id: String,
    pub name: String,
}

/// Stable roll IDs are unique within an owner family. Slots can change on a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PianoRollOwner {
    Placement,
    PatternSource,
    BlueLive,
    Clips,
    Resource,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoRollProjection {
    /// Runtime identity for detached note transfers. The wire API selects the owner by operation.
    #[serde(skip)]
    pub owner: PianoRollOwner,
    pub id: String,
    /// Notes in authored order. Each index is valid only at this revision.
    pub notes: Vec<PianoNoteProjection>,
    /// Details in the same authored order and revision as `notes`.
    pub note_details: Vec<PianoNoteDetails>,
    pub degrees: usize,
    pub midi: bool,
    pub duration_beats: f64,
    /// Authored horizontal scale in pixels per beat.
    pub pixel_second: i64,
    pub note_height: i64,
    pub snap_enabled: bool,
    pub snap_value: String,
    pub snap_beats: Option<f64>,
    pub use_global_ruler: bool,
    /// Authored local format, retained while the roll follows the project ruler.
    pub primary_time_display: String,
    pub secondary_ruler_enabled: bool,
    pub secondary_time_display: String,
    /// Resolved ruler rows. Inheritance never overwrites the local settings.
    pub effective_primary_time_display: String,
    /// None when the active ruler has only one row.
    pub effective_secondary_time_display: Option<String>,
    pub template: String,
    pub instrument_id: String,
    pub scale_name: String,
    pub base_frequency: f64,
    pub pch_generation_method: i64,
    pub transposition: i64,
    pub field_definitions: Vec<PianoFieldDefinition>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoNoteProjection {
    pub start: f64,
    pub duration: f64,
    pub octave: i64,
    pub scale_degree: i64,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PianoRollZoom {
    HorizontalIn,
    HorizontalOut,
    VerticalIn,
    VerticalOut,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PianoRollEdit {
    /// Move one note to an absolute pitch and start in roll-local beats.
    MoveNote {
        index: usize,
        start: f64,
        octave: i64,
        scale_degree: i64,
    },
    /// Resize one note by setting its start and duration in roll-local beats.
    ResizeNote {
        index: usize,
        start: f64,
        duration: f64,
    },
    /// Append a note using the roll's template and custom-field defaults.
    AddNote {
        start: f64,
        duration: f64,
        octave: i64,
        scale_degree: i64,
    },
    /// Remove one note at the current revision's authored index.
    RemoveNote { index: usize },
    /// Move distinct notes in one history step.
    MoveNotes { notes: Vec<PianoNoteMove> },
    /// Resize distinct notes in one history step.
    ResizeNotes { notes: Vec<PianoNoteResize> },
    /// Remove distinct notes while preserving the authored order of survivors.
    RemoveNotes { indices: Vec<usize> },
    /// Append an absolute phrase with complete authored note payloads.
    PasteNotes { notes: Vec<PianoNotePaste> },
    /// Replace the editable roll settings without altering the scale ratios or notes.
    SetProperties {
        instrument_id: String,
        template: String,
        base_frequency: f64,
        pch_generation_method: i64,
        transposition: i64,
    },
    /// Set the roll's independent snap toggle and grid step.
    SetSnap { enabled: bool, value: String },
    /// Set ruler inheritance and the authored local settings in one edit.
    SetRuler {
        use_global_ruler: bool,
        primary_time_display: String,
        secondary_ruler_enabled: bool,
        secondary_time_display: String,
    },
    /// Step the roll's own display scale by the editor's zoom increment.
    Zoom { direction: PianoRollZoom },
    /// Replace the tuning from Scala text while preserving authored note coordinates.
    ImportScale { text: String },
    /// Restore the canonical 12TET tuning, including its base frequency.
    ResetScale {},
    /// Append a field and initialize it on every authored note.
    AddField {
        #[serde(deserialize_with = "named")]
        definition: PianoFieldDefinition,
    },
    /// Replace one definition while preserving every attached note value.
    UpdateField {
        index: usize,
        #[serde(deserialize_with = "named")]
        definition: PianoFieldDefinition,
    },
    /// Remove one definition and its attached note values.
    RemoveField { index: usize },
    /// Move one definition to its final authored index.
    MoveField { index: usize, to: usize },
    /// Replace one note's template. Empty text or the roll template inherits.
    SetNoteTemplate { index: usize, template: String },
    /// Set one field on distinct notes at the patch's revision.
    SetFieldValues {
        field: usize,
        values: Vec<PianoFieldValue>,
    },
}

impl PianoRollEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::MoveNote { .. } => "Move Piano Roll Note",
            Self::ResizeNote { .. } => "Resize Piano Roll Note",
            Self::AddNote { .. } => "Add Piano Roll Note",
            Self::RemoveNote { .. } => "Remove Piano Roll Note",
            Self::MoveNotes { .. } => "Move Piano Roll Notes",
            Self::ResizeNotes { .. } => "Resize Piano Roll Notes",
            Self::RemoveNotes { .. } => "Remove Piano Roll Notes",
            Self::PasteNotes { .. } => "Paste Piano Roll Notes",
            Self::SetProperties { .. } => "Edit Piano Roll Properties",
            Self::SetSnap { .. } => "Change Piano Roll Snap",
            Self::SetRuler { .. } => "Configure Piano Roll Ruler",
            Self::Zoom { .. } => "Zoom Piano Roll",
            Self::ImportScale { .. } => "Import Piano Roll Scale",
            Self::ResetScale {} => "Reset Piano Roll Scale",
            Self::AddField { .. } => "Add Piano Roll Field",
            Self::UpdateField { .. } => "Edit Piano Roll Field",
            Self::RemoveField { .. } => "Remove Piano Roll Field",
            Self::MoveField { .. } => "Move Piano Roll Field",
            Self::SetNoteTemplate { .. } => "Edit Piano Roll Note Template",
            Self::SetFieldValues { .. } => "Edit Piano Roll Field Values",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct PianoRollPatch {
    pub document: String,
    pub revision: u32,
    /// The opaque placement ID from the roll projection or keyed timeline.
    pub target: String,
    pub op: PianoRollEdit,
}

named_patch! { PianoRollPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: PianoRollEdit,
} }

/// A direct PianoRoll source is addressed by its owning Pattern row and source key.
#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct PatternSourcePianoRollPatch {
    pub document: String,
    pub revision: u32,
    pub row: String,
    pub target: String,
    pub op: PianoRollEdit,
}

named_patch! { PatternSourcePianoRollPatch {
    row: String,
    target: String,
    #[serde(deserialize_with = "named")]
    op: PianoRollEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct PianoRollAction(Action);

#[derive(Retained, Clone, Debug)]
enum Action {
    Edit(PianoRollEdit),
    RestorePosition {
        index: usize,
        position: NotePosition,
    },
    RestoreSpan {
        index: usize,
        span: NoteSpan,
    },
    RemoveAttached {
        index: usize,
        key: NodeId,
    },
    RestoreNote {
        index: usize,
        key: NodeId,
        event: Event,
    },
    RestoreGroup(GroupHistory),
    RestoreProperties(Properties),
    RestoreZoom {
        pixel_second: i64,
        note_height: i64,
    },
    RestoreScale(Scale),
    RestoreField(FieldHistory),
    RestoreNoteDetails(NoteDetailsHistory),
}

impl PianoRollAction {
    pub(in crate::project) fn edit(&self) -> Option<&PianoRollEdit> {
        match &self.0 {
            Action::Edit(edit) => Some(edit),
            _ => None,
        }
    }
    pub(in crate::project) fn is_single_note_move(&self) -> bool {
        matches!(&self.0, Action::Edit(PianoRollEdit::MoveNote { .. }))
            || matches!(&self.0, Action::Edit(PianoRollEdit::MoveNotes { notes }) if notes.len() == 1)
    }
}

impl From<PianoRollEdit> for PianoRollAction {
    fn from(edit: PianoRollEdit) -> Self {
        Self(Action::Edit(edit))
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
struct NotePosition {
    start: f64,
    octave: i64,
    degree: i64,
}

impl From<&Event> for NotePosition {
    fn from(note: &Event) -> Self {
        Self {
            start: note.start,
            octave: note.octave,
            degree: note.degree,
        }
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
struct NoteSpan {
    start: f64,
    duration: f64,
}

impl From<&Event> for NoteSpan {
    fn from(note: &Event) -> Self {
        Self {
            start: note.start,
            duration: note.duration,
        }
    }
}

impl Piano {
    fn editor_snap_beats(&self) -> Option<f64> {
        if !self.snap {
            return None;
        }
        // The piano roll has local snapping independent of project tempo,
        // frame rate and sample rate. Match the maintained Electron editor.
        if self.snap_value == "FRAME" {
            return Some(1. / 24.);
        }
        snap_step(&self.snap_value, 44_100., 1., self.pixel as f64)
    }
}

impl ProjectDocument {
    pub fn piano_roll_patch(&self, target: String, op: PianoRollEdit) -> PianoRollPatch {
        PianoRollPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    pub fn piano_roll(&self, target: &str) -> Result<PianoRollProjection, EditError> {
        let (_, object, piano) = self.placed_piano_roll(target)?;
        self.roll_projection(PianoRollOwner::Placement, target, object, piano)
    }

    pub fn pattern_source_piano_roll_patch(
        &self,
        row: String,
        target: String,
        op: PianoRollEdit,
    ) -> PatternSourcePianoRollPatch {
        PatternSourcePianoRollPatch {
            document: self.document.clone(),
            revision: self.revision,
            row,
            target,
            op,
        }
    }

    pub fn pattern_source_piano_roll(
        &self,
        row: &str,
        target: &str,
    ) -> Result<PianoRollProjection, EditError> {
        let (_, object, piano) = self.resolve_piano_roll(Some(row), target)?;
        self.roll_projection(PianoRollOwner::PatternSource, target, object, piano)
    }

    fn roll_projection(
        &self,
        owner: PianoRollOwner,
        target: &str,
        object: &Object,
        piano: &Piano,
    ) -> Result<PianoRollProjection, EditError> {
        let state = &self
            .current
            .as_ref()
            .ok_or(EditError::NoProject)?
            .score
            .timing
            .state;
        Ok(Self::project_roll(owner, target, object, piano, state))
    }

    fn project_roll(
        owner: PianoRollOwner,
        target: &str,
        object: &Object,
        piano: &Piano,
        state: &crate::project::timing::TimeState,
    ) -> PianoRollProjection {
        let (notes, note_details) = piano
            .events
            .iter()
            .map(|note| {
                (
                    PianoNoteProjection {
                        start: note.start,
                        duration: note.duration,
                        octave: note.octave,
                        scale_degree: note.degree,
                    },
                    PianoNoteDetails {
                        note_template: note.template.clone(),
                        field_values: note.field_values_in_definition_order(),
                    },
                )
            })
            .unzip();
        let (primary, secondary) = if piano.global {
            let [primary, secondary] = state.displays();
            (
                primary,
                state.secondary_ruler_enabled().then_some(secondary),
            )
        } else {
            (
                piano.primary.as_str(),
                piano.secondary_enabled.then_some(piano.secondary.as_str()),
            )
        };
        PianoRollProjection {
            owner,
            id: target.into(),
            notes,
            note_details,
            degrees: piano.degree_count(),
            midi: piano.uses_midi(),
            duration_beats: object.basic.duration.beats,
            pixel_second: piano.pixel,
            note_height: piano.height,
            snap_enabled: piano.snap,
            snap_value: piano.snap_value.clone(),
            snap_beats: piano.editor_snap_beats(),
            use_global_ruler: piano.global,
            primary_time_display: piano.primary.clone(),
            secondary_ruler_enabled: piano.secondary_enabled,
            secondary_time_display: piano.secondary.clone(),
            effective_primary_time_display: primary.to_owned(),
            effective_secondary_time_display: secondary.map(str::to_owned),
            template: piano.template.clone(),
            instrument_id: piano.instrument.clone(),
            scale_name: piano.scale.name.clone(),
            base_frequency: piano.scale.base,
            pch_generation_method: piano.method,
            transposition: piano.transpose,
            field_definitions: piano.defs.clone(),
        }
    }

    pub fn piano_roll_targets(&self) -> Vec<PianoRollTarget> {
        self.placed_object_targets(|key, object| {
            matches!(object.content, Content::Piano(_)).then(|| PianoRollTarget {
                id: key.to_opaque_id(),
                name: object.basic.name.clone(),
            })
        })
    }

    /// Native runtime keys in the same authored order as the note projection.
    pub fn piano_note_keys(&self, target: &str) -> Result<Vec<PianoNoteKey>, EditError> {
        let (placement, _, _) = self.placed_piano_roll(target)?;
        Ok(self.roll_note_keys(self.identities.piano_note_keys(placement)))
    }

    pub fn pattern_source_piano_note_keys(
        &self,
        row: &str,
        target: &str,
    ) -> Result<Vec<PianoNoteKey>, EditError> {
        let (placement, _, _) = self.resolve_piano_roll(Some(row), target)?;
        Ok(self.roll_note_keys(self.identities.piano_note_keys(placement)))
    }

    fn roll_note_keys(&self, keys: &[NodeId]) -> Vec<PianoNoteKey> {
        let document = Arc::from(self.document.as_str());
        keys.iter()
            .map(|&key| PianoNoteKey::new(&document, key))
            .collect()
    }

    pub(super) fn placed_piano_roll(
        &self,
        target: &str,
    ) -> Result<(NodeId, &Object, &Piano), EditError> {
        self.resolve_piano_roll(None, target)
    }

    fn resolve_piano_roll(
        &self,
        source_row: Option<&str>,
        target: &str,
    ) -> Result<(NodeId, &Object, &Piano), EditError> {
        let (placement, path) = self.roll_address(source_row, target)?;
        let object = self
            .current
            .as_ref()
            .ok_or(EditError::NoProject)?
            .score
            .placed_object(&path)
            .ok_or(EditError::MissingPianoRollTarget)?;
        let Content::Piano(piano) = &object.content else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        Ok((placement, object, piano))
    }

    pub(super) fn piano_roll_address(
        &self,
        target: &str,
    ) -> Result<(NodeId, Vec<usize>), EditError> {
        self.placed_object_address(
            target,
            EditError::InvalidPianoRollTarget,
            EditError::MissingPianoRollTarget,
            EditError::UnsupportedPianoRollTarget,
        )
    }

    fn roll_address(
        &self,
        source_row: Option<&str>,
        target: &str,
    ) -> Result<(NodeId, Vec<usize>), EditError> {
        match source_row {
            Some(row) => self.pattern_source_address(row, target),
            None => self.piano_roll_address(target),
        }
    }

    pub(in crate::project) fn swap_piano_roll(
        &mut self,
        source_row: Option<&str>,
        target: &str,
        action: &mut PianoRollAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let (placement, path) = self.roll_address(source_row, target)?;
        let identities = &mut self.identities;
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
            return Err(EditError::MissingPianoRollTarget);
        };
        let Content::Piano(piano) = &mut object.content else {
            return Err(EditError::UnsupportedPianoRollTarget);
        };
        let (allocator, note_keys) = identities.piano_notes_mut(placement);
        swap_roll(piano, allocator, note_keys, action)
    }
}

impl Object {
    pub(in crate::project) fn direct_roll_projection(
        &self,
        target: &str,
        state: &crate::project::timing::TimeState,
    ) -> Result<PianoRollProjection, EditError> {
        Ok(ProjectDocument::project_roll(
            PianoRollOwner::Resource,
            target,
            self,
            self.direct_roll()?,
            state,
        ))
    }

    pub(in crate::project) fn copy_direct_notes(
        &self,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        ProjectDocument::copy_authored_notes(
            self.direct_roll()?,
            PianoRollOwner::Resource,
            target,
            indices,
        )
    }

    fn direct_roll(&self) -> Result<&Piano, EditError> {
        match &self.content {
            Content::Piano(piano) => Ok(piano),
            _ => Err(EditError::UnsupportedPianoRollTarget),
        }
    }

    pub(in crate::project) fn checked_roll_note_count(&self) -> Result<usize, EditError> {
        self.direct_roll().map(Piano::note_count)
    }

    pub(in crate::project) fn direct_roll_note_count(&self) -> usize {
        self.checked_roll_note_count().unwrap_or(0)
    }
}

impl ProjectDocument {
    pub fn blue_live_piano_roll(
        &self,
        slot: &BlueLiveSlot,
        target: &str,
    ) -> Result<PianoRollProjection, EditError> {
        let (object, _) = self.blue_live_roll_source(slot, target)?;
        self.roll_projection(
            PianoRollOwner::BlueLive,
            target,
            object,
            object.direct_roll()?,
        )
    }

    pub fn blue_live_piano_note_keys(
        &self,
        slot: &BlueLiveSlot,
        target: &str,
    ) -> Result<Vec<PianoNoteKey>, EditError> {
        let (object, keys) = self.blue_live_roll_source(slot, target)?;
        object.direct_roll()?;
        Ok(self.roll_note_keys(keys))
    }

    pub fn clips_piano_roll(
        &self,
        slot: &ClipsSlot,
        target: &str,
    ) -> Result<PianoRollProjection, EditError> {
        let (object, _) = self.clips_roll_source(slot, target)?;
        self.roll_projection(PianoRollOwner::Clips, target, object, object.direct_roll()?)
    }

    pub fn clips_piano_note_keys(
        &self,
        slot: &ClipsSlot,
        target: &str,
    ) -> Result<Vec<PianoNoteKey>, EditError> {
        let (object, keys) = self.clips_roll_source(slot, target)?;
        object.direct_roll()?;
        Ok(self.roll_note_keys(keys))
    }
}

pub(in crate::project) fn swap_direct_notes(
    object: &mut Object,
    allocator: NoteAllocator<'_>,
    keys: &mut Vec<NodeId>,
    action: &mut PianoRollAction,
    owner: ChangeKind,
) -> Result<Option<ChangeKind>, EditError> {
    let Content::Piano(piano) = &mut object.content else {
        return Err(EditError::UnsupportedPianoRollTarget);
    };
    swap_roll(piano, allocator, keys, action).map(|change| change.map(|_| owner))
}

fn swap_roll(
    piano: &mut Piano,
    allocator: NoteAllocator<'_>,
    note_keys: &mut Vec<NodeId>,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    debug_assert_eq!(piano.events.len(), note_keys.len());
    match action.0 {
        Action::Edit(PianoRollEdit::SetProperties { .. }) | Action::RestoreProperties(_) => {
            properties::swap(piano, action)
        }
        Action::Edit(PianoRollEdit::SetSnap {
            ref mut enabled,
            ref mut value,
        }) => {
            if !SNAP_VALUES.contains(&value.as_str()) {
                return Err(EditError::UnknownPianoRollSnapValue);
            }
            if *enabled == piano.snap && *value == piano.snap_value {
                return Ok(None);
            }
            mem::swap(enabled, &mut piano.snap);
            mem::swap(value, &mut piano.snap_value);
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::Edit(PianoRollEdit::SetRuler {
            ref mut use_global_ruler,
            ref mut primary_time_display,
            ref mut secondary_ruler_enabled,
            ref mut secondary_time_display,
        }) => {
            if !DISPLAYS.contains(&primary_time_display.as_str())
                || !DISPLAYS.contains(&secondary_time_display.as_str())
            {
                return Err(EditError::UnknownPianoRollTimeDisplay);
            }
            if *use_global_ruler == piano.global
                && *primary_time_display == piano.primary
                && *secondary_ruler_enabled == piano.secondary_enabled
                && *secondary_time_display == piano.secondary
            {
                return Ok(None);
            }
            mem::swap(use_global_ruler, &mut piano.global);
            mem::swap(primary_time_display, &mut piano.primary);
            mem::swap(secondary_ruler_enabled, &mut piano.secondary_enabled);
            mem::swap(secondary_time_display, &mut piano.secondary);
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::Edit(PianoRollEdit::Zoom { direction }) => {
            let (mut pixel_second, mut note_height) = (piano.pixel, piano.height);
            // XML can contain historical scales outside the editor's limits.
            // Change only the selected axis and apply its directional limit.
            match direction {
                PianoRollZoom::HorizontalIn => pixel_second = (pixel_second + 8).min(512),
                PianoRollZoom::HorizontalOut => pixel_second = (pixel_second - 8).max(16),
                PianoRollZoom::VerticalIn => note_height = (note_height + 1).min(25),
                PianoRollZoom::VerticalOut => note_height = (note_height - 1).max(5),
            }
            if (pixel_second, note_height) == (piano.pixel, piano.height) {
                return Ok(None);
            }
            action.0 = Action::RestoreZoom {
                pixel_second: mem::replace(&mut piano.pixel, pixel_second),
                note_height: mem::replace(&mut piano.height, note_height),
            };
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::RestoreZoom {
            ref mut pixel_second,
            ref mut note_height,
        } => {
            mem::swap(&mut piano.pixel, pixel_second);
            mem::swap(&mut piano.height, note_height);
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::Edit(PianoRollEdit::ImportScale { .. } | PianoRollEdit::ResetScale {})
        | Action::RestoreScale(_) => scale::swap(piano, action),
        Action::Edit(
            PianoRollEdit::AddField { .. }
            | PianoRollEdit::UpdateField { .. }
            | PianoRollEdit::RemoveField { .. }
            | PianoRollEdit::MoveField { .. },
        )
        | Action::RestoreField(_) => fields::swap(piano, action),
        Action::Edit(
            PianoRollEdit::SetNoteTemplate { .. } | PianoRollEdit::SetFieldValues { .. },
        )
        | Action::RestoreNoteDetails(_) => note_details::swap(piano, action),
        Action::Edit(
            PianoRollEdit::MoveNotes { .. }
            | PianoRollEdit::ResizeNotes { .. }
            | PianoRollEdit::RemoveNotes { .. },
        )
        | Action::RestoreGroup(_) => groups::swap(piano, note_keys, action),
        Action::Edit(PianoRollEdit::PasteNotes { ref notes }) => {
            let events = clipboard::prepare_paste(piano, notes)?;
            let keys = allocator.many(events.len())?;
            let inverse = GroupHistory::remove_appended(piano.events.len(), &keys);
            piano.events.extend(events);
            note_keys.extend(keys);
            action.0 = Action::RestoreGroup(inverse);
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::Edit(PianoRollEdit::MoveNote {
            index,
            start,
            octave,
            scale_degree,
        }) => {
            let position = NotePosition {
                start,
                octave,
                degree: scale_degree,
            };
            let note = piano.events.get(index).ok_or(EditError::PianoNoteIndex)?;
            validate_move(piano, note, position)?;
            swap_position(piano, index, position, action)
        }
        Action::RestorePosition { index, position } => {
            swap_position(piano, index, position, action)
        }
        Action::Edit(PianoRollEdit::ResizeNote {
            index,
            start,
            duration,
        }) => {
            let span = NoteSpan { start, duration };
            let note = piano.events.get(index).ok_or(EditError::PianoNoteIndex)?;
            if span == NoteSpan::from(note) {
                return Ok(None);
            }
            validate_resize(span)?;
            swap_span(piano, index, span, action)
        }
        Action::RestoreSpan { index, span } => swap_span(piano, index, span, action),
        Action::Edit(PianoRollEdit::AddNote {
            start,
            duration,
            octave,
            scale_degree,
        }) => {
            validate_resize(NoteSpan { start, duration })?;
            if start < 0. {
                return Err(EditError::InvalidPianoNoteStart);
            }
            validate_pitch(piano, octave, scale_degree)?;
            let event = Event {
                start,
                duration,
                octave,
                degree: scale_degree,
                template: None,
                values: piano
                    .defs
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        field
                            .convert(field.default_value)
                            .map(|value| (index, value))
                    })
                    .collect::<Option<_>>()
                    .ok_or(EditError::InvalidPianoNoteFieldDefault)?,
            };
            let key = allocator.one()?;
            let index = piano.events.len();
            attach_note(piano, note_keys, index, key, event, action)
        }
        Action::Edit(PianoRollEdit::RemoveNote { index })
        | Action::RemoveAttached { index, .. } => {
            let key = *note_keys.get(index).ok_or(EditError::PianoNoteIndex)?;
            if let Action::RemoveAttached { key: expected, .. } = action.0
                && key != expected
            {
                return Err(EditError::HistoryStateMismatch);
            }
            let event = piano.events.remove(index);
            note_keys.remove(index);
            action.0 = Action::RestoreNote { index, key, event };
            Ok(Some(ChangeKind::PianoRoll))
        }
        Action::RestoreNote {
            index,
            key,
            ref event,
        } => {
            let event = event.clone();
            attach_note(piano, note_keys, index, key, event, action)
        }
    }
}

fn attach_note(
    piano: &mut Piano,
    note_keys: &mut Vec<NodeId>,
    index: usize,
    key: NodeId,
    event: Event,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    if index > piano.events.len() {
        return Err(EditError::PianoNoteIndex);
    }
    piano.events.insert(index, event);
    note_keys.insert(index, key);
    action.0 = Action::RemoveAttached { index, key };
    Ok(Some(ChangeKind::PianoRoll))
}

fn swap_position(
    piano: &mut Piano,
    index: usize,
    position: NotePosition,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let event = piano
        .events
        .get_mut(index)
        .ok_or(EditError::PianoNoteIndex)?;
    let previous = NotePosition::from(&*event);
    if position == previous {
        return Ok(None);
    }
    event.start = position.start;
    event.octave = position.octave;
    event.degree = position.degree;
    action.0 = Action::RestorePosition {
        index,
        position: previous,
    };
    Ok(Some(ChangeKind::PianoRoll))
}

fn swap_span(
    piano: &mut Piano,
    index: usize,
    span: NoteSpan,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let event = piano
        .events
        .get_mut(index)
        .ok_or(EditError::PianoNoteIndex)?;
    let previous = NoteSpan::from(&*event);
    if span == previous {
        return Ok(None);
    }
    event.start = span.start;
    event.duration = span.duration;
    action.0 = Action::RestoreSpan {
        index,
        span: previous,
    };
    Ok(Some(ChangeKind::PianoRoll))
}

fn validate_resize(span: NoteSpan) -> Result<(), EditError> {
    if !span.start.is_finite()
        || !span.duration.is_finite()
        || !(span.start + span.duration).is_finite()
    {
        return Err(EditError::InvalidPianoNoteTime);
    }
    if span.duration <= 0. || span.start + span.duration <= span.start {
        return Err(EditError::InvalidPianoNoteDuration);
    }
    Ok(())
}

fn validate_move(piano: &Piano, note: &Event, position: NotePosition) -> Result<(), EditError> {
    if position.start != note.start
        && (!position.start.is_finite() || !(position.start + note.duration).is_finite())
    {
        return Err(EditError::InvalidPianoNoteTime);
    }
    if (position.octave, position.degree) != (note.octave, note.degree) {
        validate_pitch(piano, position.octave, position.degree)?;
    }
    Ok(())
}

fn validate_pitch(piano: &Piano, octave: i64, degree: i64) -> Result<(), EditError> {
    validate_grid_pitch(
        piano.degree_count() as i64,
        piano.uses_midi(),
        octave,
        degree,
    )
}

fn validate_grid_pitch(
    degrees: i64,
    midi: bool,
    octave: i64,
    degree: i64,
) -> Result<(), EditError> {
    if !(0..16).contains(&octave)
        || !(0..degrees).contains(&degree)
        || (midi && octave * 12 + degree >= 128)
    {
        return Err(EditError::InvalidPianoNotePitch);
    }
    Ok(())
}
