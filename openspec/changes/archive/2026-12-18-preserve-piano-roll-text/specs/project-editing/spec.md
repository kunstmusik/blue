## ADDED Requirements

### Requirement: Retain authored piano roll text during edits

The document SHALL preserve significant text and allow updating unrelated properties of an existing field without reinterpreting its name as a new name.

#### Scenario: Change a legacy field's default

- **WHEN** a valid update changes a numeric property but leaves the loaded name intact
- **THEN** the same field name, note values and associations survive save, reload, undo and redo
- **AND** newly entered names still have to satisfy the current naming rules
