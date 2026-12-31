## ADDED Requirements

### Requirement: Realtime output selection

Blue SHALL discover available drivers and output devices explicitly and persist a validated selection for future qualified project playback.

#### Scenario: Driver or device selection

- **WHEN** a user commits an eligible choice
- **THEN** a new supported playback request uses the exact selection and an existing run remains unchanged

#### Scenario: Unavailable device

- **WHEN** a saved choice is missing
- **THEN** the selection remains identifiable and cannot silently select a different device
