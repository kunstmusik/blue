## ADDED Requirements

### Requirement: Freeze permission preflight

For each valid Freeze attempt the desktop SHALL isolate each render target once during permission preflight and use the union of required script kinds for authorization and job revocation tracking.

#### Scenario: A selection includes both actions

- **WHEN** a batch includes Freeze and Unfreeze
- **THEN** only Freeze targets contribute script requirements
- **AND** failure to isolate any render target stops the batch before prompting or starting work

#### Scenario: Permission is delayed or withdrawn

- **WHEN** a script prompt interrupts Freeze
- **THEN** cancellation or a stale request starts no worker
- **AND** a current continuation repeats preflight and records the permissions exercised with the resolved host
- **AND** revoking an exercised permission before publication prevents committing the batch
