## ADDED Requirements

### Requirement: Machine automation point gestures

Blue SHALL support placement-local point gestures and retain the correct phase and parameter throughout each gesture.

#### Scenario: Gesture end

- **WHEN** a value or point drag finishes
- **THEN** the result is one undoable edit to the intended parameter

#### Scenario: Cancel

- **WHEN** the gesture is cancelled or loses its target
- **THEN** the original values are retained
