## ADDED Requirements

### Requirement: Use the Send editor on a playing saved mix

A supported saved Send SHALL remain independently editable through the desktop controls while shared playback is active. A cancelled gesture SHALL restore the saved amount without a history edit.

#### Scenario: Preview and cancel

- **WHEN** the user starts a supported Send edit during playback and presses Escape
- **THEN** the signal returns to the earlier contribution and the stored amount remains unchanged

#### Scenario: Commit and Undo

- **WHEN** the user commits one gesture, undoes it and redoes it
- **THEN** the stored and audible values follow each action once, with no additional playback owner
