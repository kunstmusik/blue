## ADDED Requirements

### Requirement: Copy Live Space material to Clips

Blue SHALL allow a supported Blue Live object to be copied to a chosen Track and scene with the Clips destination dialog.

#### Scenario: Scene transfer

- **WHEN** the user confirms a valid target
- **THEN** an independent clip is added and the Live Space object stays intact

#### Scenario: Stale selection

- **WHEN** the project or slot has changed
- **THEN** the transfer cannot overwrite the new contents
