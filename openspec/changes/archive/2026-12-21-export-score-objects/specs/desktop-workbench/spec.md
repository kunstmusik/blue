## ADDED Requirements

### Requirement: Single Score Object export

Blue SHALL export a supported single selected Score Object to standalone XML through a scoped destination prompt.

#### Scenario: Scoped operation and verification

- **WHEN** one eligible Score Object is selected and its export destination is confirmed
- **THEN** Blue publishes standalone XML for that placement without mutating project history, replacing an existing file or applying a stale reply
