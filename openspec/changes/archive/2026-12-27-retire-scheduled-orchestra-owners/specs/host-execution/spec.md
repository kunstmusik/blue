## ADDED Requirements

### Requirement: Retire a scheduled assignment without cutting off sounding notes

For a supported scheduled Orchestra assignment the host SHALL be able to withdraw its original owner and restore the same owner with the last acknowledged source. It SHALL bind these operations to the running session, the installed assignment, the Score revision and the engine's structural capability. Pending project text MUST NOT be evaluated by a withdrawal or a restoration.

#### Scenario: Withdraw and restore a voice

- **WHEN** the original assignment is disabled or removed while a note is held and the engine confirms withdrawal
- **THEN** that note and its Mixer path continue through release, and later attacks for the missing assignment do not sound
- **AND** restoring the original identity enables later attacks without replaying missed notes

#### Scenario: Prevent ownership transfer

- **WHEN** an assignment with the same number is substituted, an operation is stale or the engine cannot apply structural changes
- **THEN** the host does not install that assignment on the old route or claim an unconfirmed change
- **AND** an ambiguous result cannot authorize subsequent writes
