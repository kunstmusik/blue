## ADDED Requirements

### Requirement: Batch repair of missing project audio

Blue SHALL offer an explicit review of missing project audio and apply confirmed replacements together through project history.

#### Scenario: Repair

- **WHEN** a user confirms replacements for some missing paths
- **THEN** one reversible edit updates matching references without changing the others

#### Scenario: Dismiss

- **WHEN** a picker completes after the repair session ended
- **THEN** the project remains unchanged
