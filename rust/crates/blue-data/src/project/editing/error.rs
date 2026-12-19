use std::fmt;

/// A rejected project edit, preview, or history step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditError {
    WrongDocument,
    StaleRevision,
    RevisionExhausted,
    DocumentIdentityExhausted,
    NodeIdentityExhausted,
    NoProject,
    HistoryStateMismatch,
    RedoUnavailable,
    NoHistoryChange,
    InvalidProjectText,
    InvalidMixerChannelTarget,
    MissingMixerChannelTarget,
    MixerDisabled,
    MasterSoloUnsupported,
    InvalidMixerGroupAssociation,
    InvalidMixerGroupName,
    InvalidExtraRenderTime,
    InvalidMixerEntryTarget,
    MissingMixerEntryTarget,
    WrongMixerEntryKind,
    InvalidEffectPortCount,
    EffectPresetsUnsupported,
    MixerNameConflict,
    InvalidMixerSend,
    MixerEntryIndex,
    MixerAutomationReference,
    InvalidInstrumentTarget,
    MissingInstrumentTarget,
    MissingAssignmentTarget,
    InvalidArrangementId,
    DuplicateArrangementId,
    ArrangementGeneratedId,
    NoAvailableArrangementId,
    InvalidInstrumentName,
    UnsupportedInstrumentClipboard,
    InvalidInstrumentClipboard,
    MissingBsbInstrument,
    MissingBsbWidget,
    InvalidBsbValue,
    InvalidBsbDesign,
    BsbDesignConflict,
    BsbAutomation,
    AmbiguousBsbBinding,
    MissingBsbPreset,
    BsbPresetPathsTooLarge,
    InvalidBsbPreset,
    InvalidBsbChannel,
    ArrangementMixerReference,
    ArrangementTrackReference,
    ArrangementAutomationReference,
    InvalidScoreTarget,
    MissingScoreTarget,
    InvalidLayerTarget,
    MissingLayerTarget,
    InvalidLayerName,
    InvalidLayerColor,
    InvalidLayerHeight,
    FixedLayerHeight,
    UnlinkedTrackChannel,
    LayerNameChangesMixerRoute,
    LayerXmlLimit,
    PlacementAlreadyAttached,
    InvalidSavedPlacementSlot,
    PatternPlacement,
    EmptyScoreSelection,
    DuplicateScoreTarget,
    MixedScoreSurfaces,
    InconsistentSelectionMove,
    InvalidScoreClipboard,
    ClipboardLayerOutOfRange,
    InvalidPlacementBounds,
    InvalidObjectPropertiesTarget,
    MissingObjectPropertiesTarget,
    UnsupportedObjectProperties,
    InvalidObjectColor,
    InvalidObjectTime,
    RepeatPointUnavailable,
    InvalidPatternGridTarget,
    MissingPatternGridTarget,
    UnsupportedPatternGridTarget,
    PatternGridRow,
    PatternGridStep,
    PatternGridDimension,
    PatternGridLimit,
    PatternGridXmlLimit,
    InvalidPianoRollTarget,
    MissingPianoRollTarget,
    UnsupportedPianoRollTarget,
    PianoNoteIndex,
    PianoFieldIndex,
    InvalidPianoFieldName,
    DuplicatePianoFieldName,
    InvalidPianoFieldDefinition,
    PianoFieldTemplateReference,
    PianoFieldXmlLimit,
    EmptyPianoNoteSelection,
    DuplicatePianoNoteIndex,
    InvalidPianoNoteTime,
    InvalidPianoNoteStart,
    CollapsedPianoNoteInterval,
    InvalidPianoNoteDuration,
    InvalidPianoNoteFieldDefault,
    PianoClipboardFieldChanged,
    PianoNoteFieldCount,
    PianoNotePasteXmlLimit,
    InvalidPianoNoteFieldValue,
    InvalidPianoNoteTemplate,
    InvalidPianoNotePitch,
    InvalidPianoRollBaseFrequency,
    InvalidPianoRollPitchMethod,
    InvalidPianoRollTransposition,
    UnknownPianoRollSnapValue,
    UnknownPianoRollTimeDisplay,
    PianoRollScaleTextLimit,
    InvalidScalaIntervalCount,
    InvalidScalaCents,
    InvalidScalaRatio,
    InvalidScalaInterval,
    PianoNoteTemplateCollision,
    MarkerIndex,
    InvalidMarkerName,
    InvalidProjectPosition,
    MusicalBarOverflow,
    UnknownSnapValue,
    InvalidRenderRange,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WrongDocument => "Wrong document",
            Self::StaleRevision => "Stale project revision",
            Self::RevisionExhausted => "Project revision exhausted",
            Self::DocumentIdentityExhausted => "Project document identity exhausted",
            Self::NodeIdentityExhausted => "Project node identity exhausted",
            Self::NoProject => "No project loaded",
            Self::HistoryStateMismatch => "History step does not match the current state",
            Self::RedoUnavailable => "Redo is no longer available",
            Self::NoHistoryChange => "History step has no changes",
            Self::InvalidProjectText => "Project text contains a character forbidden in XML 1.0",
            Self::MissingBsbInstrument => "Target is not a BlueSynthBuilder instrument",
            Self::MissingBsbWidget => "BlueSynthBuilder control is unavailable",
            Self::InvalidBsbDesign => "Invalid widget, property or interface geometry",
            Self::BsbDesignConflict => "This design change conflicts with an existing name, code reference, parameter or preset",
            Self::InvalidBsbValue => "Invalid or unsupported control value",
            Self::BsbAutomation => "A parameter is under automation",
            Self::AmbiguousBsbBinding => "More than one control or parameter uses the same key",
            Self::BsbPresetPathsTooLarge => "BlueSynthBuilder preset paths exceed the display limit",
            Self::MissingBsbPreset => "BlueSynthBuilder preset is unavailable",
            Self::InvalidBsbPreset => "Preset contains an invalid control value",
            Self::InvalidBsbChannel => "The selected subchannel is unavailable",
            Self::InvalidMixerChannelTarget => "Invalid mixer channel target",
            Self::MissingMixerChannelTarget => "Mixer channel no longer exists",
            Self::MixerDisabled => "Mixer is disabled",
            Self::MasterSoloUnsupported => "Master channel does not support solo",
            Self::InvalidMixerGroupAssociation => "Group rename requires a unique linked track layer group",
            Self::InvalidMixerGroupName => "Group name must be nonempty, valid XML text and not \"null\"",
            Self::InvalidExtraRenderTime => "Extra render time must be a finite nonnegative number of beats",
            Self::InvalidMixerEntryTarget => "Invalid mixer entry target",
            Self::MissingMixerEntryTarget => "Mixer entry no longer exists",
            Self::WrongMixerEntryKind => "Mixer entry is not an effect",
            Self::InvalidEffectPortCount => "Effect input and output counts must be between 0 and 256",
            Self::EffectPresetsUnsupported => "Effects do not have BlueSynthBuilder presets",
            Self::MixerNameConflict => "Rename or disable the BlueMixer instrument before enabling the mixer",
            Self::InvalidMixerSend => "A mixer send needs a downstream subchannel or Master",
            Self::MixerEntryIndex => "Choose a valid position in this channel",
            Self::MixerAutomationReference => "Remove the linked automation before deleting this mixer entry",
            Self::InvalidInstrumentTarget => "Invalid instrument target",
            Self::MissingInstrumentTarget => "Missing or incompatible editable instrument target",
            Self::MissingAssignmentTarget => "Instrument assignment no longer exists",
            Self::InvalidArrangementId => "Instrument ID must be a positive number or a Csound name",
            Self::DuplicateArrangementId => "Instrument ID is already assigned",
            Self::ArrangementGeneratedId => "Instrument ID collides with an always-on instrument",
            Self::NoAvailableArrangementId => "There is no available instrument number at this position",
            Self::InvalidInstrumentName => "Instrument name contains a character forbidden in XML 1.0",
            Self::UnsupportedInstrumentClipboard => "Only GenericInstruments can be copied",
            Self::InvalidInstrumentClipboard => "Clipboard does not contain a valid GenericInstrument",
            Self::ArrangementMixerReference => "Instrument edit would alter a linked or ambiguous mixer route",
            Self::ArrangementTrackReference => "Instrument edit would alter a Track's channel association",
            Self::ArrangementAutomationReference => "Instrument has referenced or enabled automation",
            Self::InvalidScoreTarget => "Invalid GenericScore target",
            Self::MissingScoreTarget => "Missing GenericScore target",
            Self::InvalidLayerTarget => "Invalid score layer target",
            Self::MissingLayerTarget => "Missing editable score layer",
            Self::InvalidLayerName => "Layer name must be nonempty and valid XML text",
            Self::InvalidLayerColor => "Layer color must be a signed or unsigned 32-bit integer",
            Self::InvalidLayerHeight => "Layer height must be between 22 and 660 logical pixels",
            Self::FixedLayerHeight => "Pattern layer height is fixed",
            Self::UnlinkedTrackChannel => "Track has no linked mixer channel",
            Self::LayerNameChangesMixerRoute => "Track name would change an instrument mixer route",
            Self::LayerXmlLimit => "Layer does not support new phrases within project XML limits",
            Self::PlacementAlreadyAttached => "Restored placement identity is already attached",
            Self::InvalidSavedPlacementSlot => "Saved score placement slot is no longer valid",
            Self::PatternPlacement => "Pattern sources do not support placement edits",
            Self::EmptyScoreSelection => "No score objects selected",
            Self::DuplicateScoreTarget => "Score selection contains a duplicate target",
            Self::MixedScoreSurfaces => "Score selection must stay in one visible timeline",
            Self::InconsistentSelectionMove => "Score selection must move by one layer offset",
            Self::InvalidScoreClipboard => "Invalid GenericScore clipboard contents",
            Self::ClipboardLayerOutOfRange => "Not enough layers to paste the score selection",
            Self::InvalidPlacementBounds => {
                "Placement must have a finite nonnegative start and a positive span"
            }
            Self::InvalidObjectPropertiesTarget => "Invalid object properties target",
            Self::MissingObjectPropertiesTarget => "Missing placed score object",
            Self::UnsupportedObjectProperties => {
                "Object does not support these placement properties"
            }
            Self::InvalidObjectColor => "Object color must be a signed or unsigned 32-bit integer",
            Self::InvalidObjectTime => "Invalid score object time",
            Self::RepeatPointUnavailable => "Repeat point requires Repeat or Repeat (Classic)",
            Self::InvalidPatternGridTarget => "Invalid PatternObject target",
            Self::MissingPatternGridTarget => "Missing placed PatternObject",
            Self::UnsupportedPatternGridTarget => "Target is not an editable placed PatternObject",
            Self::PatternGridRow => "Pattern row index outside the authored list",
            Self::PatternGridStep => "Pattern step index outside the authored row",
            Self::PatternGridDimension => "Pattern grid dimension must be between 1 and 64",
            Self::PatternGridLimit => "Pattern grid exceeds the editing size limit",
            Self::PatternGridXmlLimit => {
                "Pattern grid does not support new rows within project XML limits"
            }
            Self::InvalidPianoRollTarget => "Invalid PianoRoll target",
            Self::MissingPianoRollTarget => "Missing placed PianoRoll",
            Self::UnsupportedPianoRollTarget => "Target is not an editable placed PianoRoll",
            Self::PianoNoteIndex => "Piano roll note index outside the authored list",
            Self::PianoFieldIndex => "Piano roll field index outside the authored list",
            Self::InvalidPianoFieldName => "Piano roll field name must be nonempty and usable in a template",
            Self::DuplicatePianoFieldName => "Piano roll field name already exists",
            Self::InvalidPianoFieldDefinition => "Piano roll field requires finite bounds and a default that fits its type and range",
            Self::PianoFieldTemplateReference => "Piano roll field is referenced by a note template",
            Self::PianoFieldXmlLimit => "Piano roll field addition exceeds the project XML node limit",
            Self::EmptyPianoNoteSelection => "No piano roll notes selected",
            Self::DuplicatePianoNoteIndex => "Piano roll note index appears more than once",
            Self::InvalidPianoNoteTime => "Piano roll note start and end must be finite",
            Self::InvalidPianoNoteStart => "Piano roll note start must be nonnegative",
            Self::CollapsedPianoNoteInterval => {
                "Piano roll note starts must stay distinct after relocation"
            }
            Self::InvalidPianoNoteDuration => {
                "Piano roll note duration must be positive and advance past start"
            }
            Self::InvalidPianoNoteFieldDefault => {
                "Piano roll note field default is outside its declared range after conversion"
            }
            Self::PianoClipboardFieldChanged => "Piano roll fields have changed since copying. Copy the notes again or undo the field edit.",
            Self::PianoNoteFieldCount => "Piano roll note has more fields than the target roll",
            Self::PianoNotePasteXmlLimit => {
                "Piano roll note paste exceeds the project XML node limit"
            }
            Self::InvalidPianoNoteFieldValue => {
                "Piano roll note field value is outside its declared range"
            }
            Self::InvalidPianoNoteTemplate => {
                "Piano roll note template contains a character forbidden in XML 1.0"
            }
            Self::InvalidPianoNotePitch => "Piano roll note pitch outside the authored grid",
            Self::InvalidPianoRollBaseFrequency => {
                "Piano roll base frequency must be finite and positive"
            }
            Self::InvalidPianoRollPitchMethod => {
                "Piano roll pitch generation method must be 0, 1, or 2"
            }
            Self::InvalidPianoRollTransposition => {
                "Piano roll transposition must be a signed 32-bit integer"
            }
            Self::UnknownPianoRollSnapValue => "Unknown piano roll snap value",
            Self::UnknownPianoRollTimeDisplay => "Unknown piano roll time display",
            Self::PianoRollScaleTextLimit => "Scala scale text exceeds 1 MiB",
            Self::InvalidScalaIntervalCount => {
                "Scala scale must declare between 1 and 4096 intervals and contain all declared intervals"
            }
            Self::InvalidScalaCents => "Invalid Scala cents",
            Self::InvalidScalaRatio => "Invalid Scala ratio",
            Self::InvalidScalaInterval => "Scala interval must produce a positive finite ratio",
            Self::PianoNoteTemplateCollision => {
                "Piano roll template matches an explicit note override"
            }
            Self::MarkerIndex => "Marker index outside the authored list",
            Self::InvalidMarkerName => "Marker name contains an invalid XML character",
            Self::InvalidProjectPosition => "Invalid project position",
            Self::MusicalBarOverflow => "bar overflow",
            Self::UnknownSnapValue => "Unknown project snap value",
            Self::InvalidRenderRange => "Invalid render range",
        })
    }
}

impl std::error::Error for EditError {}
