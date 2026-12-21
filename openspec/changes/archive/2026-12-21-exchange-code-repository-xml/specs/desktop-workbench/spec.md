## ADDED Requirements

### Requirement: Code repository XML exchange and recovery

Blue SHALL support explicit XML import and export of saved code with revision checks and recoverable conflict diagnostics.

#### Scenario: Stale import

- **WHEN** the repository changes during selection or confirmation
- **THEN** the stale replacement cannot overwrite the newer tree

#### Scenario: Export

- **WHEN** a user chooses a new XML path
- **THEN** saved content is exported without changing the repository
