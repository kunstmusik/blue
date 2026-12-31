## ADDED Requirements

### Requirement: Follow committed knob changes on a released inserted Score gain

The desktop SHALL deliver a proven fixed amount edit and its Undo and Redo to the same confirmed private processor after automation removal during ordinary Score playback.

#### Scenario: Change the released amount and restore automation

- **WHEN** the composer changes the released gain, uses Undo and Redo and reassigns its line
- **THEN** the same gain follows the committed amounts and resumes its line at elapsed playback time
- **AND** no general manual writer is authorized by the fixed value

#### Scenario: The release is unresolved

- **WHEN** a change competes with release, reassignment or a refused or uncertain delivery
- **THEN** only changes proven against the current acknowledgement may reach audio
- **AND** an unsupported change remains a project edit without replaying a rejected mode transition

## MODIFIED Requirements

### Requirement: Follow automation removal and history on a confirmed inserted Score gain

The desktop SHALL reconcile removal of one eligible inserted gain assignment and its Undo and Redo with the acknowledged private control during ordinary Score playback. It SHALL exclude this pair from general manual preview and write operations. A dedicated private amount operation requires a confirmed release.

#### Scenario: Remove and restore the active line

- **WHEN** the composer removes the assigned line and invokes Undo then Redo during playback
- **THEN** the same confirmed processor follows the authored fixed amount, the elapsed curve and the fixed amount again
- **AND** the project retains each history operation independently of the audio result

#### Scenario: Another change arrives before acknowledgement

- **WHEN** a request is superseded, refused or delayed
- **THEN** only the latest eligible intent can follow the actual acknowledged owner
- **AND** no unrelated edit retries a refusal or borrows a stale or uncertain writer
