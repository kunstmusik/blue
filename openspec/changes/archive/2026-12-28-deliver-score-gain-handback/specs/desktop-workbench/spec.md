## ADDED Requirements

### Requirement: Follow automation removal and history on a confirmed inserted Score gain

The desktop SHALL reconcile removal of one eligible inserted gain assignment and its Undo and Redo with the acknowledged private control during ordinary Score playback. It SHALL keep manual previews and writes off this private pair.

#### Scenario: Remove and restore the active line

- **WHEN** the composer removes the assigned line and invokes Undo then Redo during playback
- **THEN** the same confirmed processor follows the authored fixed amount, the elapsed curve and the fixed amount again
- **AND** the project retains each history operation independently of the audio result

#### Scenario: Another change arrives before acknowledgement

- **WHEN** a request is superseded, refused or delayed
- **THEN** only the latest eligible intent can follow the actual acknowledged owner
- **AND** no unrelated edit retries a refusal or borrows a stale or uncertain writer
