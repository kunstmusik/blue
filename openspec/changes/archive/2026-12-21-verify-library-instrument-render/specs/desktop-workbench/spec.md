## ADDED Requirements

### Requirement: Library instrument transfer through disk rendering

Blue SHALL verify a disposable Unified Libraries GenericInstrument through project transfer, project history, save and reopen, CSD and offline rendering.

#### Scenario: Transfer

- **WHEN** a saved library instrument is copied into the project arrangement
- **THEN** the user can undo and redo the transfer and reopen the saved project with the same instrument

#### Scenario: Audio

- **WHEN** the reopened fixture is rendered to disk
- **THEN** a real WAV has the expected format, duration, pitches and silent intervals
