## ADDED Requirements

### Requirement: Focused performance input

Blue SHALL route Virtual Keyboard and managed hardware through an explicit direct or focused destination, declining unavailable targets.

#### Scenario: Focused assignment

- **WHEN** the selected instrument is admitted in the current run
- **THEN** play and release use the resolved target and original press

#### Scenario: No eligible target

- **WHEN** the selected target is unavailable
- **THEN** focus mode reports the limitation without sounding another instrument
