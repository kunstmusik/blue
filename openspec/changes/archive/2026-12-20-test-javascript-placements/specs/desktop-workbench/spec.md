## ADDED Requirements

### Requirement: JavaScript score test

Blue SHALL test only the selected JavaScript placement and its initialization in a fresh granted session.

#### Scenario: Current placement

- **WHEN** the user requests Test on an authorized placement
- **THEN** only that placement runs and a read-only score appears

#### Scenario: Retirement

- **WHEN** the placement changes or the request is cancelled
- **THEN** no late result can replace the current preview
