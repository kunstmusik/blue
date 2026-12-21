## ADDED Requirements

### Requirement: Csound completion, help and custom insertion

Blue SHALL extend scoped editor completion, show contextual help and offer saved snippet insertion without losing local undo.

#### Scenario: Help

- **WHEN** a focused Csound editor requests help for a visible declaration
- **THEN** the editor can show scoped signature information without applying the draft

#### Scenario: Insert

- **WHEN** the user selects a saved snippet for a current selection
- **THEN** only the active draft changes and local undo restores it

#### Scenario: Changed target

- **WHEN** the selected source or frame changed before insertion
- **THEN** a delayed reply leaves the replacement editor untouched
