## ADDED Requirements

### Requirement: Orchestra BlueSynthBuilder authoring commands

Orchestra SHALL expose creation and guarded Generic conversion using the active project history.

#### Scenario: Settle before converting

- **WHEN** the user requests conversion with pending code
- **THEN** valid text is retained and an invalid or stale request leaves the original recoverable

#### Scenario: Show the result

- **WHEN** the user selects a newly created or converted builder
- **THEN** the existing builder editor opens and save and reopen retain the result
