## ADDED Requirements

### Requirement: Assign a library instrument to a Track

The project SHALL set a detached copy of a library instrument on a Track as one reversible operation.

#### Scenario: Replace an instrument

- **WHEN** a library instrument is assigned to a Track that has one
- **THEN** the copy replaces it, later library edits do not affect it and undo restores the previous instrument with its identity

#### Scenario: Unsupported kind

- **WHEN** the Track cannot represent the instrument
- **THEN** the operation is refused before any change
