## ADDED Requirements

### Requirement: Deliver point edits for the sounding inserted Score gain

For an ordinary Score pass with a confirmed inserted automated gain the desktop SHALL deliver qualified point edits and their Undo and Redo to the same acknowledged writer. It SHALL preserve the original playback clock and SHALL NOT recompile the processor or give a manual preview access to the automated control.

#### Scenario: Edit the sounding curve

- **WHEN** the composer assigns the same enabled control to a Score row then edits its eligible curve
- **THEN** assignment alone does not replace the writer and the point edit updates it on the existing clock
- **AND** Undo and Redo revisit the respective curves at the current playback time

#### Scenario: The writer is unavailable

- **WHEN** a paste is unconfirmed or a curve edit is refused or stale
- **THEN** the desktop preserves the project edit without authorizing a different writer or retrying on an unrelated edit
- **AND** it stops using a session whose ownership is uncertain
