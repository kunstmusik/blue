## ADDED Requirements

### Requirement: Scoped Score height controls

The workbench SHALL offer independent row, selection and group height commands and an aligned resize preview.

#### Scenario: Unselected context row

- **WHEN** a menu opens on an unselected row
- **THEN** This Layer resolves that row and Selected Layers retains the pre-existing targets

#### Scenario: Fixed row

- **WHEN** a selected range contains a Pattern layer
- **THEN** selected resize is disabled with a reason and no partial drag starts

#### Scenario: Interrupted resize

- **WHEN** a drag previews a height change then loses focus
- **THEN** the canvas and header both return to their committed heights without a command

#### Scenario: Single target inputs

- **WHEN** a selected row has handle focus among several selected rows
- **THEN** arrows change only that row by one unit or ten with Shift, Home and End reach the limits and Enter or Space opens the menu without starting transport

#### Scenario: Wheel ownership

- **WHEN** the height modifier is used over a row in a selection
- **THEN** only the hit row steps through presets, while an active handle drag suppresses wheel changes and timeline zoom
