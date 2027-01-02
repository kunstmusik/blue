//! Revision checks, publication and linear undo shared by document commands.
//! Public wire patches carry a revision. Only an opaque inverse can revisit
//! its previous history state, and only from its exact successor.
use super::{
    EditError, PatternGridPatch, PatternRowChange, PianoRollPatch, ProjectCodeField,
    ProjectCodePatch, ProjectDocument, ProjectEdit, ProjectPatch, RenderRange, TransportPatch,
    audio_clip::AudioClipAction,
    auxiliary::BlueLiveAction,
    clips::{ClipsAction, ClipsPlacementAction},
    editing::TextOrigin,
    instrument::editing::ArrangementAction,
    markers::MarkerAction,
    mixer::MixerAction,
    opcode::{ProjectOpcodeAction, ProjectOpcodeText},
    properties::ProjectPropertiesChange,
    score::{
        automation_range::AutomationRangeAction, freeze::FreezeAction, layers::LayerAction,
        object_properties::ObjectPropertiesAction, pattern_grid::PatternGridAction,
        piano::PianoRollAction, placement::PlacementAction,
        processors::editing::NoteProcessorAction, selection::SelectionAction,
        sound_object_editing::SoundObjectAction, structure::StructureAction,
    },
    timing::TimingAction,
};
use serde::{Deserialize, Deserializer};
use std::sync::Arc;

mod live;
mod silent;
pub use live::LiveEdit;

// Reject positional arrays even for fields that Serde would normally
// deserialize from either a sequence or a map.
pub(super) fn named<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    named_with_description(d, "an object with named fields")
}

pub(super) fn named_with_description<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
    description: &'static str,
) -> Result<T, D::Error> {
    struct Named<T>(&'static str, std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Named<T> {
        type Value = T;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str(self.0)
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Named(description, std::marker::PhantomData))
}

pub(super) fn named_list<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
    struct Named<T>(#[serde(deserialize_with = "named")] T);

    Ok(Vec::<Named<T>>::deserialize(d)?
        .into_iter()
        .map(|item| item.0)
        .collect())
}

pub(super) fn string_enum<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    use serde::de::{IntoDeserializer, value::StringDeserializer};
    let text = String::deserialize(d)?;
    let deserializer: StringDeserializer<D::Error> = text.into_deserializer();
    T::deserialize(deserializer)
}

// Preserve the public patch types and their field order while keeping their
// named-only, strict envelope checks in one place.
macro_rules! named_patch {
    ($patch:ident { $($(#[$attribute:meta])* $field:ident: $type:ty),+ $(,)? }) => {
        impl<'de> Deserialize<'de> for $patch {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Fields {
                    document: String,
                    revision: u32,
                    $($(#[$attribute])* $field: $type),+
                }

                let Fields { document, revision, $($field),+ } = named(d)?;
                Ok(Self { document, revision, $($field),+ })
            }
        }
    };
}
pub(super) use named_patch;

/// Clones of the same snapshot share a token. Even an identical edit on a
/// different branch gets a fresh token. None of these tokens enter the XML.
#[derive(Retained, Clone, Debug, Default)]
pub struct HistoryState(Arc<()>);

impl PartialEq for HistoryState {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for HistoryState {}

#[derive(Retained, Clone, Debug)]
pub enum ProjectOperation {
    Text(ProjectPatch),
    ProjectCode(ProjectCodePatch),
    ProjectProperties(super::ProjectPropertiesPatch),
    ScratchPad(super::ScratchPadPatch),
    MidiInput(super::MidiInputPatch),
    BlueLive(super::BlueLivePatch),
    Clips(super::ClipsPatch),
    BlueLivePatternGrid(super::BlueLivePatternGridPatch),
    BlueLivePianoRoll(super::BlueLivePianoRollPatch),
    ClipsPianoRoll(super::ClipsPianoRollPatch),
    AudioClip(super::AudioClipPatch),
    AudioRepair(super::AudioRepairPatch),
    ClipsPlacement(super::ClipsPlacementPatch),
    ProjectOpcode(super::ProjectOpcodePatch),
    ProjectOpcodeDefinition(super::ProjectOpcodeDefinitionPatch),
    Arrangement(super::ArrangementPatch),
    Transport(TransportPatch),
    ScoreTiming(super::ScoreTimingPatch),
    Structure(super::StructurePatch),
    Freeze(super::FreezePatch),
    ObjectiveDurations(super::score::selection::ObjectiveDurationsPatch),
    Placement(super::PlacementPatch),
    Marker(super::MarkerPatch),
    Automation(super::AutomationPatch),
    AutomationRange(super::AutomationRangePatch),
    Mixer(super::MixerPatch),
    Layer(super::LayerPatch),
    Selection(super::SelectionPatch),
    ObjectProperties(super::ObjectPropertiesPatch),
    NoteProcessors(super::NoteProcessorPatch),
    SoundObject(super::SoundObjectPatch),
    PatternGrid(PatternGridPatch),
    PatternSourceGrid(super::PatternSourceGridPatch),
    PianoRoll(PianoRollPatch),
    PatternSourcePianoRoll(super::PatternSourcePianoRollPatch),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChangeKind {
    Arrangement(super::ArrangementChange),
    Text {
        title: bool,
        score: bool,
        instrument: bool,
    },
    ProjectCode(ProjectCodeField),
    ProjectProperties,
    ScratchPad,
    MidiInput,
    BlueLive,
    Clips,
    AudioClip,
    AudioAssetsRelinked,
    AudioClipMedia {
        previous: String,
        current: String,
    },
    ProjectOpcode,
    Transport,
    ScoreTiming,
    Marker,
    Automation,
    AutomationRange {
        points: bool,
        placements: bool,
    },
    Mixer,
    /// A mixer edit that also changes the visible Score headers.
    MixerAndScore,
    Placement,
    Structure(super::StructureChange),
    Selection(super::SelectionChange),
    Layer,
    ObjectProperties,
    NoteProcessors,
    SoundObject,
    Freeze {
        text_targets: Vec<String>,
    },
    PatternGrid,
    PianoRoll,
    BlueLivePatternRows {
        target: String,
        change: PatternRowChange,
    },
    PatternRows {
        target: String,
        change: PatternRowChange,
    },
}

#[derive(Retained, Debug)]
pub struct UndoRecord {
    source: HistoryState,
    destination: HistoryState,
    document: String,
    operation: UndoOperation,
    live_edit: Option<LiveEdit>,
    direction: Direction,
}

impl UndoRecord {
    /// True only for a single placement's properties or its score text.
    /// A text patch can also carry a title or instrument change, or retain
    /// a validation target even though it did not change the score.
    pub fn edits_only_score_object(&self, key: &super::PlacementKey) -> bool {
        match &self.operation {
            UndoOperation::ObjectProperties { target, .. } => *target == key.to_opaque_id(),
            UndoOperation::Text {
                target: Some(target),
                edit:
                    ProjectEdit {
                        title: None,
                        score_text: Some(_),
                        instrument: None,
                    },
            } => key.to_opaque_id().strip_prefix("placement:") == Some(target.as_str()),
            _ => false,
        }
    }

    /// A text edit immediately following a specific admitted state. Matching
    /// revision counters alone would also admit edits from another branch.
    pub(super) fn edited_clip_after<'a>(
        &self,
        doc: &'a ProjectDocument,
        prior: &HistoryState,
    ) -> Option<&'a str> {
        let UndoOperation::Clips(action) = &self.operation else {
            return None;
        };
        if self.source != doc.history_state
            || &self.destination != prior
            || !matches!(self.direction, Direction::Undo)
        {
            return None;
        }
        action.edited_text_id(doc.project()?.clips.as_ref()?)
    }
}

// Returning to the same savepoint on another branch must not revive an
// abandoned redo. Each undo issues a fresh ticket and keeps the next one in
// the returned record so the document needs only the head of the redo chain.
#[derive(Retained, Debug)]
enum Direction {
    Undo,
    Redo {
        ticket: HistoryState,
        following: Option<HistoryState>,
    },
}

#[derive(Debug)]
pub struct ProjectChange {
    pub kind: ChangeKind,
    pub inverse: UndoRecord,
}

// Only these internal payloads can carry exact coordinates and detached
// identities across history travel. Public commands never deserialize them.
#[derive(Retained, Clone, Debug)]
enum UndoOperation {
    Arrangement(ArrangementAction),
    Text {
        target: Option<String>,
        edit: ProjectEdit,
    },
    ProjectCode {
        field: ProjectCodeField,
        text: String,
    },
    ProjectProperties(ProjectPropertiesChange),
    ScratchPad(super::ScratchPadEdit),
    MidiInput(super::MidiInputEdit),
    BlueLive(BlueLiveAction),
    Clips(ClipsAction),
    BlueLivePatternGrid {
        slot: super::BlueLiveSlot,
        target: String,
        action: PatternGridAction,
    },
    BlueLivePianoRoll {
        slot: super::BlueLiveSlot,
        target: String,
        action: PianoRollAction,
    },
    ClipsPianoRoll {
        slot: super::ClipsSlot,
        target: String,
        action: PianoRollAction,
    },
    AudioClip {
        target: String,
        action: AudioClipAction,
    },
    ClipsPlacement(ClipsPlacementAction),
    AudioRepair(super::score::audio_repair::AudioRepairAction),
    ProjectOpcode {
        id: String,
        text: ProjectOpcodeText,
    },
    ProjectOpcodeDefinition(ProjectOpcodeAction),
    Transport(RenderRange),
    ScoreTiming(TimingAction),
    Structure(StructureAction),
    Freeze(FreezeAction),
    Selection(SelectionAction),
    Placement {
        target: String,
        action: PlacementAction,
    },
    Marker(MarkerAction),
    Automation(super::automation::Action),
    AutomationRange(AutomationRangeAction),
    Mixer(MixerAction),
    Layer {
        target: String,
        action: LayerAction,
    },
    NoteProcessors {
        target: super::NoteProcessorTarget,
        action: NoteProcessorAction,
    },
    ObjectProperties {
        target: String,
        action: ObjectPropertiesAction,
    },
    SoundObject {
        target: String,
        action: SoundObjectAction,
    },
    PatternGrid {
        source_row: Option<String>,
        target: String,
        action: PatternGridAction,
    },
    PianoRoll {
        source_row: Option<String>,
        target: String,
        action: PianoRollAction,
    },
}

impl ProjectOperation {
    fn into_parts(self) -> (String, u32, UndoOperation) {
        match self {
            Self::Text(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Text {
                    target: patch.target,
                    edit: patch.edit,
                },
            ),
            Self::ProjectCode(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ProjectCode {
                    field: patch.field,
                    text: patch.text,
                },
            ),
            Self::ProjectProperties(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ProjectProperties(ProjectPropertiesChange::new(patch.edit)),
            ),
            Self::ScratchPad(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ScratchPad(patch.edit),
            ),
            Self::MidiInput(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::MidiInput(patch.edit),
            ),
            Self::BlueLive(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::BlueLive(BlueLiveAction::new(patch.edit)),
            ),
            Self::BlueLivePatternGrid(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::BlueLivePatternGrid {
                    slot: patch.slot,
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::BlueLivePianoRoll(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::BlueLivePianoRoll {
                    slot: patch.slot,
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::ClipsPianoRoll(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ClipsPianoRoll {
                    slot: patch.slot,
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::Clips(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Clips(ClipsAction::Edit(patch.op)),
            ),
            Self::AudioClip(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::AudioClip {
                    target: patch.target,
                    action: AudioClipAction::Edit(patch.op),
                },
            ),
            Self::AudioRepair(patch) => {
                let (document, revision, edit) = patch.into_parts();
                (document, revision, UndoOperation::AudioRepair(edit))
            }
            Self::ClipsPlacement(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ClipsPlacement(ClipsPlacementAction::Prepare(patch.request)),
            ),
            Self::ProjectOpcode(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ProjectOpcode {
                    id: patch.id,
                    text: ProjectOpcodeText {
                        code: patch.code,
                        comments: patch.comments,
                    },
                },
            ),
            Self::ProjectOpcodeDefinition(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ProjectOpcodeDefinition(ProjectOpcodeAction::Edit(patch.edit)),
            ),
            Self::Arrangement(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Arrangement(ArrangementAction::Edit(patch.op)),
            ),
            Self::Transport(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Transport(patch.range),
            ),
            Self::ScoreTiming(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ScoreTiming(TimingAction::Edit(patch.edit)),
            ),
            Self::Automation(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Automation(super::automation::Action::Edit(patch.layer, patch.op)),
            ),
            Self::AutomationRange(patch) => (
                patch.document.clone(),
                patch.revision,
                UndoOperation::AutomationRange(AutomationRangeAction::Edit(patch)),
            ),
            Self::Mixer(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Mixer(MixerAction::Edit(patch.op)),
            ),
            Self::Marker(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Marker(MarkerAction::Edit(patch.op)),
            ),
            Self::Placement(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Placement {
                    target: patch.target,
                    action: PlacementAction::Edit(patch.op),
                },
            ),
            Self::Layer(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Layer {
                    target: patch.target,
                    action: LayerAction::Edit(patch.op),
                },
            ),
            Self::NoteProcessors(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::NoteProcessors {
                    target: patch.target,
                    action: NoteProcessorAction::Edit(patch.op),
                },
            ),
            Self::ObjectProperties(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::ObjectProperties {
                    target: patch.target,
                    action: ObjectPropertiesAction::Edit(patch.op),
                },
            ),
            Self::SoundObject(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::SoundObject {
                    target: patch.target,
                    action: SoundObjectAction::Edit(patch.op),
                },
            ),
            Self::PatternGrid(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::PatternGrid {
                    source_row: None,
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::PatternSourceGrid(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::PatternGrid {
                    source_row: Some(patch.row),
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::PianoRoll(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::PianoRoll {
                    source_row: None,
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::PatternSourcePianoRoll(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::PianoRoll {
                    source_row: Some(patch.row),
                    target: patch.target,
                    action: patch.op.into(),
                },
            ),
            Self::Selection(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Selection(SelectionAction::Edit(patch.op)),
            ),
            Self::ObjectiveDurations(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Selection(SelectionAction::History(patch.values)),
            ),
            Self::Freeze(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Freeze(patch.action),
            ),
            Self::Structure(patch) => (
                patch.document,
                patch.revision,
                UndoOperation::Structure(StructureAction::Edit(patch.op)),
            ),
        }
    }
}

impl ProjectDocument {
    pub fn history_state(&self) -> HistoryState {
        self.history_state.clone()
    }

    /// Validate every supplied target before changing any field. An unchanged
    /// command keeps the current revision and leaves the redo branch intact.
    pub fn submit(
        &mut self,
        operation: ProjectOperation,
    ) -> Result<Option<ProjectChange>, EditError> {
        // Cloned documents can diverge while retaining the same ID and revision.
        // Prepared values are valid only on the snapshot that produced them.
        let wrong_state = match &operation {
            ProjectOperation::Freeze(patch) => patch.history_state != self.history_state,
            ProjectOperation::ObjectiveDurations(patch) => {
                patch.history_state != self.history_state
            }
            _ => false,
        };
        let (document, revision, operation) = operation.into_parts();
        let next = self.checked_revision(&document, Some(revision))?;
        if wrong_state {
            return Err(EditError::HistoryStateMismatch);
        }
        self.transition(document, next, operation, None)
    }

    /// Never refresh revisions on an incoming draft. A stored inverse carries
    /// the state that must be current for the next undo or redo.
    pub fn replay(&mut self, record: &UndoRecord) -> Result<ProjectChange, EditError> {
        let next = self.checked_revision(&record.document, None)?;
        if self.history_state != record.source {
            return Err(EditError::HistoryStateMismatch);
        }
        if let Direction::Redo { ticket, .. } = &record.direction
            && self.next_redo.as_ref() != Some(ticket)
        {
            return Err(EditError::RedoUnavailable);
        }
        self.transition(
            record.document.clone(),
            next,
            record.operation.clone(),
            Some(record),
        )?
        .ok_or(EditError::NoHistoryChange)
    }

    /// Several edits made on a copy and published together count as one
    /// revision after `base`, so that a running pass stays in step.
    pub fn publish_as_one(&mut self, base: u32) {
        // A single published edit retains its own intent. A compound
        // revision cannot borrow the final constituent's Send switch.
        if !self.routing_projection && self.revision > base.saturating_add(1) {
            self.set_revision(base + 1);
        }
    }

    // Each family resolves and validates before its first infallible swap.
    // The swapped operation keeps the displaced values for the next step.
    fn transition(
        &mut self,
        document: String,
        next: u32,
        mut operation: UndoOperation,
        travel: Option<&UndoRecord>,
    ) -> Result<Option<ProjectChange>, EditError> {
        let candidate = travel
            .is_none()
            .then(|| operation.live_edit_candidate(self));
        // Clearing is silent, but undoing it is not: the clip comes back.
        let (restores_launch, only_removes) = match &operation {
            UndoOperation::Clips(ClipsAction::Restore(restore)) => {
                (restore.restores_launch(), restore.only_removes())
            }
            _ => (false, false),
        };
        let mut placement = None;
        let kind = match &mut operation {
            UndoOperation::Text { target, edit } => self.swap_text(
                target.as_deref(),
                edit,
                if travel.is_some() {
                    TextOrigin::Replay
                } else {
                    TextOrigin::Command
                },
            )?,
            UndoOperation::ProjectCode { field, text } => self.swap_project_code(*field, text)?,
            UndoOperation::ProjectProperties(change) => {
                self.swap_project_properties(change, travel.is_some())?
            }
            UndoOperation::ScratchPad(edit) => self.swap_scratch_pad(edit)?,
            UndoOperation::MidiInput(edit) => self.swap_midi_input(edit, travel.is_some())?,
            UndoOperation::BlueLive(action) => self.swap_blue_live(action)?,
            UndoOperation::Clips(action) => self.swap_clips(action)?,
            UndoOperation::BlueLivePatternGrid {
                slot,
                target,
                action,
            } => self.swap_blue_live_pattern_grid(slot, target, action)?,
            UndoOperation::BlueLivePianoRoll {
                slot,
                target,
                action,
            } => self.swap_blue_live_piano_roll(slot, target, action)?,
            UndoOperation::ClipsPianoRoll {
                slot,
                target,
                action,
            } => self.swap_clips_piano_roll(slot, target, action)?,
            UndoOperation::AudioClip { target, action } => self.swap_audio_clip(target, action)?,
            UndoOperation::AudioRepair(action) => self.swap_audio_repair(action)?,
            UndoOperation::ClipsPlacement(action) => self.swap_clips_placement(action)?,
            UndoOperation::ProjectOpcode { id, text } => self.swap_project_opcode(id, text)?,
            UndoOperation::ProjectOpcodeDefinition(action) => {
                self.swap_project_opcode_definition(action)?
            }
            UndoOperation::Arrangement(action) => self.swap_arrangement(action)?,
            UndoOperation::Transport(range) => self.swap_transport(range, false)?,
            UndoOperation::ScoreTiming(action) => self.swap_score_timing(action)?,
            UndoOperation::Marker(action) => self.swap_marker(action)?,
            UndoOperation::Automation(action) => self.swap_automation(action)?,
            UndoOperation::AutomationRange(action) => self.swap_automation_range(action)?,
            UndoOperation::Mixer(action) => {
                if travel.is_none() {
                    placement = super::mixer::PlacementIntent::capture(self, action);
                }
                self.swap_mixer(action)?
            }
            UndoOperation::Placement { target, action } => self.swap_placement(target, action)?,
            UndoOperation::Structure(action) => self.swap_structure(action)?,
            UndoOperation::Freeze(action) => self.swap_freeze(action)?,
            UndoOperation::Selection(action) => self.swap_selection(action)?,
            UndoOperation::Layer { target, action } => self.swap_layer(target, action)?,
            UndoOperation::NoteProcessors { target, action } => {
                self.swap_note_processors(target, action)?
            }
            UndoOperation::ObjectProperties { target, action } => {
                self.swap_object_property(target, action)?
            }
            UndoOperation::SoundObject { target, action } => {
                self.swap_sound_object(target, action)?
            }
            UndoOperation::PatternGrid {
                source_row,
                target,
                action,
            } => self.swap_pattern_grid(source_row.as_deref(), target, action)?,
            UndoOperation::PianoRoll {
                source_row,
                target,
                action,
            } => self.swap_piano_roll(source_row.as_deref(), target, action)?,
        };
        let Some(kind) = kind else {
            return Ok(None);
        };

        // Keep only displaced fields in a text inverse. The optional target
        // still identifies which score was validated for the original edit.
        if let (
            UndoOperation::Text { edit, .. },
            ChangeKind::Text {
                title,
                score,
                instrument,
            },
        ) = (&mut operation, &kind)
        {
            if !*title {
                edit.title = None;
            }
            if !*score {
                edit.score_text = None;
            }
            if !*instrument {
                edit.instrument = None;
            }
        }

        let stored = match travel {
            Some(record) => {
                only_removes || record.live_edit == Some(LiveEdit::Stored) && !restores_launch
            }
            None => matches!(
                candidate,
                Some(live::Candidate::Classified(LiveEdit::Stored))
            ),
        };
        let live_edit = match &kind {
            // Nothing to hear, whatever the operation changed.
            _ if stored => Some(LiveEdit::Stored),
            ChangeKind::Text {
                title: true,
                score: false,
                instrument: false,
            } => Some(LiveEdit::Stored),
            // The editor captures all text fields, even when unchanged.
            // Only the validated difference may classify a body-only edit.
            ChangeKind::Text { title: true, .. } | ChangeKind::Text { score: true, .. } => None,
            ChangeKind::Clips => Some(LiveEdit::Clips),
            ChangeKind::Automation
            | ChangeKind::AutomationRange {
                points: true,
                placements: false,
            } => Some(LiveEdit::Automation),
            _ => match travel {
                Some(record) => record.live_edit,
                None => candidate.and_then(|candidate| candidate.resolve(self)),
            },
        };
        let before = self.history_state();
        let stamp = placement.map(|intent| (self.publication(), intent));
        let removal_replay =
            travel.and_then(|record| match (&record.direction, &record.operation) {
                (Direction::Undo, UndoOperation::Mixer(MixerAction::Restore { key, .. }))
                | (Direction::Redo { .. }, UndoOperation::Mixer(MixerAction::Detach { key })) => {
                    Some((self.publication(), *key))
                }
                _ => None,
            });
        let direction = self.publish_revision(next, travel);
        self.last_removal_replay = removal_replay;
        self.last_placement = stamp;
        // The inverse holds the displaced value on commit and both replay
        // directions. Restoring "on" proves this transition switched it off.
        if live_edit == Some(LiveEdit::MixerSendEnabled)
            && let UndoOperation::Mixer(MixerAction::RestoreEntryEnabled {
                target,
                enabled: true,
            }) = &operation
        {
            self.last_send_off = self.resolve_mixer_entry(target).ok().map(|(key, _)| key);
        }
        Ok(Some(ProjectChange {
            kind,
            inverse: UndoRecord {
                source: self.history_state(),
                destination: before,
                direction,
                document,
                operation,
                live_edit,
            },
        }))
    }

    pub(super) fn checked_revision(
        &self,
        document: &str,
        revision: Option<u32>,
    ) -> Result<u32, EditError> {
        if self.routing_projection {
            return Err(EditError::HistoryStateMismatch);
        }
        if document != self.document {
            return Err(EditError::WrongDocument);
        }
        if revision.is_some_and(|revision| revision != self.revision) {
            return Err(EditError::StaleRevision);
        }
        self.revision
            .checked_add(1)
            .ok_or(EditError::RevisionExhausted)
    }

    fn publish_revision(&mut self, next: u32, travel: Option<&UndoRecord>) -> Direction {
        self.set_revision(next);
        let Some(record) = travel else {
            self.next_redo = None;
            self.history_state = self.publication.0.clone();
            return Direction::Undo;
        };
        self.history_state = record.destination.clone();
        match &record.direction {
            Direction::Undo => {
                let ticket = HistoryState::default();
                let following = self.next_redo.replace(ticket.clone());
                Direction::Redo { ticket, following }
            }
            Direction::Redo { following, .. } => {
                self.next_redo = following.clone();
                Direction::Undo
            }
        }
    }

    // Legacy wire calls count every accepted patch, even an identical value.
    pub fn apply_patch(&mut self, mut patch: ProjectPatch) -> Result<ProjectPatch, EditError> {
        let next = self.checked_revision(&patch.document, Some(patch.revision))?;
        self.swap_text(patch.target.as_deref(), &mut patch.edit, TextOrigin::Wire)?;
        self.publish_revision(next, None);
        patch.revision = self.revision;
        Ok(patch)
    }

    pub fn apply_transport(
        &mut self,
        mut patch: TransportPatch,
    ) -> Result<TransportPatch, EditError> {
        let next = self.checked_revision(&patch.document, Some(patch.revision))?;
        self.swap_transport(&mut patch.range, true)?;
        self.publish_revision(next, None);
        patch.revision = self.revision;
        Ok(patch)
    }
}
