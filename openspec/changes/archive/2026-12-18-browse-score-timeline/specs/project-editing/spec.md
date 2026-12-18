## ADDED Requirements

### Requirement: Score timeline navigation

The document SHALL expose the same detached score timeline to native Rust and WASM. An editable GPUI project SHALL present its actual layers and sound objects using local beat positions. Selecting a GenericScore MUST address its existing edit target and honor the current draft. Opening a nested PolyObject, returning and changing timeline magnification MUST leave project content, app zoom and history unchanged.

#### Scenario: Repeated names at different levels

- **WHEN** a composer opens a nested PolyObject and selects a GenericScore with the same name as a parent score
- **THEN** the view uses the child’s local beat positions and opens the child’s text through the existing draft switch

#### Scenario: Cancel selection

- **WHEN** the current draft is modified and the user cancels a selection from the timeline
- **THEN** the previous target, edits and undo history survive

#### Scenario: Independent magnification

- **WHEN** the composer changes timeline magnification or application zoom
- **THEN** visible objects and hitboxes stay aligned and the saved musical coordinates do not change

#### Scenario: Source and layer coverage

- **WHEN** a project has muted or empty layers, pattern rows or tracks with audio
- **THEN** the projection preserves group and layer order, identifies pattern sources separately from scheduled events and reports the track audio count

#### Scenario: Unsupported playback

- **WHEN** a project loads but cannot generate CSD
- **THEN** its score remains available for inspection and supported edits without starting an engine
