## ADDED Requirements

### Requirement: UDO transfers and completion

The workbench SHALL offer guarded UDO file and clipboard commands and scope completion to the current project and applicable local definitions.

#### Scenario: Transfer a copy

- **WHEN** a composer copies and pastes a definition into another owner
- **THEN** editing the pasted copy does not change the source

#### Scenario: Change the active editor

- **WHEN** the composer switches owners with different signatures
- **THEN** completion follows the new owner and does not leak a stale local definition

#### Scenario: Cancel a file command

- **WHEN** a picker or a conflict is cancelled
- **THEN** the destination, project and pending drafts remain intact
