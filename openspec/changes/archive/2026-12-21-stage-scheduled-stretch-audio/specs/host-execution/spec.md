## ADDED Requirements

### Requirement: Private prepared Track media

Blue SHALL prepare immutable source and derived recordings under a bounded grant, retaining only validated media and cleaning up failures.

#### Scenario: Derive

- **WHEN** a qualified clip requires a constant speed change
- **THEN** only the stock recipe consumes a verified private source

#### Scenario: Cancellation

- **WHEN** the caller cancels preparation
- **THEN** the child and temporary resources retire without publishing an event

#### Scenario: Replacement

- **WHEN** source bytes change before launch
- **THEN** the host refuses the stale plan
