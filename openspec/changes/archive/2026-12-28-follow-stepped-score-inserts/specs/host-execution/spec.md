## ADDED Requirements

### Requirement: Follow an authored STEP line on an inserted ordinary Score gain

The host SHALL preserve the shape and elapsed Score time of a qualifying inserted stereo gain with STEP automation, strictly ordered points and inactive numeric resolution.

#### Scenario: Adopt between two step points

- **WHEN** the gain enters the ordinary Score between two authored points
- **THEN** it uses the preceding level until the first evaluation at or beyond the next point
- **AND** subsequent edits and Undo retain the same curve kind and playback clock

#### Scenario: Return from a manual preview

- **WHEN** a released stepped gain returns to automation after a manual preview
- **THEN** the elapsed step takes ownership and an earlier preview cannot overwrite it
- **AND** an unsupported curve or positive resolution cannot borrow that writer
