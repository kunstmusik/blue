## ADDED Requirements

### Requirement: Bind dynamic controls to the confirmed owner

The managed worker SHALL accept a dynamic control only for an eligible return level or Send amount in the current acknowledged pass. Numeric addresses alone MUST NOT authorize a write.

#### Scenario: Retired address

- **WHEN** a return or Send is deleted, restored or replaced and a preview arrives from the previous binding
- **THEN** the worker refuses the old target before sending a command
- **AND** only the current binding controls the sounding owner

#### Scenario: Unconfirmed routes

- **WHEN** an engine refuses or fences a proposed graph
- **THEN** newly proposed controls are unavailable and no preview silently retries against an unconfirmed owner
- **AND** an accepted preview is reversible without a project mutation
