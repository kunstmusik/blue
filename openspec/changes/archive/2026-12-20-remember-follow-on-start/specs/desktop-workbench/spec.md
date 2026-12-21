## ADDED Requirements

### Requirement: Independent playback start preference

Blue SHALL persist both follow preferences and apply the start rule to a confirmed new performance.

#### Scenario: Preferred start

- **WHEN** follow-on-start is enabled and follow was saved off
- **THEN** a confirmed performance starts following without overwriting the saved choice

#### Scenario: Disabled

- **WHEN** follow-on-start is off
- **THEN** a new performance uses the saved follow choice
