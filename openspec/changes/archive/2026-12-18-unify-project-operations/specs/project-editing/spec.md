## ADDED Requirements

### Requirement: Atomic changes and trusted history travel

One desktop command SHALL form one reversible transaction. The document MUST reject stale or invalid edits atomically, including stale equal-value edits. History SHALL distinguish a revisited savepoint from an abandoned branch.

#### Scenario: No-op with redo

- **WHEN** a valid desktop edit leaves values unchanged after undo
- **THEN** the revision, redo entry and playback remain unchanged

#### Scenario: Revisit a savepoint

- **WHEN** a saved text edit is followed by a transport change and an undo
- **THEN** the saved state is clean again at a newer revision and a patch based on the old revision is rejected
