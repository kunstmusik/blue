## ADDED Requirements

### Requirement: Independent project recovery and missing example choices

The desktop SHALL preserve committed unsaved edits independently of explicit Save and SHALL offer recovery without overwriting source material or inheriting trust. It SHALL require a fresh choice before repairing conflicting records for a missing Examples folder.

#### Scenario: Recover after forced exit

- **WHEN** a published dirty copy outlives its window
- **THEN** the next launch offers a separate unsaved document without prior grants

#### Scenario: Keep ownership

- **WHEN** two windows edit a file or another writer owns its sibling
- **THEN** each private record remains independent and cleanup preserves foreign bytes

#### Scenario: Undo and replacement

- **WHEN** a save, accepted discard, revert or undo to clean overtakes queued work
- **THEN** stale writes cannot recreate retired work and a veto cannot retire a valid copy

#### Scenario: Repair Examples safely

- **WHEN** a user chooses how to handle missing Examples
- **THEN** only a confirmed current choice may populate an absent folder without changing legacy data
