## ADDED Requirements

### Requirement: Independent desktop project sessions

A composer SHALL retain the same session across layout changes. File publication MUST preserve accepted edits and the previous saved checkpoint on failure.

#### Scenario: Competing write

- **WHEN** applying an edit during Save succeeds but another writer changed the file
- **THEN** playback is invalidated, the new edit remains undoable and dirty, and the other file is intact

#### Scenario: Independent panel identity

- **WHEN** a user reorders the tabs or rebuilds the layout and selects another score
- **THEN** the actual score editor opens for that target with all unrelated buffers intact
