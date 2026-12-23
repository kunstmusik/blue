## MODIFIED Requirements

### Requirement: Blue Live performance workspace

The desktop SHALL keep Blue Live content in project history and submit eligible cells through managed input. Preparation MUST run off the UI thread and be cancellable.

#### Scenario: Edit a cell

- **WHEN** an edit is accepted
- **THEN** undo restores the prior content and the redone content survives a save and reload

#### Scenario: Trigger a batch

- **WHEN** selected cells are available to the powered project
- **THEN** all eligible notes enter the same managed owner or the batch is rejected

#### Scenario: Retire a repeat

- **WHEN** the project or performance is replaced
- **THEN** the prior repeat cannot trigger again

#### Scenario: Cancel preparation

- **WHEN** the user stops, panics, turns Project Audio off, edits the cell or closes the project during preparation
- **THEN** its result is discarded and no note sounds
