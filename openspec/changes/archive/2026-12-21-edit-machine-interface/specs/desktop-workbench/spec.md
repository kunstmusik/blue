## ADDED Requirements

### Requirement: Private Machine interface controls

Blue SHALL render the placement-owned BSB interface using the shared layout and route eligible edits and preset recall through typed history.

#### Scenario: Same private IDs

- **WHEN** two placements use the same widget and parameter IDs
- **THEN** an edit updates only the selected placement

#### Scenario: Preset recall

- **WHEN** a valid preset is recalled and undone
- **THEN** the widget bindings and generated output follow history

#### Scenario: Cancellation

- **WHEN** a gesture is interrupted by selection or a stale frame
- **THEN** no update reaches another placement
