## ADDED Requirements

### Requirement: Pattern Layer Group grid gestures

Score SHALL render Pattern Layer Groups on the shared beat axis and commit at most one command per completed stroke.

#### Scenario: Skipped cells

- **WHEN** a press on inactive cell 2 moves to cell 6 over a different row and back to 4
- **THEN** cells 2 through 6 on the pressed row are active and no other row changes

#### Scenario: Erase and cancel

- **WHEN** a stroke starts on an active cell and loses focus before release
- **THEN** the erase preview disappears without changing the project

#### Scenario: Shared geometry

- **WHEN** the user scrolls and changes magnification
- **THEN** active block edges, hit tests and the single playhead agree with ruler beats

#### Scenario: Reachable last cell

- **WHEN** painting activates index 16 at length 4
- **THEN** the grid contributes 68 beats to horizontal extent, erasing back to index 15 contributes 64 and undo and reload recompute from active cells without counting padding

#### Scenario: Embedded source navigation

- **WHEN** the grid replaces the source bar
- **THEN** the header still opens the correct same-name GenericScore or supported non-Generic source without creating an occurrence selection

#### Scenario: Change the Pattern Layer Group step length

- **WHEN** the composer chooses Set Step Length… on a group spacer
- **THEN** the dialog displays the current length in beats and applying a different valid integer updates that group in one undoable operation

#### Scenario: Invalid or cancelled length

- **WHEN** the composer enters a fractional, nonpositive, malformed or overflowing length
- **THEN** the dialog explains the error and blocks submission, and Cancel or Escape discards the draft without changing cells, timing or history
