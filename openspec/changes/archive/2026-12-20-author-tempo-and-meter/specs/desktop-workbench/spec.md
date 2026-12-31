## ADDED Requirements

### Requirement: Score timing controls

The Score SHALL expose tempo and meter editing and project committed map changes to the ruler and transport.

#### Scenario: Edit maps

- **WHEN** a composer changes a point or meter entry
- **THEN** the confirmed edit appears in the corresponding view and undo restores the previous projection

#### Scenario: Preview a tempo change

- **WHEN** the user cancels a numeric edit or pointer preview
- **THEN** the existing timing map is retained
