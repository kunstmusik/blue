## ADDED Requirements

### Requirement: Safe initial decisions for pending edits and Revert

The desktop SHALL keep destructive choices out of the initial keyboard action for Settings close, pending project text switches, Track instrument close, project save decisions and Revert. A missing or unknown response MUST cancel. The initiating owner MUST revalidate the pending operation before acting.

#### Scenario: Resolve three choices

- **WHEN** a user closes dirty Settings or a Track instrument, switches with pending text or faces a project save decision
- **THEN** the prompt offers Cancel, Discard and Apply or Cancel, Don't Save and Save in that logical order
- **AND** only an explicit destructive choice may discard edits

#### Scenario: Revert a project

- **WHEN** the project owner presents Revert
- **THEN** the in-window prompt selects Cancel for initial Return and Space and Escape always cancels
- **AND** explicitly choosing Revert may reload only the same current project and draft
