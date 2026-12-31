## ADDED Requirements

### Requirement: Display the active Score snap grid

The desktop SHALL draw the enabled project snap grid behind SoundObject layer placements and the tempo curve using the same beat coordinates and scale as the respective gestures. It SHALL limit guide work to the visible range, thin dense lines without changing snap destinations and preserve input ownership.

#### Scenario: Change subdivision and disable snap

- **WHEN** the composer switches from beat to sixteenth snap at a scale showing every subdivision
- **THEN** both surfaces show quarter-beat guides at matching horizontal positions
- **AND** disabling snap hides those guides without removing ruler labels or changing authored objects or points

#### Scenario: Cross a meter change

- **WHEN** a project starts in 3/4 and switches to 7/8 at measure two
- **THEN** BAR guides include beats 0, 3 and 6.5 at sufficient scale and finer AUTO subdivisions restart at each measure
- **AND** a fixed beat grid stays anchored to zero through the change

#### Scenario: Scroll across dense steps and changing tempo

- **WHEN** the composer scrolls a sample grid or a fractional frame grid through a tempo ramp
- **THEN** overlapping visible guides remain at the same project coordinates and frame positions follow the project clock
- **AND** dense views can omit intermediate lines while gestures retain every valid destination

#### Scenario: Restore the current geometry

- **WHEN** the composer changes local zoom, undoes a meter edit or reopens a project
- **THEN** the guides agree with the current snap settings and geometry
- **AND** drawing, scrolling and cancelling a drag add no history entry and preserve selection, focus and saved state

#### Scenario: Use a guide on a fractional pixel

- **WHEN** a create, paste or Clips drop lands on the device-pixel edge of its nearest visible subdivision
- **THEN** rounding through the scroll offset and axis does not move the destination one interval early
- **AND** positions between guides retain floor snapping including suppressed dense subdivisions
