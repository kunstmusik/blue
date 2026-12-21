## ADDED Requirements

### Requirement: Tracker track and column authoring

Blue SHALL provide track column creation, selection, configuration, ordering and deletion with validated history edits.

#### Scenario: Column edit

- **WHEN** a valid column change is applied
- **THEN** the track and affected row cells update atomically and undo restores both

#### Scenario: Invalid content

- **WHEN** a change conflicts with existing data or a draft is cancelled
- **THEN** no partial change reaches the project
