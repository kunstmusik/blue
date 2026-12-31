## ADDED Requirements

### Requirement: Reversible TrackerObject Freeze

The model SHALL support a top-level TrackerObject in an otherwise eligible Freeze selection while retaining the original grid and placement identity.

#### Scenario: Isolate an offset grid

- **WHEN** an eligible grid is prepared beside a same-name sibling
- **THEN** only its events enter the isolated disk render, retaining internal timing relative to the selected placement
- **AND** stale or incompatible requests cannot swap the live placement

#### Scenario: Restore after reload

- **WHEN** a frozen grid is reopened and unfrozen without access to the WAV
- **THEN** the stored TrackerObject, cells and timing are restored at the wrapper's start
- **AND** a single undo or redo replays the corresponding complete selection change
