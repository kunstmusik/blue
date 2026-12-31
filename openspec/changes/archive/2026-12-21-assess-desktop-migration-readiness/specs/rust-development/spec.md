## ADDED Requirements

### Requirement: Repeatable desktop migration assessment

Blue SHALL report the Electron inventory by workflow and dimension alongside individual project outcomes and platform qualification before considering release changes.

#### Scenario: Partial evidence

- **WHEN** a workflow lacks an applicable verification
- **THEN** the assessment keeps the missing evidence visible

#### Scenario: Release decision

- **WHEN** a phase closes with open workflows
- **THEN** release defaults remain unchanged pending a separate decision
