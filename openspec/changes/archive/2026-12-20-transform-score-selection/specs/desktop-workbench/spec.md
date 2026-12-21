## ADDED Requirements

### Requirement: Score selection transformations

The desktop SHALL offer atomic transformations and conversions for eligible Score selections.

#### Scenario: Align selected blocks

- **WHEN** the user aligns multiple eligible placements
- **THEN** update the selection as a single undoable edit and leave other placements unchanged

#### Scenario: Convert a phrase

- **WHEN** the user converts an eligible selection into a PolyObject
- **THEN** preserve relative timing and allow restoration of original identities by undo

#### Scenario: Stale selection

- **WHEN** a menu or shift dialog refers to an old selection or document
- **THEN** make no partial change
