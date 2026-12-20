## ADDED Requirements

### Requirement: Bounded desktop host failures

The desktop SHALL bound helper failure handling and preserve control of pending writes.

#### Scenario: Unknown write outcome

- **WHEN** a helper fails during a mutation
- **THEN** the caller reconciles without replay and raw output stays private

#### Scenario: Review a desktop extension

- **WHEN** production code adds a new helper responsibility or Node build step
- **THEN** the dependency audit flags it without blocking existing comparison tooling

#### Scenario: Retire a broken queue

- **WHEN** a lock is poisoned while the layout writer waits
- **THEN** shutdown can wake and retire the writer
