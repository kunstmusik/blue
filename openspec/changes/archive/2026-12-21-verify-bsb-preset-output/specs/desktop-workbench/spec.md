## ADDED Requirements

### Requirement: BSB preset generation and persistence

Blue SHALL verify recall through the editor and check the generated parameter value in the next render.

#### Scenario: Recall

- **WHEN** a performer selects a preset with a different bound value
- **THEN** the generated instrument uses the recalled value

#### Scenario: Persistence

- **WHEN** a recall is undone, redone and saved
- **THEN** the reopened project retains the resulting preset and control state
