## ADDED Requirements

### Requirement: Recover from missing or externally modified save targets

Blue SHALL preserve in-memory changes and identify a recovery action when a project disappears or a competing save prevents publication.

#### Scenario: Missing file

- **WHEN** the destination no longer exists
- **THEN** Save identifies the affected path and recommends Save As without recreating it

#### Scenario: Competing publication

- **WHEN** a peer has modified the target
- **THEN** the peer’s file remains untouched and a new destination can receive the current edits
