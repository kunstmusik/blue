## ADDED Requirements

### Requirement: Select and edit multiple notes in a placed roll

The focused Notes editor SHALL select groups via Shift-click, an empty-space drag or Select All. Moving, resizing and deleting the selection SHALL each publish at most one undoable edit to that roll.

#### Scenario: Build and clear the selection

- **WHEN** a user drags a rectangle from empty space and releases in the visible grid
- **THEN** the selection includes the notes intersecting the rectangle in either drag direction
- **AND** Shift-click toggles individual notes, an unmodified empty click clears the selection, and Cmd or Ctrl plus A includes offscreen notes
- **AND** these actions leave playback and history unchanged

#### Scenario: Move and trim as a group

- **WHEN** a composer drags the body or either edge of a selected note
- **THEN** all selected notes preview a shared displacement with group pitch limits, local snap and minimum drag lengths, keeping each opposite edge fixed for a trim
- **AND** a valid release applies the final values once while keeping the selection
- **AND** pressing an unselected note replaces the selection and Shift-drawing in empty space still enters a single note

#### Scenario: Cancel and delete safely

- **WHEN** the editor loses ownership or the selection, geometry or target changes before a command completes
- **THEN** it discards stale group previews and requests without consuming redo
- **AND** Delete or Backspace in the focused roll removes only the selected notes and clears their selection without deleting the placement
