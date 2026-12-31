## ADDED Requirements

### Requirement: Program preferences and application information

The desktop SHALL provide application settings distinct from Project Properties, an About window and access to the local Blue Manual.

#### Scenario: Apply validated defaults

- **WHEN** an author applies valid defaults and creates a project
- **THEN** the new clean document uses the defaults and previously open projects retain their content and history

#### Scenario: Cancel and validation

- **WHEN** input is invalid, saving fails or a draft is cancelled
- **THEN** the previous preferences remain in force

#### Scenario: Application information

- **WHEN** the user selects About Blue or Blue Manual
- **THEN** the corresponding window or local documentation opens, with an actionable diagnostic if documentation is unavailable
