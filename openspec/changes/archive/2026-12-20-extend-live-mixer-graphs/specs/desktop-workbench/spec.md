## ADDED Requirements

### Requirement: Multiple live mixer destinations

The desktop SHALL route compatible channels across multiple installed mixer destinations during playback.

#### Scenario: Reroute a channel

- **WHEN** a channel moves between qualified submixes
- **THEN** its audio follows the new route while independent channels continue

#### Scenario: Reject unsafe routing

- **WHEN** an edit references a missing destination or creates feedback
- **THEN** the installed graph remains unchanged
