## ADDED Requirements

### Requirement: Scheduled Score dependency qualification

The Rust playback path SHALL implement scheduled score dependency qualification within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** a parameterized score is prepared
- **THEN** startup channels and dependencies match the instrument and mixer that will play

#### Scenario: Reject unsupported publication

- **WHEN** an edit replaces a frozen dependency or an unsupported feature is present
- **THEN** publication fails closed and ordinary playback remains available before startup
