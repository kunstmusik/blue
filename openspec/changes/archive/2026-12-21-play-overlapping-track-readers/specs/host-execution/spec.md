## ADDED Requirements

### Requirement: Concurrent scheduled Score readers

Blue SHALL install each prepared recording with an exact acknowledgement and run qualified events on independent readers.

#### Scenario: Concurrent audio

- **WHEN** two verified events overlap in one eligible pass
- **THEN** each contributes its intended signal

#### Scenario: Teardown

- **WHEN** a pass ends or is cancelled
- **THEN** media stays alive until the owning reader is retired and the process reaped

#### Scenario: Replay

- **WHEN** a recording is replaced between plays
- **THEN** fresh preparation uses the new recording
