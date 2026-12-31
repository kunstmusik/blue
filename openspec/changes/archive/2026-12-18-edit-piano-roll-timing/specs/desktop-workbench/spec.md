## ADDED Requirements

### Requirement: Configure snap and the ruler in Notes

The desktop SHALL expose a snap toggle, step menu and ruler dialog and display the effective primary and optional secondary formats.

#### Scenario: Toggle snapping independently

- **WHEN** the composer presses the snap button or Alt+S in the roll and chooses a new step
- **THEN** note gestures and the grid use the new roll setting without changing score snap

#### Scenario: Apply or abandon the dialog

- **WHEN** the composer confirms a local ruler change
- **THEN** one history entry updates the visible rows
- **AND** cancellation, Escape or an obsolete dialog cannot change any roll
