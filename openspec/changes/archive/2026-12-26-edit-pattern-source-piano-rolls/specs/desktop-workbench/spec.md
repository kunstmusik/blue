## ADDED Requirements

### Requirement: Open a Pattern layer source in the Piano Roll editor

The desktop SHALL share the placed Piano Roll editing controls with a direct Pattern layer PianoRoll source and keep source editing independent of the outer trigger grid.

#### Scenario: Open from either context

- **WHEN** the composer chooses Edit Sound Object on the row header or Properties on an active or empty cell of that row
- **THEN** the existing Score Object Editor focuses the same source with its notes and settings without selecting an occurrence, enabling placement audition or leaving Delete targeted at a trigger

#### Scenario: Publish or cancel a note change

- **WHEN** a valid note gesture commits
- **THEN** the owning project receives one labeled undoable action and a running pass follows the existing playback reconciliation policy
- **AND** cancelling a subsequent gesture restores the committed projection without additional history

#### Scenario: Switch while editing

- **WHEN** an invalid field or active composition blocks navigation
- **THEN** the original editor retains its input and target
- **AND** after a successful switch, reorder, replacement or frame change a stale completion cannot edit either the previous source or its successor
