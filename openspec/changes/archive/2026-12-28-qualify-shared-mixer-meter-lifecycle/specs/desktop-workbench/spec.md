## ADDED Requirements

### Requirement: Distinguish meter readings from unavailable shared audio

Shared Mixer telemetry SHALL be attributable to the current run and SHALL NOT create document history or invent levels for missing samples.

#### Scenario: Route changes

- **WHEN** the monitored path changes while audio continues
- **THEN** eligible readings follow the new signal and clearing retained peaks leaves project content unchanged

#### Scenario: Disable and restart

- **WHEN** metering or playback stops and later resumes
- **THEN** stale readings cannot be mistaken for the new performance
