## ADDED Requirements

### Requirement: JMask and TrackerObject editing

The desktop SHALL allow supported JMask and TrackerObject placements to be created and edited with reversible project operations.

#### Scenario: Edit supported generation settings

- **WHEN** valid generator settings are applied
- **THEN** preserve unrelated parameters and use the new settings on generation

#### Scenario: Edit the grid

- **WHEN** a valid Tracker edit is committed
- **THEN** retain unedited authored cells in order and restore the prior grid on Undo

#### Scenario: Reject invalid changes

- **WHEN** validation fails or the placement is stale
- **THEN** preserve the project and history branch
