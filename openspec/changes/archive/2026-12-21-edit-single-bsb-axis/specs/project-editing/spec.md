## ADDED Requirements

### Requirement: Independent XY axis edits

Blue SHALL provide additive typed setX and setY operations with one value and a widget key, keeping setXy for paired pointer gestures.

#### Scenario: Automated peer

- **WHEN** a Y change arrives with X between two automation points
- **THEN** the X curve and saved widget remain unchanged

#### Scenario: Manual peer

- **WHEN** a change targets the opposite axis of a manual parameter with a divergent fixed value
- **THEN** the original parameter still has its authored value
