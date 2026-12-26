## ADDED Requirements

### Requirement: Concurrent prepared stretch on independent Tracks

The host SHALL isolate simultaneous prepared readers by Track, placement and run, sharing only verified identical derivatives. A tempo variation inside a stretched pass SHALL remain unsupported.

#### Scenario: Overlapping readers

- **WHEN** two Tracks use overlapping excerpts with different stretch recipes
- **THEN** each contributes its own expected signal and their combined stereo output agrees with offline rendering

#### Scenario: Changed source

- **WHEN** a source is replaced during preparation or a run is cancelled
- **THEN** stale derivatives cannot enter a new run and unused resources are reclaimed

#### Scenario: Ramp crossing

- **WHEN** a stretched pass crosses a ramp or a small tempo step
- **THEN** preparation reports the limitation before adoption and never approximates the pass at its initial tempo
