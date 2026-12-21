## ADDED Requirements

### Requirement: Complete Note Processor parameters and presets

Blue SHALL make processor parameter and preset workflows available for every supported family, with a focused code editor for Python and visible tuning details.

#### Scenario: Detached preset

- **WHEN** a user imports a named chain
- **THEN** the processors append as independent rows and the stored template remains unchanged

#### Scenario: Pending edits

- **WHEN** a processor field is invalid or composing
- **THEN** no partial preset or chain is published

#### Scenario: Python source

- **WHEN** the user edits or cancels a nested code draft
- **THEN** only accepted source enters the pending chain
