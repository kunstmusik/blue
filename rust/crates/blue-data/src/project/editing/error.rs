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
    InvalidInstrumentTarget,
    MissingInstrumentTarget,
    InvalidScoreTarget,
    MissingScoreTarget,
    InvalidLayerTarget,
    MissingLayerTarget,
    LayerXmlLimit,
    PlacementAlreadyAttached,
    InvalidSavedPlacementSlot,
    PatternPlacement,
    InvalidPlacementBounds,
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
            Self::InvalidInstrumentTarget => "Invalid instrument target",
            Self::MissingInstrumentTarget => "Missing GenericInstrument target",
            Self::InvalidScoreTarget => "Invalid GenericScore target",
            Self::MissingScoreTarget => "Missing GenericScore target",
            Self::InvalidLayerTarget => "Invalid score layer target",
            Self::MissingLayerTarget => "Missing editable score layer",
            Self::LayerXmlLimit => "Layer does not support new phrases within project XML limits",
            Self::PlacementAlreadyAttached => "Restored placement identity is already attached",
            Self::InvalidSavedPlacementSlot => "Saved score placement slot is no longer valid",
            Self::PatternPlacement => "Pattern sources do not support placement edits",
            Self::InvalidPlacementBounds => {
                "Placement must have a finite nonnegative start and a positive span"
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
