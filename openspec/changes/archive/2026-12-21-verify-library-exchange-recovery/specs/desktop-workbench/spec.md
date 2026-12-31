## ADDED Requirements

### Requirement: Shared library exchange and recovery checks

Blue SHALL preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use.

#### Scenario: Concurrent users

- **WHEN** an Electron peer or GPUI helper is writing a library
- **THEN** another client cannot reset the underlying store and a stale save cannot discard the write

#### Scenario: Exchange

- **WHEN** a user exports supported resources through either client
- **THEN** the equivalent XML contains the same payloads and can be read by the other client
