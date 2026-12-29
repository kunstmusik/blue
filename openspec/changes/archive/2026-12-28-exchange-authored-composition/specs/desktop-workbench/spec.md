## ADDED Requirements

### Requirement: Two-way authored composition exchange

Blue SHALL check authored values after edits in both desktop applications.

#### Scenario: Return trip

- **WHEN** the originating application reopens the exchanged copy
- **THEN** the receiver edits survive alongside untouched references and media timing

#### Scenario: Savepoint

- **WHEN** a later edit is undone to the saved state
- **THEN** the project is clean and redo restores the edit
