## ADDED Requirements

### Requirement: Author a direct user library PianoRoll

The library owner SHALL bind a user library PianoRoll to the current store, item ID, expected node revision and mount request. The portable model SHALL require the corresponding opaque draft target, generation and direct standalone PianoRoll payload. A validated user resource SHALL preserve authored values through standalone reload. Its save path SHALL require the item revision and SHALL leave all open project histories untouched.

#### Scenario: Edit the intended phrase

- **WHEN** the user saves a phrase to the second of two same-name items, then copies it to a project and edits the library source again
- **THEN** only the second repository item receives the subsequent save, and its prior project transfer retains the earlier phrase

#### Scenario: Reject stale ownership

- **WHEN** another window publishes a newer revision after the draft opened
- **THEN** the older conditional update is rejected, its draft remains recoverable and no stale XML replaces the winning revision

#### Scenario: Retain authored note data

- **WHEN** a note with a custom field and template moves in local beats and its owner is saved and reopened
- **THEN** duration, tuning, template, field value and sibling order survive the round trip
- **AND** an invalid or unchanged follow-up edit leaves authored values, dirty state and redo unchanged
