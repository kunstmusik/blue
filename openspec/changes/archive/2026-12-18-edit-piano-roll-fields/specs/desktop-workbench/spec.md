## ADDED Requirements

### Requirement: Show Additional Fields in piano roll properties

The desktop SHALL provide the Electron-style table with editable name, type, minimum, maximum and default, a remove control and Add Field.

#### Scenario: Edit a definition in a compact dock

- **WHEN** the composer scrolls to Additional Fields and edits a cell
- **THEN** Enter or leaving a valid field applies the edit once and Escape discards uncommitted text
- **AND** invalid input stays correctable without changing the project or allowing a stale action on another roll
