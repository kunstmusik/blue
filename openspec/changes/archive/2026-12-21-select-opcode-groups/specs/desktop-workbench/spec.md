## ADDED Requirements

### Requirement: Grouped user-defined opcode operations

Blue SHALL offer range and toggle selection, grouped up and down movement and guarded removal in the project and embedded UDO workspaces.

#### Scenario: Reorder

- **WHEN** several rows move together
- **THEN** their relative order and identities survive undo and redo

#### Scenario: External caller

- **WHEN** a surviving definition depends on one of the selected definitions
- **THEN** removal is rejected without a partial edit

#### Scenario: Single-row operations

- **WHEN** a multiple selection is active
- **THEN** commands requiring one source cannot consume an arbitrary member
