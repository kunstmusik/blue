## ADDED Requirements

### Requirement: Score note processor chains

The desktop SHALL edit ordered Score note processor chains through a staged dialog and project history.

#### Scenario: Save a chain

- **WHEN** a user edits and reorders processors and saves
- **THEN** use that order on the next generation and make one reversible project edit

#### Scenario: Dismiss or reject

- **WHEN** a user cancels or the captured target is stale or invalid
- **THEN** preserve the committed chain and undo branch
