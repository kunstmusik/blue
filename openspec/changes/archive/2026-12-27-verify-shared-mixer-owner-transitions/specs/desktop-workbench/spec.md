## ADDED Requirements

### Requirement: Shared Mixer and managed voice acceptance

For an eligible stereo launcher project the desktop SHALL preserve a held Clip and independent managed input ownership through a Score join, selective Track return and supported Mixer edits. Audio acceptance MUST compare actual output with expected levels and timing separately from control or UI observations.

#### Scenario: Return one Track and change a shared return level

- **WHEN** two looping Clips are playing under a held MIDI note, Score joins, one Track returns to Score and the composer adjusts a return fader with rapid Undo and Redo
- **THEN** the same managed MIDI lease remains active and the held note stays audible through join and selective return
- **AND** the held Clip remains on its original phase and only the intended return contribution changes
- **AND** the joined Score, supported Blue Live note, MIDI and preview voices follow their shared instrument fader and Undo without changing the held Clip level

#### Scenario: Release only the intended owners

- **WHEN** preview ends, All Notes Off is issued and Stop All Clips follows
- **THEN** preview release preserves the other voices, All Notes Off retires managed input without ending Score or Clips and Stop All Clips preserves Score
- **AND** an earlier input lease cannot start another note

#### Scenario: Reject an obsolete or foreign trigger

- **WHEN** the input port receives a Blue Live batch from a different document or an obsolete project revision over held Clips and a preview
- **THEN** neither batch sounds and the existing voices continue
- **AND** a current trigger sounds once without replacing the active session

#### Scenario: MIDI device termination during Clips

- **WHEN** a MIDI endpoint disconnects or the device loop receives more held presses than it can track
- **THEN** the loop releases the voices it owns and leaves the existing Clips and independent preview sounding
- **AND** the managed input port remains available for a new explicit connection

#### Scenario: Park and power off

- **WHEN** the composer stops an explicitly powered transport, makes a supported idle fader edit and replays without pending structural changes
- **THEN** the parked session supports managed input and the replayed Score reflects that edit
- **AND** a fresh Disk render after saving and reloading the document reflects the same Score level and Power off retires the input lease and releases the worker generation fence

#### Scenario: Launch on demand

- **WHEN** the composer edits a fader with audio off, launches Clips without holding power and stops the resulting performance
- **THEN** the edit alone starts no performance, the Clips use the current gain and Stop releases the automatic owner
- **AND** immediate Redo leaves audio off, the worker generation fence releases and the stale input lease rejects new notes
