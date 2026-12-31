## ADDED Requirements

### Requirement: Author a direct Clips bin PianoRoll

The portable model SHALL validate a Clips bin PianoRoll by document, revision, ClipsSlot (scene, group and Track IDs), expected clip ID and direct PianoRoll payload. A valid gesture SHALL preserve scene, group, Track, mode, duration, color, authored quantization and independent copies. An old command SHALL fail atomically after move or replacement.

#### Scenario: Edit the intended phrase

- **WHEN** the composer adds a note in the second of two identically named bin rolls and duplicates that clip
- **THEN** the two rolls initially have equivalent authored notes and distinct runtime identities, and moving the copied note affects only the copy

#### Scenario: Reject stale ownership

- **WHEN** the clip moves to another scene, its old slot is reused and a delayed resize arrives
- **THEN** neither roll changes and the user can reopen the moved clip at its new address

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged
