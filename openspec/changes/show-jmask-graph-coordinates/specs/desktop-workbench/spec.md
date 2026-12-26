## ADDED Requirements

### Requirement: Show JMask graph crosshair and point coordinates

The JMask table graph SHALL show the active crosshair, marker and coordinates using the same constrained geometry as the gesture.

#### Scenario: Pointer feedback

- **WHEN** the pointer approaches a point on a scrolled graph
- **THEN** the marker, crosshair and coordinates refer to the same graph location without dirtying the project

#### Scenario: Constrained edit

- **WHEN** a point moves against a locked boundary and the drag is cancelled
- **THEN** the preview reports the constrained value and cancellation restores the saved curve
