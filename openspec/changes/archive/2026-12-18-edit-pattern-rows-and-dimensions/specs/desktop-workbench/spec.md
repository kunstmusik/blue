## ADDED Requirements

### Requirement: Pattern row and timing controls

The desktop SHALL place row controls below the name and mute column and editable beat and subdivision counts above the grid. It SHALL route accepted edits through project history and preserve selection by position during a row mutation.

#### Scenario: Move similar rows

- **WHEN** two rows have matching names and the selected row moves
- **THEN** selection follows the moved row without comparing its label, including through undo and redo

#### Scenario: Empty pattern

- **WHEN** the last row is removed
- **THEN** the grid allows adding a new row and never displays an editable buffer belonging to the removed row

#### Scenario: Set grid timing

- **WHEN** a user edits the displayed counts and commits a valid value
- **THEN** the grid, step count, history and playback state reflect the accepted edit and a cancelled or invalid value has no lasting effect
