## ADDED Requirements

### Requirement: Prepare multiple shared Orchestra voices

The compiler SHALL preserve independent voice and writer identity in eligible fixed multi-instrument shared programs.

#### Scenario: Sparse owners in a different Mixer order

- **WHEN** multiple supported numeric instruments are prepared in a different order from the Mixer
- **THEN** each has a distinct private range and uses its original bus, and the Mixer declaration and event run after all voices

#### Scenario: Prepare one edit

- **WHEN** a selected instrument changes while another body is also edited
- **THEN** only the requested source becomes a candidate and no other change is implicitly published

#### Scenario: Refuse an unsafe layout

- **WHEN** an event cannot retain its target, fractional p1 or required fields, or a strip owner changes
- **THEN** the companion refuses preparation without modifying the project or installed graph
