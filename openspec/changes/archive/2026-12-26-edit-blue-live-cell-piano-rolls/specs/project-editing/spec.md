## ADDED Requirements

### Requirement: Author a direct Blue Live cell PianoRoll

The portable model SHALL validate a Blue Live cell PianoRoll by document, revision, BlueLiveSlot (column and row), stable live object ID and direct PianoRoll payload. A valid gesture SHALL retain the Live object ID, slot, enablement, set membership, trigger assignments, tempo, repeat and Live Code. A stale coordinate or foreign cell ID SHALL fail atomically.

#### Scenario: Edit the intended phrase

- **WHEN** a disabled roll in a saved set receives a note while an enabled sibling has the same name
- **THEN** only the disabled cell's authored notes change and an explicit preparation by its ID sees the updated phrase

#### Scenario: Reject stale ownership

- **WHEN** a row insertion shifts the edited cell and the previous coordinates now hold an independent copy
- **THEN** the previous gesture fails, a fresh projection resolves the surviving ID and undo restores the original structure without aliasing the copy

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged
