## ADDED Requirements

### Requirement: BlueSynthBuilder interface authoring

The document SHALL accept typed reversible interface edits while preserving unrelated data and control identities.

#### Scenario: Author a control

- **WHEN** the user adds a widget to an existing group and changes its position, size or properties
- **THEN** history restores the exact affected controls and the saved interface reopens with authored dimensions

#### Scenario: Protect linked controls

- **WHEN** a requested design edit has invalid geometry, a stale or repeated target or an unsafe binding
- **THEN** the operation fails atomically and leaves the previous history intact

#### Scenario: Configure the grid

- **WHEN** the user changes grid style, spacing or snapping
- **THEN** the settings survive save and participate in undo and redo
