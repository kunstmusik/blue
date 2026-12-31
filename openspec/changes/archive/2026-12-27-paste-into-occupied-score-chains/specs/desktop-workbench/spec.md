## ADDED Requirements

### Requirement: Paste a sounding effect into an occupied Score chain

During eligible ordinary Score playback the Mixer SHALL paste an independent copy of a qualified unbound effect immediately after the selected entry in an occupied Pre or Post chain. Each accepted change SHALL reach audio in one complete revision while retaining unaffected processing state and Master-last execution.

#### Scenario: Insert between a saved trim and a Send

- **WHEN** the composer copies a sounding Master delay and pastes after the saved trim preceding a manual Send
- **THEN** Copy leaves history and audio unchanged and Paste selects a fresh delay between the trim and the Send
- **AND** the copy starts with empty memory while the original continues processing the sum

#### Scenario: Reorder and travel through history

- **WHEN** the composer moves the copy ahead of the trim and then past the Send and uses Undo and Redo after each change has settled
- **THEN** the confirmed stereo output follows the authored order and moves preserve the running copy without retriggering the Score
- **AND** undoing Paste restores the saved chain and redoing Paste restores its authored copy identity with fresh processing state

#### Scenario: Reject an obsolete insertion point

- **WHEN** a selected paste anchor becomes stale before submission
- **THEN** the Mixer neither appends nor retargets the copy and the rejected request produces no history or audio revision
