## ADDED Requirements

### Requirement: Desktop audio lifecycle measurements

Blue SHALL report comparable playback and rendering boundaries.

#### Scenario: Silent backend

- **WHEN** only engine samples are observed
- **THEN** device latency stays unverified

#### Scenario: Cancellation

- **WHEN** a cancellation sample is recorded
- **THEN** it includes destination integrity, cleanup and replay eligibility
