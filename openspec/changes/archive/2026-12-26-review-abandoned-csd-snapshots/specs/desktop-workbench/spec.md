## ADDED Requirements

### Requirement: Review abandoned temporary Csound documents

The desktop SHALL offer review of abandoned CSD snapshots with Keep as default, never remove project recovery data, and refuse deletion of active, replaced or unverifiable Rust-owned snapshots.

#### Scenario: Legacy project folder

- **WHEN** an old generated candidate exists beside a project and another window opens that folder
- **THEN** a single review lists candidates and cancellation leaves every file intact

#### Scenario: Abnormal termination

- **WHEN** a new launch encounters a Rust-owned snapshot from an exited session
- **THEN** only matching inactive snapshot bytes are eligible for cleanup

#### Scenario: Replaced or failed entry

- **WHEN** a file is changed or cannot be removed after a prompt
- **THEN** the remaining results are reported individually and unrelated files survive
