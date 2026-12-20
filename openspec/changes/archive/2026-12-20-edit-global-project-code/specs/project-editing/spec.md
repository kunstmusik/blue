## ADDED Requirements

### Requirement: Project code fields

The portable document SHALL edit project orchestra, score and tables independently through reversible validated edits.

#### Scenario: Author code

- **WHEN** a field changes and the project is saved and reopened
- **THEN** the field keeps its text, independent instrument fields and CSD section ordering

#### Scenario: Reject stale updates

- **WHEN** a request uses an earlier project revision
- **THEN** the document, saved state and redo remain unchanged
