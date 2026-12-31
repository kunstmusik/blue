## ADDED Requirements

### Requirement: Sequential Freeze progress and cancellation

A desktop Freeze operation that renders audio SHALL report ordered per-object progress and keep the batch cancellable before publication.

#### Scenario: Prepare the next object

- **WHEN** a selection advances from one staged recording to another object
- **THEN** the dialog identifies the active ordinal and total, action and object, distinguishes staged from queued items and clears the previous render time
- **AND** restore items need no render and no item reports success before the project accepts the batch

#### Scenario: Cancel while a worker is active

- **WHEN** the user cancels before publication with one or more items staged
- **THEN** the worker retires without committing project history or publishing the batch, preserving existing and replacement media
- **AND** the dialog distinguishes pending cancellation from the terminal result and can close after retirement

#### Scenario: Resolve the selection together

- **WHEN** the worker returns a complete batch
- **THEN** only the original authorized selection can publish a single reversible edit and display all rows as complete
- **AND** a rejection or stale result leaves no rows marked successful
