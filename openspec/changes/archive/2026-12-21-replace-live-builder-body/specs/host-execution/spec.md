## ADDED Requirements

### Requirement: Scheduled BlueSynthBuilder body replacement

Blue SHALL admit a stable numeric BlueSynthBuilder with fixed scalar controls to scheduled instrument body replacement.

#### Scenario: Accepted instrument

- **WHEN** only the eligible body changes
- **THEN** held voices continue and new attacks use the new body

#### Scenario: Changed dependency

- **WHEN** the startup control or global dependencies change
- **THEN** body publication is refused without replacing the running voice
