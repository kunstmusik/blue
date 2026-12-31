## ADDED Requirements

### Requirement: Machine preview runtime selection

Blue SHALL generate Machine Test output with the same supported runtime gates as the selected project and an isolated instrument scope.

#### Scenario: Denied runtime

- **WHEN** a script would need an unavailable host
- **THEN** no script starts and a diagnostic is returned

#### Scenario: Private output

- **WHEN** a supported Machine is tested
- **THEN** preview notes use the detached placement and preserve the project and playback state
