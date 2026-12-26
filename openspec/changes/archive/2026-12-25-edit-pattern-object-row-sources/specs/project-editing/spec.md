## ADDED Requirements

### Requirement: Address a PatternObject grid inside a Pattern row

A Pattern row source operation SHALL validate the owning row and direct PatternObject key together before editing the grid through project history.

#### Scenario: Source edit isolation

- **WHEN** an inner cell edit is accepted and undone
- **THEN** only that source changes and its original grid returns with the row and outer pattern intact

#### Scenario: Stale source

- **WHEN** a row is replaced while its editor is open
- **THEN** the old edit is refused without changing either grid or history
