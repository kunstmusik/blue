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

#### Scenario: First Repeat click

- **WHEN** Repeat is pressed on a powered project whose preference is off
- **THEN** the preference is saved and the repeat stays armed

#### Scenario: Queued notes survive arming

- **WHEN** Repeat is armed while a triggered batch waits for the engine
- **THEN** the batch still sounds

#### Scenario: Replaced trigger

- **WHEN** a trigger replaces one whose script is running
- **THEN** that script finishes within its time limit, its notes are dropped and the session is kept

#### Scenario: Scripts keep their state

- **WHEN** several triggers or beats run scripts while Project Audio stays on
- **THEN** they share one session and On Load runs once

#### Scenario: Edit during preparation

- **WHEN** a project edit other than the Repeat preference discards a manual trigger
- **THEN** the desktop reports that the project changed

#### Scenario: Cancel preparation

- **WHEN** the user stops, panics, presses Escape, turns Project Audio off, edits the project or closes it during preparation
- **THEN** its result is discarded and no note sounds
