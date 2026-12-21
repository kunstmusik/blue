## ADDED Requirements

### Requirement: Reviewed Java compatibility observations

Blue SHALL require named, digest-pinned cases and explicit Java authorization before producing Java observations.

#### Scenario: Unapproved input

- **WHEN** a case is unknown or its bytes changed
- **THEN** the host is not run for that case

#### Scenario: Scope

- **WHEN** an approved case is generated
- **THEN** results stay separate from the portable baseline, project playback and audio grants
