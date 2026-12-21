## ADDED Requirements

### Requirement: Live Code run ownership

Blue SHALL keep evaluation scoped to the initiating editor and active Project Audio run.

#### Scenario: Stopped run

- **WHEN** a new run replaces the requested session
- **THEN** the queued evaluation cannot target the new session

#### Scenario: Accepted code

- **WHEN** an authorized evaluation reaches the intended run
- **THEN** the controlled engine output reflects that edit
