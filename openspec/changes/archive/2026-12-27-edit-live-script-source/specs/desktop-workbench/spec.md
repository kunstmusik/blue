## ADDED Requirements

### Requirement: Edit scripted Blue Live cells

Blue SHALL edit scripted Blue Live cells.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses to select an existing Python, JavaScript, or Clojure cell and Apply its source draft
- **THEN** Blue SHALL store the new source as one undoable edit and retain the existing authorization state
- **AND** Blue SHALL preserve the earlier source on cancellation, stale selection or undo

#### Scenario: Keep draft actions reachable

- **WHEN** a composer edits a disabled script cell at 120% zoom in a 900 × 650 default window
- **THEN** both Apply and Close remain visible beneath the source without covering the selected cell
- **AND** when a higher zoom cannot fit all content, scrolling reaches both commands without changing or submitting the draft
