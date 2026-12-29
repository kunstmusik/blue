## ADDED Requirements

### Requirement: Migration evidence reconciliation

Blue SHALL publish a traceable candidate assessment without selecting a release.

#### Scenario: Evidence gap

- **WHEN** an applicable check is missing or simulated only
- **THEN** the report names the remaining check, priority and consequence for release

#### Scenario: Rollback

- **WHEN** a return to Electron is evaluated
- **THEN** verified recovery steps and unsupported cases are listed separately
