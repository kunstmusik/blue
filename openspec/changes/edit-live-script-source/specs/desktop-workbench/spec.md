## ADDED Requirements

### Requirement: Edit scripted Blue Live cells

Blue SHALL edit scripted Blue Live cells.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses to select an existing Python, JavaScript, or Clojure cell and Apply its source draft
- **THEN** Blue SHALL store the new source as one undoable edit and retain the existing authorization state
- **AND** Blue SHALL preserve the earlier source on cancellation, stale selection or undo
