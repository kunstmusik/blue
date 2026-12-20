# Project Editing Delta

## ADDED Requirements

### Requirement: Atomic automation range and placement transformations

Native and WASM document operations SHALL move or scale ordered automation segments across eligible Score rows together with explicitly included SoundObjects and audio clips. They SHALL validate every row, target, boundary and new coordinate before publication. Moves SHALL apply a common delta within the nonnegative time domain. Scaling SHALL transform both edges of fully included placements and reject selected placements that cross the range boundary.

#### Scenario: Move a mixed selection

- **WHEN** a valid range move includes curves and explicitly selected clips or SoundObjects on eligible rows
- **THEN** the affected values and placements move together, retaining runtime keys, clip interleaving and authored timebases, and one undo and redo restore them together

#### Scenario: Protect the curve outside a range

- **WHEN** a move or scale changes several lines with discontinuities at their boundaries
- **THEN** the transform publishes only if the candidate preserves the evaluated outside shape through canonical save and reload. If one line cannot represent its anchors, the entire operation is rejected.

#### Scenario: Reject a joint edit before publication

- **WHEN** one member is stale, a selected placement straddles a scale edge, or a transformed clip cannot represent its new timing including its derived duration
- **THEN** no curve, placement, history or prepared playback state changes

#### Scenario: Replay committed timing

- **WHEN** a valid range operation or its history replay changes authored timing
- **THEN** explicit replay or render prepares output from the newly committed curves and placements
