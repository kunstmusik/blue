## ADDED Requirements

### Requirement: Project utility panels

The desktop SHALL offer independent Markers, Scratch Pad and Undo History panels for editable projects.

#### Scenario: Navigate and edit markers

- **WHEN** a user changes a marker from the list
- **THEN** update the matching score marker through reversible edits and keep navigation independent of history

#### Scenario: Reopen project notes

- **WHEN** a user edits multiline notes and Word Wrap and saves
- **THEN** reopen with the saved text and wrap choice and undo changes independently

#### Scenario: Inspect a history branch

- **WHEN** a user undoes a saved edit and commits another edit
- **THEN** show the new branch and current position without presenting the abandoned redo state as saved
