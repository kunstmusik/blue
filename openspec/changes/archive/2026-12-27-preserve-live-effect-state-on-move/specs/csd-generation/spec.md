## ADDED Requirements

### Requirement: Stateful startup effect ownership during a live reorder

A qualified live Mixer plan SHALL identify each eligible stateful startup processor independently of its position and use that one processor for every surviving order in the same run. Ordinary generation and authored XML MUST remain independent of runtime storage.

#### Scenario: Two identical delay definitions in the same chain

- **WHEN** either delay moves past a gain in the same qualified Master Post chain
- **THEN** the changed order identifies each original processor exactly once and consumes no replacement slot or compiler submission
- **AND** each delay keeps its own stored samples and bindings

#### Scenario: Decline a different processor

- **WHEN** the body, dependencies, effective layout or owner identity no longer match the qualified startup processor
- **THEN** the change cannot pass as a reorder
- **AND** fresh ordinary generation uses the authored definitions regardless of the live decision

#### Scenario: Bypass a qualified delay and restore it

- **WHEN** the same startup delay is disabled and enabled again without removal
- **THEN** its paused history resumes on that owner alone
- **AND** the bypass interval neither advances that delay nor invokes a replacement
