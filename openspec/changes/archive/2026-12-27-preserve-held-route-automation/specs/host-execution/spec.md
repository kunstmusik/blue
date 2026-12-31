## ADDED Requirements

### Requirement: Preserve held route automation at the next block

A native engine advertising route automation handoff SHALL apply the active curve to a confirmed route even when an earlier manual write drains after automation has produced a held value. A client requiring this guarantee SHALL check support before using the route automation path.

#### Scenario: Install before the next drain

- **WHEN** a manual Send or Subchannel write is queued after a block begins and automation installs before that write drains
- **THEN** the active definition remains audible on the next block even when its value has stopped changing
- **AND** a new definition installed after a release receives the same protection

#### Scenario: Release without reassignment

- **WHEN** a definition has been deleted and the stored manual value is restored
- **THEN** the deleted definition cannot regain control
- **AND** an unrelated gate or stale write cannot change automation ownership
