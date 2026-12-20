## ADDED Requirements

### Requirement: Scheduled Track media

The Rust playback path SHALL implement scheduled track media within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** an eligible linked Track is prepared and played
- **THEN** the verified source, seek, audible range and route belong to that pass

#### Scenario: Reject unsupported publication

- **WHEN** media changes, cannot be prepared or misses a deadline
- **THEN** the stale input cannot be published as a successful revision
