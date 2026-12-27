## ADDED Requirements

### Requirement: Author a direct Project SoundObject PianoRoll

The project publication path SHALL validate document, shared definition ID, revision and baseline canonical XML. The portable draft SHALL validate its captured target, draft generation and direct PianoRoll payload. The detached resource SHALL combine validated roll and common edits without losing project timing or authored fields. One accepted definition replacement SHALL update all linked Instances, retaining their own overrides and preserving detached copies.

#### Scenario: Edit the intended phrase

- **WHEN** two Instances share a roll and a third placement holds an independent copy, then the definition's note and name are saved together
- **THEN** the two Instances resolve the new phrase with original placement timing, the copy is independent and project undo and redo restore the corresponding values and references

#### Scenario: Reject stale ownership

- **WHEN** a different revision replaces a definition before its prior draft is published
- **THEN** the earlier publication is rejected with no writes, changes to project history or automatic retry

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged
