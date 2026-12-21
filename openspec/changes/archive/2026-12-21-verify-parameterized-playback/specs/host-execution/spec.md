## ADDED Requirements

### Requirement: Parameterized performance integrity

Blue SHALL verify a supported parameterized playback path across a change, refusal and recovery without mutating authored automation.

#### Scenario: Valid change

- **WHEN** the installed owner receives a supported control value
- **THEN** the signal reflects that value

#### Scenario: Invalid update

- **WHEN** a write no longer matches the parameter or run
- **THEN** it cannot alter another owner and valid playback can continue
