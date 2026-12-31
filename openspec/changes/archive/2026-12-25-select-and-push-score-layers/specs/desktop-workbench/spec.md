## ADDED Requirements

### Requirement: Select and push Score layers

The Score SHALL select layers from their headers and push a contiguous top-level selection up or down by one row in the same group.

#### Scenario: Move a block

- **WHEN** a focused contiguous selection has a preceding sibling and the composer presses Alt+Up
- **THEN** the selection moves one position with internal order intact and a single history entry

#### Scenario: Boundary

- **WHEN** a selection spans groups or is already at the requested edge
- **THEN** the request leaves history and authored data unchanged
