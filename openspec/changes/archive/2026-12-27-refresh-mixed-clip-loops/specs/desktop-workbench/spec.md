## ADDED Requirements

### Requirement: Refresh a numeric loop alongside recordings

The desktop SHALL coalesce eligible synth loop changes, undo and redo during established mixed playback, retaining the last good version on refusal.

#### Scenario: Edit and stop

- **WHEN** a composer changes a looping synth note while two recordings play
- **THEN** the current cycle finishes before the accepted change sounds at repeat, both recordings continue and Stop retires pending work

#### Scenario: Blue Live changes during a mixed pass

- **WHEN** a composer adds a Blue Live cell, changes and undoes a mixed loop note and then undoes the cell addition
- **THEN** earlier prepared results are superseded and the waiting notice clears as soon as the compatible graph is restored

### Requirement: Defer refresh during pending Clips crossings

The desktop SHALL keep only the latest eligible refresh while any accepted command awaits its crossing on a refreshable graph, including synth-only and private Machine passes.

#### Scenario: Pending Track on another loop

- **WHEN** the composer edits a loop while a different Track awaits a quantized relaunch or Return to Score
- **THEN** the worker continues serving Stop and cancellation, observes the command outcome and retries the latest eligible update after pending Tracks clear
