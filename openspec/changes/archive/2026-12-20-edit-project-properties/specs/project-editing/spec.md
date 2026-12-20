## ADDED Requirements

### Requirement: Project property edits

The document SHALL support validated reversible project settings without altering machine preferences or unrelated authored fields.

#### Scenario: Change render settings

- **WHEN** a valid settings update commits and is saved
- **THEN** a reload retains the fields and applicable CSD header values

#### Scenario: Keep old data

- **WHEN** a user edits an unrelated property
- **THEN** unchanged historical values and optional field presence survive
