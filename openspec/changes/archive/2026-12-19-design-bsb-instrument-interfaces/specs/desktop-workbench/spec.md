## ADDED Requirements

### Requirement: BlueSynthBuilder design mode

The Orchestra interface SHALL offer a reversible designer for selected instruments while keeping design gestures separate from performance.

#### Scenario: Design a nested instrument

- **WHEN** the user enters a group and moves or resizes its child
- **THEN** the preview uses local coordinates, honors snapping and publishes at most one typed edit on release

#### Scenario: Set properties

- **WHEN** the user selects a control or edits grid settings
- **THEN** the inspector targets the current instrument and the document saves valid edits through history

#### Scenario: Cancel a design gesture

- **WHEN** the user cancels or a gesture loses its frame, geometry or target
- **THEN** the document stays unchanged and no performance gesture is delivered
