## ADDED Requirements

### Requirement: Track instrument edits

Creating, clearing and editing the instrument of a Track MUST be typed operations on the Track's stable identity with exact undo and redo.

#### Scenario: Replace and undo

- **WHEN** a new instrument replaces a Track's instrument and the edit is undone
- **THEN** the earlier instrument returns with its identity, contents and automation

#### Scenario: Missing Track

- **WHEN** an edit names a Track or instrument that no longer exists
- **THEN** the project does not change
