## ADDED Requirements

### Requirement: Hear an installed manual gain while dragging

During eligible ordinary Score playback the desktop SHALL preview an installed manual Master Post gain only while its exact binding, enabled owner and current authored baseline are confirmed. Gesture cancellation SHALL restore the confirmed sound without an edit. A successful release SHALL produce one undoable edit.

#### Scenario: Preview and cancel

- **WHEN** the composer drags the confirmed knob and presses Escape
- **THEN** the preview changes the running sound and cancellation restores the previous value without changing history

#### Scenario: Release and undo

- **WHEN** the composer releases the knob at a new value and then undoes the resulting edit
- **THEN** playback follows the released value and the previous committed value without restarting

#### Scenario: Protect the current owner

- **WHEN** the owner, run or control is stale or the engine lacks ordered preview delivery
- **THEN** no preview is redirected to an unconfirmed processor
- **AND** a failed restoration or uncertain write cannot leave the pass playing an unacknowledged override
