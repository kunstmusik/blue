//! Edits that change no sound, so a running pass has nothing to report.
//!
//! No arm here may be a wildcard: a new operation or edit variant has to be
//! placed. When it is unclear whether an edit changes sound, it is `false`.
use super::{AudioClipAction, ClipsAction, UndoOperation};
use crate::project::{
    AudioClipEdit, AutomationEdit, ClipsEdit, LayerEdit, NoteProcessorEdit, PatternGridEdit,
    PianoRollEdit, ScoreTimingEdit,
    automation::Action as AutomationAction,
    score::{
        layers::LayerAction,
        object_properties::{ObjectPropertiesAction, ObjectPropertyEdit},
        processors::editing::NoteProcessorAction,
        selection::{SelectionAction, SelectionEdit},
        sound_object_editing::{SoundObjectAction, SoundObjectContent, SoundObjectEdit},
        structure::{StructureAction, StructureEdit},
    },
    timing::TimingAction,
};

impl UndoOperation {
    pub(super) fn is_silent(&self) -> bool {
        match self {
            // Markers and the scratch pad are never compiled.
            Self::Marker(_) | Self::ScratchPad(_) => true,
            Self::ProjectProperties(change) => change.is_silent(),
            Self::ScoreTiming(TimingAction::Edit(edit)) => match edit {
                ScoreTimingEdit::SetRuler { .. }
                | ScoreTimingEdit::SetSmpteFormat { .. }
                | ScoreTimingEdit::SetTempoVisible { .. }
                | ScoreTimingEdit::SetTempoRowVisible { .. }
                | ScoreTimingEdit::SetMeterVisible { .. } => true,
                ScoreTimingEdit::SetTempoEnabled { .. }
                | ScoreTimingEdit::ReplaceTempo { .. }
                | ScoreTimingEdit::ReplaceMeters { .. } => false,
            },
            Self::Layer {
                action: LayerAction::Edit(edit),
                ..
            } => match edit {
                LayerEdit::Rename { .. }
                | LayerEdit::SetHeight { .. }
                | LayerEdit::SetHeights { .. }
                | LayerEdit::ResetHeights { .. }
                | LayerEdit::SetDefaultHeight { .. }
                | LayerEdit::ResetHeight
                | LayerEdit::SetColor { .. }
                | LayerEdit::ApplyColorToAllClips => true,
                LayerEdit::SetPatternCells { .. }
                | LayerEdit::SetPatternBeatsLength { .. }
                | LayerEdit::SetMuted { .. }
                | LayerEdit::SetSolo { .. }
                | LayerEdit::SetInstrument { .. }
                | LayerEdit::NewInstrument { .. }
                | LayerEdit::ClearInstrument => false,
            },
            Self::Structure(StructureAction::Edit(edit)) => match edit {
                StructureEdit::CreateComment { .. } | StructureEdit::RenameGroup { .. } => true,
                StructureEdit::Create { .. }
                | StructureEdit::CreatePianoRoll { .. }
                | StructureEdit::CreatePatternObject { .. }
                | StructureEdit::CreatePolyObject { .. }
                | StructureEdit::CreateAudioFile { .. }
                | StructureEdit::CreateExternal { .. }
                | StructureEdit::CreateLineObject { .. }
                | StructureEdit::CreateZakLineObject { .. }
                | StructureEdit::CreateJMask { .. }
                | StructureEdit::CreateMachine { .. }
                | StructureEdit::CreateTrackerObject { .. }
                | StructureEdit::CreatePythonObject { .. }
                | StructureEdit::CreateJavaScriptObject { .. }
                | StructureEdit::Duplicate { .. }
                | StructureEdit::Delete { .. }
                | StructureEdit::AddGroup { .. }
                | StructureEdit::MoveGroup { .. }
                | StructureEdit::RemoveGroup { .. }
                | StructureEdit::AddLayer { .. }
                | StructureEdit::MoveLayer { .. }
                | StructureEdit::RemoveLayer { .. }
                | StructureEdit::RemoveLayers { .. } => false,
            },
            Self::ObjectProperties {
                action: ObjectPropertiesAction::Edit(edit),
                ..
            } => match edit {
                ObjectPropertyEdit::Rename { .. } | ObjectPropertyEdit::SetColor { .. } => true,
                ObjectPropertyEdit::SetStart { .. }
                | ObjectPropertyEdit::SetDuration { .. }
                | ObjectPropertyEdit::SetTimeBehavior { .. }
                | ObjectPropertyEdit::EnableRepeatPoint
                | ObjectPropertyEdit::DisableRepeatPoint
                | ObjectPropertyEdit::SetRepeatPoint { .. } => false,
            },
            Self::AudioClip {
                action: AudioClipAction::Edit(edit),
                ..
            } => match edit {
                AudioClipEdit::Rename { .. } => true,
                AudioClipEdit::Create { .. }
                | AudioClipEdit::Relink { .. }
                | AudioClipEdit::Move { .. }
                | AudioClipEdit::MoveToTrack { .. }
                | AudioClipEdit::TrimLeft { .. }
                | AudioClipEdit::TrimRight { .. }
                | AudioClipEdit::SetSourceRange { .. }
                | AudioClipEdit::FitToBeats { .. }
                | AudioClipEdit::SetBpm { .. }
                | AudioClipEdit::SetDuration { .. }
                | AudioClipEdit::SetSpeedMode { .. }
                | AudioClipEdit::FadeIn { .. }
                | AudioClipEdit::FadeOut { .. }
                | AudioClipEdit::Paste { .. } => false,
            },
            // Scene names, colours and order, clip names and colours, and what
            // a later launch does: a performance reads all of it from the
            // project as it is now.
            Self::Clips(ClipsAction::Edit(edit)) => match edit {
                ClipsEdit::CreateScene {}
                | ClipsEdit::UpdateScene { .. }
                | ClipsEdit::MoveScene { .. }
                | ClipsEdit::RemoveScene { .. }
                | ClipsEdit::SetLaunchMode { .. }
                | ClipsEdit::SetLaunchQuantization { .. }
                | ClipsEdit::SetStop { .. }
                | ClipsEdit::ClearCell { .. } => true,
                ClipsEdit::UpdateClip { mode, .. } => mode.is_none(),
                ClipsEdit::DuplicateScene { .. }
                | ClipsEdit::CreateClip { .. }
                | ClipsEdit::SetClipText { .. }
                | ClipsEdit::DuplicateClip { .. }
                | ClipsEdit::CreateAudioClip { .. }
                | ClipsEdit::PasteClip { .. }
                | ClipsEdit::PasteLibraryClip { .. }
                | ClipsEdit::CopyScoreClip { .. }
                | ClipsEdit::CopyClip { .. }
                | ClipsEdit::MoveClip { .. } => false,
            },
            Self::PianoRoll { action, .. } | Self::ClipsPianoRoll { action, .. } => {
                action.edit().is_some_and(|edit| match edit {
                    PianoRollEdit::SetSnap { .. }
                    | PianoRollEdit::SetRuler { .. }
                    | PianoRollEdit::Zoom { .. } => true,
                    PianoRollEdit::MoveNote { .. }
                    | PianoRollEdit::ResizeNote { .. }
                    | PianoRollEdit::AddNote { .. }
                    | PianoRollEdit::RemoveNote { .. }
                    | PianoRollEdit::MoveNotes { .. }
                    | PianoRollEdit::ResizeNotes { .. }
                    | PianoRollEdit::RemoveNotes { .. }
                    | PianoRollEdit::PasteNotes { .. }
                    | PianoRollEdit::SetProperties { .. }
                    | PianoRollEdit::ImportScale { .. }
                    | PianoRollEdit::ResetScale { .. }
                    | PianoRollEdit::AddField { .. }
                    | PianoRollEdit::UpdateField { .. }
                    | PianoRollEdit::RemoveField { .. }
                    | PianoRollEdit::MoveField { .. }
                    | PianoRollEdit::SetNoteTemplate { .. }
                    | PianoRollEdit::SetFieldValues { .. } => false,
                })
            }
            Self::PatternGrid { action, .. } => action.edit().is_some_and(|edit| match edit {
                PatternGridEdit::SetRowName { .. } => true,
                PatternGridEdit::SetSteps { .. }
                | PatternGridEdit::SetRowMute { .. }
                | PatternGridEdit::SetRowScore { .. }
                | PatternGridEdit::AddRow { .. }
                | PatternGridEdit::RemoveRow { .. }
                | PatternGridEdit::MoveRow { .. }
                | PatternGridEdit::SetBeats { .. }
                | PatternGridEdit::SetSubdivisions { .. } => false,
            }),
            Self::SoundObject {
                action: SoundObjectAction::Edit(edit),
                ..
            } => match edit {
                SoundObjectEdit::SetContent { content } => {
                    matches!(content, SoundObjectContent::Comment { .. })
                }
                // The Machine has its own live classes.
                SoundObjectEdit::Machine { .. }
                | SoundObjectEdit::ReplaceAudioFileSource { .. } => false,
            },
            Self::Automation(AutomationAction::Edit(_, edit)) => match edit {
                AutomationEdit::Select { .. } | AutomationEdit::Color { .. } => true,
                AutomationEdit::Assign { .. }
                | AutomationEdit::Move { .. }
                | AutomationEdit::Remove { .. }
                | AutomationEdit::InsertPoint { .. }
                | AutomationEdit::MovePoint { .. }
                | AutomationEdit::DeletePoint { .. }
                | AutomationEdit::MoveRange { .. }
                | AutomationEdit::ScaleRange { .. }
                | AutomationEdit::ShiftRangeValues { .. }
                | AutomationEdit::Clear
                | AutomationEdit::Cleanup => false,
            },
            Self::NoteProcessors {
                action: NoteProcessorAction::Edit(edit),
                ..
            } => match edit {
                NoteProcessorEdit::SavePreset { .. } => true,
                NoteProcessorEdit::Replace { .. } => false,
            },
            // Adding to the shared library places nothing.
            Self::Selection(SelectionAction::Edit(edit)) => match edit {
                SelectionEdit::AddShared { .. } => true,
                SelectionEdit::SetSubjectiveDurationToObjective { .. }
                | SelectionEdit::ConvertToMachine { .. }
                | SelectionEdit::PasteBsbAsMachine { .. }
                | SelectionEdit::PasteAsPolyObject { .. }
                | SelectionEdit::ReplaceTrackAudio { .. }
                | SelectionEdit::ReplaceWithBuffer { .. }
                | SelectionEdit::Transform { .. }
                | SelectionEdit::ConvertToPolyObject { .. }
                | SelectionEdit::Move { .. }
                | SelectionEdit::Remove { .. }
                | SelectionEdit::Paste { .. }
                | SelectionEdit::ReplaceShared { .. }
                | SelectionEdit::RemoveShared { .. }
                | SelectionEdit::InsertShared { .. }
                | SelectionEdit::InsertSoundObject { .. } => false,
            },
            // Undo and redo reuse the class of the command, so restores never
            // reach here.
            Self::ScoreTiming(_)
            | Self::Layer { .. }
            | Self::Structure(_)
            | Self::ObjectProperties { .. }
            | Self::AudioClip { .. }
            | Self::Clips(_)
            | Self::SoundObject { .. }
            | Self::Automation(_)
            | Self::NoteProcessors { .. }
            | Self::Selection(_) => false,
            // Classified with the live classes, or heard at the next Play.
            Self::Arrangement(_)
            | Self::Text { .. }
            | Self::ProjectCode { .. }
            | Self::MidiInput(_)
            | Self::BlueLive(_)
            | Self::BlueLivePatternGrid { .. }
            | Self::BlueLivePianoRoll { .. }
            | Self::ClipsPlacement(_)
            | Self::AudioRepair(_)
            | Self::ProjectOpcode { .. }
            | Self::ProjectOpcodeDefinition(_)
            | Self::Transport(_)
            | Self::Freeze(_)
            | Self::Placement { .. }
            | Self::AutomationRange(_)
            | Self::Mixer(_) => false,
        }
    }
}
